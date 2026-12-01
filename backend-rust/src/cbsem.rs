//! Normal-theory covariance SEM for continuous reflective models.
mod groups;
pub use groups::run_groups;

use nalgebra::{DMatrix, DVector};
use serde_json::{json, Value};
use statrs::distribution::{ChiSquared, ContinuousCDF, Normal};
use std::collections::{HashMap, HashSet, VecDeque};

type Matrix = DMatrix<f64>;
type Vector = DVector<f64>;

#[derive(Clone, Copy, PartialEq)]
enum Term {
    Arrow(usize, usize),
    Variance(usize),
    Covariance(usize, usize),
}

#[derive(Clone, Copy)]
struct Optimization {
    max_iterations: usize,
    gradient_tolerance: f64,
    objective_tolerance: f64,
}

impl Optimization {
    fn parse(settings: &Value) -> Result<Self, String> {
        let max_iterations = match settings.get("max_iterations") {
            None => 1000,
            Some(v) => {
                v.as_u64()
                    .filter(|v| (10..=5000).contains(v))
                    .ok_or("CB-SEM maximum iterations must be 10–5,000.")? as usize
            }
        };
        let tolerance = |key: &str, default| match settings.get(key) {
            None => Ok(default),
            Some(v) => v
                .as_f64()
                .filter(|v| (1e-12..=1e-4).contains(v))
                .ok_or_else(|| format!("Invalid CB-SEM {key}.")),
        };
        Ok(Self {
            max_iterations,
            gradient_tolerance: tolerance("gradient_tolerance", 1e-7)?,
            objective_tolerance: tolerance("objective_tolerance", 1e-9)?,
        })
    }
}

struct Model {
    optimization: Optimization,
    observed: usize,
    names: Vec<String>,
    ids: Vec<String>,
    columns: Vec<usize>,
    markers: Vec<(usize, usize)>,
    error_free: Vec<usize>,
    terms: Vec<Term>,
    endogenous: Vec<bool>,
}

