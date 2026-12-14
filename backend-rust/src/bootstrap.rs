//! Native seeded bootstrap, parameter extraction and inference. Replicate
//! indices remain ordered independently of worker completion order.
use crate::{inference, model, pipeline, rng, stats};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Mutex,
};

type Parameters = Vec<(String, f64)>;
fn is_nonconverged(result: &Value) -> bool {
    result.get("converged").and_then(Value::as_bool) == Some(false)
        || result.pointer("/results_pls_original/converged").and_then(Value::as_bool) == Some(false)
}
fn extract_converged(result: &Value, spec: &Value, mode: &str) -> Result<Parameters, String> {
    if is_nonconverged(result) { return Err("PLS estimation did not converge".into()); }
    extract(result, spec, mode)
}
fn studentized_interval(original: f64, se: f64, pivots: &mut [f64], low: f64) -> [f64; 2] {
    pivots.sort_by(f64::total_cmp);
    [original - inference::percentile(pivots, 1.0 - low) * se, original - inference::percentile(pivots, low) * se]
}
fn put(params: &mut Parameters, key: String, value: f64) {
    if let Some((_, old)) = params.iter_mut().find(|(k, _)| k == &key) {
        *old = value;
    } else {
        params.push((key, value));
    }
}
fn get(params: &Parameters, key: &str) -> f64 {
    params
        .iter()
        .find(|(k, _)| k == key)
        .map_or(0.0, |(_, v)| *v)
}

fn report_diagnostic(key: &str) -> bool {
    ["construct_corr:", "predictor_vif:", "indicator_vif:"]
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

fn report_histogram(values: &[f64]) -> Value {
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let bins = if min == max { 1 } else { 24 };
    let scale = min.abs().max(max.abs()).max(f64::MIN_POSITIVE);
    let (lower, upper) = (min / scale, max / scale);
    let mut counts = vec![0; bins];
    for &value in values {
        let index = if bins == 1 { 0 } else {
            (((value / scale - lower) / (upper - lower) * bins as f64) as usize).min(bins - 1)
        };
        counts[index] += 1;
    }
    json!({"min": min, "max": max, "counts": counts})
}

pub fn extract(result: &Value, spec: &Value, mode: &str) -> Result<Parameters, String> {
    let original_model = model::parse(spec)?;
    let copula_spec = crate::copula::parameter_spec(spec);
    let parsed = model::parse(result.get("_expanded_spec").unwrap_or(&copula_spec))?;
    let mut params = Vec::new();
    let ids: Vec<_> = parsed.blocks.iter().map(|b| &b.id).collect();
    for [from, to] in &original_model.paths {
        put(
            &mut params,
            format!("path:{from}->{to}"),
            result["structural"]["path_coefficients"][to][from]
                .as_f64().ok_or_else(|| format!("Missing path estimate: {from} -> {to}"))?,
        );
    }
    for to in &ids {
        for from in &ids {
            if let Some(value) = result["structural"]["path_coefficients"][*to][*from].as_f64() {
                let key = format!("path:{from}->{to}");
                if !params.iter().any(|(k, _)| k == &key) {
                    put(&mut params, key, value);
                }
            }
        }
    }
    for moderation in result["moderation"]["moderating_effects"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let term = moderation["interaction_term"].as_str().unwrap_or("");
        let target = moderation["target"].as_str().unwrap_or("");
        for slope in moderation["simple_slopes"].as_array().into_iter().flatten() {
            let level = slope["moderator_level"]
                .as_str()
                .unwrap_or("")
                .split(' ')
                .next()
                .unwrap_or("");
            put(
                &mut params,
                format!("simple_slope:{term}->{target}:{level}"),
                slope["slope"].as_f64().unwrap_or(0.0),
            );
        }
    }
    for effect in result["moderation"]["conditional_indirect_effects"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let chain = effect["chain"].as_str().unwrap_or("");
        let moderator = effect["moderator"].as_str().unwrap_or("");
        put(
            &mut params,
            format!("index_of_moderated_mediation:{chain}({moderator})"),
            effect["index_of_moderated_mediation"]
                .as_f64()
                .unwrap_or(0.0),
        );
        for row in effect["conditional_effects"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let level = row["w_label"]
                .as_str()
                .unwrap_or("")
                .split(' ')
                .next()
                .unwrap_or("");
            for (prefix, field) in [
                ("cond_indirect", "indirect_effect"),
                ("cond_direct", "direct_effect"),
                ("cond_total", "total_effect"),
            ] {
                put(
                    &mut params,
                    format!("{prefix}:{chain}({moderator}):{level}"),
                    row[field].as_f64().unwrap_or(0.0),
                );
            }
        }
    }
    for effect in result["gaussian_copula"]["effects_of_correction"]
        .as_array()
        .into_iter()
        .flatten()
    {
        put(
            &mut params,
            format!(
                "gc_diff:{}->{}",
                effect["source"].as_str().unwrap_or(""),
                effect["target"].as_str().unwrap_or("")
            ),
            effect["difference"].as_f64().unwrap_or(0.0),
        );
    }
    for b in &parsed.blocks {
        for iid in &b.indicators {
            if let Some(value) = result["measurement"]["outer_loadings"][&b.id][iid].as_f64() {
                put(&mut params, format!("loading:{}->{iid}", b.id), value);
                put(
                    &mut params,
                    format!("weight:{}->{iid}", b.id),
                    result["measurement"]["outer_weights"][&b.id][iid]
                        .as_f64()
                        .unwrap_or(0.0),
                );
            }
        }
    }
    let summary = result["effects_decomposition"]["effects_summary"]
        .as_array()
        .or_else(|| result["structural"]["effects"].as_array());
    for effect in summary.into_iter().flatten() {
        if let (Some(from), Some(to)) = (effect["from"].as_str(), effect["to"].as_str()) {
            for (prefix, field) in [
                ("total_effect", "total"),
                ("total_indirect", "indirect"),
                ("direct_effect", "direct"),
            ] {
                put(
                    &mut params,
                    format!("{prefix}:{from}->{to}"),
                    effect[field].as_f64().unwrap_or(0.0),
                );
            }
        }
    }
    for effect in result["effects_decomposition"]["specific_indirect"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if let Some(path) = effect["path"].as_str() {
            put(
                &mut params,
                format!("specific_indirect:{path}"),
                effect["effect"].as_f64().unwrap_or(0.0),
            );
        }
    }
    if mode == "basic" {
        return Ok(params);
    }
    for id in &ids {
        if let Some(value) = result["structural"]["r_squared"][*id].as_f64() {
            put(&mut params, format!("r2:{id}"), value);
            if let Some(value) = result["structural"]["r_squared_adj"][*id].as_f64() {
                put(&mut params, format!("r2_adj:{id}"), value);
            }
        }
    }
    for to in &ids {
        for from in &ids {
            if let Some(value) = result["structural"]["f_squared"][*to][*from].as_f64() {
                put(&mut params, format!("f2:{from}->{to}"), value);
            }
        }
    }
    for (prefix, metric) in [
        ("alpha", "cronbachs_alpha"),
        ("rho_a", "rho_a"),
        ("cr", "composite_reliability"),
        ("ave", "ave"),
    ] {
        for id in &ids {
            if let Some(value) = result["reliability_and_validity"][metric][*id].as_f64() {
                put(&mut params, format!("{prefix}:{id}"), value);
            }
        }
    }
    for c1 in &ids {
        for c2 in &ids {
            if c1 != c2 {
                if let Some(value) = result["reliability_and_validity"]["htmt"][*c1][*c2].as_f64() {
                    let mut pair = [*c1, *c2];
                    pair.sort();
                    put(
                        &mut params,
                        format!("htmt:{}<->{}", pair[0], pair[1]),
                        value,
                    );
                }
            }
        }
    }
    for (i, &from) in ids.iter().enumerate() {
        for &to in &ids[i + 1..] {
            if let Some(value) = result["construct_correlations"][from][to]
                .as_f64()
                .or_else(|| result["measurement"]["construct_correlations"][from][to].as_f64())
            {
                params.push((format!("construct_corr:{from}<->{to}"), value));
            }
        }
    }
    for (prefix, matrix) in [
        ("predictor_vif", &result["structural"]["inner_vif"]),
        ("indicator_vif", &result["measurement"]["outer_vif"]),
    ] {
        for (target, predictors) in matrix.as_object().into_iter().flatten() {
            for (predictor, value) in predictors.as_object().into_iter().flatten() {
                if let Some(value) = value.as_f64() {
                    params.push((format!("{prefix}:{predictor}->{target}"), value));
                }
            }
        }
    }
    Ok(params)
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Options {
    pub n_boot: usize,
    pub seed: Option<u64>,
    pub scheme: String,
    pub consistent: bool,
    pub max_iter: usize,
    pub tol: f64,
    pub mode: String,
    pub sign_change: String,
    pub test_distribution: String,
    pub significance_level: f64,
    pub tails: String,
    pub direction: String,
    pub ci_method: String,
    pub studentized_resamples: usize,
    pub n_workers: Option<usize>,
    pub sign_alignment: Option<bool>,
    pub alpha: Option<f64>,
    pub model_settings: Value,
    pub include_raw_samples: bool,
    pub include_histograms: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            n_boot: 5000,
            seed: Some(42),
            scheme: "path".into(),
            consistent: false,
            max_iter: 300,
            tol: 1e-7,
            mode: "complete".into(),
            sign_change: "none".into(),
            test_distribution: "t".into(),
            significance_level: 0.05,
            tails: "two".into(),
            direction: "positive".into(),
            ci_method: "percentile".into(),
            studentized_resamples: 50,
            n_workers: None,
            sign_alignment: None,
            alpha: None,
            model_settings: Value::Null,
            include_raw_samples: true,
            include_histograms: false,
        }
    }
}

