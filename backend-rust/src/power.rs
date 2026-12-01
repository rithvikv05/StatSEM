//! Regression power and discrete minimum sample sizes, without SciPy runtime.
use crate::{inference, model};
use serde::Deserialize;
use serde_json::{json, Value};

mod designs;
mod calculator;
mod curve;
mod rank;
mod fisher;
mod slopes;
mod proportions;
mod unconditional;
mod tetrachoric;
mod glm;
mod pearson;
mod dependent_correlations;
mod random_regression;
mod binomial;
mod variance_ratio;

fn hotelling_dimensions(body: &Value) -> Result<usize, String> {
    body["outcomes"].as_u64().filter(|v| (1..=100).contains(v))
        .map(|v| v as usize).ok_or_else(|| "Choose between 1 and 100 outcomes".into())
}

fn hotelling_parameters(n: usize, second: usize, k: usize, effect: f64)
    -> Result<(usize, usize, f64, f64, f64), String> {
    let total = n + second;
    let lost = k + usize::from(second > 0);
    if total <= lost { return Err("Too few observations for the number of outcomes".into()); }
    let effective = if second == 0 { n as f64 } else { n as f64 * second as f64 / total as f64 };
    Ok((n, second, k as f64, (total - lost) as f64, effect.powi(2) * effective))
}

use libm::lgamma;

// G*Power univariate fixed-effects formulation, marginal-SD effect size convention.
fn ancova_covariates(body:&Value)->Result<usize,String>{
    body["covariates"].as_u64().filter(|v|(1..=100).contains(v)).map(|v|v as usize).ok_or_else(||"Use between 1 and 100 covariates".into())
}

fn anova_parameters(test: &str, body: &Value, n: usize, groups: usize, effect: f64)
    -> Result<(usize, usize, f64, f64, f64), String> {
    let minimum_groups = if test == "rm_within" { 1 } else { 2 };
    if !(minimum_groups..=50).contains(&groups) || n % groups != 0 || n / groups < 2 {
        return Err("Use balanced groups with at least two cases per group".into());
    }
    let residual = (n - groups) as f64;
    let base = n as f64 * effect.powi(2);
    if matches!(test, "factorial_anova"|"factorial_ancova") {
        let q = body["degrees_of_freedom"].as_u64().filter(|v| *v > 0 && *v < groups as u64)
            .ok_or("Effect degrees of freedom must be between 1 and the number of cells minus one")?;
        let covariates=if test=="factorial_ancova"{ancova_covariates(body)?}else{0};
        if n-groups<=covariates{return Err("Sample size must leave positive residual degrees of freedom after covariate adjustment".into());}
        return Ok((n, 0, q as f64, residual-covariates as f64, base));
    }
    let m = body["measurements"].as_u64().filter(|v| (2..=1000).contains(v))
        .ok_or("Choose between 2 and 1000 measurements")? as f64;
    let rho = body["correlation"].as_f64().ok_or("Enter the repeated-measure correlation")?;
    if !(rho > -1.0 / (m - 1.0) && rho < 1.0) { return Err("Invalid repeated-measure correlation".into()); }
    if test == "rm_between" {
        return Ok((n, 0, (groups - 1) as f64, residual, base * m / (1.0 + (m - 1.0) * rho)));
    }
    let epsilon = body["epsilon"].as_f64().filter(|v| (1.0 / (m - 1.0)..=1.0).contains(v))
        .ok_or("Nonsphericity correction must be between 1/(measurements − 1) and 1")?;
    let within = (m - 1.0) * epsilon;
    let contrasts = if test == "rm_interaction" { groups - 1 } else { 1 };
    Ok((n, 0, contrasts as f64 * within, residual * within, base * m * epsilon / (1.0 - rho)))
}

fn correlation_shift_squared(q: f64, first: usize, second: usize) -> Result<f64, String> {
    if first < 4 || second < 4 { return Err("Each correlation requires at least four observations".into()); }
    Ok(q.powi(2) / (1.0 / (first - 3) as f64 + 1.0 / (second - 3) as f64))
}

fn point_biserial(n: usize, r: f64) -> Result<(usize, usize, f64, f64, f64), String> {
    if n < 3 || !(0.0..1.0).contains(&r) {
        return Err("Use at least three observations and an absolute correlation below one".into());
    }
    Ok((n, 0, 1.0, (n - 2) as f64, n as f64 * r * r / (1.0 - r * r)))
}

fn signed_shift(test: &str, effect: f64, magnitude: f64) -> f64 {
    if matches!(test, "correlation_two" | "generic_t" | "generic_z") { magnitude.copysign(effect) } else { magnitude }
}

fn critical_t(df: f64, tail_probability: f64) -> f64 {
    let mut low=0.0; let mut high=1.0;
    while inference::student_t_cdf(-high,df)>tail_probability && high<1e12 {high*=2.0;}
    for _ in 0..80 { let mid=(low+high)/2.0; if inference::student_t_cdf(-mid,df)>tail_probability {low=mid} else {high=mid} }
    (low+high)/2.0
}

// Integrate the noncentral-t tail over the square root of a chi-square variate.
fn one_sided_t_power(df: f64, noncentrality: f64, alpha: f64) -> f64 {
    noncentral_t_upper(critical_t(df,alpha), df, noncentrality)
}