impl Model {
    fn parse(columns: &[String], spec: &Value, settings: &Value) -> Result<Self, String> {
        let model = crate::model::parse(spec)?;
        if model.blocks.is_empty()
            || model.blocks.iter().any(|b| {
                b.is_interaction
                    || b.measurement_type != "reflective"
                    || b.outer_mode.as_deref() == Some("B")
                    || b.weighting != "estimated"
                    || !b.predefined_weights.is_empty()
                    || b.indicators.is_empty()
            })
        {
            return Err("CB-SEM requires reflective factors with indicators and estimated loadings; interactions and fixed PLS weights are unsupported.".into());
        }
        for field in [
            "moderating_effects",
            "quadratic_effects",
            "gaussian_copulas",
            "higher_order_constructs",
        ] {
            if spec[field].as_array().is_some_and(|a| !a.is_empty()) {
                return Err(format!("CB-SEM does not support {field} in this model."));
            }
        }
        if spec["constructs"].as_array().map(Vec::len) != Some(model.blocks.len())
            || spec["paths"]
                .as_array()
                .is_some_and(|paths| paths.len() != model.paths.len())
        {
            return Err("CB-SEM model contains duplicate construct IDs or malformed paths.".into());
        }
        let p: usize = model.blocks.iter().map(|b| b.indicators.len()).sum();
        let q = model.blocks.len();
        let factors: HashMap<_, _> = model
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (b.id.as_str(), i))
            .collect();
        let mut selection = Vec::new();
        let mut markers = Vec::new();
        let mut error_free = Vec::new();
        let auto_covariances = match settings.get("correlate_exogenous") {
            None => true,
            Some(value) => value
                .as_bool()
                .ok_or("correlate_exogenous must be a boolean.")?,
        };
        let mut terms = Vec::new();
        let mut names = Vec::new();
        let mut ids = Vec::new();
        for (factor, block) in model.blocks.iter().enumerate() {
            for (i, indicator) in block.indicators.iter().enumerate() {
                let column = &model
                    .indicators
                    .iter()
                    .find(|(id, _)| id == indicator)
                    .ok_or_else(|| format!("Unknown indicator: {indicator}"))?
                    .1;
                let mut matches = columns.iter().enumerate().filter(|(_, c)| *c == column);
                let (index, _) = matches
                    .next()
                    .ok_or_else(|| format!("Indicator column '{column}' is missing."))?;
                if matches.next().is_some() || selection.contains(&index) {
                    return Err(format!(
                        "Indicator column '{column}' is duplicated or shared across factors."
                    ));
                }
                if i == 0 {
                    markers.push((selection.len(), p + factor));
                    if block.indicators.len() == 1 {
                        error_free.push(selection.len());
                    }
                } else {
                    terms.push(Term::Arrow(selection.len(), p + factor));
                }
                selection.push(index);
                names.push(column.clone());
                ids.push(indicator.clone());
            }
        }
        ids.extend(model.blocks.iter().map(|b| b.id.clone()));
        names.extend(
            model
                .blocks
                .iter()
                .map(|b| b.name.clone().unwrap_or_else(|| b.id.clone())),
        );
        let mut edges = HashSet::new();
        let mut out = vec![vec![]; q];
        let mut indegree = vec![0; q];
        for [from, to] in &model.paths {
            let (&source, &target) = factors
                .get(from.as_str())
                .zip(factors.get(to.as_str()))
                .ok_or("CB-SEM structural paths must connect constructs.")?;
            if source == target || !edges.insert((source, target)) {
                return Err(
                    "CB-SEM structural paths cannot repeat or point to the same construct.".into(),
                );
            }
            terms.push(Term::Arrow(p + target, p + source));
            out[source].push(target);
            indegree[target] += 1;
        }
        let endogenous: Vec<_> = indegree.iter().map(|&d| d > 0).collect();
        let mut queue: VecDeque<_> = (0..q).filter(|&i| indegree[i] == 0).collect();
        let mut visited = 0;
        while let Some(i) = queue.pop_front() {
            visited += 1;
            for &j in &out[i] {
                indegree[j] -= 1;
                if indegree[j] == 0 {
                    queue.push_back(j);
                }
            }
        }
        if visited != q {
            return Err(
                "CB-SEM currently requires a recursive structural model without feedback loops."
                    .into(),
            );
        }
        terms.extend(
            (0..p + q)
                .filter(|i| !error_free.contains(i))
                .map(Term::Variance),
        );
        let mut covariances = std::collections::BTreeSet::new();
        if let Some(pairs) = spec.get("cbsem_covariances") {
            for pair in pairs.as_array().ok_or("Covariances must be an array.")? {
                let left = pair["from"]
                    .as_str()
                    .and_then(|id| factors.get(id))
                    .copied()
                    .ok_or("Unknown covariance endpoint.")?;
                let right = pair["to"]
                    .as_str()
                    .and_then(|id| factors.get(id))
                    .copied()
                    .ok_or("Unknown covariance endpoint.")?;
                if left == right || endogenous[left] || endogenous[right] {
                    return Err(
                        "A CB-SEM covariance must connect two different exogenous factors.".into(),
                    );
                }
                if !covariances.insert((left.max(right), left.min(right))) {
                    return Err("A CB-SEM covariance was specified twice.".into());
                }
            }
        }
        if auto_covariances {
            for i in 0..q {
                for j in 0..i {
                    if !endogenous[i] && !endogenous[j] {
                        covariances.insert((i, j));
                    }
                }
            }
        }
        terms.extend(
            covariances
                .into_iter()
                .map(|(i, j)| Term::Covariance(p + i, p + j)),
        );
        if terms.len() > p * (p + 1) / 2 {
            return Err(
                "CB-SEM model is underidentified: more free parameters than covariance moments."
                    .into(),
            );
        }
        Ok(Self {
            optimization: Optimization::parse(settings)?,
            observed: p,
            names,
            ids,
            columns: selection,
            markers,
            error_free,
            terms,
            endogenous,
        })
    }

    fn start(&self, sample: &Matrix) -> Vector {
        let p = self.observed;
        Vector::from_iterator(
            self.terms.len(),
            self.terms.iter().map(|term| match *term {
                Term::Arrow(i, j) if i < p => {
                    let marker = self.markers[j - p].0;
                    let r = sample[(i, marker)] / 0.5;
                    if r.abs() < 0.1 {
                        0.3
                    } else {
                        r.clamp(-1.5, 1.5)
                    }
                }
                Term::Variance(_) => 0.5_f64.ln(),
                _ => 0.0,
            }),
        )
    }

    fn evaluate(&self, x: &Vector, sample: &Matrix) -> Option<Evaluation> {
        if x.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let p = self.observed;
        let m = self.names.len();
        let mut a = Matrix::identity(m, m);
        let mut psi = Matrix::zeros(m, m);
        for &(i, j) in &self.markers {
            a[(i, j)] = -1.0;
        }
        for (&term, &value) in self.terms.iter().zip(x.iter()) {
            match term {
                Term::Arrow(i, j) => a[(i, j)] = -value,
                Term::Variance(i) => psi[(i, i)] = value.exp(),
                Term::Covariance(i, j) => {
                    psi[(i, j)] = value;
                    psi[(j, i)] = value;
                }
            }
        }
        if psi.iter().any(|v| !v.is_finite())
            || psi
                .view((p, p), (m - p, m - p))
                .into_owned()
                .cholesky()
                .is_none()
        {
            return None;
        }
        let u = a.try_inverse()?;
        let full = &u * &psi * u.transpose();
        let sigma = full.view((0, 0), (p, p)).into_owned();
        let (inverse, log_det) = spd(&sigma)?;
        let product = &inverse * sample;
        let loss = log_det + product.trace();
        if !loss.is_finite() {
            return None;
        }
        let influence = &inverse - product * &inverse;
        let derivatives: Vec<_> = self
            .terms
            .iter()
            .map(|term| {
                let (i, j) = match *term {
                    Term::Arrow(i, j) | Term::Covariance(i, j) => (i, j),
                    Term::Variance(i) => (i, i),
                };
                let left = u.view((0, i), (p, 1));
                match *term {
                    Term::Variance(_) => left * left.transpose() * psi[(i, i)],
                    Term::Arrow(..) => {
                        let right = full.view((0, j), (p, 1));
                        let product = left * right.transpose();
                        &product + product.transpose()
                    }
                    Term::Covariance(..) => {
                        let right = u.view((0, j), (p, 1));
                        let product = left * right.transpose();
                        &product + product.transpose()
                    }
                }
            })
            .collect();
        let gradient = Vector::from_iterator(
            x.len(),
            derivatives.iter().map(|d| influence.component_mul(d).sum()),
        );
        gradient
            .iter()
            .all(|v| v.is_finite())
            .then_some(Evaluation {
                loss,
                gradient,
                derivatives,
                inverse,
                sigma,
                full,
            })
    }
}

struct Evaluation {
    loss: f64,
    gradient: Vector,
    derivatives: Vec<Matrix>,
    inverse: Matrix,
    sigma: Matrix,
    full: Matrix,
}