pub fn run(
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
    spec: Value,
    options: Options,
) -> Result<Value, String> {
    run_with_control(
        columns,
        rows,
        spec,
        options,
        &AtomicBool::new(false),
        &|_, _| {},
    )
}
pub fn run_with_control(
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
    spec: Value,
    mut options: Options,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Value, String> {
    if let Some(alpha) = options.alpha {
        options.significance_level = alpha;
    }
    if options.sign_change == "none" && options.sign_alignment == Some(true) {
        options.sign_change = "construct".into();
    }
    if !(0.0..1.0).contains(&options.significance_level)
        || !["none", "individual", "construct"].contains(&options.sign_change.as_str())
        || !["one", "two"].contains(&options.tails.as_str())
        || !["positive", "negative"].contains(&options.direction.as_str())
        || !["percentile", "bias_corrected", "bca", "studentized"].contains(&options.ci_method.as_str())
        || (options.ci_method == "studentized" && options.studentized_resamples < 10)
    {
        return Err("Invalid bootstrap settings".into());
    }
    let mut settings = json!({"inner_weighting":options.scheme,"max_iter":options.max_iter,"tolerance":options.tol,"consistent":options.consistent,
        "sign_convention":if options.sign_change == "none" { "none" } else { "dominant" },"missing_treatment":"mean"});
    if let Some(input) = options.model_settings.as_object() { for (key, value) in input { settings[key] = value.clone(); } }
    settings["consistent"] = json!(options.consistent);
    let settings = model::settings(&settings)?;
    if !["mean", "listwise", "none"].contains(&settings["missing_treatment"].as_str().unwrap_or("")) { return Err("Bootstrap supports mean replacement, complete cases or no missing data".into()); }
    let prepared = model::prepare_analysis_rows(&columns, rows, &spec, &settings)?;
    if options.ci_method == "bca" && (prepared.rows.len() > 500 || prepared.has_missing && settings["missing_treatment"] != "listwise") {
        return Err("BCa currently requires complete data and at most 500 observations for jackknife estimation.".into());
    }
    let rows = prepared.rows;
    if let Some(column) = settings["weight_column"].as_str() {
        let index = columns.iter().position(|c| c == column).ok_or("Weight variable is not in the dataset")?;
        if rows.iter().any(|row| row.get(index).map(model::numeric).is_none_or(|weight| !weight.is_finite() || weight <= 0.0)) {
            return Err("Observation weights must be finite, positive numbers".into());
        }
    }
    let base = pipeline::run_without_fit(
        columns.clone(),
        rows.clone(),
        spec.clone(),
        settings.clone(),
    )?;
    let original = extract_converged(&base, &spec, &options.mode)
        .map_err(|e| format!("Original bootstrap model failed: {e}"))?;
    let parsed = model::parse(&spec)?;
    let mut used = Vec::new();
    for b in &parsed.blocks {
        for id in &b.indicators {
            let column = parsed
                .indicators
                .iter()
                .find(|(iid, _)| iid == id)
                .map(|(_, c)| c.clone())
                .unwrap_or(id.clone());
            used.push(column);
        }
    }
    if used.iter().enumerate().any(|(i, c)| used[..i].contains(c)) {
        return Err("Duplicate bootstrap dataset columns require compatibility handling".into());
    }
    if let Some(column) = settings["weight_column"].as_str() {
        if !used.iter().any(|c| c == column) { used.push(column.to_string()); }
    }
    let positions: Vec<usize> = used
        .iter()
        .map(|c| {
            columns
                .iter()
                .position(|column| column == c)
                .ok_or_else(|| format!("Missing bootstrap column: {c}"))
        })
        .collect::<Result<_, _>>()?;
    // Resample projected rows containing only the required columns to avoid cloning unused data
    let clean: Vec<Vec<Value>> = rows
        .into_iter()
        .map(|r| positions.iter().map(|&idx| r[idx].clone()).collect())
        .collect();
    let used_columns = used.clone();
    let n = clean.len();
    let entropy = rng::integer_entropy(options.seed.unwrap_or(42));
    let seeds = rng::seed_sequence(&entropy, options.n_boot);
    let next = AtomicUsize::new(0);
    let parameter_indices: HashMap<&str, usize> = original.iter().enumerate().map(|(i, (key, _))| (key.as_str(), i)).collect();
    let optional_parameters: Vec<bool> = original.iter().map(|(key, _)| report_diagnostic(key)).collect();
    let encode = |params: Parameters| {
        // JSON numeric results are finite; NaN marks an absent parameter.
        let mut values = vec![f64::NAN; original.len()];
        for (key, value) in params {
            if let Some(&index) = parameter_indices.get(key.as_str()) { values[index] = value; }
        }
        values
    };
    let samples: Mutex<Vec<Option<(Vec<f64>, Option<Vec<f64>>)>>>
        = Mutex::new(vec![None; options.n_boot]);
    let completed = AtomicUsize::new(0);
    let nonconverged = AtomicUsize::new(0);
    let workers = options
        .n_workers
        .unwrap_or_else(|| {
            std::thread::available_parallelism().map_or(1, |n| n.get())
        })
        .max(1)
        .min(options.n_boot.max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let mut local_batch = Vec::with_capacity(32);
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= seeds.len() {
                        break;
                    }
                    let mut random = rng::Pcg64::new(&[seeds[i]]);
                    let mut resampled: Vec<_> = (0..n)
                        .map(|_| clean[random.bounded(n as u64).unwrap() as usize].clone())
                        .collect();
                    let sample_rows = if options.ci_method == "studentized" {
                        resampled.clone()
                    } else {
                        std::mem::take(&mut resampled)
                    };
                    let sample = pipeline::run_bootstrap_replicate(
                        used_columns.clone(),
                        sample_rows,
                        spec.clone(),
                        settings.clone(),
                    )
                    .and_then(|result| {
                        if is_nonconverged(&result) { nonconverged.fetch_add(1, Ordering::Relaxed); }
                        extract_converged(&result, &spec, &options.mode)
                    })
                    .ok()
                    .map(|mut params| {
                        align(&mut params, &original, &parsed, &options.sign_change);
                        let standard_errors = if options.ci_method == "studentized" {
                            let mut inner = Vec::new();
                            for _ in 0..options.studentized_resamples {
                                if cancel.load(Ordering::Relaxed) { break; }
                                let nested: Vec<_> = (0..n).map(|_| resampled[random.bounded(n as u64).unwrap() as usize].clone()).collect();
                                if let Ok(mut estimate) = pipeline::run_bootstrap_replicate(used.clone(), nested, spec.clone(), settings.clone()).and_then(|r| extract_converged(&r, &spec, &options.mode)) {
                                    align(&mut estimate, &params, &parsed, &options.sign_change);
                                    inner.push(estimate);
                                }
                            }
                            let mut ses = Vec::new();
                            for (key, _) in &params {
                                let values: Vec<_> = inner.iter().filter_map(|p| p.iter().find(|(k, _)| k == key).map(|(_, v)| *v)).collect();
                                if values.len() >= (options.studentized_resamples * 4).div_ceil(5) {
                                    put(&mut ses, key.clone(), stats::std(&values, None, 1));
                                }
                            }
                            Some(ses)
                        } else { None };
                        (encode(params), standard_errors.map(&encode))
                    })
                    // A sample missing any requested parameter cannot be paired safely
                    // with the other samples in downstream MGA or inference.
                    .filter(|(params, _)| params.iter().zip(&optional_parameters).all(|(value, optional)| *optional || value.is_finite()));

                    local_batch.push((i, sample));
                    if local_batch.len() >= 32 {
                        let mut results = samples.lock().unwrap();
                        for (idx, s) in local_batch.drain(..) {
                            results[idx] = s;
                        }
                    }

                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    if done % 50 == 0 || done == options.n_boot {
                        progress(done, options.n_boot);
                    }
                }

                if !local_batch.is_empty() {
                    let mut results = samples.lock().unwrap();
                    for (idx, s) in local_batch.drain(..) {
                        results[idx] = s;
                    }
                }
            });
        }
    });
    if cancel.load(Ordering::Relaxed) {
        return Err("Bootstrapping was cancelled by the user.".into());
    }
    let sample_pairs: Vec<_> = samples
        .into_inner()
        .unwrap()
        .into_iter()
        .flatten()
        .collect();
    if sample_pairs.len() < 2 {
        return Err("Fewer than two bootstrap models succeeded; inference could not be calculated.".into());
    }
    let names: Vec<_> = original.iter().map(|(k, _)| k.clone()).collect();
    // Build all parameter distributions in one pass. Repeated linear searches
    // made finalization quadratic in parameter count and cloned every key.
    let mut distributions: Vec<Vec<f64>> = (0..names.len()).map(|_| Vec::with_capacity(sample_pairs.len())).collect();
    for (sample, _) in &sample_pairs {
        for (distribution, value) in distributions.iter_mut().zip(sample) {
            if value.is_finite() { distribution.push(*value); }
        }
    }
    let mut jack = Vec::<Parameters>::new();
    if options.ci_method == "bca" {
        for i in 0..n {
            if cancel.load(Ordering::Relaxed) {
                return Err("Bootstrapping was cancelled by the user.".into());
            }
            let subset = clean
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, r)| r.clone())
                .collect();
            let mut result = pipeline::run_bootstrap_replicate(used.clone(), subset, spec.clone(), settings.clone())
                .and_then(|r| extract_converged(&r, &spec, &options.mode))
                .map_err(|_| "A jackknife model failed; BCa intervals could not be calculated")?;
            align(&mut result, &original, &parsed, &options.sign_change);
            jack.push(result);
        }
    }
    let mut parameters = Map::new();
    let mut samples_dict = Map::new();
    let mut histograms = Map::new();
    for (index, (key, original_value)) in original.iter().enumerate() {
        let original_value = *original_value;
        let distribution = &distributions[index];
        if options.include_raw_samples {
            let samples = if distribution.len() == sample_pairs.len() {
                json!(distribution)
            } else {
                json!(sample_pairs.iter().map(|(sample, _)| sample[index]).collect::<Vec<_>>())
            };
            samples_dict.insert(key.clone(), samples);
        }
        let optional = optional_parameters[index];
        if optional && distribution.len() < 2 { continue; }
        if distribution.len() < 2 { return Err(format!("Fewer than two bootstrap estimates are available for {key}")); }
        if options.include_histograms && ["path:", "total_indirect:", "specific_indirect:", "total_effect:", "weight:"]
            .iter().any(|prefix| key.starts_with(prefix))
        {
            histograms.insert(key.clone(), report_histogram(distribution));
        }
        let se = stats::std(&distribution, None, 1);
        let t = if se > 1e-9 { Some(original_value / se) } else { None };
        let df = if key.starts_with("path:") {
            let predictors = base["structural"]["path_coefficients"]
                .as_object()
                .into_iter()
                .flatten()
                .find(|(target, from)| {
                    from.as_object().is_some_and(|from| {
                        from.keys()
                            .any(|from| key == &format!("path:{from}->{target}"))
                    })
                })
                .map(|(_, from)| from.as_object().unwrap().len())
                .unwrap_or(1);
            n.saturating_sub(predictors + 1).max(1)
        } else {
            n.saturating_sub(1).max(1)
        };
        let p = t.filter(|_| !optional).map(|t| {
            let statistic = if options.tails == "one" { if options.direction == "negative" { -t } else { t } } else { t.abs() };
            let upper_tail = if options.test_distribution == "t" {
                inference::student_t_cdf(-statistic, df as f64)
            } else {
                inference::normal_cdf(-statistic)
            };
            upper_tail * if options.tails == "one" { 1.0 } else { 2.0 }
        });
        let jackknife: Vec<_> = jack
            .iter()
            .filter_map(|sample| sample.iter().find(|(k, _)| k == key).map(|(_, v)| *v))
            .collect();
        if options.ci_method == "bca" && jackknife.len() != n && !optional {
            return Err(format!("The jackknife estimate is missing for {key}; BCa intervals could not be calculated"));
        }
        let mut intervals = inference::intervals(
            original_value,
            distribution,
            if jackknife.len() != n {
                if options.ci_method == "bca" && optional { continue; }
                None
            } else {
                Some(&jackknife)
            },
            options.significance_level,
            &options.tails,
        )?;
        if options.ci_method != "bca" { intervals.as_object_mut().unwrap().remove("bca"); }
        if options.ci_method == "studentized" {
            let mut pivots: Vec<f64> = sample_pairs.iter().filter_map(|(params, errors)| {
                let estimate = params[index];
                let error = errors.as_ref()?[index];
                if error > 1e-12 { Some((estimate - original_value) / error) } else { None }
            }).filter(|x| x.is_finite()).collect();
            let interval = if se > 1e-12 && pivots.len() >= (sample_pairs.len() * 4).div_ceil(5) && pivots.len() >= 2 {
                let low = if options.tails == "one" { options.significance_level } else { options.significance_level / 2.0 };
                json!(studentized_interval(original_value, se, &mut pivots, low))
            } else { Value::Null };
            intervals["studentized"] = interval;
        }
        let chosen = intervals
            .get(&options.ci_method)
            .unwrap_or(&intervals["percentile"]);
        let significance = if p.is_none() {
            "undefined"
        } else if p.unwrap() < 0.001 {
            "***"
        } else if p.unwrap() < 0.01 {
            "**"
        } else if p.unwrap() < options.significance_level {
            "*"
        } else {
            "ns"
        };
        parameters.insert(key.clone(),json!({"original":original_value,"n_samples":distribution.len(),"mean":stats::mean(distribution,None),"se":se,"standard_error":se,"inference_warning":if t.is_none() && !optional { Some("Bootstrap standard error is too small for a reliable test statistic") } else { None },
            "t_stat":if optional { None } else { t },"t_statistic":if optional { None } else { t },"p_value":if optional { None } else { p },"ci_low":chosen[0],"ci_lower":chosen[0],"ci_high":chosen[1],"ci_upper":chosen[1],
            "confidence_intervals":intervals,"significance":if optional { "undefined" } else { significance },"df":df}));
    }
    let mut paths = Vec::new();
    for [from, to] in &parsed.paths {
        let mut item = parameters
            .get(&format!("path:{from}->{to}"))
            .cloned()
            .unwrap_or(json!({}));
        item["from"] = json!(from);
        item["to"] = json!(to);
        item["from_name"] = base["construct_names"][from].clone();
        item["to_name"] = base["construct_names"][to].clone();
        paths.push(item);
    }
    for name in &names {
        let pair = base["structural"]["path_coefficients"]
            .as_object()
            .into_iter()
            .flatten()
            .find_map(|(to, from)| {
                from.as_object().and_then(|from| {
                    from.keys()
                        .find(|from| name == &format!("path:{from}->{to}"))
                        .map(|from| (from.as_str(), to.as_str()))
                })
            });
        if let Some((from, to)) = pair {
            if parsed.paths.iter().any(|[a, b]| a == from && b == to) {
                continue;
            }
            let mut item = parameters[name].clone();
            item["from"] = json!(from);
            item["to"] = json!(to);
            item["from_name"] = base["construct_names"]
                .get(from)
                .cloned()
                .unwrap_or(json!(from));
            item["to_name"] = base["construct_names"]
                .get(to)
                .cloned()
                .unwrap_or(json!(to));
            paths.push(item);
        }
    }
    let mut loadings = Vec::new();
    let mut weights = Vec::new();
    for b in &parsed.blocks {
        for iid in &b.indicators {
            for (prefix, output) in [("loading", &mut loadings), ("weight", &mut weights)] {
                if let Some(summary) = parameters.get(&format!("{prefix}:{}->{iid}", b.id)) {
                    let mut item = summary.clone();
                    item["construct"] = json!(b.id);
                    item["indicator"] = json!(iid);
                    item["construct_name"] = base["construct_names"][&b.id].clone();
                    item["indicator_name"] = base["indicator_names"][iid].clone();
                    output.push(item);
                }
            }
        }
    }
    let indirect: Vec<_> = names
        .iter()
        .filter(|k| k.starts_with("specific_indirect:") || k.starts_with("total_indirect:"))
        .map(|k| {
            let mut item = parameters[k].clone();
            item["parameter"] = json!(k);
            item
        })
        .collect();
    let mut warnings = Vec::new();
    if sample_pairs.len() < options.n_boot { warnings.push(format!("{} of {} bootstrap samples failed or did not converge; inference uses the remaining samples.", options.n_boot-sample_pairs.len(), options.n_boot)); }
    let undefined = parameters.values().filter(|item| item["inference_warning"].is_string()).count();
    if undefined > 0 { warnings.push(format!("Test statistics and p-values are unavailable for {undefined} parameter(s) with effectively zero bootstrap standard error.")); }
    let mut result =
        json!({"n_boot":options.n_boot,"actual_samples":sample_pairs.len(),"failed_samples":options.n_boot-sample_pairs.len(),"nonconverged_samples":nonconverged.load(Ordering::Relaxed),"warnings":warnings,"settings":{"mode":options.mode,"sign_change":options.sign_change,
        "test_distribution":options.test_distribution,"significance_level":options.significance_level,"tails":options.tails,"direction":options.direction,"ci_method":options.ci_method,"studentized_resamples":options.studentized_resamples,"seed":options.seed,"consistent":options.consistent},
        "parameters":parameters,"parameter_summary":parameters,"paths":paths,"loadings":loadings,"weights":weights,"indirect_effects":indirect,
        "parameter_names":names});
    if !histograms.is_empty() {
        result["histograms"] = Value::Object(histograms);
    }
    if options.include_raw_samples {
        let matrix: Vec<_> = sample_pairs.into_iter().map(|(estimate, _)| estimate).collect();
        result["samples_matrix"] = json!(matrix);
        result["samples_dict"] = Value::Object(samples_dict);
    }
    Ok(result)
}

