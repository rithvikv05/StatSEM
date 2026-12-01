//! Correlation-matrix PLS kernel for ordinal indicators. This kernel does not
//! yet provide observation scores, PLSc or app interface integration.
use crate::{inference, linalg, model, ordinal, rng, stats};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct BootstrapOptions {
    pub samples: usize,
    pub seed: u64,
    pub alpha: f64,
}
impl Default for BootstrapOptions {
    fn default() -> Self { Self { samples:200, seed:42, alpha:0.05 } }
}

fn parameter_map(result: &Value, spec: &Value) -> Result<BTreeMap<String,f64>, String> {
    let parsed = model::parse(spec)?;
    let mut values = BTreeMap::new();
    for b in &parsed.blocks { for id in &b.indicators { for (prefix,field) in [("weight","outer_weights"),("loading","outer_loadings")] {
        let value=result["measurement"][field][&b.id][id].as_f64().ok_or_else(|| format!("Missing {prefix} for {}: {id}",b.id))?;
        values.insert(format!("{prefix}:{}->{id}",b.id),value);
    }}}
    for [from,to] in &parsed.paths {
        let value=result["structural"]["path_coefficients"][to][from].as_f64().ok_or_else(|| format!("Missing path {from}->{to}"))?;
        values.insert(format!("path:{from}->{to}"),value);
    }
    for b in &parsed.blocks { if parsed.paths.iter().any(|[_,to]| to==&b.id) {
        let value=result["structural"]["r_squared"][&b.id].as_f64().ok_or_else(|| format!("Missing R² for {}",b.id))?;
        values.insert(format!("r2:{}",b.id),value);
    }}
    Ok(values)
}

/// Percentile bootstrap with independent seeded case draws. Each draw re-fits
/// ordinal thresholds, correlations and PLS; incomplete/nonconvergent draws
/// are discarded and at least 80% must succeed.
pub fn bootstrap(columns: Vec<String>, rows: Vec<Vec<Value>>, spec: Value, settings: Value, ordinal_columns: Vec<String>, options: BootstrapOptions) -> Result<Value,String> {
    if !(20..=1000).contains(&options.samples) || !options.alpha.is_finite() || !(0.0..0.5).contains(&options.alpha) || options.alpha==0.0 { return Err("Ordinal bootstrap requires 20–1000 samples and alpha between 0 and 0.5".into()); }
    if settings.get("data_filter").is_some_and(|v| !v.is_null()) { return Err("Ordinal bootstrap does not yet support data filters".into()); }
    let cfg = model::settings(&settings)?;
    if cfg["missing_treatment"] != "listwise" && cfg["missing_treatment"] != "none" { return Err("Ordinal bootstrap supports complete cases or no missing data only".into()); }
    let prepared=model::prepare_analysis_rows(&columns,rows,&spec,&cfg)?;
    let rows=prepared.rows;
    let original=run(columns.clone(),rows.clone(),spec.clone(),cfg.clone(),ordinal_columns.clone())?;
    if original["converged"] != true { return Err("Original ordinal PLS model did not converge".into()); }
    let reference=parameter_map(&original,&spec)?;
    let parsed=model::parse(&spec)?;
    let mut distributions:BTreeMap<String,Vec<f64>>=reference.keys().map(|key| (key.clone(),Vec::new())).collect();
    let seeds=rng::seed_sequence(&rng::integer_entropy(options.seed),options.samples);
    let mut successful=0usize; let mut warnings=0usize;
    for seed in seeds {
        let mut random=rng::Pcg64::new(&[seed]);
        let sampled:Vec<_>=(0..rows.len()).map(|_| rows[random.bounded(rows.len() as u64).unwrap() as usize].clone()).collect();
        let result=match run(columns.clone(),sampled,spec.clone(),cfg.clone(),ordinal_columns.clone()) { Ok(value) if value["converged"]==true => value, _=>continue };
        let mut params=match parameter_map(&result,&spec) { Ok(value)=>value, Err(_)=>continue };
        let mut signs=BTreeMap::<String,f64>::new();
        for block in &parsed.blocks {
            let dot:f64=block.indicators.iter().map(|id| {
                let key=format!("weight:{}->{id}",block.id);
                params.get(&key).copied().unwrap_or(0.0)*reference.get(&key).copied().unwrap_or(0.0)
            }).sum();
            signs.insert(block.id.clone(),if dot<0.0 {-1.0} else {1.0});
            for id in &block.indicators { for prefix in ["weight","loading"] {
                if let Some(v)=params.get_mut(&format!("{prefix}:{}->{id}",block.id)) { *v*=signs[&block.id]; }
            }}
        }
        for [from,to] in &parsed.paths {
            if let Some(v)=params.get_mut(&format!("path:{from}->{to}")) { *v*=signs[from]*signs[to]; }
        }
        if reference.keys().any(|key| !params.get(key).is_some_and(|v| v.is_finite())) { continue; }
        if result["diagnostics"].as_array().is_some_and(|d| !d.is_empty()) { warnings+=1; }
        for (key,distribution) in &mut distributions { distribution.push(params[key]); }
        successful+=1;
    }
    let minimum=(options.samples*4).div_ceil(5).max(2);
    if successful<minimum { return Err(format!("Only {successful} of {} ordinal bootstrap samples succeeded; at least {minimum} are required",options.samples)); }
    let mut summaries=serde_json::Map::new();
    for (key,mut values) in distributions {
        let standard_error=stats::std(&values,None,1);
        values.sort_by(f64::total_cmp);
        summaries.insert(key.clone(),json!({"original":reference[&key],"standard_error":standard_error,"ci_lower":inference::percentile(&values,options.alpha/2.0),"ci_upper":inference::percentile(&values,1.0-options.alpha/2.0),"n_samples":successful}));
    }
    let failed_samples=options.samples-successful;
    Ok(json!({"algorithm":"ordinal_pls_percentile_bootstrap","original":original,"options":options,"actual_samples":successful,"failed_samples":failed_samples,"diagnostic_samples":warnings,"parameters":summaries,"limitations":["Only percentile intervals are available; p-values, BCa, studentized intervals and ordinal PLSc are not implemented."]}))
}