fn spd(matrix: &Matrix) -> Option<(Matrix, f64)> {
    let factor = matrix.clone().cholesky()?;
    let log_det = 2.0
        * factor
            .l_dirty()
            .diagonal()
            .iter()
            .map(|v| v.ln())
            .sum::<f64>();
    let inverse = factor.inverse();
    (log_det.is_finite() && inverse.iter().all(|v| v.is_finite())).then_some((inverse, log_det))
}

fn minimize(
    settings: Optimization,
    mut x: Vector,
    evaluate: impl Fn(&Vector) -> Option<(f64, Vector)>,
) -> Result<(Vector, f64, usize), String> {
    let (mut loss, mut gradient) = evaluate(&x).ok_or("CB-SEM starting covariance is invalid.")?;
    let mut inverse_hessian = Matrix::identity(x.len(), x.len());
    let mut loss_change = 0.0;
    for iteration in 0..=settings.max_iterations {
        if gradient.amax() <= settings.gradient_tolerance
            && loss_change <= settings.objective_tolerance
        {
            return Ok((x, loss, iteration));
        }
        if iteration == settings.max_iterations {
            break;
        }
        let mut direction = -(&inverse_hessian * &gradient);
        let mut slope = gradient.dot(&direction);
        if !slope.is_finite() || slope >= 0.0 {
            inverse_hessian.fill_with_identity();
            direction = -&gradient;
            slope = -gradient.norm_squared();
        }
        let mut step = 1.0;
        let mut accepted = None;
        for _ in 0..40 {
            let candidate = &x + &direction * step;
            if let Some((next_loss, next_gradient)) = evaluate(&candidate) {
                if next_loss <= loss + 1e-4 * step * slope {
                    accepted = Some((candidate, next_loss, next_gradient));
                    break;
                }
            }
            step *= 0.5;
        }
        let (candidate, next_loss, next_gradient) =
            accepted.ok_or("CB-SEM line search failed to find a valid improving covariance.")?;
        let s = &candidate - &x;
        let y = &next_gradient - &gradient;
        let sy = s.dot(&y);
        if sy > 1e-10 * s.norm() * y.norm() && sy > 0.0 {
            let hy = &inverse_hessian * &y;
            inverse_hessian += (&s * s.transpose()) * ((sy + y.dot(&hy)) / (sy * sy))
                - (&hy * s.transpose() + &s * hy.transpose()) / sy;
        }
        x = candidate;
        loss_change = (loss - next_loss).abs();
        loss = next_loss;
        gradient = next_gradient;
    }
    Err(format!(
        "CB-SEM did not converge within {} iterations.",
        settings.max_iterations
    ))
}

fn expected_covariance(fit: &Evaluation, n: usize) -> Result<Matrix, String> {
    let d: Vec<_> = fit.derivatives.iter().map(|v| &fit.inverse * v).collect();
    let information = Matrix::from_fn(d.len(), d.len(), |i, j| {
        (n as f64 / 2.0) * d[i].component_mul(&d[j].transpose()).sum()
    });
    let diagonal = information.diagonal().map(f64::sqrt);
    if diagonal.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err("CB-SEM information matrix is singular.".into());
    }
    let scaled = Matrix::from_fn(d.len(), d.len(), |i, j| {
        information[(i, j)] / (diagonal[i] * diagonal[j])
    });
    let eigen = scaled.clone().symmetric_eigen().eigenvalues;
    if eigen.min() <= 1e-8 * eigen.max() {
        return Err(
            "CB-SEM model is locally underidentified or numerically ill-conditioned.".into(),
        );
    }
    let (inverse, _) = spd(&scaled).ok_or("CB-SEM information matrix is not positive definite.")?;
    Ok(Matrix::from_fn(d.len(), d.len(), |i, j| {
        inverse[(i, j)] / (diagonal[i] * diagonal[j])
    }))
}

fn prepare(
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    settings: &Value,
) -> Result<(Model, Vec<Vec<f64>>), String> {
    if settings
        .get("missing_treatment")
        .is_some_and(|v| !matches!(v.as_str(), Some("listwise" | "none")))
    {
        return Err("CB-SEM supports listwise deletion or complete data.".into());
    }
    if settings.get("weight_column").is_some_and(|v| !v.is_null()) {
        return Err("CB-SEM does not support observation weights.".into());
    }
    let model = Model::parse(columns, spec, settings)?;
    let codes = crate::model::missing_codes(settings)?;
    let mut complete = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if row.len() != columns.len() {
            return Err(format!("Dataset row {} has the wrong width.", index + 1));
        }
        let mut values = Vec::new();
        let mut missing = false;
        for &j in &model.columns {
            let value = &row[j];
            let v = crate::model::numeric(value);
            if value.is_null()
                || value.as_str().is_some_and(|s| s.trim().is_empty())
                || codes.contains(&v)
            {
                missing = true;
            } else if !v.is_finite() || value.is_boolean() {
                return Err(format!(
                    "Row {}, column '{}' is not a finite numeric observation.",
                    index + 1,
                    columns[j]
                ));
            }
            values.push(v);
        }
        if !missing {
            complete.push(values);
        } else if settings["missing_treatment"] == "none" {
            return Err("CB-SEM complete-data mode encountered a missing observation.".into());
        }
    }
    Ok((model, complete))
}

pub fn run(
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    settings: &Value,
) -> Result<Value, String> {
    let (model, complete) = prepare(columns, rows, spec, settings)?;
    let mut result = fit_rows(&model, &complete, None)?;
    result["dropped_rows"] = json!(rows.len() - complete.len());
    result["settings"] = json!({"missing_treatment":settings["missing_treatment"].as_str().unwrap_or("listwise"),
        "correlate_exogenous":settings["correlate_exogenous"].as_bool().unwrap_or(true),
        "max_iterations":model.optimization.max_iterations,"gradient_tolerance":model.optimization.gradient_tolerance,
        "objective_tolerance":model.optimization.objective_tolerance});
    Ok(result)
}

