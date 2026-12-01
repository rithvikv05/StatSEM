//! Joint normal-theory ML tests with equality constraints across independent groups.
use super::*;

#[derive(Clone, Copy)]
enum Stage {
    Configural,
    Metric,
    Scalar,
    Strict,
    Paths,
}

impl Stage {
    fn common(self, term: Term, p: usize) -> bool {
        match term {
            Term::Arrow(i, _) if i < p => !matches!(self, Self::Configural),
            Term::Arrow(..) => matches!(self, Self::Paths),
            Term::Variance(i) if i < p => matches!(self, Self::Strict),
            _ => false,
        }
    }

    fn constrained_means(self) -> bool {
        matches!(self, Self::Scalar | Self::Strict)
    }
}

struct Group {
    label: Value,
    n: usize,
    dropped: usize,
    sample: Matrix,
    mean: Vector,
    log_det: f64,
    initial: Vector,
}

struct JointFit {
    statistic: f64,
    df: usize,
    iterations: usize,
}

pub fn run_groups(
    columns: &[String],
    rows: &[Vec<Value>],
    spec: &Value,
    settings: &Value,
    options: &Value,
    invariance: bool,
) -> Result<Value, String> {
    let model = Model::parse(columns, spec, settings)?;
    let column = options["group_column"]
        .as_str()
        .ok_or("Choose a group variable.")?;
    let mut matches = columns
        .iter()
        .enumerate()
        .filter(|(_, name)| *name == column);
    let index = matches.next().ok_or("Group variable not found.")?.0;
    if matches.next().is_some() {
        return Err("The group variable has a duplicate column name.".into());
    }
    if model.columns.contains(&index) {
        return Err("A group variable cannot also be a model indicator.".into());
    }
    if invariance && model.endogenous.iter().any(|&v| v) {
        return Err(
            "Measurement invariance uses a CFA. Remove structural paths before running it.".into(),
        );
    }
    if !invariance && !model.endogenous.iter().any(|&v| v) {
        return Err("Structural multigroup analysis requires at least one path.".into());
    }
    let (partitions, excluded_groups) = partition(columns, rows, settings, index)?;
    let p = model.observed;
    let mut groups = Vec::new();
    let mut pooled = Vector::zeros(p);
    let mut group_results = Vec::new();
    for (label, rows) in partitions {
        let (_, cases) = prepare(columns, &rows, spec, settings)?;
        let n = cases.len();
        if n <= p {
            return Err(format!(
                "Group {label} needs more complete observations than indicators."
            ));
        }
        let mean = Vector::from_fn(p, |j, _| cases.iter().map(|row| row[j] / n as f64).sum());
        let data = Matrix::from_fn(n, p, |i, j| cases[i][j] - mean[j]);
        let sample = data.transpose() * data / n as f64;
        pooled += sample.diagonal() * n as f64;
        if !invariance {
            let fit = fit_rows(&model, &cases, None)
                .map_err(|error| format!("Group {label}: {error}"))?;
            group_results.push(json!({"group":label,"n_samples":n,"paths":fit["parameters"].as_array().unwrap().iter().filter(|p| p["kind"]=="path").collect::<Vec<_>>()}));
        }
        groups.push(Group {
            label,
            n,
            dropped: rows.len() - n,
            sample,
            mean,
            log_det: 0.0,
            initial: Vector::zeros(model.terms.len()),
        });
    }
    let total: usize = groups.iter().map(|g| g.n).sum();
    let center = groups[0].mean.clone();
    let scales = pooled.map(|v| (v / total as f64).sqrt());
    if scales.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err("Invalid pooled indicator variances.".into());
    }
    for group in &mut groups {
        group.sample = Matrix::from_fn(p, p, |i, j| group.sample[(i, j)] / scales[i] / scales[j]);
        group.mean = (&group.mean - &center).component_div(&scales);
        group.log_det = spd(&group.sample)
            .ok_or_else(|| format!("Group {} has a singular covariance.", group.label))?
            .1;
        let start = model.start(&group.sample);
        group.initial = minimize(model.optimization, start, |x| {
            model
                .evaluate(x, &group.sample)
                .map(|e| (e.loss, e.gradient))
        })
        .map_err(|error| format!("Group {}: {error}", group.label))?
        .0;
        let fit = model
            .evaluate(&group.initial, &group.sample)
            .ok_or("Invalid group covariance.")?;
        expected_covariance(&fit, group.n)
            .map_err(|error| format!("Group {}: {error}", group.label))?;
    }
    let stages: &[(&str, Stage)] = if invariance {
        &[
            ("Configural", Stage::Configural),
            ("Metric", Stage::Metric),
            ("Scalar", Stage::Scalar),
            ("Strict", Stage::Strict),
        ]
    } else {
        &[
            ("Configural", Stage::Configural),
            ("Equal loadings", Stage::Metric),
            ("Equal loadings and structural paths", Stage::Paths),
        ]
    };
    let mut output = Vec::new();
    let mut previous: Option<JointFit> = None;
    for &(name, stage) in stages {
        let fit =
            fit_joint(&model, &groups, total, stage).map_err(|error| format!("{name}: {error}"))?;
        let change = previous.as_ref().map(|old| {
            let difference = fit.statistic - old.statistic;
            if difference < -0.001 { return Err("A constrained model fit better than its nested reference. Check convergence."); }
            let df = fit.df.checked_sub(old.df).ok_or("The comparison is not nested.")?;
            if df == 0 { return Ok(Value::Null); }
            Ok(json!({"chi_square":difference.max(0.0),"df":df,"p_value":ChiSquared::new(df as f64).unwrap().sf(difference.max(0.0))}))
        }).transpose()?;
        output.push(json!({"stage":name,"chi_square":fit.statistic,"df":fit.df,"iterations":fit.iterations,
            "p_value":ChiSquared::new(fit.df as f64).ok().map(|d|d.sf(fit.statistic)),"comparison":change}));
        previous = Some(fit);
    }
    Ok(
        json!({"algorithm":if invariance {"cbsem_measurement_invariance"}else{"cbsem_mga"},
        "group_column":column,"n_samples":total,"excluded_missing_group":excluded_groups,
        "groups":groups.iter().map(|g|json!({"group":g.label,"n_samples":g.n,"dropped_rows":g.dropped})).collect::<Vec<_>>(),
        "group_paths":group_results,"stages":output,
        "limitations":if invariance {vec!["Normal-theory ML tests for continuous CFA. Metric shares loadings, scalar also shares intercepts, and strict also shares observed residual variances."]}
            else {vec!["The omnibus likelihood-ratio test compares structural paths under equal loadings. Inspect measurement invariance independently before interpreting group differences.","Displayed group paths are from separate unconstrained fits. The omnibus test uses joint constrained fits."]}}),
    )
}