#[derive(Clone)]
pub struct MatrixBlock {
    pub id: String,
    pub indicators: Vec<usize>,
    pub mode_b: bool,
}

#[derive(Serialize)]
pub struct MatrixPlsResult {
    pub weights: Vec<Vec<f64>>,
    pub loadings: Vec<Vec<f64>>,
    pub construct_correlations: Vec<Vec<f64>>,
    pub path_coefficients: Vec<Vec<f64>>,
    pub iterations: usize,
    pub converged: bool,
}

fn quadratic(r: &[Vec<f64>], left: &[f64], right: &[f64]) -> f64 {
    (0..left.len()).map(|i| (0..right.len()).map(|j| left[i]*r[i][j]*right[j]).sum::<f64>()).sum()
}
fn normalize(r: &[Vec<f64>], w: &mut [f64]) -> Result<(), String> {
    let variance = quadratic(r,w,w);
    if !variance.is_finite() || variance <= 1e-14 { return Err("Ordinal PLS encountered a zero-variance composite".into()); }
    for x in w { *x /= variance.sqrt(); }
    Ok(())
}
fn solve(matrix: &[Vec<f64>], rhs: &[f64]) -> Result<Vec<f64>, String> {
    let inverse = linalg::inverse(matrix).map_err(|e| format!("Ordinal PLS regression failed: {e}"))?;
    Ok(inverse.iter().map(|row| row.iter().zip(rhs).map(|(a,b)| a*b).sum()).collect())
}

