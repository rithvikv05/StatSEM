//! Exploratory fixed-score regression partitioning primitive.
//! This is not yet the PLS-POS algorithm: construct scores are fixed, there is
//! one equation, and the target is within-segment SSE rather than a POS R².
use crate::{linalg, model, pipeline, rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ModelOptions {
    pub segments: usize,
    pub min_segment_size: usize,
    pub starts: usize,
    pub max_moves: usize,
    pub max_evaluations: usize,
    pub seed: u64,
}
impl Default for ModelOptions {
    fn default() -> Self { Self { segments:2, min_segment_size:10, starts:3, max_moves:50, max_evaluations:1000, seed:42 } }
}

struct GroupFit { n:usize, result:Value, sum_r2:f64 }
fn fit_group(columns: &[String], rows: &[Vec<Value>], labels: &[usize], segment: usize, spec: &Value, cfg: &Value, endogenous: &[String], minimum: usize) -> Result<GroupFit, String> {
    let subset: Vec<_> = rows.iter().zip(labels).filter_map(|(row,&label)| (label==segment).then_some(row.clone())).collect();
    if subset.len()<minimum { return Err("Segment below minimum size".into()); }
    let result = pipeline::run_without_fit(columns.to_vec(), subset.clone(), spec.clone(), cfg.clone())?;
    if result["converged"] != true { return Err("Segment PLS estimation did not converge".into()); }
    let sum_r2 = endogenous.iter().map(|id| result["structural"]["r_squared"][id].as_f64().ok_or_else(|| format!("Missing R² for {id}"))).collect::<Result<Vec<_>,_>>()?.iter().sum();
    Ok(GroupFit { n:subset.len(), result, sum_r2 })
}

/// Experimental single-observation hill climbing of the sum of segment R².
/// This re-estimates PLS after each move but does not yet implement the
/// published distance-based initialization/candidate ordering of PLS-POS.
pub fn run_model(columns: Vec<String>, rows: Vec<Vec<Value>>, spec: Value, settings: Value, options: ModelOptions) -> Result<Value, String> {
    if settings.get("data_filter").is_some_and(|v| !v.is_null()) { return Err("Experimental PLS segmentation does not yet support data filters".into()); }
    let cfg = model::settings(&settings)?;
    if cfg["missing_treatment"] != "listwise" && cfg["missing_treatment"] != "none" { return Err("Experimental PLS segmentation requires listwise or complete data".into()); }
    if cfg["consistent"] == true || !cfg["weight_column"].is_null() || cfg["result_type"] != "standardized" { return Err("Experimental PLS segmentation supports unweighted standardized ordinary PLS only".into()); }
    if ["moderating_effects","moderatingEffects","quadratic_effects","quadraticEffects","gaussian_copulas","gaussianCopulas"].iter().any(|key| spec[*key].as_array().is_some_and(|v| !v.is_empty())) { return Err("Experimental PLS segmentation does not yet support model extensions".into()); }
    let parsed = model::parse(&spec)?;
    let mut endogenous = Vec::<String>::new();
    for [_,to] in &parsed.paths { if !endogenous.contains(to) { endogenous.push(to.clone()); } }
    if endogenous.is_empty() { return Err("PLS segmentation requires an endogenous construct".into()); }
    let prepared = model::prepare_analysis_rows(&columns, rows, &spec, &cfg)?;
    let retained = prepared.retained;
    let rows = prepared.rows; let n = rows.len();
    if options.segments<2 || options.min_segment_size<5 || options.segments.checked_mul(options.min_segment_size).is_none_or(|m| m>n) || n>250 || options.starts==0 || options.starts>20 || options.max_moves==0 || options.max_moves>1000 || options.max_evaluations==0 || options.max_evaluations>10000 {
        return Err("Invalid experimental PLS segmentation size or search settings".into());
    }
    let mut best: Option<(f64, Vec<usize>, Vec<GroupFit>, Vec<f64>, usize, bool, usize, usize)> = None;
    let mut failed_starts = 0;
    for start in 0..options.starts {
        let mut random = rng::Pcg64::new(&rng::integer_entropy(options.seed.wrapping_add(start as u64)));
        let mut labels = vec![0;n];
        for (i,&row) in random.permutation(n).iter().enumerate() { labels[row]=i%options.segments; }
        let fits = (0..options.segments).map(|k| fit_group(&columns,&rows,&labels,k,&spec,&cfg,&endogenous,options.min_segment_size)).collect::<Result<Vec<_>,_>>();
        let mut fits = match fits { Ok(fits)=>fits, Err(_)=>{ failed_starts+=1; continue; } };
        let mut objective = fits.iter().map(|f| f.sum_r2).sum::<f64>();
        let mut history=vec![objective]; let mut evaluations=0; let mut failed_evaluations=0; let mut converged=false;
        for _ in 0..options.max_moves {
            let mut best_move: Option<(usize,usize,GroupFit,GroupFit,f64)> = None;
            let mut truncated = false;
            'candidates: for i in random.permutation(n) {
                let old=labels[i];
                if fits[old].n <= options.min_segment_size { continue; }
                for target in 0..options.segments {
                    if target==old { continue; }
                    if evaluations >= options.max_evaluations { truncated=true; break 'candidates; }
                    evaluations+=1;
                    labels[i]=target;
                    let a=fit_group(&columns,&rows,&labels,old,&spec,&cfg,&endogenous,options.min_segment_size);
                    let b=fit_group(&columns,&rows,&labels,target,&spec,&cfg,&endogenous,options.min_segment_size);
                    labels[i]=old;
                    if let (Ok(a),Ok(b))=(a,b) {
                        let candidate = objective - fits[old].sum_r2 - fits[target].sum_r2 + a.sum_r2 + b.sum_r2;
                        let threshold = best_move.as_ref().map_or(objective, |m| m.4);
                        if candidate > threshold+1e-10 { best_move=Some((i,target,a,b,candidate)); }
                    } else { failed_evaluations+=1; }
                }
            }
            if let Some((i,target,a,b,value))=best_move {
                let old=labels[i]; labels[i]=target; fits[old]=a; fits[target]=b; objective=value; history.push(objective);
            } else { converged=!truncated && failed_evaluations==0; break; }
            if truncated { break; }
        }
        if best.as_ref().is_none_or(|b| objective>b.0) { best=Some((objective,labels,fits,history,evaluations,converged,start,failed_evaluations)); }
    }
    let (objective,labels,fits,history,evaluations,converged,start,failed_evaluations) = best.ok_or("No segmentation start produced estimable segment models")?;
    let groups: Vec<_> = fits.into_iter().enumerate().map(|(i,f)| json!({"segment":i+1,"n_samples":f.n,"results":f.result})).collect();
    Ok(json!({"algorithm":"experimental_pls_r2_partition","n_samples":n,"retained_row_indices":retained,"assignments":labels.iter().map(|v| v+1).collect::<Vec<_>>(),"segments":groups,
        "objective":"sum of segment endogenous R²","objective_value":objective,"objective_history":history,"evaluations":evaluations,"failed_evaluations":failed_evaluations,"converged":converged,"best_start":start+1,"failed_starts":failed_starts,"settings":cfg,"run_options":options,
        "warnings":["Experimental search variant: distance-based initialization and candidate ordering from PLS-POS are not yet implemented.","The objective is in-sample; improved R² does not establish out-of-sample predictive performance."]}))
}

#[derive(Debug, Serialize)]
pub struct ScorePartition {
    pub labels: Vec<usize>,
    pub segment_sizes: Vec<usize>,
    pub coefficients: Vec<Vec<f64>>,
    pub sse: f64,
    pub objective_history: Vec<f64>,
    pub converged: bool,
}

fn evaluate(predictors: &[Vec<f64>], outcome: &[f64], labels: &[usize], segments: usize, min_size: usize) -> Result<(f64, Vec<Vec<f64>>, Vec<usize>), String> {
    let mut total = 0.0;
    let mut coefficients = Vec::new();
    let mut sizes = Vec::new();
    for k in 0..segments {
        let indices: Vec<_> = labels.iter().enumerate().filter_map(|(i, &label)| (label == k).then_some(i)).collect();
        if indices.len() < min_size { return Err("Segment below minimum size".into()); }
        sizes.push(indices.len());
        let mut columns = vec![vec![1.0; indices.len()]];
        columns.extend(predictors.iter().map(|c| indices.iter().map(|&i| c[i]).collect::<Vec<_>>()));
        let y: Vec<_> = indices.iter().map(|&i| outcome[i]).collect();
        let fit = linalg::least_squares(&columns, &y, None)?;
        if fit.rank < columns.len() { return Err("Segment regression is rank deficient".into()); }
        total += (0..y.len()).map(|i| {
            let predicted: f64 = columns.iter().zip(&fit.coefficients).map(|(x,b)| x[i]*b).sum();
            (y[i]-predicted).powi(2)
        }).sum::<f64>();
        coefficients.push(fit.coefficients);
    }
    Ok((total, coefficients, sizes))
}

/// Greedy exact-SSE reallocation of observations using fixed score vectors.
pub fn partition_fixed_scores(predictors: &[Vec<f64>], outcome: &[f64], segments: usize, min_size: usize, seed: u64, max_passes: usize) -> Result<ScorePartition, String> {
    let n = outcome.len();
    if predictors.is_empty() || predictors.iter().any(|v| v.len()!=n) || outcome.iter().chain(predictors.iter().flatten()).any(|v| !v.is_finite()) || segments < 2 || min_size < predictors.len()+2 || segments.checked_mul(min_size).is_none_or(|v| v>n) || n>1000 || max_passes == 0 || max_passes>100 {
        return Err("Invalid fixed-score partition dimensions or settings".into());
    }
    let mut random = rng::Pcg64::new(&rng::integer_entropy(seed));
    let order = random.permutation(n);
    let mut labels = vec![0; n];
    for (i, &index) in order.iter().enumerate() { labels[index] = i % segments; }
    let (mut sse, _, _) = evaluate(predictors, outcome, &labels, segments, min_size)?;
    let mut history = vec![sse];
    let mut converged = false;
    for _ in 0..max_passes {
        let mut changed = false;
        for i in random.permutation(n) {
            let old = labels[i];
            let mut best = old;
            let mut best_sse = sse;
            for k in 0..segments {
                if k == old { continue; }
                labels[i] = k;
                if let Ok((candidate,_,_)) = evaluate(predictors, outcome, &labels, segments, min_size) {
                    if candidate < best_sse - 1e-10*(1.0+sse.abs()) { best = k; best_sse = candidate; }
                }
            }
            labels[i] = best;
            if best != old { changed = true; sse = best_sse; }
        }
        history.push(sse);
        if !changed { converged = true; break; }
    }
    let (sse, coefficients, segment_sizes) = evaluate(predictors, outcome, &labels, segments, min_size)?;
    Ok(ScorePartition { labels, segment_sizes, coefficients, sse, objective_history:history, converged })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partition_preserves_sizes_and_never_increases_objective() {
        let x: Vec<_> = (0..32).map(|i| ((i/2) as f64-8.0)/4.0).collect();
        let y: Vec<_> = x.iter().enumerate().map(|(i,x)| (if i%2==0 { 2.0*x } else { -2.0*x }) + 0.05*(i as f64).sin()).collect();
        let result = partition_fixed_scores(&[x.clone()], &y, 2, 5, 42, 20).unwrap();
        assert!(result.segment_sizes.iter().all(|&n| n>=5));
        assert!(result.objective_history.windows(2).all(|w| w[1] <= w[0] + 1e-9));
        let repeat = partition_fixed_scores(&[x], &y, 2, 5, 42, 20).unwrap();
        assert_eq!(result.labels, repeat.labels);
    }
    #[test]
    fn model_search_reestimates_segments_and_improves_r_squared() {
        let columns=vec!["x".into(),"y".into()];
        let rows:Vec<Vec<Value>>=(0..40).map(|i| {
            let x=((i/2) as f64-10.0)/5.0;
            let y=(if i%2==0 { 1.5*x } else { -1.5*x })+0.1*(i as f64*0.7).sin();
            vec![json!(x),json!(y)]
        }).collect();
        let spec=json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]});
        let options=ModelOptions { segments:2,min_segment_size:8,starts:1,max_moves:4,max_evaluations:100,seed:42 };
        let result=run_model(columns.clone(),rows.clone(),spec.clone(),json!({"missing_treatment":"none"}),options.clone()).unwrap();
        let history=result["objective_history"].as_array().unwrap();
        assert!(history.windows(2).all(|v| v[1].as_f64().unwrap() >= v[0].as_f64().unwrap()));
        assert_eq!(result["assignments"].as_array().unwrap().len(),40);
        assert!(result["segments"].as_array().unwrap().iter().all(|s| s["n_samples"].as_u64().unwrap()>=8));
        let reference:f64=result["segments"].as_array().unwrap().iter().map(|s| s["results"]["structural"]["r_squared"]["Y"].as_f64().unwrap()).sum();
        assert!((result["objective_value"].as_f64().unwrap()-reference).abs()<1e-10);
        let repeat=run_model(columns,rows,spec,json!({"missing_treatment":"none"}),options).unwrap();
        assert_eq!(result["assignments"],repeat["assignments"]);
    }
}