fn fit_joint(
    model: &Model,
    groups: &[Group],
    total: usize,
    stage: Stage,
) -> Result<JointFit, String> {
    let p = model.observed;
    let q = model.markers.len();
    let mut initial = Vec::new();
    let mut shared = vec![None; model.terms.len()];
    let mut mapping = vec![Vec::new(); groups.len()];
    for (g, group) in groups.iter().enumerate() {
        for (i, &term) in model.terms.iter().enumerate() {
            let parameter = if stage.common(term, p) {
                *shared[i].get_or_insert_with(|| {
                    initial.push(groups[0].initial[i]);
                    initial.len() - 1
                })
            } else {
                initial.push(group.initial[i]);
                initial.len() - 1
            };
            mapping[g].push(parameter);
        }
    }
    let cov_params = initial.len();
    if stage.constrained_means() {
        initial.extend(groups[0].mean.iter().copied());
        for group in &groups[1..] {
            initial.extend(
                model
                    .markers
                    .iter()
                    .map(|&(i, _)| group.mean[i] - groups[0].mean[i]),
            );
        }
    }
    let evaluate = |x: &Vector| -> Option<(f64, Vector)> {
        let mut loss = 0.0;
        let mut grad = Vector::zeros(x.len());
        for (g, group) in groups.iter().enumerate() {
            let local = Vector::from_iterator(model.terms.len(), mapping[g].iter().map(|&i| x[i]));
            let covariance = model.evaluate(&local, &group.sample)?;
            let weight = group.n as f64 / total as f64;
            let mut local_grad = covariance.gradient;
            loss += weight * (covariance.loss - group.log_det - p as f64);
            if stage.constrained_means() {
                let intercepts = x.rows(cov_params, p);
                let mean_offset = (g > 0).then(|| cov_params + p + (g - 1) * q);
                let mut lambda = Matrix::zeros(p, q);
                for &(i, j) in &model.markers {
                    lambda[(i, j - p)] = 1.0;
                }
                for (i, &term) in model.terms.iter().enumerate() {
                    if let Term::Arrow(j, k) = term {
                        lambda[(j, k - p)] = local[i];
                    }
                }
                let mut residual = &group.mean - intercepts;
                if let Some(offset) = mean_offset {
                    residual -= &lambda * x.rows(offset, q);
                }
                let score = &covariance.inverse * &residual;
                loss += weight * score.dot(&residual);
                for j in 0..p {
                    grad[cov_params + j] -= 2.0 * weight * score[j];
                }
                if let Some(offset) = mean_offset {
                    let mean_gradient = -2.0 * weight * lambda.transpose() * &score;
                    for k in 0..q {
                        grad[offset + k] += mean_gradient[k];
                    }
                }
                for (i, deriv) in covariance.derivatives.iter().enumerate() {
                    local_grad[i] -= score.dot(&(deriv * &score));
                    if let (Some(offset), Term::Arrow(j, k)) = (mean_offset, model.terms[i]) {
                        local_grad[i] -= 2.0 * score[j] * x[offset + k - p];
                    }
                }
            }
            for (i, &j) in mapping[g].iter().enumerate() {
                grad[j] += weight * local_grad[i];
            }
        }
        (loss.is_finite() && grad.iter().all(|v: &f64| v.is_finite())).then_some((loss, grad))
    };
    let n_parameters = initial.len();
    let (x, loss, iterations) = minimize(model.optimization, Vector::from_vec(initial), evaluate)?;
    if mapping.iter().any(|indices| {
        model
            .terms
            .iter()
            .zip(indices)
            .any(|(term, &i)| matches!(term, Term::Variance(_)) && x[i].exp() < 1e-7)
    }) {
        return Err("A fitted variance reached the boundary.".into());
    }
    let moments = groups.len() * (p * (p + 1) / 2 + if stage.constrained_means() { p } else { 0 });
    let df = moments
        .checked_sub(n_parameters)
        .ok_or("Joint model is underidentified.")?;
    Ok(JointFit {
        statistic: (loss * total as f64).max(0.0),
        df,
        iterations,
    })
}

