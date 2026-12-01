//! Observed regression, equal-weight path analysis and GSCA.
mod gsca;
mod regression;

use nalgebra::{DMatrix, DVector};
use serde_json::{json, Value};
use statrs::distribution::{ContinuousCDF, Normal};
use std::collections::{HashMap, HashSet};

type Mat = DMatrix<f64>;
type VecF = DVector<f64>;

#[derive(Clone)]
struct Block {
    id: String,
    name: String,
    items: Vec<String>,
    item_names: Vec<String>,
    start: usize,
    end: usize,
}
struct Model {
    blocks: Vec<Block>,
    parents: Vec<Vec<usize>>,
    interactions: Vec<(usize, usize, usize)>,
    quadratics: Vec<(usize, usize)>,
    copulas: Vec<(usize, usize)>,
    data: Mat,
    dropped: usize,
    case_indices: Vec<usize>,
    intercept: bool,
}

pub const ANALYSES: &[&str] = &[
    "linear-regression",
    "regression-bootstrap",
    "logistic-regression",
    "regression-nca",
    "regression-nca-permutation",
    "path-analysis",
    "path-bootstrap",
    "gsca",
    "gsca-bootstrap",
];

impl Model {
    fn prepare(
        kind: &str,
        columns: &[String],
        rows: &[Vec<Value>],
        spec: &Value,
        settings: &Value,
    ) -> Result<Self, String> {
        let parsed = crate::model::parse(spec)?;
        if parsed.blocks.is_empty()
            || Some(parsed.blocks.len()) != spec["constructs"].as_array().map(Vec::len)
        {
            return Err("Add uniquely identified variables to the model.".into());
        }
        if spec["paths"]
            .as_array()
            .is_some_and(|v| v.len() != parsed.paths.len())
        {
            return Err("A path is missing its source or target.".into());
        }
        let path_model = kind.starts_with("path-");
        let gsca = kind.starts_with("gsca");
        let effects_present = |key: &str| spec[key].as_array().is_some_and(|v| !v.is_empty());
        if effects_present("cbsem_covariances") {
            return Err("This estimator does not support covariance edges.".into());
        }
        if !path_model
            && !gsca
            && (effects_present("moderating_effects") || effects_present("quadratic_effects"))
        {
            return Err(
                "Use a Path Analysis or GSCA model for interaction and quadratic terms.".into(),
            );
        }
        if (kind.starts_with("regression-nca") || kind == "logistic-regression")
            && effects_present("gaussian_copulas")
        {
            return Err("Copula terms are available for linear regression, Path Analysis and GSCA. Remove them for this calculation.".into());
        }
        let mut blocks = Vec::new();
        let mut indices = Vec::new();
        for b in &parsed.blocks {
            if b.indicators.is_empty() || (!gsca && !path_model && b.indicators.len() != 1) {
                return Err(format!(
                    "Assign {} to '{}'.",
                    if gsca || path_model {
                        "at least one indicator"
                    } else {
                        "one dataset column"
                    },
                    b.id
                ));
            }
            if b.is_interaction
                || (gsca && b.measurement_type != "reflective")
                || b.weighting != "estimated"
                || !b.predefined_weights.is_empty()
            {
                return Err("Use ordinary model nodes with estimated weights. GSCA requires reflective blocks.".into());
            }
            let start = indices.len();
            let mut item_names = Vec::new();
            for id in &b.indicators {
                let name = &parsed
                    .indicators
                    .iter()
                    .find(|(key, _)| key == id)
                    .ok_or("Unknown indicator")?
                    .1;
                let mut matches = columns.iter().enumerate().filter(|(_, c)| *c == name);
                let index = matches
                    .next()
                    .ok_or_else(|| format!("Missing dataset column '{name}'."))?
                    .0;
                if matches.next().is_some() || indices.contains(&index) {
                    return Err(format!(
                        "Dataset column '{name}' appears more than once in the model."
                    ));
                }
                indices.push(index);
                item_names.push(name.clone());
            }
            blocks.push(Block {
                id: b.id.clone(),
                name: b.name.clone().unwrap_or_else(|| b.id.clone()),
                items: b.indicators.clone(),
                item_names,
                start,
                end: indices.len(),
            });
        }
        let names: HashMap<_, _> = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.id.as_str(), i))
            .collect();
        let node = |v: &Value| {
            v.as_str()
                .and_then(|s| names.get(s))
                .copied()
                .ok_or("Unknown variable in model effect.")
        };
        let mut parents = vec![Vec::new(); blocks.len()];
        let controls: HashSet<_> = spec["constructs"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["is_control"] == true)
            .map(|v| node(&v["id"]))
            .collect::<Result<_, _>>()?;
        for [from, to] in &parsed.paths {
            let (&a, &b) = names
                .get(from.as_str())
                .zip(names.get(to.as_str()))
                .ok_or("A path references an unknown variable.")?;
            if a == b || parents[b].contains(&a) {
                return Err("A path is repeated or points to itself.".into());
            }
            if path_model && controls.contains(&b) {
                return Err("A control variable cannot receive a path.".into());
            }
            if settings["use_controls"] == false && controls.contains(&a) {
                continue;
            }
            parents[b].push(a);
        }
        let mut interactions = Vec::new();
        let mut quadratics = Vec::new();
        if path_model || gsca {
            for value in spec["moderating_effects"].as_array().into_iter().flatten() {
                if !value["attachToModId"].is_null() {
                    return Err("Higher-order interactions are unsupported.".into());
                }
                let a = node(&value["source"])?;
                let b = node(&value["moderator"])?;
                let y = node(&value["target"])?;
                if settings["use_controls"] == false
                    && (controls.contains(&a) || controls.contains(&b))
                {
                    continue;
                }
                if a == b
                    || b == y
                    || !parents[y].contains(&a)
                    || interactions
                        .iter()
                        .any(|&(x, z, t)| t == y && ((x == a && z == b) || (x == b && z == a)))
                {
                    return Err(
                        "Interactions need two distinct predictors and a valid moderated path."
                            .into(),
                    );
                }
                if !parents[y].contains(&b) {
                    parents[y].push(b);
                }
                interactions.push((a, b, y));
            }
            for value in spec["quadratic_effects"].as_array().into_iter().flatten() {
                let a = node(&value["predictor_construct"])?;
                let y = node(&value["target_construct"])?;
                if settings["use_controls"] == false && controls.contains(&a) {
                    continue;
                }
                if !parents[y].contains(&a) || quadratics.contains(&(a, y)) {
                    return Err("A quadratic term needs a unique linear path.".into());
                }
                quadratics.push((a, y));
            }
        }
        let mut copulas = Vec::new();
        for value in spec["gaussian_copulas"].as_array().into_iter().flatten() {
            let a = node(&value["source_construct"])?;
            let y = node(&value["target_construct"])?;
            if settings["use_controls"] == false && controls.contains(&a) {
                continue;
            }
            if !parents[y].contains(&a) || copulas.contains(&(a, y)) {
                return Err("A copula term requires a unique directed predictor path.".into());
            }
            copulas.push((a, y));
        }
        let mut ready = vec![false; blocks.len()];
        for _ in 0..blocks.len() {
            let next =
                (0..ready.len()).find(|&i| !ready[i] && parents[i].iter().all(|&j| ready[j]));
            let i = next.ok_or("Model paths contain a directed cycle.")?;
            ready[i] = true;
        }
        let equations = parents.iter().filter(|p| !p.is_empty()).count();
        if (!path_model
            && !gsca
            && (equations != 1 || parents.iter().map(Vec::len).sum::<usize>() + 1 != blocks.len()))
            || (path_model && equations == 0)
        {
            return Err(if path_model {
                "Draw at least one directed path."
            } else {
                "Connect every predictor to one common outcome."
            }
            .into());
        }
        let mut selected = vec![true; indices.len()];
        if path_model && settings["use_controls"] == false {
            for i in controls {
                selected[blocks[i].start..blocks[i].end].fill(false);
            }
        }
        let codes = crate::model::missing_codes(settings)?;
        let missing = settings["missing_treatment"].as_str().unwrap_or("listwise");
        if !matches!(missing, "listwise" | "none") {
            return Err("Choose listwise deletion or require complete cases.".into());
        }
        let mut values = Vec::new();
        let mut dropped = 0;
        let mut case_indices = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if row.len() != columns.len() {
                return Err(format!("Row {} has the wrong width.", i + 1));
            }
            let mut vector = Vec::new();
            let mut skip = false;
            for (&j, &used) in indices.iter().zip(&selected) {
                if !used {
                    vector.push(0.0);
                    continue;
                }
                let v = crate::model::numeric(&row[j]);
                if row[j].is_null()
                    || row[j].as_str().is_some_and(|s| s.trim().is_empty())
                    || codes.contains(&v)
                {
                    skip = true;
                } else if !v.is_finite() || row[j].is_boolean() {
                    return Err(format!(
                        "Row {}, column '{}' must be numeric.",
                        i + 1,
                        columns[j]
                    ));
                }
                vector.push(v);
            }
            if skip {
                if missing == "none" {
                    return Err(format!("Row {} contains missing model data.", i + 1));
                }
                dropped += 1;
            } else {
                values.extend(vector);
                case_indices.push(i + 1);
            }
        }
        let n = rows.len() - dropped;
        if n < 3 {
            return Err("Use at least three complete observations.".into());
        }
        Ok(Self {
            blocks,
            parents,
            interactions,
            quadratics,
            copulas,
            data: Mat::from_row_slice(n, indices.len(), &values),
            dropped,
            case_indices,
            intercept: spec["regression_intercept"] != false,
        })
    }
}