pub fn bootstrap(
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    settings: &Value,
    options: &Value,
) -> Result<Value, String> {
    let samples = match options.get("samples") {
        None => 500,
        Some(value) => value
            .as_u64()
            .filter(|n| (100..=1000).contains(n))
            .ok_or("Use 100–1,000 CB-SEM bootstrap samples.")?,
    };
    let interval = match options.get("interval") {
        None => "bias_corrected",
        Some(value) => value
            .as_str()
            .filter(|m| matches!(*m, "percentile" | "bias_corrected"))
            .ok_or("Choose a percentile or bias-corrected bootstrap interval.")?,
    };
    let seed = match options.get("seed") {
        None => 42,
        Some(value) => value
            .as_u64()
            .ok_or("CB-SEM bootstrap seed must be a nonnegative integer.")?,
    };
    let (model, complete) = prepare(columns, rows, spec, settings)?;
    let original = fit_rows(&model, &complete, None)?;
    let original_parameters = original["parameters"]
        .as_array()
        .ok_or("Missing original parameter estimates.")?;
    let mut estimates = vec![Vec::new(); model.terms.len()];
    let mut failures = std::collections::BTreeMap::new();
    let mut rng = crate::rng::Pcg64::from_optional_seed(Some(seed))?;
    let mut successful = 0;
    for _ in 0..samples {
        let indices = (0..complete.len())
            .map(|_| rng.bounded(complete.len() as u64).map(|i| i as usize))
            .collect::<Result<Vec<_>, _>>()?;
        match fit_rows(&model, &complete, Some(&indices)) {
            Ok(result) => {
                for (values, parameter) in estimates.iter_mut().zip(
                    result["parameters"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|p| p["fixed"] == false),
                ) {
                    values.push(
                        parameter["estimate"]
                            .as_f64()
                            .ok_or("Nonfinite bootstrap estimate.")?,
                    );
                }
                successful += 1;
            }
            Err(error) => *failures.entry(error).or_insert(0) += 1,
        }
    }
    let adequate = successful * 10 >= samples * 9;
    let mut parameters = Vec::new();
    for (parameter, values) in original_parameters
        .iter()
        .filter(|p| p["fixed"] == false)
        .zip(&mut estimates)
    {
        let mut result = json!({"kind":parameter["kind"],"source":parameter["source"],"target":parameter["target"],"estimate":parameter["estimate"]});
        if adequate {
            values.sort_by(f64::total_cmp);
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let se = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
                / (values.len() - 1) as f64)
                .sqrt();
            let percentile = |p: f64| {
                let position = p * (values.len() - 1) as f64;
                let low = position.floor() as usize;
                let high = position.ceil() as usize;
                values[low] + position.fract() * (values[high] - values[low])
            };
            result["standard_error"] = json!(se);
            let original = parameter["estimate"]
                .as_f64()
                .ok_or("Nonfinite original estimate.")?;
            let (low, high) = if interval == "bias_corrected" {
                let below = values.partition_point(|v| *v < original);
                let equal = values.partition_point(|v| *v <= original) - below;
                let limit = 0.5 / values.len() as f64;
                let fraction = ((below as f64 + 0.5 * equal as f64) / values.len() as f64)
                    .clamp(limit, 1.0 - limit);
                let normal = Normal::standard();
                let shift = 2.0 * normal.inverse_cdf(fraction);
                (
                    normal.cdf(shift + normal.inverse_cdf(0.025)),
                    normal.cdf(shift + normal.inverse_cdf(0.975)),
                )
            } else {
                (0.025, 0.975)
            };
            result["ci_lower"] = json!(percentile(low));
            result["ci_upper"] = json!(percentile(high));
        }
        parameters.push(result);
    }
    let mut limitations = vec!["95% intervals for unstandardized parameters. Complete cases are resampled with replacement."];
    if !adequate {
        limitations.push("Fewer than 90% of bootstrap fits succeeded. Intervals and standard errors are withheld.");
    }
    Ok(
        json!({"algorithm":"cbsem_bootstrap","interval":interval,"n_samples":complete.len(),"dropped_rows":rows.len()-complete.len(),
        "seed":seed,"requested_samples":samples,"successful_samples":successful,"failed_samples":samples-successful,
        "failures":failures,"parameters":parameters,"limitations":limitations}),
    )
}