fn noncentral_t_upper(t: f64, df: f64, noncentrality: f64) -> f64 {
    let root=df.sqrt();
    let lo=(root-14.0).max(0.0); let hi=(root+14.0).max(16.0);
    let count=1024; let step=(hi-lo)/count as f64;
    let log_norm=-(df/2.0)*std::f64::consts::LN_2-lgamma(df/2.0)+std::f64::consts::LN_2;
    let integrand=|w:f64| {
        let density=if w==0.0 { if df==1.0 {log_norm.exp()} else {0.0} } else {(log_norm+(df-1.0)*w.ln()-w*w/2.0).exp()};
        density*inference::normal_cdf(noncentrality-t*w/root)
    };
    let mut sum=integrand(lo)+integrand(hi);
    for i in 1..count {sum+=if i%2==0 {2.0}else{4.0}*integrand(lo+i as f64*step);}
    (sum*step/3.0).clamp(0.0,1.0)
}

pub(crate) fn chi_square_tail(x: f64, df: f64, lambda: f64) -> Result<f64, String> {
    let mu=lambda/2.0;
    if !mu.is_finite() || mu>10_000_000.0 {return Err("Noncentrality exceeds the supported range".into());}
    let mode=mu.floor() as usize;
    let tail=|j:usize| statrs::function::gamma::gamma_ur(df/2.0+j as f64,x/2.0);
    let mut mass=1.0; let mut weighted=tail(mode);
    let mut weight=1.0;
    for j in (1..=mode).rev() {
        weight*=j as f64/mu;
        mass+=weight; weighted+=weight*tail(j-1);
        if weight<1e-15 {break;}
    }
    weight=1.0;
    for j in mode+1..mode+1_000_000 {
        weight*=mu/j as f64;
        mass+=weight; weighted+=weight*tail(j);
        if weight<1e-15 {break;}
    }
    if !weighted.is_finite() || !mass.is_finite() {return Err("Could not evaluate the chi-square power".into());}
    Ok((weighted/mass).clamp(0.0,1.0))
}

fn chi_square_critical(df:f64, alpha:f64) -> Result<f64,String> {
    let mut low=0.0;let mut high=df.max(1.0);
    while statrs::function::gamma::gamma_ur(df/2.0,high/2.0)>alpha {high*=2.0;if high>1e12{return Err("Could not determine the chi-square critical value".into());}}
    for _ in 0..80 {let mid=(low+high)/2.0;if statrs::function::gamma::gamma_ur(df/2.0,mid/2.0)>alpha {low=mid}else{high=mid}}
    Ok((low+high)/2.0)
}