pub fn run(
    kind: &str,
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    settings: &Value,
    options: &Value,
) -> Result<Value, String> {
    if !ANALYSES.contains(&kind) {
        return Err("Unknown structural analysis.".into());
    }
    let model = Model::prepare(kind, columns, rows, spec, settings)?;
    let fit = |data: &Mat, original: Option<&Value>| {
        if kind.starts_with("gsca") {
            gsca::fit(&model, data, settings, original, kind == "gsca")
        } else {
            regression::fit(
                kind,
                &model,
                data,
                settings,
                original,
                original.is_none() && !kind.ends_with("bootstrap"),
            )
        }
    };
    let mut result = if kind.starts_with("regression-nca") {
        regression::nca(&model, kind.ends_with("permutation"), options)?
    } else {
        let original = fit(&model.data, None)?;
        if kind.ends_with("bootstrap") {
            bootstrap(&model, options, &fit, original)?
        } else {
            original
        }
    };
    result["n_samples"] = json!(model.data.nrows());
    result["dropped_rows"] = json!(model.dropped);
    result["settings"] = settings.clone();
    Ok(result)
}

fn bootstrap(
    model: &Model,
    options: &Value,
    fit: &impl Fn(&Mat, Option<&Value>) -> Result<Value, String>,
    original: Value,
) -> Result<Value, String> {
    let samples = integer(options, "samples", 500, 100, 5000)?;
    let seed = integer(options, "seed", 42, 0, u64::MAX)?;
    let method = match options.get("interval") {
        None => "percentile",
        Some(v) => v
            .as_str()
            .filter(|m| matches!(*m, "percentile" | "bias_corrected"))
            .ok_or("Unknown interval method.")?,
    };
    let parameters = original["parameters"]
        .as_array()
        .ok_or("Fit produced no parameters.")?;
    let mut estimates = vec![Vec::new(); parameters.len()];
    let mut rng = crate::rng::Pcg64::from_optional_seed(Some(seed))?;
    let mut failures = std::collections::BTreeMap::new();
    let n = model.data.nrows();
    let mut success = 0;
    for _ in 0..samples {
        let select = (0..n)
            .map(|_| rng.bounded(n as u64).map(|v| v as usize))
            .collect::<Result<Vec<_>, _>>()?;
        let data = Mat::from_fn(n, model.data.ncols(), |i, j| model.data[(select[i], j)]);
        let attempt = fit(&data, Some(&original)).and_then(|draw| {
            let entries = draw["parameters"]
                .as_array()
                .ok_or("Missing bootstrap parameters.")?;
            if entries.len() != parameters.len() {
                return Err("Bootstrap parameter set changed.".into());
            }
            entries
                .iter()
                .map(|p| {
                    p["estimate"]
                        .as_f64()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| "Nonfinite bootstrap estimate.".into())
                })
                .collect::<Result<Vec<_>, String>>()
        });
        match attempt {
            Ok(draw) => {
                for (values, value) in estimates.iter_mut().zip(draw) {
                    values.push(value);
                }
                success += 1;
            }
            Err(error) => *failures.entry(error).or_insert(0) += 1,
        }
    }
    let adequate = success * 10 >= samples * 9;
    let normal = Normal::standard();
    let mut output = parameters.clone();
    for (param, values) in output.iter_mut().zip(&mut estimates) {
        for key in [
            "standard_error",
            "p_value",
            "statistic",
            "ci_lower",
            "ci_upper",
            "odds_ratio",
            "vif",
        ] {
            param.as_object_mut().unwrap().remove(key);
        }
        if !adequate {
            continue;
        }
        values.sort_by(f64::total_cmp);
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let se = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
        let adj = if method == "bias_corrected" {
            let point = param["estimate"]
                .as_f64()
                .ok_or("Invalid original estimate.")?;
            let below = values.partition_point(|v| *v < point);
            let equal = values.partition_point(|v| *v <= point) - below;
            Some(
                2.0 * normal.inverse_cdf(
                    ((below as f64 + 0.5 * equal as f64) / n).clamp(0.5 / n, 1.0 - 0.5 / n),
                ),
            )
        } else {
            None
        };
        let quantile = |u: f64| {
            let u = adj.map_or(u, |a| normal.cdf(a + normal.inverse_cdf(u)));
            let at = u * (n - 1.0);
            values[at.floor() as usize] * (1.0 - at.fract())
                + values[at.ceil() as usize] * at.fract()
        };
        param["bootstrap_mean"] = json!(mean);
        param["standard_error"] = json!(se);
        param["ci_lower"] = json!(quantile(0.025));
        param["ci_upper"] = json!(quantile(0.975));
    }
    Ok(
        json!({"algorithm":format!("{}_bootstrap",original["algorithm"].as_str().unwrap_or("model")),
        "parameters":output,"requested_samples":samples,"successful_samples":success,
        "failed_samples":samples-success,"failures":failures,"interval":method,"seed":seed,
        "notes":if adequate {vec!["95% case-bootstrap intervals."]} else {vec!["Intervals withheld because fewer than 90% of fits succeeded."]}}),
    )
}