fn fit_rows(model: &Model, rows: &[Vec<f64>], indices: Option<&[usize]>) -> Result<Value, String> {
    let p = model.observed;
    let n = indices.map_or(rows.len(), <[usize]>::len);
    if n <= p {
        return Err("CB-SEM needs more complete observations than indicators.".into());
    }
    let row = |i: usize| &rows[indices.map_or(i, |idx| idx[i])];
    let means: Vec<_> = (0..p)
        .map(|j| (0..n).map(|i| row(i)[j] / n as f64).sum::<f64>())
        .collect();
    let centered = Matrix::from_fn(n, p, |i, j| row(i)[j] - means[j]);
    let covariance = centered.transpose() * &centered / n as f64;
    let scales = covariance.diagonal().map(f64::sqrt);
    if scales.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err("CB-SEM indicators must have positive finite variance.".into());
    }
    let sample = Matrix::from_fn(p, p, |i, j| covariance[(i, j)] / scales[i] / scales[j]);
    let (sample_inverse, sample_log_det) =
        spd(&sample).ok_or("CB-SEM observed covariance is not positive definite.")?;
    let start = model.start(&sample);
    let (x, _, iterations) = minimize(model.optimization, start, |x| {
        model.evaluate(x, &sample).map(|e| (e.loss, e.gradient))
    })?;
    let fit = model
        .evaluate(&x, &sample)
        .ok_or("Invalid fitted covariance.")?;
    if fit
        .full
        .diagonal()
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.0)
        || model
            .terms
            .iter()
            .zip(x.iter())
            .any(|(term, v)| matches!(term, Term::Variance(_)) && v.exp() < 1e-7)
    {
        return Err("CB-SEM obtained a boundary solution. Check for a near-zero residual or factor variance.".into());
    }
    let vcov = expected_covariance(&fit, n)?;
    let m = model.names.len();
    let mut units = Vector::from_element(m, 1.0);
    for i in 0..p {
        units[i] = scales[i];
    }
    for &(i, j) in &model.markers {
        units[j] = scales[i];
    }
    let normal = Normal::standard();
    let mut parameters: Vec<_> = model
        .markers
        .iter()
        .map(|&(i, j)| {
            json!({
                "kind":"loading", "source":model.names[j], "target":model.names[i], "source_id":model.ids[j],"target_id":model.ids[i], "estimate":1,
                "standardized": (fit.full[(j,j)] / fit.full[(i,i)]).sqrt(), "fixed":true,
            })
        })
        .collect();
    parameters.extend(model.error_free.iter().map(|&i| json!({
        "kind":"residual_variance","source":model.names[i],"target":model.names[i],"source_id":model.ids[i],"target_id":model.ids[i],"estimate":0,"standardized":0,"fixed":true,
    })));
    for (k, term) in model.terms.iter().enumerate() {
        let (kind, i, j, estimate, derivative, standardized) = match *term {
            Term::Arrow(i, j) => {
                let scale = units[i] / units[j];
                (
                    if i < p { "loading" } else { "path" },
                    i,
                    j,
                    x[k] * scale,
                    scale,
                    x[k] * (fit.full[(j, j)] / fit.full[(i, i)]).sqrt(),
                )
            }
            Term::Variance(i) => {
                let value = x[k].exp();
                let raw = value * units[i].powi(2);
                (
                    if i < p || model.endogenous[i - p] {
                        "residual_variance"
                    } else {
                        "variance"
                    },
                    i,
                    i,
                    raw,
                    raw,
                    value / fit.full[(i, i)],
                )
            }
            Term::Covariance(i, j) => {
                let scale = units[i] * units[j];
                (
                    "covariance",
                    i,
                    j,
                    x[k] * scale,
                    scale,
                    x[k] / fit.full[(i, i)].sqrt() / fit.full[(j, j)].sqrt(),
                )
            }
        };
        let se = derivative * vcov[(k, k)].sqrt();
        let z = estimate / se;
        parameters.push(json!({"kind":kind,"source":model.names[j],"target":model.names[i],"source_id":model.ids[j],"target_id":model.ids[i],
            "estimate":estimate,"standardized":standardized,"standard_error":se,"z":z,"p_value":2.0*normal.sf(z.abs()),
            "ci_lower":estimate-1.959963984540054*se,"ci_upper":estimate+1.959963984540054*se,"fixed":false}));
    }
    let df = p * (p + 1) / 2 - x.len();
    let df_base = p * (p - 1) / 2;
    let chi = n as f64 * (fit.loss - sample_log_det - p as f64).max(0.0);
    let baseline = n as f64 * (-sample_log_det).max(0.0);
    let excess = (chi - df as f64).max(0.0);
    let cfi_denom = excess.max(baseline - df_base as f64);
    let log_likelihood = -(n as f64) / 2.0
        * (fit.loss
            + p as f64 * (2.0 * std::f64::consts::PI).ln()
            + 2.0 * scales.iter().map(|v| v.ln()).sum::<f64>());
    let rmsea_interval = if df > 0 && indices.is_none() {
        rmsea_interval(chi, df as f64, n as f64)
    } else {
        None
    };
    let covariance_ratio = &fit.inverse * &sample;
    let deviation = &covariance_ratio - Matrix::identity(p, p);
    let gfi_denominator = (&covariance_ratio * &covariance_ratio).trace();
    let gfi = 1.0 - (&deviation * &deviation).trace() / gfi_denominator;
    let moments = (p * (p + 1) / 2) as f64;
    let agfi = (df > 0).then(|| 1.0 - moments / df as f64 * (1.0 - gfi));
    let pgfi = gfi * df as f64 / moments;
    let k = x.len() as f64;
    let implied: Vec<Vec<_>> = (0..p)
        .map(|i| {
            (0..p)
                .map(|j| fit.sigma[(i, j)] * scales[i] * scales[j])
                .collect()
        })
        .collect();
    let observed: Vec<Vec<_>> = (0..p)
        .map(|i| (0..p).map(|j| covariance[(i, j)]).collect())
        .collect();
    let residual: Vec<Vec<_>> = (0..p)
        .map(|i| (0..p).map(|j| observed[i][j] - implied[i][j]).collect())
        .collect();
    let srmr = ((0..p)
        .flat_map(|i| (0..=i).map(move |j| (i, j)))
        .map(|(i, j)| (sample[(i, j)] - fit.sigma[(i, j)]).powi(2))
        .sum::<f64>()
        / (p * (p + 1) / 2) as f64)
        .sqrt();
    if parameters.iter().any(|p| {
        ["estimate", "standardized"]
            .iter()
            .any(|key| p[*key].is_null())
            || (p["fixed"] == false
                && ["standard_error", "z", "p_value", "ci_lower", "ci_upper"]
                    .iter()
                    .any(|key| p[*key].is_null()))
    }) || !log_likelihood.is_finite()
    {
        return Err("CB-SEM estimates overflowed at the original data scale.".into());
    }
    let r_squared: Vec<_> = model
        .terms
        .iter()
        .zip(x.iter())
        .filter_map(|(term, v)| {
            if let Term::Variance(i) = *term {
                if i >= p && model.endogenous[i - p] {
                    return Some(
                        json!({"factor":model.names[i],"id":model.ids[i],"r_squared":1.0-v.exp()/fit.full[(i,i)]}),
                    );
                }
            }
            None
        })
        .collect();
    let q = m - p;
    let mut structural = Matrix::zeros(q, q);
    for (&term, &value) in model.terms.iter().zip(x.iter()) {
        if let Term::Arrow(i, j) = term {
            if i >= p {
                structural[(i - p, j - p)] = value;
            }
        }
    }
    let total = (Matrix::identity(q, q) - &structural)
        .try_inverse()
        .ok_or("Invalid structural effects.")?
        - Matrix::identity(q, q);
    let indirect = &total - &structural;
    let effects = (0..q).flat_map(|j|(0..q).map(move |i|(i,j))).filter_map(|(i,j)| {
        let direct = structural[(i,j)];
        let indirect = indirect[(i,j)];
        if direct == 0.0 && indirect == 0.0 { return None; }
        let unit_scale = units[p+i]/units[p+j];
        let sd_ratio = (fit.full[(p+j,p+j)]/fit.full[(p+i,p+i)]).sqrt();
        Some(json!({"source":model.names[p+j],"target":model.names[p+i],"direct":direct*unit_scale,
            "indirect":indirect*unit_scale,"total":total[(i,j)]*unit_scale,"standardized_direct":direct*sd_ratio,
            "standardized_indirect":indirect*sd_ratio,"standardized_total":total[(i,j)]*sd_ratio}))
    }).collect::<Vec<_>>();
    let factor_covariance: Vec<Vec<_>> = (p..m)
        .map(|i| {
            (p..m)
                .map(|j| fit.full[(i, j)] * units[i] * units[j])
                .collect()
        })
        .collect();
    let factor_correlation: Vec<Vec<_>> = (p..m)
        .map(|i| {
            (p..m)
                .map(|j| fit.full[(i, j)] / fit.full[(i, i)].sqrt() / fit.full[(j, j)].sqrt())
                .collect()
        })
        .collect();
    let observed_correlation: Vec<Vec<_>> = (0..p)
        .map(|i| (0..p).map(|j| sample[(i, j)]).collect())
        .collect();
    let implied_correlation: Vec<Vec<_>> = (0..p)
        .map(|i| {
            (0..p)
                .map(|j| fit.sigma[(i, j)] / fit.sigma[(i, i)].sqrt() / fit.sigma[(j, j)].sqrt())
                .collect()
        })
        .collect();
    let normality = indices
        .is_none()
        .then(|| mardia(&centered, &scales, &sample_inverse));
    let diagnostics = indices.is_none().then(|| {
        measurement_diagnostics(
            model,
            &parameters,
            &sample,
            &covariance,
            &implied,
            &factor_correlation,
        )
    });
    let specific = indices
        .is_none()
        .then(|| specific_indirect(model, &structural, &units, &fit.full))
        .flatten();
    Ok(
        json!({"algorithm":"cbsem_ml","n_samples":n,"iterations":iterations,"parameters":parameters,
        "r_squared":r_squared,"effects":effects,"specific_indirect_effects":specific,"measurement_diagnostics":diagnostics,"multivariate_normality":normality,
        "factors":&model.names[p..],"factor_covariance":factor_covariance,"factor_correlation":factor_correlation,
        "observed_correlation":observed_correlation,"implied_correlation":implied_correlation,"columns":&model.names[..p],"observed_covariance":observed,"implied_covariance":implied,"residual_covariance":residual,
        "fit":{"chi_square":chi,"df":df,"p_value":ChiSquared::new(df as f64).ok().map(|d| d.sf(chi)),
            "baseline_chi_square":baseline,"baseline_df":df_base,"cfi":(df>0 && cfi_denom>0.0).then(||1.0-excess/cfi_denom),
            "tli":(df>0 && baseline>df_base as f64).then(||(baseline/df_base as f64-chi/df as f64)/(baseline/df_base as f64-1.0)),
            "rmsea":(df>0).then(||(excess/(n as f64*df as f64)).sqrt()),
            "rmsea_ci_lower":rmsea_interval.map(|v|v.0),"rmsea_ci_upper":rmsea_interval.map(|v|v.1),
            "srmr":srmr,"gfi":gfi,"agfi":agfi,"pgfi":pgfi,"n_parameters":x.len(),
            "chi_square_over_df":(df>0).then(||chi/df as f64),
            "log_likelihood":log_likelihood,"aic":2.0*k-2.0*log_likelihood,"bic":(n as f64).ln()*k-2.0*log_likelihood,
            "discrepancy_aic":chi+2.0*k,"discrepancy_bic":chi+(n as f64).ln()*k,
            "nfi":(baseline>0.0).then(||1.0-chi/baseline)},
        "limitations":["Continuous reflective models with recursive paths. First loading fixed to one per factor. Single-indicator measurement residual variances are fixed at zero. Normal-theory ML with covariance divisor N and expected-information standard errors."]}),
    )
}