/// Fixed-sample achieved power for the same test families as the planner.
pub fn post_hoc(body: &Value) -> Result<Value, String> {
    let test=body["test"].as_str().ok_or("Choose a statistical test")?;
    let effect=body["effect_size"].as_f64().ok_or("Enter an effect size")?;
    let alpha=body["alpha"].as_f64().unwrap_or(0.05);
    let tails=body["tails"].as_str().unwrap_or("two");
    if !effect.is_finite() || effect.abs() > 10.0 || (effect < 0.0 && !matches!(test,"correlation_two" | "generic_t" | "generic_z")) { return Err("Effect size must be between zero and 10".into()); }
    if !alpha.is_finite() || alpha<=0.0 || alpha>=0.5 { return Err("Alpha must be between 0 and 0.5".into()); }
    if !["one","two"].contains(&tails) { return Err("Choose one- or two-sided testing".into()); }
    let integer=|key:&str| -> Result<usize,String> { body[key].as_u64().and_then(|v| usize::try_from(v).ok()).ok_or_else(|| format!("{key} must be a whole number")) };
    let n=integer("sample_size")?;
    if !(2..=1_000_000).contains(&n) { return Err("Sample size must be between 2 and 1,000,000".into()); }
    let (n1,n2,df1,df2,lambda)=match test {
        "generic_f"|"generic_chi" => {
            let df=|key:&str|body[key].as_f64().filter(|v|(1.0..=1_000_000.0).contains(v)).ok_or("Degrees of freedom must be between 1 and 1,000,000");
            (n,0,df("degrees_of_freedom")?,if test=="generic_f" {df("denominator_df")?} else {0.0},effect)
        }
        "generic_z" => (n,0,0.0,0.0,effect*effect),
        "regression_coefficient" => {
            let predictors=integer("predictors")?;
            if !(1..=100).contains(&predictors)||n<=predictors+1{return Err("Enter 1–100 predictors and enough observations for positive residual df".into());}
            (n,0,1.0,(n-predictors-1) as f64,n as f64*effect)
        }
        "generic_t" => {
            let df = body["degrees_of_freedom"].as_f64()
                .filter(|v| (1.0..=1_000_000.0).contains(v))
                .ok_or("Degrees of freedom must be between 1 and 1,000,000")?;
            (n, 0, 1.0, df, effect * effect)
        }
        "factorial_ancova" | "factorial_anova" | "rm_between" | "rm_within" | "rm_interaction" => anova_parameters(test, body, n, integer("groups")?, effect)?,
        "point_biserial" => point_biserial(n, effect)?,
        "hotelling_one" => hotelling_parameters(n, 0, hotelling_dimensions(body)?, effect)?,
        "hotelling_two" => {
            let a = integer("group_1")?;
            let b = integer("group_2")?;
            if a < 2 || b < 2 || a.checked_add(b) != Some(n) { return Err("Invalid group sizes".into()); }
            hotelling_parameters(a, b, hotelling_dimensions(body)?, effect)?
        }
        "one_sample_t"|"paired_t" => (n,0,1.0,(n-1) as f64,effect*effect*n as f64),
        "one_sample_z" => (n,0,0.0,0.0,effect*effect*n as f64),
        "correlation_two" => {
            let a = integer("group_1")?;
            let b = integer("group_2")?;
            if a.checked_add(b) != Some(n) { return Err("Group sizes must add to total sample size".into()); }
            (a, b, 0.0, 0.0, correlation_shift_squared(effect, a, b)?)
        }
        "independent_t"|"independent_z" => {
            let a=integer("group_1")?; let b=integer("group_2")?;
            if a<2 || b<2 || a.checked_add(b)!=Some(n) { return Err("Both group sizes must be at least two and add to the total".into()); }
            (a,b,if test=="independent_t" {1.0}else{0.0},if test=="independent_t" {(n-2) as f64}else{0.0},effect*effect*a as f64*b as f64/n as f64)
        },
        "anova" => { let g=integer("groups")?; if !(2..=50).contains(&g) || n%g!=0 || n/g<2 {return Err("ANOVA requires 2–50 equal-sized groups with at least two cases each".into());} (n,0,(g-1) as f64,(n-g) as f64,effect*effect*n as f64) },
        "regression" => { let p=integer("predictors")?; let q=integer("tested_predictors")?; if p==0 || p>100 || q==0 || q>p || n<=p+1 {return Err("Invalid predictor counts or insufficient sample size".into());} (n,0,q as f64,(n-p-1) as f64,effect*n as f64) },
        "chi_square" => { let df=integer("degrees_of_freedom")?; if !(1..=100).contains(&df) {return Err("Choose between 1 and 100 degrees of freedom".into());} (n,0,df as f64,0.0,effect*effect*n as f64) },
        _ => return Err("This test is not yet supported".into()),
    };
    let is_t=["regression_coefficient","generic_t","one_sample_t","paired_t","independent_t","point_biserial"].contains(&test);
    let is_z=["generic_z","one_sample_z","independent_z","correlation_two"].contains(&test);
    let (power,critical)=if matches!(test,"generic_chi"|"chi_square") {
        let critical=chi_square_critical(df1,alpha)?; (chi_square_tail(critical,df1,lambda)?,critical)
    } else if is_z {
        let critical=inference::normal_ppf(1.0-if tails=="one" {alpha}else{alpha/2.0});
        let spread=if test=="generic_z" { body["alternative_sd"].as_f64().filter(|s|*s>0.0).ok_or("Enter a positive alternative SD")? } else {1.0};
        (inference::normal_cdf((lambda.sqrt()-critical)/spread)+if tails=="two" {inference::normal_cdf((-lambda.sqrt()-critical)/spread)}else{0.0},critical)
    } else if is_t && tails=="one" {
        (one_sided_t_power(df2,lambda.sqrt(),alpha),critical_t(df2,alpha))
    } else {
        let mut low=0.0;let mut high=1.0;
        while inference::noncentral_f_cdf(high,df1,df2,0.0)?<1.0-alpha {high*=2.0;if high>1e12{return Err("Could not determine critical value".into());}}
        for _ in 0..80 {let mid=(low+high)/2.0;if inference::noncentral_f_cdf(mid,df1,df2,0.0)?<1.0-alpha{low=mid}else{high=mid}}
        let f=(low+high)/2.0;
        (inference::regression_power(df1,df2,lambda,alpha)?,if is_t {f.sqrt()} else {f})
    };
    Ok(json!({"analysis_type":"post_hoc","test":test,"tails":if is_t||is_z {tails}else{"upper"},"sample_size":n,"group_1":if n2>0 {Some(n1)}else{None},"group_2":if n2>0 {Some(n2)}else{None},"effect_size":effect,"alpha":alpha,"achieved_power":power,"df1":df1,"df2":df2,
        "critical_t":if is_t {Some(if tails=="one" {signed_shift(test,effect,critical)} else {critical})}else{None},"critical_z":if is_z {Some(if tails=="one" {signed_shift(test,effect,critical)} else {critical})}else{None},"critical_chi_square":if matches!(test,"generic_chi"|"chi_square") {Some(critical)}else{None},"critical_f":if !is_t&&!is_z&&!matches!(test,"generic_chi"|"chi_square") {Some(critical)}else{None},"noncentrality":if is_t||is_z {signed_shift(test,effect,lambda.sqrt())}else{lambda}}))
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    if body["test"] == "power_curve" { return curve::calculate(body); }
    if body["test"] == "distribution" { return calculator::calculate(body); }
    if matches!(body["test"].as_str(), Some("slope_one" | "slope_two" | "intercept_two")) { return slopes::analyze(body); }
    if matches!(body["test"].as_str(), Some("dependent_shared" | "dependent_distinct")) { return dependent_correlations::analyze(body); }
    if matches!(body["test"].as_str(), Some("random_regression" | "pearson_exact" | "pearson_z")) { return random_regression::analyze(body); }
    if matches!(body["test"].as_str(), Some("logistic_power" | "poisson_power")) { return glm::analyze(body); }
    if body["test"] == "tetrachoric" { return tetrachoric::analyze(body); }
    if body["test"] == "tetrachoric_effect_size" { return tetrachoric::effect_size(body); }
    if body["test"] == "proportions_unconditional" { return unconditional::analyze(body); }
    if body["test"] == "proportions_z" { return proportions::analyze(body); }
    if body["test"] == "fisher_exact" { return fisher::analyze(body); }
    if body["test"] == "mcnemar" { return binomial::mcnemar(body); }
    if matches!(body["test"].as_str(), Some("wilcoxon_one" | "wilcoxon_paired" | "mann_whitney")) { return rank::analyze(body); }
    if matches!(body["test"].as_str(), Some("exact_proportion" | "exact_sign" | "binomial_generic")) { return binomial::analyze(body); }
    if matches!(body["test"].as_str(), Some("variance_ratio" | "variance_one")) { return variance_ratio::analyze(body); }
    let mode=body["analysis_type"].as_str().unwrap_or("a_priori");
    if mode=="a_priori" && matches!(body["test"].as_str(),Some("generic_t"|"generic_f"|"generic_chi"|"generic_z")) { return Err("Generic distribution planning requires a fixed sample size".into()); }
    if mode=="a_priori" { let mut result=plan(body)?; result["analysis_type"]=json!(mode); return Ok(result); }
    if let Some(test) = body["test"].as_str().filter(|test| designs::supports(test)) {
        if matches!(test, "cbsem" | "pls_sem") { return Err("This design supports a priori sample size planning".into()); }
        return designs::plan(body, test);
    }
    if mode=="post_hoc" { return post_hoc(body); }
    if !["sensitivity","criterion","compromise"].contains(&mode) { return Err("Unsupported power analysis mode".into()); }
    let mut input=body.clone();
    if !input.is_object() {return Err("Power request must be an object".into());}
    let power_at=|v:&Value| -> Result<f64,String> { post_hoc(v)?["achieved_power"].as_f64().ok_or_else(|| "Power calculation failed".into()) };
    let (key,mut low,mut high,target,ratio) = if mode=="sensitivity" {
        let target=body["power"].as_f64().ok_or("Enter target power")?;
        if !target.is_finite() || target<=0.0 || target>=1.0 { return Err("Target power must be between 0 and 1".into()); }
        ("effect_size",0.0,if body["test"] == "point_biserial" { 0.5 } else { 10.0 },target,0.0)
    } else if mode=="criterion" {
        let target=body["power"].as_f64().ok_or("Enter target power")?;
        if !target.is_finite() || target<=0.0 || target>=1.0 { return Err("Target power must be between 0 and 1".into()); }
        ("alpha",1e-9,0.499999999,target,0.0)
    } else {
        let ratio=body["beta_alpha_ratio"].as_f64().ok_or("Enter beta/alpha ratio")?;
        if !ratio.is_finite() || ratio<=0.0 {return Err("Beta/alpha ratio must be positive".into());}
        ("alpha",1e-9,0.499999999_f64.min((1.0-1e-9)/ratio),0.0,ratio)
    };
    if high<=low { return Err("The requested ratio is outside the supported search range".into()); }
    let difference=|value:f64, input:&mut Value| -> Result<f64,String> {
        input[key]=json!(value);
        let power=power_at(input)?;
        Ok(power-if mode=="compromise" {1.0-ratio*value} else {target})
    };
    if mode == "sensitivity" && body["test"] == "point_biserial" {
        while difference(high, &mut input)? < 0.0 {
            let next = (1.0 + high) / 2.0;
            if next >= 1.0 { return Err("Required correlation exceeds numerical precision".into()); }
            high = next;
        }
    }
    let a=difference(low,&mut input)?; let b=difference(high,&mut input)?;
    if a>0.0 && mode=="sensitivity" { high=low; }
    else if a>0.0 || b<0.0 { return Err("The requested result is outside the supported search range".into()); }
    else { for _ in 0..55 {let mid=(low+high)/2.0;if difference(mid,&mut input)? >= 0.0 {high=mid}else{low=mid}} }
    input[key]=json!(high);
    let mut result=post_hoc(&input)?;
    result["analysis_type"]=json!(mode);
    if mode=="sensitivity" { result["target_power"]=json!(target); }
    if mode=="criterion" { result["target_power"]=json!(target); }
    if mode=="compromise" { result["beta_alpha_ratio"]=json!(ratio); result["beta"]=json!(1.0-result["achieved_power"].as_f64().unwrap()); }
    Ok(result)
}

