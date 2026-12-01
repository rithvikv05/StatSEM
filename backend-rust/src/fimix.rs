//! Mixture-of-regressions EM primitive for future FIMIX-PLS integration.
//! Inputs here are already-computed scores for a single structural equation;
//! this primitive alone is not a full FIMIX-PLS analysis.
use crate::{linalg, model, pipeline, rng};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ModelOptions {
    pub segments: usize,
    pub starts: usize,
    pub max_iter: usize,
    pub tolerance: f64,
    pub seed: u64,
}
impl Default for ModelOptions {
    fn default() -> Self { Self { segments:2, starts:10, max_iter:1000, tolerance:1e-7, seed:42 } }
}

/// Experimental fixed-overall-score joint structural mixture. It does not
/// re-estimate measurement models per segment or implement all FIMIX criteria.
pub fn run_model(columns: Vec<String>, rows: Vec<Vec<Value>>, spec: Value, settings: Value, options: ModelOptions) -> Result<Value, String> {
    if settings.get("data_filter").is_some_and(|v| !v.is_null()) { return Err("Experimental mixture analysis does not yet support data filters".into()); }
    let cfg=model::settings(&settings)?;
    if cfg["missing_treatment"]!="listwise" && cfg["missing_treatment"]!="none" { return Err("Experimental mixture analysis requires listwise or complete data".into()); }
    if cfg["consistent"]==true || !cfg["weight_column"].is_null() || cfg["result_type"]!="standardized" { return Err("Experimental mixture analysis supports unweighted standardized ordinary PLS only".into()); }
    if ["moderating_effects","moderatingEffects","quadratic_effects","quadraticEffects","gaussian_copulas","gaussianCopulas"].iter().any(|k| spec[*k].as_array().is_some_and(|v| !v.is_empty())) { return Err("Experimental mixture analysis does not yet support model extensions".into()); }
    if options.segments==0 || options.starts==0 || options.starts>100 || options.max_iter==0 || options.max_iter>10000 || !options.tolerance.is_finite() || options.tolerance<=0.0 { return Err("Invalid mixture analysis settings".into()); }
    let parsed=model::parse(&spec)?;
    let prepared=model::prepare_analysis_rows(&columns,rows,&spec,&cfg)?;
    let retained=prepared.retained; let rows=prepared.rows;
    let original=pipeline::run_without_fit(columns,rows.clone(),spec,cfg.clone())?;
    if original["converged"]!=true { return Err("Overall PLS model did not converge".into()); }
    let mut endogenous=Vec::<String>::new();
    for [_,target] in &parsed.paths { if !endogenous.contains(target) { endogenous.push(target.clone()); } }
    if endogenous.is_empty() { return Err("Mixture analysis requires at least one endogenous construct".into()); }
    let score = |id:&str| -> Result<Vec<f64>,String> {
        original["construct_scores"][id].as_array().ok_or_else(|| format!("Missing scores for {id}"))?.iter().map(|v| v.as_f64().ok_or_else(|| format!("Invalid score for {id}"))).collect()
    };
    let mut equations=Vec::new(); let mut predictor_names=Vec::new();
    for target in &endogenous {
        let predictors:Vec<_>=parsed.paths.iter().filter_map(|[source,to]| (to==target).then_some(source.clone())).collect();
        equations.push(Equation { name:target.clone(),predictors:predictors.iter().map(|v| score(v)).collect::<Result<_,_>>()?,outcome:score(target)? });
        predictor_names.push(predictors);
    }
    let mut best:Option<(JointRegressionMixture,usize)>=None; let mut failed_starts=0;
    for start in 0..options.starts {
        match fit_equations(&equations,options.segments,options.seed.wrapping_add(start as u64),options.max_iter,options.tolerance) {
            Ok(result) if result.converged => { if best.as_ref().is_none_or(|(b,_)| result.log_likelihood>b.log_likelihood) { best=Some((result,start)); } },
            _ => failed_starts+=1,
        }
    }
    let (best,start)=best.ok_or("No mixture start converged; try more starts or inspect the model and data")?;
    let n=rows.len(); let k=options.segments;
    let parameters=(k-1)+k*equations.iter().map(|e| e.predictors.len()+2).sum::<usize>();
    let aic=2.0*parameters as f64-2.0*best.log_likelihood;
    let bic=(n as f64).ln()*parameters as f64-2.0*best.log_likelihood;
    let entropy=if k>1 { Some(1.0+best.posterior.iter().flatten().filter(|&&p| p>0.0).map(|p| p*p.ln()).sum::<f64>()/(n as f64*(k as f64).ln())) } else { None };
    let assignments:Vec<_>=best.posterior.iter().map(|p| p.iter().enumerate().max_by(|a,b| a.1.total_cmp(b.1)).unwrap().0+1).collect();
    Ok(json!({"algorithm":"experimental_fixed_score_structural_mixture","n_samples":n,"retained_row_indices":retained,"segments":k,"equation_names":best.equation_names,"predictor_names":predictor_names,
        "proportions":best.proportions,"coefficients":best.coefficients,"residual_variances":best.residual_variances,"posterior":best.posterior,"assignments":assignments,
        "log_likelihood":best.log_likelihood,"parameter_count":parameters,"aic":aic,"bic":bic,"normalized_entropy":entropy,"iterations":best.iterations,"converged":best.converged,
        "variance_floors":best.variance_floors,"variance_floor_used":best.variance_floor_used,"best_start":start+1,"failed_starts":failed_starts,"settings":cfg,"run_options":options,
        "warnings":["Experimental fixed-overall-score mixture: conditional Gaussian residuals are independent across equations; score-estimation uncertainty is not included.","This is not yet a complete or independently validated FIMIX-PLS implementation."]}))
}