/// Mardia's large-sample multivariate skewness and kurtosis tests.
fn mardia(centered: &Matrix, scales: &Vector, sample_inverse: &Matrix) -> Value {
    let n = centered.nrows();
    let p = centered.ncols();
    if n > 1500 || p > 100 {
        return json!({"warning":"Mardia’s tests are available for up to 1,500 complete cases and 100 indicators."});
    }
    let standardized = Matrix::from_fn(n, p, |i, j| centered[(i, j)] / scales[j]);
    let inner_products = (&standardized * sample_inverse) * standardized.transpose();
    let n = n as f64;
    let expected = (p * (p + 2)) as f64;
    let skewness = (inner_products.iter().map(|v| v.powi(3)).sum::<f64>() / n / n).max(0.0);
    let kurtosis = inner_products.diagonal().norm_squared() / n;
    let skew_test = n * skewness / 6.0;
    let skew_df = p * (p + 1) * (p + 2) / 6;
    let kurtosis_z = (kurtosis - expected) / (8.0 * expected / n).sqrt();
    json!({"skewness":skewness,"skewness_chi_square":skew_test,"skewness_df":skew_df,
        "skewness_p_value":ChiSquared::new(skew_df as f64).ok().map(|d|d.sf(skew_test)),
        "kurtosis":kurtosis,"kurtosis_z":kurtosis_z,"kurtosis_p_value":2.0*Normal::standard().sf(kurtosis_z.abs())})
}