/// PLS-SEM on a positive-definite indicator correlation matrix, with Mode A/B
/// blocks and centroid, factor or path inner weighting.
pub fn estimate(r: &[Vec<f64>], blocks: &[MatrixBlock], paths: &[(usize,usize)], inner: &str, max_iter: usize, tolerance: f64) -> Result<MatrixPlsResult, String> {
    let p = r.len(); let k = blocks.len();
    if p == 0 || k == 0 || r.iter().any(|row| row.len()!=p || row.iter().any(|v| !v.is_finite())) || max_iter == 0 || max_iter > 5000 || !tolerance.is_finite() || tolerance <= 0.0 || !["path","factor","centroid"].contains(&inner) {
        return Err("Invalid ordinal PLS matrix or settings".into());
    }
    if (0..p).any(|i| (r[i][i]-1.0).abs()>1e-8 || (0..p).any(|j| (r[i][j]-r[j][i]).abs()>1e-8)) { return Err("Ordinal PLS requires a symmetric correlation matrix with unit diagonal".into()); }
    if linalg::symmetric_eigen(r)?.0.into_iter().any(|e| e <= 1e-8) { return Err("Ordinal PLS correlation matrix must be positive definite".into()); }
    let mut assigned = vec![false;p];
    for block in blocks {
        if block.id.is_empty() || block.indicators.is_empty() { return Err("Ordinal PLS blocks need an ID and indicators".into()); }
        for &i in &block.indicators {
            if i>=p || assigned[i] { return Err("Ordinal PLS indicators must be assigned exactly once".into()); }
            assigned[i] = true;
        }
    }
    if assigned.contains(&false) || blocks.iter().enumerate().any(|(i,b)| blocks[..i].iter().any(|v| v.id==b.id)) { return Err("Ordinal PLS needs distinct blocks and all indicators assigned".into()); }
    let mut adjacency = vec![vec![false;k];k];
    for &(from,to) in paths {
        if from>=k || to>=k || from==to || adjacency[from][to] { return Err("Invalid or duplicate ordinal PLS path".into()); }
        adjacency[from][to] = true;
    }
    // Reject cycles rather than returning a model whose path semantics are ambiguous.
    let mut indegree: Vec<_> = (0..k).map(|j| (0..k).filter(|&i| adjacency[i][j]).count()).collect();
    let mut queue: Vec<_> = (0..k).filter(|&j| indegree[j]==0).collect(); let mut seen = 0;
    while let Some(i) = queue.pop() { seen+=1; for j in 0..k { if adjacency[i][j] { indegree[j]-=1; if indegree[j]==0 { queue.push(j); } } } }
    if seen!=k { return Err("Ordinal PLS requires an acyclic path model".into()); }
    let mut weights = vec![vec![0.0;p];k];
    for (j,b) in blocks.iter().enumerate() {
        for &i in &b.indicators { weights[j][i]=1.0; }
        normalize(r, &mut weights[j])?;
    }
    let mut converged = false; let mut iterations = 0;
    for iteration in 0..max_iter {
        let corr: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| quadratic(r,&weights[i],&weights[j])).collect()).collect();
        let mut inner_weights = vec![vec![0.0;k];k];
        for j in 0..k {
            if inner == "factor" || inner == "centroid" {
                for i in 0..k { if adjacency[i][j] || adjacency[j][i] { inner_weights[i][j] = if inner=="factor" { corr[i][j] } else if corr[i][j]<0.0 { -1.0 } else { 1.0 }; } }
            } else {
                let pred: Vec<_> = (0..k).filter(|&i| adjacency[i][j]).collect();
                if !pred.is_empty() {
                    let matrix: Vec<Vec<f64>> = pred.iter().map(|&a| pred.iter().map(|&b| corr[a][b]).collect()).collect();
                    let rhs: Vec<_> = pred.iter().map(|&i| corr[i][j]).collect();
                    let beta = solve(&matrix,&rhs)?;
                    for (&i,b) in pred.iter().zip(beta) { inner_weights[i][j]=b; }
                }
                for i in 0..k { if adjacency[j][i] { inner_weights[i][j]=corr[i][j]; } }
            }
        }
        let mut change = 0.0;
        let old_weights = weights.clone();
        for j in 0..k {
            let mut proxy = vec![0.0;p];
            for i in 0..k { for (t,v) in proxy.iter_mut().enumerate() { *v += inner_weights[i][j]*old_weights[i][t]; } }
            if proxy.iter().all(|v| *v == 0.0) { proxy.clone_from(&old_weights[j]); }
            let covariance: Vec<_> = blocks[j].indicators.iter().map(|&i| r[i].iter().zip(&proxy).map(|(a,b)| a*b).sum::<f64>()).collect();
            let updated = if blocks[j].mode_b {
                let sub: Vec<Vec<f64>> = blocks[j].indicators.iter().map(|&i| blocks[j].indicators.iter().map(|&t| r[i][t]).collect()).collect();
                solve(&sub,&covariance)?
            } else { covariance };
            let mut full = vec![0.0;p];
            for (&i,value) in blocks[j].indicators.iter().zip(updated) { full[i]=value; }
            normalize(r,&mut full)?;
            change += full.iter().zip(&weights[j]).map(|(a,b)| (a-b).abs()).sum::<f64>();
            weights[j]=full;
        }
        iterations=iteration+1;
        if change < tolerance { converged=true; break; }
    }
    let mut loadings: Vec<Vec<f64>> = blocks.iter().enumerate().map(|(j,b)| b.indicators.iter().map(|&i| r[i].iter().zip(&weights[j]).map(|(a,b)| a*b).sum()).collect()).collect();
    for j in 0..k { if loadings[j].iter().sum::<f64>() < 0.0 { for w in &mut weights[j] { *w = -*w; } for v in &mut loadings[j] { *v = -*v; } } }
    let corr: Vec<Vec<f64>> = (0..k).map(|i| (0..k).map(|j| quadratic(r,&weights[i],&weights[j])).collect()).collect();
    let mut path_coefficients=vec![vec![0.0;k];k];
    for j in 0..k {
        let pred: Vec<_> = (0..k).filter(|&i| adjacency[i][j]).collect();
        if pred.is_empty() { continue; }
        let matrix: Vec<Vec<f64>> = pred.iter().map(|&a| pred.iter().map(|&b| corr[a][b]).collect()).collect();
        let rhs: Vec<_> = pred.iter().map(|&i| corr[i][j]).collect();
        for (&i,b) in pred.iter().zip(solve(&matrix,&rhs)?) { path_coefficients[j][i]=b; }
    }
    let weights = blocks.iter().enumerate().map(|(j,b)| b.indicators.iter().map(|&i| weights[j][i]).collect()).collect();
    Ok(MatrixPlsResult { weights, loadings, construct_correlations:corr, path_coefficients, iterations, converged })
}