fn integer(value: &Value, key: &str, default: u64, low: u64, high: u64) -> Result<u64, String> {
    match value.get(key) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .filter(|v| (low..=high).contains(v))
            .ok_or_else(|| format!("{key} must be an integer between {low} and {high}.")),
    }
}

fn copula_scores(values: &VecF) -> Result<VecF, String> {
    let mut distinct: Vec<_> = values.iter().copied().collect();
    distinct.sort_by(f64::total_cmp);
    distinct.dedup();
    if distinct.len() < 3 {
        return Err("Gaussian copula correction requires a nonbinary predictor.".into());
    }
    Ok(VecF::from_vec(crate::copula::term(
        values.as_slice(),
        true,
        None,
    )))
}

fn least_squares(x: &Mat, y: &VecF) -> Result<(VecF, Mat), String> {
    let svd = x.clone().svd(true, true);
    let max = svd.singular_values.max();
    if !max.is_finite()
        || max <= 0.0
        || svd.singular_values.min() <= max * 1e-10
        || x.nrows() < x.ncols()
    {
        return Err("The model has a rank-deficient or ill-conditioned predictor matrix.".into());
    }
    let coef = svd.solve(y, max * 1e-10).map_err(str::to_owned)?;
    let vt = svd
        .v_t
        .as_ref()
        .ok_or("SVD did not return right singular vectors.")?;
    let inverse =
        vt.transpose() * Mat::from_diagonal(&svd.singular_values.map(|s| 1.0 / (s * s))) * vt;
    Ok((coef, inverse))
}