fn measurement_diagnostics(
    model: &Model,
    parameters: &[Value],
    sample: &Matrix,
    covariance: &Matrix,
    implied: &[Vec<f64>],
    factor_correlation: &[Vec<f64>],
) -> Value {
    let p = model.observed;
    let mut groups = Vec::new();
    let mut reliability = Vec::new();
    for (factor, &(start, _)) in model.markers.iter().enumerate() {
        let end = model.markers.get(factor + 1).map_or(p, |v| v.0);
        let loadings: Vec<_> = (start..end)
            .map(|i| {
                parameters
                    .iter()
                    .find(|v| {
                        v["kind"] == "loading"
                            && v["target_id"].as_str() == Some(model.ids[i].as_str())
                    })
                    .and_then(|v| v["standardized"].as_f64())
                    .unwrap_or(f64::NAN)
            })
            .collect();
        let n = loadings.len();
        let ave = (n > 1).then(|| loadings.iter().map(|l| l * l).sum::<f64>() / n as f64);
        let omega = |standardized: bool| {
            (n > 1).then(|| {
                let mut common = 0.0;
                let mut error = 0.0;
                for (j, &loading) in loadings.iter().enumerate() {
                    let variance = if standardized {
                        1.0
                    } else {
                        implied[start + j][start + j]
                    };
                    common += loading * variance.sqrt();
                    error += (1.0 - loading * loading) * variance;
                }
                common.powi(2) / (common.powi(2) + error)
            })
        };
        let alpha = |moments: &Matrix| {
            if n <= 1 {
                return None;
            }
            let sum: f64 = (start..end)
                .flat_map(|i| (start..end).map(move |j| moments[(i, j)]))
                .sum();
            let total_variances = (start..end).map(|i| moments[(i, i)]).sum::<f64>();
            (sum > 0.0).then(|| n as f64 / (n as f64 - 1.0) * (1.0 - total_variances / sum))
        };
        reliability.push(
            json!({"factor":model.names[p+factor],"standardized_alpha":alpha(sample),
            "raw_alpha":alpha(covariance),"omega":omega(false),"standardized_omega":omega(true),"ave":ave}),
        );
        groups.push(start..end);
    }
    let within = |i: usize| {
        let group = groups[i].clone();
        let count = group.len();
        (count > 1).then(|| {
            group
                .clone()
                .flat_map(|j| (group.start..j).map(move |k| sample[(j, k)].abs()))
                .sum::<f64>()
                / (count * (count - 1) / 2) as f64
        })
    };
    let mut htmt = Vec::new();
    let mut fornell = Vec::new();
    for i in 0..groups.len() {
        let mut htmt_row = Vec::new();
        let mut fornell_row = Vec::new();
        for j in 0..groups.len() {
            let estimate = if i == j {
                None
            } else {
                within(i).zip(within(j)).and_then(|(a, b)| {
                    if a <= 0.0 || b <= 0.0 {
                        return None;
                    }
                    let sum: f64 = groups[i]
                        .clone()
                        .flat_map(|left| {
                            groups[j]
                                .clone()
                                .map(move |right| sample[(left, right)].abs())
                        })
                        .sum();
                    Some(sum / (groups[i].len() * groups[j].len()) as f64 / (a * b).sqrt())
                })
            };
            htmt_row.push(estimate);
            fornell_row.push(if i == j {
                reliability[i]["ave"].as_f64().map(f64::sqrt)
            } else {
                Some(factor_correlation[i][j])
            });
        }
        htmt.push(htmt_row);
        fornell.push(fornell_row);
    }
    json!({"reliability":reliability,"htmt":htmt,"fornell_larcker":fornell})
}

fn specific_indirect(
    model: &Model,
    structural: &Matrix,
    units: &Vector,
    full: &Matrix,
) -> Option<Vec<Value>> {
    let p = model.observed;
    let q = structural.nrows();
    let mut effects = Vec::new();
    for source in 0..q {
        let mut stack = vec![(vec![source], 1.0)];
        while let Some((chain, product)) = stack.pop() {
            let &tail = chain.last()?;
            if chain.len() > 2 {
                // Path counts can grow exponentially even for recursive models.
                if effects.len() >= 10_000 {
                    return None;
                }
                let estimate = product * units[p + tail] / units[p + source];
                let standardized =
                    product * (full[(p + source, p + source)] / full[(p + tail, p + tail)]).sqrt();
                effects.push(
                    json!({"path":chain.iter().map(|i| &model.names[p+i]).collect::<Vec<_>>(),
                    "estimate":estimate,"standardized":standardized}),
                );
            }
            for target in 0..q {
                let coefficient = structural[(target, tail)];
                if coefficient != 0.0 {
                    let mut extended = chain.clone();
                    extended.push(target);
                    stack.push((extended, product * coefficient));
                }
            }
        }
    }
    Some(effects)
}