/// A priori sample size for supported two-sided tests and omnibus F tests.
pub fn plan(body: &Value) -> Result<Value, String> {
    let test=body["test"].as_str().ok_or("Choose a statistical test")?;
    if designs::supports(test) {
        return designs::plan(body, test);
    }
    let effect=body["effect_size"].as_f64().ok_or("Enter an effect size")?;
    let alpha=body["alpha"].as_f64().unwrap_or(0.05);
    let target=body["power"].as_f64().unwrap_or(0.8);
    if !effect.is_finite() || effect == 0.0 || effect.abs()>10.0 || (effect < 0.0 && test != "correlation_two") {return Err("Effect size must be greater than zero and at most 10".into());}
    if !(0.0..0.5).contains(&alpha) || !(0.0..1.0).contains(&target) || alpha==0.0 || target==0.0 {return Err("Alpha must be between 0 and 0.5 and target power between 0 and 1".into());}
    let predictors=if body["predictors"].is_null() {1} else {body["predictors"].as_u64().ok_or("Predictors must be a whole number")? as usize};
    let tested=if body["tested_predictors"].is_null() {predictors} else {body["tested_predictors"].as_u64().ok_or("Tested predictors must be a whole number")? as usize};
    let groups=if body["groups"].is_null() {2} else {body["groups"].as_u64().ok_or("Groups must be a whole number")? as usize};
    let ratio=body["allocation_ratio"].as_f64().unwrap_or(1.0);
    let chi_df=if body["degrees_of_freedom"].is_null() {1} else {body["degrees_of_freedom"].as_u64().ok_or("Degrees of freedom must be a whole number")? as usize};
    let tails=body["tails"].as_str().unwrap_or("two");
    if !["one","two"].contains(&tails) {return Err("Choose one- or two-sided testing".into());}
    if matches!(test,"regression"|"regression_coefficient") && !(1..=100).contains(&predictors) {return Err("Choose between 1 and 100 predictors".into());}
    if test=="regression" && (tested==0 || tested>predictors) {return Err("Tested predictors must be between 1 and the total number of predictors".into());}
    if test=="anova" && !(2..=50).contains(&groups) {return Err("Choose between 2 and 50 groups".into());}
    if ["independent_t","independent_z","hotelling_two","correlation_two"].contains(&test) && (!ratio.is_finite() || !(0.1..=10.0).contains(&ratio)) {return Err("Allocation ratio must be between 0.1 and 10".into());}
    if test=="chi_square" && !(1..=100).contains(&chi_df) {return Err("Choose between 1 and 100 degrees of freedom".into());}
    let chi_critical=if test=="chi_square" {Some(chi_square_critical(chi_df as f64,alpha)?)}else{None};
    let calculate=|unit:usize| -> Result<(f64,usize,usize,f64,f64,f64),String> {
        let (n1,n2,df1,df2,lambda)=match test {
            "factorial_ancova" | "factorial_anova" | "rm_between" | "rm_within" | "rm_interaction" => anova_parameters(test, body, unit.checked_mul(groups).ok_or("Sample size overflow")?, groups, effect)?,
            "point_biserial" => point_biserial(unit, effect)?,
            "hotelling_one" => hotelling_parameters(unit, 0, hotelling_dimensions(body)?, effect)?,
            "hotelling_two" => hotelling_parameters(unit, (unit as f64 * ratio).ceil() as usize, hotelling_dimensions(body)?, effect)?,
            "one_sample_t" | "paired_t" => (unit,0,1.0,(unit-1) as f64,effect*effect*unit as f64),
            "independent_t" => {let second=((unit as f64)*ratio).ceil() as usize; (unit,second,1.0,(unit+second-2) as f64,effect*effect*(unit as f64)*(second as f64)/((unit+second) as f64))},
            "correlation_two" => {
                let second = (unit as f64 * ratio).ceil() as usize;
                (unit, second, 0.0, 0.0, correlation_shift_squared(effect, unit, second)?)
            }
            "independent_z" => {let second=((unit as f64)*ratio).ceil() as usize; (unit,second,0.0,0.0,effect*effect*(unit as f64)*(second as f64)/((unit+second) as f64))},
            "one_sample_z" => (unit,0,0.0,0.0,effect*effect*unit as f64),
            "chi_square" => (unit,0,chi_df as f64,0.0,effect*effect*unit as f64),
            "anova" => {let n=unit*groups;(n,0,(groups-1) as f64,(n-groups) as f64,effect*effect*n as f64)},
            "regression_coefficient" => (unit,0,1.0,(unit-predictors-1) as f64,effect*unit as f64),
            "regression" => (unit,0,tested as f64,(unit-predictors-1) as f64,effect*unit as f64),
            _ => return Err("This test is not yet supported".into()),
        };
        let power=if test=="chi_square" {chi_square_tail(chi_critical.unwrap(),df1,lambda)?}
        else if ["one_sample_z","independent_z","correlation_two"].contains(&test) {
            let crit=inference::normal_ppf(1.0-if tails=="one"{alpha}else{alpha/2.0});
            inference::normal_cdf(lambda.sqrt()-crit)+if tails=="two"{inference::normal_cdf(-lambda.sqrt()-crit)}else{0.0}
        } else if tails=="one" && ["regression_coefficient","one_sample_t","paired_t","independent_t","point_biserial"].contains(&test) {
            one_sided_t_power(df2,lambda.sqrt(),alpha)
        } else {inference::regression_power(df1,df2,lambda,alpha)?};
        Ok((power,n1,n2,df1,df2,lambda))
    };
    let minimum=match test {
        "factorial_ancova" => {
            if !(2..=50).contains(&groups){return Err("Use between 2 and 50 design cells".into());}
            (ancova_covariates(body)?/groups+2).max(2)
        }
        "factorial_anova" | "rm_between" | "rm_within" | "rm_interaction" => 2,
        "correlation_two" => (4..).find(|&a| (a as f64 * ratio).ceil() >= 4.0).unwrap(),
        "point_biserial" => 3,
        "hotelling_one" => hotelling_dimensions(body)? + 1,
        "hotelling_two" => {
            let k = hotelling_dimensions(body)?;
            (2..).find(|&a| {
                let b = (a as f64 * ratio).ceil() as usize;
                b >= 2 && a + b > k + 1
            }).unwrap()
        },"one_sample_t" | "paired_t" | "anova" | "one_sample_z" | "chi_square"=>2,"independent_t" | "independent_z" => 2usize.max((2.0/ratio).ceil() as usize),"regression"|"regression_coefficient"=>predictors+2,_=>return Err("This test is not yet supported".into())};
    let mut high=minimum;
    while calculate(high)?.0 < target {
        if high >= 1_000_000 {return Err("Required sample size exceeds the supported search limit".into());}
        high=(high*2).min(1_000_000);
    }
    let mut low=minimum;
    while low<high {let mid=low+(high-low)/2;if calculate(mid)?.0>=target {high=mid}else{low=mid+1}}
    let (achieved,n1,n2,df1,df2,lambda)=calculate(low)?;
    let is_z=["one_sample_z","independent_z","correlation_two"].contains(&test);
    let mut left=0.0;let mut right=1.0;
    if !is_z && test!="chi_square" {
        while inference::noncentral_f_cdf(right,df1,df2,0.0)? < 1.0-alpha {right*=2.0;if right>1e12{return Err("Could not determine the critical value".into());}}
        for _ in 0..80 {let mid=(left+right)/2.0;if inference::noncentral_f_cdf(mid,df1,df2,0.0)?<1.0-alpha{left=mid}else{right=mid}}
    }
    let critical_f=if !is_z && test!="chi_square" {Some((left+right)/2.0)}else{None};
    let is_t=["regression_coefficient","one_sample_t","paired_t","independent_t","point_biserial"].contains(&test);
    let mut curve=Vec::new();
    let mut last=0;
    for percent in [50usize,65,80,90,100,110,125,140,160] {
        let unit=(low.saturating_mul(percent)/100).max(minimum).min(1_000_000);
        if unit<=last {continue;}
        let (p,a,b,_,_,_)=calculate(unit)?;
        curve.push(json!({"sample_size":a+b,"power":p})); last=unit;
    }
    Ok(json!({"test":test,"tails":if is_t || is_z {tails}else{"upper"},"sample_size":n1+n2,"group_1":if ["independent_t","independent_z","hotelling_two","correlation_two"].contains(&test){Some(n1)}else{None},"group_2":if ["independent_t","independent_z","hotelling_two","correlation_two"].contains(&test){Some(n2)}else{None},"per_group":if matches!(test,"anova"|"factorial_ancova"|"factorial_anova"|"rm_between"|"rm_within"|"rm_interaction"){Some(low)}else{None},"achieved_power":achieved,"target_power":target,"alpha":alpha,"effect_size":effect,"df1":df1,"df2":df2,"critical_f":if is_t && tails=="one" {None}else{critical_f},"critical_t":if is_t {Some(if tails=="one" {critical_t(df2,alpha)}else{critical_f.unwrap().sqrt()})} else {None},"critical_z":if is_z {Some(if tails=="one" {signed_shift(test,effect,inference::normal_ppf(1.0-alpha))} else {inference::normal_ppf(1.0-alpha/2.0)})} else {None},"critical_chi_square":chi_critical,"noncentrality":if is_t || is_z {signed_shift(test,effect,lambda.sqrt())} else {lambda},"curve":curve}))
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    #[test]
    fn a_priori_matches_reference_values_and_checks_bounds() {
        let paired=plan(&json!({"test":"paired_t","effect_size":0.5,"alpha":0.05,"power":0.8})).unwrap();
        assert_eq!(paired["sample_size"],34);
        let independent=plan(&json!({"test":"independent_t","effect_size":0.5,"alpha":0.05,"power":0.8,"allocation_ratio":1.0})).unwrap();
        assert_eq!(independent["group_1"],64);
        assert_eq!(independent["group_2"],64);
        let one_sided=plan(&json!({"test":"paired_t","effect_size":0.5,"alpha":0.05,"power":0.8,"tails":"one"})).unwrap();
        assert_eq!(one_sided["sample_size"],27);
        assert!((one_sided["achieved_power"].as_f64().unwrap()-0.8118316).abs()<1e-6);
        let independent_one=plan(&json!({"test":"independent_t","effect_size":0.5,"alpha":0.05,"power":0.8,"tails":"one"})).unwrap();
        assert_eq!(independent_one["group_1"],51);
        assert!((independent_one["achieved_power"].as_f64().unwrap()-0.8058986).abs()<1e-6);
        let anova=plan(&json!({"test":"anova","effect_size":0.25,"alpha":0.05,"power":0.8,"groups":3})).unwrap();
        assert_eq!(anova["per_group"],53);
        let regression=plan(&json!({"test":"regression","effect_size":0.15,"alpha":0.05,"power":0.8,"predictors":3})).unwrap();
        assert_eq!(regression["sample_size"],77);
        let incremental=plan(&json!({"test":"regression","effect_size":0.15,"alpha":0.05,"power":0.8,"predictors":5,"tested_predictors":2})).unwrap();
        assert_eq!(incremental["sample_size"],68);
        let published=plan(&json!({"test":"regression","effect_size":1.0,"alpha":0.05,"power":0.95,"predictors":3,"tested_predictors":3})).unwrap();
        assert_eq!(published["sample_size"],22);
        let z=plan(&json!({"test":"independent_z","effect_size":0.5,"alpha":0.05,"power":0.8})).unwrap();
        assert_eq!(z["group_1"],63);
        let chi=plan(&json!({"test":"chi_square","effect_size":0.3,"alpha":0.05,"power":0.8,"degrees_of_freedom":2})).unwrap();
        assert_eq!(chi["sample_size"],108);
        assert!((chi["achieved_power"].as_f64().unwrap()-0.803693898199823).abs()<1e-9);
        let unequal=plan(&json!({"test":"independent_t","effect_size":0.4,"alpha":0.05,"power":0.9,"allocation_ratio":1.5})).unwrap();
        assert_eq!(unequal["group_1"],111);
        assert_eq!(unequal["group_2"],167);
        assert!(plan(&json!({"test":"paired_t","effect_size":0,"alpha":0.05,"power":0.8})).is_err());
        assert!(plan(&json!({"test":"regression","effect_size":0.15,"predictors":0})).is_err());
    }
    #[test]
    fn post_hoc_matches_scipy_distribution_references() {
        let cases=[
            (json!({"test":"regression","sample_size":80,"predictors":5,"tested_predictors":2,"effect_size":0.15}),0.8692613574133923),
            (json!({"test":"anova","sample_size":90,"groups":3,"effect_size":0.25}),0.5396133415765971),
            (json!({"test":"independent_t","sample_size":64,"group_1":32,"group_2":32,"effect_size":0.5,"tails":"one"}),0.6305265797403456),
            (json!({"test":"independent_t","sample_size":64,"group_1":32,"group_2":32,"effect_size":0.5,"tails":"two"}),0.5036381673680052),
            (json!({"test":"chi_square","sample_size":100,"degrees_of_freedom":3,"effect_size":0.3}),0.7112535997950421),
            (json!({"test":"one_sample_t","sample_size":30,"effect_size":0.4,"tails":"two"}),0.5628136071410568),
            (json!({"test":"paired_t","sample_size":25,"effect_size":0.6,"tails":"one"}),0.8977639442557672),
            (json!({"test":"one_sample_z","sample_size":40,"effect_size":0.5,"tails":"two"}),0.8853791407623512),
            (json!({"test":"independent_z","sample_size":50,"group_1":20,"group_2":30,"effect_size":0.4,"tails":"one"}),0.3977354580044732),
        ];
        for (request,expected) in cases { let observed=post_hoc(&request).unwrap()["achieved_power"].as_f64().unwrap(); assert!((observed-expected).abs()<1e-7,"{request}: {observed} vs {expected}"); }
    }
    #[test]
    fn inverse_modes_recover_the_given_effect_and_alpha() {
        let base=json!({"test":"regression","sample_size":80,"predictors":5,"tested_predictors":2,"effect_size":0.15,"alpha":0.05});
        let target=post_hoc(&base).unwrap()["achieved_power"].as_f64().unwrap();
        let mut sensitivity=base.clone(); sensitivity["analysis_type"]=json!("sensitivity"); sensitivity["power"]=json!(target);
        let result=analyze(&sensitivity).unwrap();
        assert!((result["effect_size"].as_f64().unwrap()-0.15).abs()<1e-7);
        let mut criterion=base.clone(); criterion["analysis_type"]=json!("criterion"); criterion["power"]=json!(target);
        let result=analyze(&criterion).unwrap();
        assert!((result["alpha"].as_f64().unwrap()-0.05).abs()<1e-7);
        let mut compromise=base; compromise["analysis_type"]=json!("compromise"); compromise["beta_alpha_ratio"]=json!(4.0);
        let result=analyze(&compromise).unwrap();
        assert!((result["beta"].as_f64().unwrap()-4.0*result["alpha"].as_f64().unwrap()).abs()<1e-7);
    }
    #[test]
    fn regression_power_rejects_invalid_inputs_and_does_not_invent_adequacy() {
        let options=Options { n_samples:80,n_predictors:3,effect_size_f2:Some(0.0),..Options::default() };
        assert!((compute(&options).unwrap()-0.05).abs()<1e-9);
        assert!(minimum(&options).unwrap_err().contains("zero effect"));
        assert!(compute(&Options { n_samples:4,..options.clone() }).is_err());
        assert!(compute(&Options { effect_size_f2:Some(-0.1),..options }).is_err());
        let spec=json!({"paths":[{"from":"X","to":"Y"}]});
        let missing=evaluate(100,spec.clone(),json!({}),0.05).unwrap();
        assert!(missing["general_adequate"].is_null());
        let zero=evaluate(100,spec,json!({"Y":0.0}),0.05).unwrap();
        assert!((zero["construct_evaluations"][0]["observed_power"].as_f64().unwrap()-0.05).abs()<1e-9);
    }
}