#[derive(Debug, Serialize)]
pub struct RegressionMixture {
    pub proportions: Vec<f64>,
    pub coefficients: Vec<Vec<f64>>,
    pub residual_variances: Vec<f64>,
    pub posterior: Vec<Vec<f64>>,
    pub log_likelihood: f64,
    pub iterations: usize,
    pub converged: bool,
    pub variance_floor: f64,
    pub variance_floor_used: bool,
}

#[derive(Clone)]
pub struct Equation {
    pub name: String,
    pub predictors: Vec<Vec<f64>>,
    pub outcome: Vec<f64>,
}

#[derive(Debug, Serialize)]
pub struct JointRegressionMixture {
    pub equation_names: Vec<String>,
    pub proportions: Vec<f64>,
    /// Segment → equation → intercept and regression coefficients.
    pub coefficients: Vec<Vec<Vec<f64>>>,
    pub residual_variances: Vec<Vec<f64>>,
    pub posterior: Vec<Vec<f64>>,
    pub log_likelihood: f64,
    pub iterations: usize,
    pub converged: bool,
    pub variance_floors: Vec<f64>,
    pub variance_floor_used: bool,
}

/// Joint EM for a set of structural equations with shared membership and
/// conditionally independent Gaussian residuals. Inputs are fixed scores;
/// callers must account for the first-stage score estimation separately.
pub fn fit_equations(equations: &[Equation], segments: usize, seed: u64, max_iter: usize, tolerance: f64) -> Result<JointRegressionMixture, String> {
    let n=equations.first().map_or(0, |e| e.outcome.len());
    if n<10 || equations.is_empty() || segments==0 || segments>n/5 || max_iter==0 || max_iter>10000 || !tolerance.is_finite() || tolerance<=0.0 { return Err("Invalid joint mixture settings".into()); }
    let mut designs=Vec::new(); let mut floors=Vec::new();
    for (index,e) in equations.iter().enumerate() {
        if e.name.is_empty() || equations[..index].iter().any(|v| v.name==e.name) || e.outcome.len()!=n || e.predictors.is_empty() || e.predictors.iter().any(|v| v.len()!=n) || e.outcome.iter().chain(e.predictors.iter().flatten()).any(|v| !v.is_finite()) { return Err("Invalid joint mixture equation or data shape".into()); }
        if n <= (e.predictors.len()+1)*segments { return Err(format!("Too few observations for equation {}",e.name)); }
        let mean=e.outcome.iter().sum::<f64>()/n as f64;
        let variance=e.outcome.iter().map(|v| (v-mean).powi(2)).sum::<f64>()/n as f64;
        if !variance.is_finite() || variance<=1e-12 { return Err(format!("Outcome {} must have finite nonzero variance",e.name)); }
        floors.push(variance*1e-6);
        let mut design=vec![vec![1.0;n]]; design.extend_from_slice(&e.predictors); designs.push(design);
    }
    let mut random=rng::Pcg64::new(&rng::integer_entropy(seed));
    let mut posterior=vec![vec![0.0;segments];n];
    for row in &mut posterior {
        let assigned=random.bounded(segments as u64)? as usize;
        for (k,v) in row.iter_mut().enumerate() { *v=if segments==1 { 1.0 } else if k==assigned { 0.9 } else { 0.1/(segments-1) as f64 }; }
    }
    let mut proportions=vec![0.0;segments];
    let mut coefficients=vec![vec![Vec::new();equations.len()];segments];
    let mut variances=vec![vec![0.0;equations.len()];segments];
    let mut previous=f64::NEG_INFINITY; let mut log_likelihood=previous; let mut converged=false; let mut iterations=0; let mut floor_used=false;
    for iter in 0..max_iter {
        for k in 0..segments {
            let weights:Vec<_>=posterior.iter().map(|row| row[k].max(1e-100)).collect();
            let sum=weights.iter().sum::<f64>();
            if sum<1e-6 { return Err(format!("Mixture segment {} collapsed",k+1)); }
            proportions[k]=sum/n as f64;
            for (j,e) in equations.iter().enumerate() {
                let fit=linalg::least_squares(&designs[j],&e.outcome,Some(&weights))?;
                if fit.rank<designs[j].len() { return Err(format!("Segment {} equation {} is rank deficient",k+1,e.name)); }
                let residual=(0..n).map(|i| {
                    let prediction:f64=designs[j].iter().zip(&fit.coefficients).map(|(x,b)| x[i]*b).sum();
                    weights[i]*(e.outcome[i]-prediction).powi(2)
                }).sum::<f64>()/sum;
                if residual<floors[j] { floor_used=true; }
                variances[k][j]=residual.max(floors[j]); coefficients[k][j]=fit.coefficients;
            }
        }
        let mut total=0.0;
        for i in 0..n {
            let logp:Vec<_>=(0..segments).map(|k| {
                proportions[k].ln()+equations.iter().enumerate().map(|(j,e)| {
                    let prediction:f64=designs[j].iter().zip(&coefficients[k][j]).map(|(x,b)| x[i]*b).sum();
                    -0.5*((2.0*std::f64::consts::PI*variances[k][j]).ln()+(e.outcome[i]-prediction).powi(2)/variances[k][j])
                }).sum::<f64>()
            }).collect();
            let maximum=logp.iter().copied().fold(f64::NEG_INFINITY,f64::max);
            let normalizer=maximum+logp.iter().map(|v| (v-maximum).exp()).sum::<f64>().ln();
            total+=normalizer;
            for k in 0..segments { posterior[i][k]=(logp[k]-normalizer).exp(); }
        }
        if !total.is_finite() { return Err("Joint mixture likelihood is non-finite".into()); }
        if previous.is_finite() && total < previous-1e-8*(1.0+previous.abs()) { return Err("Joint mixture likelihood decreased unexpectedly".into()); }
        iterations=iter+1; log_likelihood=total;
        if previous.is_finite() && (total-previous).abs() <= tolerance*(1.0+previous.abs()) { converged=true; break; }
        previous=total;
    }
    Ok(JointRegressionMixture { equation_names:equations.iter().map(|e| e.name.clone()).collect(),proportions,coefficients,residual_variances:variances,posterior,log_likelihood,iterations,converged,variance_floors:floors,variance_floor_used:floor_used })
}