/// Invert the noncentral chi-square tails for a central 90% RMSEA interval.
fn rmsea_interval(chi: f64, df: f64, n: f64) -> Option<(f64, f64)> {
    let invert = |target| {
        if crate::power::chi_square_tail(chi, df, 0.0).ok()? >= target {
            return Some(0.0);
        }
        let mut low = 0.0;
        let mut high = chi.max(1.0);
        while crate::power::chi_square_tail(chi, df, high).ok()? < target {
            high *= 2.0;
        }
        for _ in 0..48 {
            let midpoint = (low + high) * 0.5;
            if crate::power::chi_square_tail(chi, df, midpoint).ok()? < target {
                low = midpoint;
            } else {
                high = midpoint;
            }
        }
        Some((high / (n * df)).sqrt())
    };
    Some((invert(0.05)?, invert(0.95)?))
}

/// Compare models fitted to identical observed variables and observations.
pub fn compare(
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    other: &Value,
    settings: &Value,
    group_column: Option<&str>,
) -> Result<Value, String> {
    let a = Model::parse(columns, spec, settings)?;
    let b = Model::parse(columns, other, settings)?;
    let same_variables =
        a.columns.len() == b.columns.len() && a.columns.iter().all(|v| b.columns.contains(v));
    if !same_variables {
        return Err("CB-SEM model comparison requires the same set of observed indicators.".into());
    }
    let (partitions, excluded) = if let Some(column) = group_column {
        let mut indices = columns
            .iter()
            .enumerate()
            .filter(|(_, name)| *name == column);
        let index = indices.next().ok_or("Group variable not found.")?.0;
        if indices.next().is_some() || a.columns.contains(&index) {
            return Err("Use an unambiguous group variable that is outside the model.".into());
        }
        groups::partition(columns, rows, settings, index)?
    } else {
        (vec![(Value::Null, rows.to_vec())], 0)
    };
    let aligned = a.columns == b.columns
        && a.markers == b.markers
        && a.error_free == b.error_free
        && a.names == b.names;
    let reduced = if aligned
        && a.terms.len() < b.terms.len()
        && a.terms.iter().all(|t| b.terms.contains(t))
    {
        Some("current")
    } else if aligned
        && b.terms.len() < a.terms.len()
        && b.terms.iter().all(|t| a.terms.contains(t))
    {
        Some("comparison")
    } else {
        None
    };
    let mut group_fits = Vec::new();
    let mut total_n = 0;
    let mut log_likelihoods = [0.0; 2];
    let mut chi_squares = [0.0; 2];
    let mut dfs = [0; 2];
    for (label, data) in partitions {
        let first = run(columns, &data, spec, settings)
            .map_err(|error| format!("Current model, group {label}: {error}"))?;
        let second = run(columns, &data, other, settings)
            .map_err(|error| format!("Comparison model, group {label}: {error}"))?;
        let n = first["n_samples"].as_u64().ok_or("Missing sample size")?;
        total_n += n;
        for (i, fit) in [&first["fit"], &second["fit"]].into_iter().enumerate() {
            log_likelihoods[i] += fit["log_likelihood"]
                .as_f64()
                .ok_or("Invalid log likelihood")?;
            chi_squares[i] += fit["chi_square"].as_f64().ok_or("Invalid chi-square")?;
            dfs[i] += fit["df"].as_u64().ok_or("Invalid degrees of freedom")?;
        }
        group_fits.push(json!({"group":label,"n_samples":n,"dropped_rows":first["dropped_rows"],"current":first["fit"],"comparison":second["fit"]}));
    }
    let info = |i: usize, k: usize| {
        let parameters = (k * group_fits.len()) as f64;
        json!({"chi_square":chi_squares[i],"df":dfs[i],"log_likelihood":log_likelihoods[i],
            "aic":2.0*parameters-2.0*log_likelihoods[i],"bic":(total_n as f64).ln()*parameters-2.0*log_likelihoods[i]})
    };
    let likelihood_ratio = reduced.map(|reduced| {
        let (i,j) = if reduced=="current" {(0,1)}else{(1,0)};
        let diff = 2.0*(log_likelihoods[j]-log_likelihoods[i]);
        if diff < -0.001 { return Err("A reduced model fit better than its nested reference. Check convergence."); }
        let df = dfs[i]-dfs[j];
        let statistic=diff.max(0.0);
        Ok(json!({"reduced_model":reduced,"chi_square":statistic,"df":df,"p_value":ChiSquared::new(df as f64).unwrap().sf(statistic)}))
    }).transpose()?;
    Ok(
        json!({"algorithm":if group_column.is_some() {"cbsem_mga_model_comparison"} else {"cbsem_model_comparison"},
        "group_column":group_column,"groups":group_fits,"n_samples":total_n,"excluded_missing_group":excluded,
        "current":info(0,a.terms.len()),"comparison":info(1,b.terms.len()),"likelihood_ratio":likelihood_ratio,
        "limitations":["Both models use the same complete observations. Group comparisons allow parameters to vary independently by group. A likelihood-ratio comparison is reported only when a nested parameter subset can be established."]}),
    )
}