#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct Options {
    pub n_samples: usize,
    pub n_predictors: usize,
    pub r_squared: Option<f64>,
    pub effect_size_f2: Option<f64>,
    pub alpha: f64,
    pub target_power: f64,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            n_samples: 100,
            n_predictors: 1,
            r_squared: None,
            effect_size_f2: None,
            alpha: 0.05,
            target_power: 0.80,
        }
    }
}
pub fn compute(o: &Options) -> Result<f64, String> {
    if o.n_predictors == 0 || o.n_predictors > 100 { return Err("Number of predictors must be between 1 and 100".into()); }
    if o.n_samples <= o.n_predictors + 1 { return Err("Sample size must exceed the number of predictors plus one".into()); }
    if !o.alpha.is_finite() || o.alpha <= 0.0 || o.alpha >= 0.5 { return Err("Alpha must be between 0 and 0.5".into()); }
    if !o.target_power.is_finite() || o.target_power <= 0.0 || o.target_power >= 1.0 { return Err("Target power must be between 0 and 1".into()); }
    let f2 = if let Some(f2) = o.effect_size_f2 {
        if !f2.is_finite() || f2 < 0.0 { return Err("Effect size f² must be finite and nonnegative".into()); }
        f2
    } else if let Some(r2) = o.r_squared {
        if !r2.is_finite() || !(0.0..1.0).contains(&r2) { return Err("R² must be at least zero and less than one".into()); }
        r2 / (1.0 - r2)
    } else { return Err("Provide effect size f² or R²".into()); };
    let u = o.n_predictors;
    let v = o.n_samples - u - 1;
    inference::regression_power(u as f64, v as f64, f2 * o.n_samples as f64, o.alpha)
}
pub fn minimum(o: &Options) -> Result<usize, String> {
    let mut opts = o.clone();
    let mut low = opts.n_predictors.saturating_add(2);
    let mut high = low;
    opts.n_samples=low;
    let baseline=compute(&opts)?;
    let zero_effect=opts.effect_size_f2==Some(0.0) || (opts.effect_size_f2.is_none() && opts.r_squared==Some(0.0));
    if zero_effect && baseline < o.target_power { return Err("No finite sample can reach target power above alpha for a zero effect".into()); }
    loop {
        opts.n_samples=high;
        if compute(&opts)? >= o.target_power { break; }
        if high>=1_000_000 { return Err("Required sample size exceeds the supported search limit".into()); }
        high=(high*2).min(1_000_000);
    }
    while low < high {
        let mid = (low + high) / 2;
        opts.n_samples = mid;
        if compute(&opts)? >= o.target_power {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    Ok(low)
}
pub fn ten_times(formative: usize, paths: usize) -> Value {
    let formative = formative.max(1);
    let paths = paths.max(1);
    json!({"ten_times_rule_min_n":10*formative.max(paths),"max_formative_indicators":formative,"max_paths_into_construct":paths,
        "inverse_square_root_method":{"min_path_0_10":(2.486_f64/0.10).powi(2).ceil() as usize,"min_path_0_20":(2.486_f64/0.20).powi(2).ceil() as usize},
        "note":"The 10-times rule is a rough rule of thumb. Modern recommendations favor power analyses based on noncentral F distributions or the inverse square root method (Hair et al. 2017; Kock & Hadaya 2018)."})
}
pub fn table(alpha: f64, target: f64) -> Result<Value, String> {
    let mut rows = Vec::new();
    for predictors in 1..=10 {
        let mut row = json!({"predictors":predictors});
        for r2 in [0.10, 0.25, 0.50, 0.75] {
            row[format!("r2_{}", (r2 * 100.0) as usize)] = json!(minimum(&Options {
                n_predictors: predictors,
                r_squared: Some(r2),
                alpha,
                target_power: target,
                ..Options::default()
            })?);
        }
        rows.push(row);
    }
    Ok(
        json!({"target_power":target,"significance_level":alpha,"table":rows,"reference":"Hair, Hult, Ringle, Sarstedt (2017) Appendix C & Cohen (1992)."}),
    )
}
pub fn evaluate(samples: usize, spec: Value, r2: Value, alpha: f64) -> Result<Value, String> {
    let mut targets: Vec<(String, Vec<String>)> = Vec::new();
    for path in spec["paths"].as_array().into_iter().flatten() {
        let source = model::alias(path, &["from", "from_node"]).unwrap_or("None");
        let target = model::alias(path, &["to", "to_node"]).unwrap_or("None");
        if let Some((_, preds)) = targets.iter_mut().find(|(id, _)| id == target) {
            preds.push(source.into());
        } else {
            targets.push((target.into(), vec![source.into()]));
        }
    }
    let mut evaluations = Vec::new();
    let mut all = Some(true);
    for (target, preds) in targets {
        let o = Options {
            n_samples: samples,
            n_predictors: preds.len(),
            r_squared: Some(0.25),
            alpha,
            ..Options::default()
        };
        let benchmark = compute(&o)?;
        let required = minimum(&o)?;
        let observed = r2[&target].as_f64();
        let observed_power = if let Some(r2) = observed {
            Some(compute(&Options {
                r_squared: Some(r2),
                ..o
            })?)
        } else {
            None
        };
        let adequate = observed_power.map(|p| p >= 0.80);
        all = all.zip(adequate).map(|(a,b)| a && b);
        evaluations.push(json!({"endogenous_construct":target,"n_predictors":preds.len(),"predictors":preds,"observed_r_squared":observed,"observed_power":observed_power,"power_at_benchmark_r2_0_25":benchmark,"n_required_for_power_80_percent":required,"has_adequate_power":adequate}));
    }
    Ok(
        json!({"n_samples":samples,"alpha":alpha,"construct_evaluations":evaluations,"general_adequate":all}),
    )
}