/// Fit a Gaussian mixture of regressions with an intercept. A variance floor
/// prevents the unbounded zero-variance likelihood and is explicitly reported.
pub fn fit_equation(predictors: &[Vec<f64>], outcome: &[f64], segments: usize, seed: u64, max_iter: usize, tolerance: f64) -> Result<RegressionMixture, String> {
    let n = outcome.len();
    if n < 10 || predictors.is_empty() || predictors.iter().any(|c| c.len() != n) || segments == 0 || segments > n / 5 || max_iter == 0 || !tolerance.is_finite() || tolerance <= 0.0 {
        return Err("Invalid mixture regression dimensions or convergence settings".into());
    }
    if outcome.iter().chain(predictors.iter().flatten()).any(|v| !v.is_finite()) { return Err("Mixture regression inputs must be finite".into()); }
    let mean = outcome.iter().sum::<f64>() / n as f64;
    let total_variance = outcome.iter().map(|v| (v-mean).powi(2)).sum::<f64>() / n as f64;
    if total_variance <= 1e-12 { return Err("Mixture regression outcome must vary".into()); }
    let variance_floor = total_variance * 1e-6;
    let mut columns = vec![vec![1.0; n]];
    columns.extend_from_slice(predictors);
    if n <= columns.len() * segments { return Err("Too few observations for the requested mixture regressions".into()); }
    let mut random = rng::Pcg64::new(&rng::integer_entropy(seed));
    let mut posterior = vec![vec![0.0; segments]; n];
    for row in &mut posterior {
        let selected = random.bounded(segments as u64)? as usize;
        for (k, value) in row.iter_mut().enumerate() { *value = if k == selected { 0.9 } else { 0.1 / (segments-1).max(1) as f64 }; }
        if segments == 1 { row[0] = 1.0; }
    }
    let mut proportions = vec![0.0; segments];
    let mut coefficients = vec![vec![0.0; columns.len()]; segments];
    let mut variances = vec![0.0; segments];
    let mut previous = f64::NEG_INFINITY;
    let mut converged = false;
    let mut iterations = 0;
    let mut floor_used = false;
    let mut log_likelihood = f64::NEG_INFINITY;
    for iter in 0..max_iter {
        for k in 0..segments {
            let weights: Vec<f64> = posterior.iter().map(|r| r[k].max(1e-100)).collect();
            let sum = weights.iter().sum::<f64>();
            if sum < 1e-6 { return Err(format!("Mixture segment {} collapsed", k+1)); }
            proportions[k] = sum / n as f64;
            let fit = linalg::least_squares(&columns, outcome, Some(&weights))?;
            if fit.rank < columns.len() { return Err(format!("Mixture segment {} has a rank-deficient regression", k+1)); }
            coefficients[k] = fit.coefficients;
            let residual_sum = (0..n).map(|i| {
                let predicted: f64 = columns.iter().zip(&coefficients[k]).map(|(c,b)| c[i]*b).sum();
                weights[i] * (outcome[i]-predicted).powi(2)
            }).sum::<f64>();
            let variance = residual_sum/sum;
            if variance < variance_floor { floor_used = true; }
            variances[k] = variance.max(variance_floor);
        }
        let mut total = 0.0;
        for i in 0..n {
            let log_probs: Vec<_> = (0..segments).map(|k| {
                let predicted: f64 = columns.iter().zip(&coefficients[k]).map(|(c,b)| c[i]*b).sum();
                proportions[k].ln() - 0.5*((2.0*std::f64::consts::PI*variances[k]).ln() + (outcome[i]-predicted).powi(2)/variances[k])
            }).collect();
            let maximum = log_probs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let sum = log_probs.iter().map(|v| (v-maximum).exp()).sum::<f64>();
            let normalizer = maximum + sum.ln();
            total += normalizer;
            for k in 0..segments { posterior[i][k] = (log_probs[k]-normalizer).exp(); }
        }
        if !total.is_finite() { return Err("Mixture regression likelihood is non-finite".into()); }
        if previous.is_finite() && total < previous-1e-8*(1.0+previous.abs()) { return Err("Mixture regression likelihood decreased unexpectedly".into()); }
        iterations = iter+1;
        log_likelihood = total;
        if previous.is_finite() && (total-previous).abs() <= tolerance*(1.0+previous.abs()) { converged = true; break; }
        previous = total;
    }
    Ok(RegressionMixture { proportions, coefficients, residual_variances:variances, posterior, log_likelihood, iterations, converged, variance_floor, variance_floor_used:floor_used })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_segment_recovers_ordinary_least_squares() {
        let x: Vec<_> = (0..30).map(|i| i as f64-15.0).collect();
        let y: Vec<_> = x.iter().enumerate().map(|(i,x)| 2.0+3.0*x+if i%2==0 { 0.2 } else { -0.2 }).collect();
        let result = fit_equation(&[x.clone()], &y, 1, 42, 100, 1e-9).unwrap();
        let reference = linalg::least_squares(&[vec![1.0;x.len()],x], &y, None).unwrap();
        for (a,b) in result.coefficients[0].iter().zip(reference.coefficients) { assert!((a-b).abs()<1e-10); }
        assert!(result.converged);
        assert!(result.posterior.iter().all(|p| (p[0]-1.0).abs()<1e-12));
    }
    #[test]
    fn rejects_invalid_shapes_and_rank_deficiency() {
        let x: Vec<_> = (0..20).map(|i| i as f64).collect();
        assert!(fit_equation(&[x.clone(),x.clone()], &x, 1, 1, 10, 1e-6).unwrap_err().contains("rank-deficient"));
        assert!(fit_equation(&[x.clone()], &x[..10], 1, 1, 10, 1e-6).is_err());
    }
    #[test]
    fn multiple_starts_recover_two_distinct_regression_slopes() {
        let x: Vec<_> = (0..100).map(|i| ((i/2) as f64-25.0)/10.0).collect();
        let y: Vec<_> = x.iter().enumerate().map(|(i,x)| (if i%2==0 { 2.0*x } else { -2.0*x }) + 0.1*(i as f64*0.73).sin()).collect();
        let best = (1..=6).map(|seed| fit_equation(&[x.clone()], &y, 2, seed, 300, 1e-8).unwrap()).max_by(|a,b| a.log_likelihood.total_cmp(&b.log_likelihood)).unwrap();
        let mut slopes = vec![best.coefficients[0][1],best.coefficients[1][1]];
        slopes.sort_by(f64::total_cmp);
        assert!((slopes[0]+2.0).abs() < 0.2 && (slopes[1]-2.0).abs() < 0.2, "{slopes:?}");
        assert!(best.posterior.iter().all(|p| (p.iter().sum::<f64>()-1.0).abs() < 1e-10));
    }
    #[test]
    fn joint_model_shares_membership_across_two_equations() {
        let x:Vec<_>=(0..100).map(|i| ((i/2) as f64-25.0)/10.0).collect();
        let first:Vec<_>=x.iter().enumerate().map(|(i,x)| (if i%2==0 { 2.0*x } else { -2.0*x })+0.12*(i as f64*0.73).sin()).collect();
        let second:Vec<_>=x.iter().enumerate().map(|(i,x)| (if i%2==0 { -1.5*x } else { 1.5*x })+0.15*(i as f64*0.57).cos()).collect();
        let equations=vec![Equation{name:"Y1".into(),predictors:vec![x.clone()],outcome:first},Equation{name:"Y2".into(),predictors:vec![x],outcome:second}];
        let best=(1..=6).map(|seed| fit_equations(&equations,2,seed,300,1e-8).unwrap()).max_by(|a,b| a.log_likelihood.total_cmp(&b.log_likelihood)).unwrap();
        let mut pairs:Vec<_>=best.coefficients.iter().map(|segment| (segment[0][1],segment[1][1])).collect();
        pairs.sort_by(|a,b| a.0.total_cmp(&b.0));
        assert!((pairs[0].0+2.0).abs()<0.2 && (pairs[0].1-1.5).abs()<0.2, "{pairs:?}");
        assert!((pairs[1].0-2.0).abs()<0.2 && (pairs[1].1+1.5).abs()<0.2, "{pairs:?}");
        assert!(best.posterior.iter().all(|row| (row.iter().sum::<f64>()-1.0).abs()<1e-10));
    }
    #[test]
    fn model_wrapper_one_segment_agrees_with_pls_path() {
        let columns=vec!["x".into(),"y".into()];
        let rows:Vec<Vec<Value>>=(0..40).map(|i| { let x=i as f64; vec![json!(x),json!(0.5*x+(x*0.7).sin())] }).collect();
        let spec=json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]});
        let settings=json!({"missing_treatment":"none"});
        let reference=pipeline::run_without_fit(columns.clone(),rows.clone(),spec.clone(),settings.clone()).unwrap();
        let result=run_model(columns,rows,spec,settings,ModelOptions { segments:1, starts:1,..Default::default() }).unwrap();
        let expected=reference["structural"]["path_coefficients"]["Y"]["X"].as_f64().unwrap();
        let observed=result["coefficients"][0][0][1].as_f64().unwrap();
        assert!((expected-observed).abs()<1e-10);
        assert_eq!(result["converged"],true);
        assert!(result["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("not yet a complete")));
    }
}