fn align(params: &mut Parameters, original: &Parameters, parsed: &model::ParsedModel, mode: &str) {
    if mode == "individual" {
        for (key, value) in params {
            let orig = get(original, key);
            if (orig > 0.0 && *value < 0.0) || (orig < 0.0 && *value > 0.0) {
                *value = -*value;
            }
        }
    } else if mode == "construct" {
        let signs: Vec<_> = parsed
            .blocks
            .iter()
            .map(|b| {
                let prefix = format!("loading:{}->", b.id);
                let mut plus = 0.0;
                let mut minus = 0.0;
                for (key, value) in params.iter().filter(|(key, _)| key.starts_with(&prefix)) {
                    let orig = get(original, key);
                    plus += (value - orig).powi(2);
                    minus += (-value - orig).powi(2);
                }
                (&b.id, if minus < plus { -1.0 } else { 1.0 })
            })
            .collect();
        for (key, value) in params {
            let Some((kind, ids)) = key.split_once(':') else { continue };
            let separator = match kind {
                "construct_corr" => "<->",
                "specific_indirect" => " -> ",
                "loading" | "weight" | "path" | "total_effect" | "total_indirect" | "direct_effect" => "->",
                _ => continue,
            };
            // Match complete IDs because generated copula names contain arrows.
            let source = signs.iter().filter(|(id, _)| ids.strip_prefix(id.as_str()).is_some_and(|rest| rest.starts_with(separator)))
                .max_by_key(|(id, _)| id.len()).map_or(1.0, |(_, sign)| *sign);
            let target = if kind == "loading" || kind == "weight" { 1.0 } else {
                signs.iter().filter(|(id, _)| ids.strip_suffix(id.as_str()).is_some_and(|rest| rest.ends_with(separator)))
                    .max_by_key(|(id, _)| id.len()).map_or(1.0, |(_, sign)| *sign)
            };
            *value *= source * target;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nonconverged_and_missing_path_estimates_are_rejected() {
        let spec = json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]});
        let nonconverged = json!({"converged":false});
        assert!(extract_converged(&nonconverged, &spec, "basic").unwrap_err().contains("did not converge"));
        let consistent = json!({"results_pls_original":{"converged":false}});
        assert!(extract_converged(&consistent, &spec, "basic").unwrap_err().contains("did not converge"));
        let missing = json!({"converged":true,"structural":{"path_coefficients":{}}});
        assert!(extract_converged(&missing, &spec, "basic").unwrap_err().contains("Missing path estimate"));
    }
    #[test]
    fn studentized_pivot_interval_matches_hand_calculation() {
        let interval = studentized_interval(2.0, 0.5, &mut [2.0, -2.0, 1.0, 0.0, -1.0], 0.1);
        assert!((interval[0] - 1.2).abs() < 1e-12);
        assert!((interval[1] - 2.8).abs() < 1e-12);
    }
    fn fixture() -> (Vec<String>, Vec<Vec<Value>>, Value) {
        let rows = (0..24)
            .map(|i| {
                let x = i as f64;
                vec![json!(x), json!(0.7 * x + (i % 3) as f64)]
            })
            .collect();
        (
            vec!["x".into(), "y".into()],
            rows,
            json!({"constructs":[{"id":"X","name":"X","indicators":["x"]},{"id":"Y","name":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]}),
        )
    }
    #[test]
    fn optimized_replicates_preserve_all_bootstrap_parameters() {
        let columns: Vec<String> = ["x1", "x2", "m1", "m2", "y1", "y2"].iter().map(|s| s.to_string()).collect();
        let rows: Vec<Vec<Value>> = (0..60).map(|i| {
            let i=i as f64;
            let x=(i*0.13).sin()+(i*0.07).cos();
            let m=(i*0.19).sin()+(i*0.11).cos();
            let y=0.4*x+0.3*m+0.2*x*m+0.1*(i*0.47).sin();
            vec![json!(x+0.1*(i*0.31).sin()),json!(x+0.13*(i*0.21).cos()),json!(m+0.09*(i*0.41).cos()),json!(m+0.1*(i*0.29).sin()),json!(y+0.11*(i*0.53).sin()),json!(y+0.14*(i*0.37).cos())]
        }).collect();
        let base=json!({"constructs":[{"id":"X","name":"X","type":"reflective","indicators":["x1","x2"]},{"id":"M","name":"M","type":"reflective","indicators":["m1","m2"]},{"id":"Y","name":"Y","type":"reflective","indicators":["y1","y2"]}],"indicators":columns.iter().map(|c|json!({"id":c,"column":c})).collect::<Vec<_>>(),"paths":[{"from":"X","to":"Y"},{"from":"M","to":"Y"}]});
        for method in ["two_stage", "product_indicator", "orthogonalizing"] {
            for quadratic in [false, true] {
                for consistent in [false, true] {
                    let mut spec=base.clone();
                    spec["moderating_effects"]=json!([{"id":"mod","source":"X","moderator":"M","target":"Y","method":method}]);
                    if quadratic { spec["quadratic_effects"]=json!([{"id":"q","predictor":"X","target":"Y"}]); }
                    let settings=json!({"consistent":consistent,"max_iter":300,"missing_treatment":"mean","sign_convention":"none"});
                    let full=pipeline::run_without_fit(columns.clone(),rows.clone(),spec.clone(),settings.clone()).unwrap();
                    let fast=pipeline::run_bootstrap_replicate(columns.clone(),rows.clone(),spec.clone(),settings).unwrap();
                    for mode in ["basic","complete"] {
                        assert_eq!(extract(&full,&spec,mode).unwrap(),extract(&fast,&spec,mode).unwrap(),"{method}, quadratic={quadratic}, consistent={consistent}, {mode}");
                    }
                }
            }
        }
        let mut with_copula=base.clone();
        with_copula["moderating_effects"]=json!([{"id":"mod","source":"X","moderator":"M","target":"Y","method":"two_stage"}]);
        with_copula["gaussian_copulas"]=json!([{"source_construct":"X","target_construct":"Y"}]);
        let settings=json!({"max_iter":300,"missing_treatment":"mean","sign_convention":"none"});
        let full=pipeline::run_without_fit(columns.clone(),rows.clone(),with_copula.clone(),settings.clone()).unwrap();
        let fast=pipeline::run_bootstrap_replicate(columns,rows,with_copula.clone(),settings).unwrap();
        assert!(full["gaussian_copula"]["effects_of_correction"].as_array().is_some_and(|items| !items.is_empty()),"copula fixture must exercise correction estimates");
        for mode in ["basic","complete"] {
            assert_eq!(extract(&full,&with_copula,mode).unwrap(),extract(&fast,&with_copula,mode).unwrap(),"copula with moderation, {mode}");
        }
    }
    #[test]
    #[ignore = "Run in release mode to compare moderated bootstrap replicate timings"]
    fn benchmark_moderated_bootstrap_replicates() {
        use std::time::Instant;

        let variables = ["X", "M", "W", "Y"];
        let indicators = |id: &str| (1..=3).map(|j| format!("{id}{j}")).collect::<Vec<_>>();
        let columns = variables.iter().flat_map(|id| indicators(id)).collect::<Vec<_>>();
        let constructs = variables.iter().map(|id| json!({
            "id": id, "type": "reflective", "indicators": indicators(id),
        })).collect::<Vec<_>>();
        let rows = (0..400).map(|i| {
            let i = i as f64;
            let x = (i * 0.13).sin() + (i * 0.07).cos();
            let m = (i * 0.19).sin() + (i * 0.11).cos();
            let w = (i * 0.27).sin() + (i * 0.21).cos();
            let y = 0.5 * x + 0.2 * m + 0.15 * w + 0.3 * x * m - 0.2 * x * w
                + 0.3 * (i * 0.47).sin();
            [x, m, w, y].iter().enumerate().flat_map(|(k, value)| {
                (0..3).map(move |j| json!(value + 0.22 * (i * (0.31 + (k * 3 + j) as f64 * 0.07)).sin()))
            }).collect::<Vec<_>>()
        }).collect::<Vec<_>>();
        let settings = json!({"max_iter":300,"missing_treatment":"mean","sign_convention":"none"});
        let seeds = rng::seed_sequence(&rng::integer_entropy(42), 100);
        let samples = seeds.iter().map(|seed| {
            let mut random = rng::Pcg64::new(&[*seed]);
            (0..rows.len()).map(|_| rows[random.bounded(rows.len() as u64).unwrap() as usize].clone())
                .collect::<Vec<_>>()
        }).collect::<Vec<_>>();

        for (method, moderators) in [("two_stage", 1), ("two_stage", 2), ("product_indicator", 2), ("orthogonalizing", 2)] {
            let moderation = [("mod", "M"), ("second", "W")].into_iter().take(moderators)
                .map(|(id, variable)| json!({"id":id,"source":"X","moderator":variable,"target":"Y","method":method}))
                .collect::<Vec<_>>();
            let spec = json!({"constructs":constructs,"paths":[{"from":"X","to":"Y"},{"from":"M","to":"Y"},{"from":"W","to":"Y"}],"moderating_effects":moderation});
            let measure = |fast| {
                let start = Instant::now();
                let results = samples.iter().map(|sample| {
                    let estimate = if fast { pipeline::run_bootstrap_replicate } else { pipeline::run_without_fit };
                    let result = estimate(columns.clone(), sample.clone(), spec.clone(), settings.clone()).unwrap();
                    if fast { assert!(result.get("_expanded_df").is_none()); }
                    extract_converged(&result, &spec, "complete").unwrap()
                }).collect::<Vec<_>>();
                (start.elapsed(), results)
            };
            let mut full_times = Vec::new();
            let mut fast_times = Vec::new();
            for iteration in 0..3 {
                let ((full, baseline), (fast, optimized)) = if iteration % 2 == 0 {
                    (measure(false), measure(true))
                } else {
                    let optimized = measure(true);
                    (measure(false), optimized)
                };
                assert_eq!(baseline, optimized, "{method}, {moderators} moderators");
                full_times.push(full);
                fast_times.push(fast);
            }
            full_times.sort_unstable();
            fast_times.sort_unstable();
            let full = full_times[1].as_secs_f64();
            let fast = fast_times[1].as_secs_f64();
            eprintln!("{method}, {moderators} moderator(s): {full:.3}s full, {fast:.3}s optimized, {:.2}x", full / fast);
        }
    }

    #[test]
    fn moderated_bootstrap_is_reproducible_across_worker_counts() {
        let columns:Vec<String>=["x","m","y"].iter().map(|v|v.to_string()).collect();
        let rows:Vec<Vec<Value>>=(0..30).map(|i| {
            let x=(i as f64*0.23).sin();
            let m=(i as f64*0.31).cos();
            vec![json!(x),json!(m),json!(0.5*x+0.3*m+0.2*x*m+0.1*(i as f64*0.71).sin())]
        }).collect();
        let spec=json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"M","indicators":["m"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"},{"from":"M","to":"Y"}],"moderating_effects":[{"id":"mod","source":"X","moderator":"M","target":"Y","method":"two_stage"}]});
        let options=|workers| Options {n_boot:20,n_workers:Some(workers),seed:Some(42),..Options::default()};
        assert_eq!(run(columns.clone(),rows.clone(),spec.clone(),options(1)).unwrap(),run(columns,rows,spec,options(3)).unwrap());
    }
    #[test]
    fn results_are_identical_across_worker_counts() {
        let (columns, rows, spec) = fixture();
        let options = |workers| Options {
            n_boot: 12,
            n_workers: Some(workers),
            ci_method: "percentile".into(),
            ..Options::default()
        };
        let serial = run(columns.clone(), rows.clone(), spec.clone(), options(1)).unwrap();
        let parallel = run(columns.clone(), rows.clone(), spec.clone(), options(3)).unwrap();
        assert_eq!(serial, parallel);
        let summaries = run(columns, rows, spec, Options {
            include_raw_samples: false,
            ..options(3)
        }).unwrap();
        let mut expected = serial;
        expected.as_object_mut().unwrap().remove("samples_dict");
        expected.as_object_mut().unwrap().remove("samples_matrix");
        assert_eq!(expected, summaries);
    }
    #[test]
    fn bootstrap_honors_model_settings_and_missing_data_policy() {
        let (columns, mut rows, spec) = fixture();
        rows[0][0] = Value::Null;
        let listwise = json!({"missing_treatment":"listwise", "inner_weighting":"factor", "max_iter":400});
        let retained: Vec<_> = rows.iter().skip(1).cloned().collect();
        let expected = pipeline::run_without_fit(columns.clone(), retained, spec.clone(), listwise.clone()).unwrap();
        let result = run(columns.clone(), rows.clone(), spec.clone(), Options { n_boot: 12, n_workers: Some(1), model_settings: listwise, ..Options::default() }).unwrap();
        assert_eq!(result["parameters"]["path:X->Y"]["original"], expected["structural"]["path_coefficients"]["Y"]["X"]);
        let err = run(columns.clone(), rows.clone(), spec.clone(), Options { n_boot: 5, model_settings: json!({"missing_treatment":"none"}), ..Options::default() }).unwrap_err();
        assert!(err.contains("Missing values"));
        let mean = run(columns, rows, spec, Options { n_boot: 12, n_workers: Some(1), model_settings: json!({"missing_treatment":"mean"}), ..Options::default() }).unwrap();
        assert!(mean["parameters"]["path:X->Y"]["se"].is_number());
    }
    #[test]
    fn bootstrap_preserves_the_observation_weight_column() {
        let (mut columns, mut rows, spec) = fixture();
        columns.push("weight".into());
        for (i, row) in rows.iter_mut().enumerate() { row.push(json!(1 + i % 4)); }
        let settings = json!({"weight_column":"weight", "sign_convention":"none"});
        let base = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), settings.clone()).unwrap();
        let result = run(columns, rows, spec, Options { n_boot: 20, n_workers: Some(1), model_settings: settings, ..Options::default() }).unwrap();
        assert_eq!(result["parameters"]["path:X->Y"]["original"], base["structural"]["path_coefficients"]["Y"]["X"]);
        assert_eq!(result["actual_samples"], 20);
    }
    #[test]
    fn zero_bootstrap_standard_error_does_not_produce_a_p_value() {
        let (columns, mut rows, spec) = fixture();
        for row in &mut rows { row[1] = row[0].clone(); }
        let result = run(columns, rows, spec, Options { n_boot: 20, n_workers: Some(1), ..Options::default() }).unwrap();
        let path = &result["parameters"]["path:X->Y"];
        assert!(path["se"].as_f64().unwrap() < 1e-9);
        assert!(path["t_statistic"].is_null());
        assert!(path["p_value"].is_null());
        assert_eq!(path["significance"], "undefined");
    }
    #[test]
    fn studentized_intervals_are_reproducible_and_one_sided_tests_are_directional() {
        let (columns, rows, spec) = fixture();
        let opts = |workers, direction: &str| Options { n_boot: 30, n_workers: Some(workers), mode: "basic".into(), ci_method: "studentized".into(), studentized_resamples: 20, tails: "one".into(), direction: direction.into(), ..Options::default() };
        let positive = run(columns.clone(), rows.clone(), spec.clone(), opts(1, "positive")).unwrap();
        let parallel = run(columns.clone(), rows.clone(), spec.clone(), opts(3, "positive")).unwrap();
        assert_eq!(positive, parallel);
        let negative = run(columns, rows, spec, opts(2, "negative")).unwrap();
        let path = &positive["parameters"]["path:X->Y"];
        assert!(path["ci_low"].is_number() && path["ci_high"].is_number());
        assert!(path["ci_low"].as_f64().unwrap() < path["ci_high"].as_f64().unwrap());
        let p = path["p_value"].as_f64().unwrap();
        let opposite = negative["parameters"]["path:X->Y"]["p_value"].as_f64().unwrap();
        assert!((p + opposite - 1.0).abs() < 1e-12);
        assert!(p < opposite);
    }
    #[test]
    fn cancellation_discards_partial_result() {
        let (columns, rows, spec) = fixture();
        let cancel = AtomicBool::new(false);
        let result = run_with_control(
            columns,
            rows,
            spec,
            Options {
                n_boot: 50,
                n_workers: Some(2),
                ci_method: "percentile".into(),
                ..Options::default()
            },
            &cancel,
            &|_, _| {
                cancel.store(true, Ordering::Relaxed);
            },
        );
        assert_eq!(
            result.unwrap_err(),
            "Bootstrapping was cancelled by the user."
        );
    }
    #[test]
    fn consistent_bootstrap_uses_consistent_path_estimates() {
        let columns: Vec<String> = ["a1", "a2", "a3", "b1", "b2", "b3"].iter().map(|s| s.to_string()).collect();
        let rows: Vec<Vec<Value>> = (0..48).map(|i| {
            let x = i as f64 * 0.13 - 3.0;
            let noise = (i as f64 * 1.7).sin();
            let y = 0.6 * x + 0.4 * noise;
            vec![json!(x + 0.1 * noise), json!(x - 0.2 * noise), json!(0.9 * x + 0.07 * noise), json!(y + 0.1 * noise), json!(y - 0.08 * noise), json!(1.1 * y + 0.03 * noise)]
        }).collect();
        let spec = json!({"constructs":[{"id":"A","type":"reflective","indicators":["a1","a2","a3"]},{"id":"B","type":"reflective","indicators":["b1","b2","b3"]}],"paths":[{"from":"A","to":"B"}]});
        let base = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), json!({"consistent":true,"max_iter":300,"sign_convention":"none"})).unwrap();
        let result = run(columns, rows, spec, Options { consistent: true, n_boot: 12, n_workers: Some(1), ci_method: "percentile".into(), ..Options::default() }).unwrap();
        assert_eq!(result["settings"]["consistent"], true);
        assert_eq!(result["parameters"]["path:A->B"]["original"], base["structural"]["path_coefficients"]["B"]["A"]);
        assert!(result["actual_samples"].as_u64().unwrap() > 1);
    }
    #[test]
    fn bca_uses_jackknife_and_rejects_missing_data() {
        let (columns, mut rows, spec) = fixture();
        let opts = || Options { n_boot: 16, n_workers: Some(1), ci_method: "bca".into(), ..Options::default() };
        let result = run(columns.clone(), rows.clone(), spec.clone(), opts()).unwrap();
        let path = &result["parameters"]["path:X->Y"];
        assert_eq!(path["ci_low"], path["confidence_intervals"]["bca"][0]);
        assert_eq!(path["ci_high"], path["confidence_intervals"]["bca"][1]);
        rows[0][0] = Value::Null;
        assert!(run(columns, rows, spec, opts()).unwrap_err().contains("complete data"));
    }
}