/// Restricted end-to-end ordinal PLS backend. Only listwise or complete data,
/// equal initial weights and an ordinary acyclic model are supported.
pub fn run(columns: Vec<String>, rows: Vec<Vec<Value>>, spec: Value, settings: Value, ordinal_columns: Vec<String>) -> Result<Value, String> {
    if rows.iter().any(|r| r.len()!=columns.len()) { return Err("Dataset row width differs from columns".into()); }
    if ["moderating_effects","moderatingEffects","quadratic_effects","quadraticEffects","gaussian_copulas","gaussianCopulas","higher_order_constructs"].iter().any(|key| spec[*key].as_array().is_some_and(|a| !a.is_empty())) { return Err("Ordinal PLS does not yet support moderation, nonlinear terms, copulas or higher-order constructs".into()); }
    if settings.get("data_filter").is_some_and(|v| !v.is_null()) { return Err("Ordinal PLS does not yet support data filters".into()); }
    let cfg = model::settings(&settings)?;
    if cfg["consistent"] == true { return Err("Ordinal consistent PLS is not yet available".into()); }
    if !cfg["weight_column"].is_null() { return Err("Ordinal PLS does not yet support observation weights".into()); }
    if cfg["result_type"] != "standardized" || cfg["initial_weights"] != "equal" || cfg["sign_convention"] != "dominant" { return Err("Ordinal PLS currently requires standardized results, equal initial weights and the dominant sign convention".into()); }
    if cfg["missing_treatment"] != "listwise" && cfg["missing_treatment"] != "none" { return Err("Ordinal PLS supports complete cases or no missing data only".into()); }
    if ordinal_columns.is_empty() { return Err("Select at least one ordinal indicator column".into()); }
    let parsed = model::parse(&spec)?;
    if parsed.blocks.iter().any(|b| !["estimated", ""].contains(&b.weighting.as_str()) || b.is_interaction) { return Err("Ordinal PLS does not yet support fixed weights or interaction constructs".into()); }
    if spec["paths"].as_array().is_some_and(|p| p.len()!=parsed.paths.len()) { return Err("An ordinal PLS path is missing its source or target".into()); }
    let mut needed = Vec::<String>::new(); let mut blocks = Vec::new();
    for b in &parsed.blocks {
        let mut indices = Vec::new();
        for id in &b.indicators {
            let column = parsed.indicators.iter().find(|(iid,_)| iid==id).map(|(_,col)| col).ok_or_else(|| format!("Unmapped indicator: {id}"))?;
            if !columns.contains(column) { return Err(format!("Missing indicator column: {column}")); }
            if needed.contains(column) { return Err(format!("Ordinal PLS does not support a repeated indicator column: {column}")); }
            indices.push(needed.len()); needed.push(column.clone());
        }
        blocks.push(MatrixBlock { id:b.id.clone(), indicators:indices, mode_b:b.outer_mode.as_deref()==Some("B") });
    }
    if ordinal_columns.iter().any(|c| !needed.contains(c)) { return Err("Each selected ordinal column must be a model indicator".into()); }
    let positions: Vec<_> = needed.iter().map(|c| columns.iter().position(|v| v==c).unwrap()).collect();
    let codes = model::missing_codes(&cfg)?;
    let mut clean = Vec::new();
    for row in rows {
        let values: Vec<_> = positions.iter().map(|&i| model::numeric(&row[i])).collect();
        if values.iter().any(|v| v.is_infinite()) { return Err("Ordinal PLS indicators contain infinite values".into()); }
        if values.iter().any(|v| v.is_nan() || codes.contains(v)) {
            if cfg["missing_treatment"] == "none" { return Err("Missing values found in ordinal PLS indicators".into()); }
        } else { clean.push(values); }
    }
    let flags: Vec<_> = needed.iter().map(|c| ordinal_columns.contains(c)).collect();
    let mixed = ordinal::mixed_correlation_matrix(&clean, &flags)?;
    let paths: Vec<_> = parsed.paths.iter().map(|[a,b]| {
        let source = blocks.iter().position(|v| &v.id==a).ok_or_else(|| format!("Unknown path source: {a}"))?;
        let target = blocks.iter().position(|v| &v.id==b).ok_or_else(|| format!("Unknown path target: {b}"))?;
        Ok((source,target))
    }).collect::<Result<_,String>>()?;
    let result = estimate(&mixed.correlations, &blocks, &paths, cfg["inner_weighting"].as_str().unwrap(), cfg["max_iter"].as_u64().unwrap() as usize, cfg["tolerance"].as_f64().unwrap())?;
    let mut weights = serde_json::Map::new(); let mut loadings = serde_json::Map::new(); let mut coefficients = serde_json::Map::new();
    let mut r_squared = serde_json::Map::new(); let mut r_squared_adj = serde_json::Map::new();
    let mut reliability = serde_json::Map::new();
    let mut diagnostics = mixed.warnings;
    for (j,b) in parsed.blocks.iter().enumerate() {
        weights.insert(b.id.clone(), b.indicators.iter().cloned().zip(result.weights[j].iter().map(|v| json!(v))).collect());
        loadings.insert(b.id.clone(), b.indicators.iter().cloned().zip(result.loadings[j].iter().map(|v| json!(v))).collect());
        let row: serde_json::Map<String,Value> = paths.iter().filter(|(_,to)| *to==j).map(|(from,_)| (blocks[*from].id.clone(),json!(result.path_coefficients[j][*from]))).collect();
        coefficients.insert(b.id.clone(),Value::Object(row));
        let predecessors:Vec<_>=paths.iter().filter_map(|(from,to)| (*to==j).then_some(*from)).collect();
        if !predecessors.is_empty() {
            let r2:f64=predecessors.iter().map(|&i| result.path_coefficients[j][i]*result.construct_correlations[j][i]).sum();
            if !(-1e-8..=1.0+1e-8).contains(&r2) { return Err(format!("Ordinal PLS produced an invalid R² for {}",b.id)); }
            let r2=r2.clamp(0.0,1.0);
            r_squared.insert(b.id.clone(),json!(r2));
            let adjusted=if mixed.n>predecessors.len()+1 { Some(1.0-(1.0-r2)*(mixed.n-1) as f64/(mixed.n-predecessors.len()-1) as f64) } else { None };
            r_squared_adj.insert(b.id.clone(),json!(adjusted));
        }
        if b.measurement_type=="reflective" {
            let k=b.indicators.len();
            if k==1 {
                diagnostics.push(format!("Construct {} has one indicator; composite reliability and AVE of one assume no measurement error.",b.id));
                reliability.insert(b.id.clone(),json!({"alpha":null,"composite_reliability":1.0,"ave":1.0}));
            } else {
                let mut sum_corr=0.0;
                for &a in &blocks[j].indicators { for &c in &blocks[j].indicators { sum_corr+=mixed.correlations[a][c]; } }
                let alpha=if sum_corr>1e-12 { Some(k as f64/(k-1) as f64*(1.0-k as f64/sum_corr)) } else { None };
                let lambda=&result.loadings[j]; let sum=lambda.iter().sum::<f64>();
                let errors=lambda.iter().map(|l| 1.0-l*l).sum::<f64>(); let denominator=sum*sum+errors;
                let cr=if denominator>1e-12 { Some(sum*sum/denominator) } else { None };
                let ave=lambda.iter().map(|l| l*l).sum::<f64>()/k as f64;
                if alpha.is_none_or(|v| v<0.0) || cr.is_none_or(|v| !(0.0..=1.0).contains(&v)) || ave>1.0 { diagnostics.push(format!("Construct {} has undefined or improper reliability estimates; inspect coding and loadings.",b.id)); }
                reliability.insert(b.id.clone(),json!({"alpha":alpha,"composite_reliability":cr,"ave":ave}));
            }
        } else { reliability.insert(b.id.clone(),json!({"alpha":null,"composite_reliability":null,"ave":null})); }
    }
    let construct_correlations:serde_json::Map<String,Value>=blocks.iter().enumerate().map(|(i,b)| (b.id.clone(),Value::Object(blocks.iter().enumerate().map(|(j,c)| (c.id.clone(),json!(result.construct_correlations[i][j]))).collect()))).collect();
    Ok(json!({"algorithm":"ordinal_pls", "n_samples":mixed.n,"ordinal_columns":ordinal_columns,"settings":cfg,"indicator_columns":needed,
        "indicator_correlations":mixed.correlations,"minimum_eigenvalue":mixed.minimum_eigenvalue,"diagnostics":diagnostics,"construct_correlations":construct_correlations,
        "converged":result.converged,"iterations":result.iterations,"measurement":{"outer_weights":weights,"outer_loadings":loadings},
        "structural":{"path_coefficients":coefficients,"r_squared":r_squared,"r_squared_adj":r_squared_adj},"reliability":reliability,
        "limitations":["Reliability estimates use the estimated latent-response correlations and are not PLSc corrections.","Observation scores, model fit, rho_A, HTMT and PLSc are not yet available; percentile bootstrap is a separate operation."]}))
}