pub(super) type Partition = Vec<(Value, Vec<Vec<Value>>)>;

pub(super) fn partition(
    columns: &[String],
    rows: &[Vec<Value>],
    settings: &Value,
    index: usize,
) -> Result<(Partition, usize), String> {
    let codes = crate::model::missing_codes(settings)?;
    let mut labels = Vec::new();
    let mut partitions: Vec<Vec<Vec<Value>>> = Vec::new();
    let mut excluded_groups = 0;
    for row in rows {
        if row.len() != columns.len() {
            return Err("Dataset row width differs from columns.".into());
        }
        let value = &row[index];
        if value.is_null()
            || value.as_str().is_some_and(|s| s.trim().is_empty())
            || codes.contains(&crate::model::numeric(value))
        {
            excluded_groups += 1;
            continue;
        }
        if !(value.is_string() || value.is_number() || value.is_boolean()) {
            return Err("Group values must be text, numeric or boolean.".into());
        }
        let group = match labels.iter().position(|v| v == value) {
            Some(i) => i,
            None if labels.len() < 8 => {
                labels.push(value.clone());
                partitions.push(Vec::new());
                labels.len() - 1
            }
            None => {
                return Err(
                    "Choose a categorical group variable with two to eight observed values.".into(),
                )
            }
        };
        partitions[group].push(row.clone());
    }
    if labels.len() < 2 {
        return Err("At least two groups are required.".into());
    }
    Ok((
        labels.into_iter().zip(partitions).collect(),
        excluded_groups,
    ))
}
