use super::*;

struct Basis {
    u: Mat,
    weights: Mat,
}
struct Fit {
    loadings: Mat,
    paths: Mat,
    residual: Mat,
    objective: f64,
}
fn coefficients(model: &Model, z: &Mat, scores: &Mat, targets: &[usize]) -> Result<Fit, String> {
    let q = scores.ncols();
    let p = z.ncols();
    let mut loadings = Mat::zeros(q, p);
    let mut paths = Mat::zeros(q, q);
    for (j, block) in model.blocks.iter().enumerate() {
        for k in block.start..block.end {
            loadings[(j, k)] = scores.column(j).dot(&z.column(k));
        }
    }
    for &j in targets {
        let parents = &model.parents[j];
        let x = Mat::from_fn(z.nrows(), parents.len(), |i, k| scores[(i, parents[k])]);
        let (b, _) = least_squares(&x, &scores.column(j).into_owned())?;
        for (&source, &value) in parents.iter().zip(b.iter()) {
            paths[(source, j)] = value;
        }
    }
    let measurement = z - scores * &loadings;
    let structural = scores - scores * &paths;
    let residual = Mat::from_fn(z.nrows(), p + targets.len(), |i, j| {
        if j < p {
            measurement[(i, j)]
        } else {
            structural[(i, targets[j - p])]
        }
    });
    let objective = residual.norm_squared();
    if !objective.is_finite() {
        return Err("GSCA objective is nonfinite.".into());
    }
    Ok(Fit {
        loadings,
        paths,
        residual,
        objective,
    })
}

pub(super) fn fit(
    model: &Model,
    data: &Mat,
    settings: &Value,
    reference: Option<&Value>,
    report_scores: bool,
) -> Result<Value, String> {
    let expanded =
        !model.interactions.is_empty() || !model.quadratics.is_empty() || !model.copulas.is_empty();
    let stage_one_reference = if expanded {
        reference.map(|v| &v["stage_one"])
    } else {
        reference
    };
    let (stage_one, scores) = fit_linear(model, data, settings, stage_one_reference)?;
    let (mut result, final_scores) = if expanded {
        let mut blocks = model.blocks.clone();
        let mut parents = model.parents.clone();
        let mut additions = Vec::<VecF>::new();
        let mut add = |name: String, target: usize, values: VecF| {
            let mut id = format!("__gsca_term_{}", additions.len());
            while blocks.iter().any(|b| b.id == id || b.items.contains(&id)) {
                id.push('_');
            }
            let start = data.ncols() + additions.len();
            parents[target].push(blocks.len());
            parents.push(Vec::new());
            blocks.push(Block {
                id: id.clone(),
                name: name.clone(),
                items: vec![id],
                item_names: vec![name],
                start,
                end: start + 1,
            });
            additions.push(values);
        };
        let unit = |i: usize| scores.column(i).into_owned() * (data.nrows() as f64).sqrt();
        let name = |i: usize| &model.blocks[i].name;
        for &(a, m, y) in &model.interactions {
            add(
                format!("{} × {}", name(a), name(m)),
                y,
                unit(a).component_mul(&unit(m)),
            );
        }
        for &(a, y) in &model.quadratics {
            add(format!("{}²", name(a)), y, unit(a).map(|x| x * x));
        }
        for &(a, y) in &model.copulas {
            add(
                format!("Gaussian copula · {}", name(a)),
                y,
                copula_scores(&unit(a))?,
            );
        }
        let expanded_data = Mat::from_fn(data.nrows(), data.ncols() + additions.len(), |i, j| {
            if j < data.ncols() {
                data[(i, j)]
            } else {
                additions[j - data.ncols()][i]
            }
        });
        let stage_two = Model {
            blocks,
            parents,
            interactions: vec![],
            quadratics: vec![],
            copulas: vec![],
            data: Mat::zeros(0, 0),
            dropped: 0,
            case_indices: vec![],
            intercept: true,
        };
        let mut stage_settings = settings.clone();
        if let Some(weights) = stage_settings
            .get_mut("initial_weights")
            .and_then(Value::as_object_mut)
        {
            for block in stage_two.blocks.iter().skip(model.blocks.len()) {
                weights.insert(block.items[0].clone(), json!(1.0));
            }
        }
        let (mut fit, final_scores) =
            fit_linear(&stage_two, &expanded_data, &stage_settings, reference)?;
        fit["stage_one"] = json!({"loadings":stage_one["loadings"],"fit":stage_one["fit"],"iterations":stage_one["iterations"]});
        if let Some(notes) = fit["notes"].as_array_mut() {
            notes.push(json!("Nonlinear and copula regressors are generated from stage-one scores and entered as single-indicator blocks in stage two. Bootstrap repeats both stages."));
        }
        (
            fit,
            final_scores.columns(0, model.blocks.len()).into_owned(),
        )
    } else {
        (stage_one, scores)
    };
    if report_scores {
        let n = data.nrows();
        let scale = (n as f64).sqrt();
        result["component_scores"] = json!({
            "names":model.blocks.iter().map(|b|format!("GSCA score · {}",b.name)).collect::<Vec<_>>(),
            "case_indices":model.case_indices,
            "values":(0..n).map(|i|(0..model.blocks.len()).map(|j|scale*final_scores[(i,j)]).collect::<Vec<_>>()).collect::<Vec<_>>()
        });
    }
    Ok(result)
}

fn fit_linear(
    model: &Model,
    data: &Mat,
    settings: &Value,
    reference: Option<&Value>,
) -> Result<(Value, Mat), String> {
    let n = data.nrows();
    let p = data.ncols();
    let q = model.blocks.len();
    let max_iterations = integer(settings, "max_iterations", 3000, 1, 5000)?;
    let tolerance = match settings.get("tolerance") {
        None => 1e-7,
        Some(v) => v
            .as_f64()
            .filter(|v| (1e-12..=1e-4).contains(v))
            .ok_or("Invalid GSCA objective tolerance.")?,
    };
    let mut z = data.clone();
    for mut col in z.column_iter_mut() {
        let mean = col.mean();
        col.add_scalar_mut(-mean);
        let norm = col.norm();
        if !norm.is_finite() || norm <= 0.0 {
            return Err("GSCA requires nonconstant finite indicators.".into());
        }
        col.scale_mut(1.0 / norm);
    }
    let initial = settings.get("initial_weights").filter(|v| !v.is_null());
    if initial.is_some_and(|v| !v.is_object()) {
        return Err("Initial weights must be keyed by indicator ID.".into());
    }
    let targets: Vec<_> = (0..q).filter(|&i| !model.parents[i].is_empty()).collect();
    let mut bases = Vec::new();
    let mut scores = Mat::zeros(n, q);
    for (k, block) in model.blocks.iter().enumerate() {
        let width = block.end - block.start;
        let x = z.columns(block.start, width).into_owned();
        let w = if let Some(values) = initial {
            VecF::from_vec(
                block
                    .items
                    .iter()
                    .map(|id| {
                        values[id]
                            .as_f64()
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| format!("Enter a finite starting weight for '{id}'."))
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            )
        } else {
            VecF::from_element(width, 1.0)
        };
        let start = &x * w;
        if start.norm() <= 1e-12 || !start.norm().is_finite() {
            return Err(format!(
                "Starting weights give '{}' a constant score.",
                block.name
            ));
        }
        scores.set_column(k, &start.normalize());
        let decomposition = x.svd(true, true);
        let rank = decomposition
            .singular_values
            .iter()
            .take_while(|v| **v > decomposition.singular_values[0] * 1e-10)
            .count();
        if rank < width {
            return Err(format!(
                "'{}' has linearly dependent indicators.",
                block.name
            ));
        }
        let u = decomposition
            .u
            .ok_or("Missing left singular vectors.")?
            .columns(0, rank)
            .into_owned();
        let vt = decomposition
            .v_t
            .ok_or("Missing right singular vectors.")?
            .rows(0, rank)
            .into_owned();
        let weights = vt.transpose()
            * Mat::from_diagonal(&decomposition.singular_values.rows(0, rank).map(|v| 1.0 / v));
        bases.push(Basis { u, weights });
    }
    let mut fit = coefficients(model, &z, &scores, &targets)?;
    let mut iteration = 0;
    let mut converged = false;
    for step in 1..=max_iterations {
        let before = fit.objective;
        for (j, basis) in bases.iter().enumerate() {
            // The squared norm of a unit-length score times its coefficient row
            // is constant. Optimize the remaining linear term in the block span.
            let a = VecF::from_iterator(
                p + targets.len(),
                (0..p).map(|k| -fit.loadings[(j, k)]).chain(
                    targets
                        .iter()
                        .map(|&k| f64::from(j == k) - fit.paths[(j, k)]),
                ),
            );
            let current = scores.column(j).into_owned();
            let gradient = basis.u.transpose() * (&fit.residual * &a - a.norm_squared() * &current);
            let norm = gradient.norm();
            if norm <= 1e-13 {
                continue;
            }
            let next = -&basis.u * (gradient / norm);
            fit.residual += (&next - &current) * a.transpose();
            scores.set_column(j, &next);
        }
        fit = coefficients(model, &z, &scores, &targets)?;
        iteration = step;
        let change = before - fit.objective;
        if change < -1e-10 * (1.0 + before) {
            return Err("GSCA objective increased during optimization.".into());
        }
        if change <= tolerance {
            converged = true;
            break;
        }
    }
    if !converged {
        return Err(format!(
            "GSCA did not converge in {max_iterations} iterations."
        ));
    }
    for (j, block) in model.blocks.iter().enumerate() {
        let loadings = fit
            .loadings
            .row(j)
            .columns(block.start, block.end - block.start)
            .into_owned();
        let anchor = if block.items.len() == 1 {
            loadings[0]
        } else if let Some(prior) = reference {
            let prior = prior["loadings"][&block.id]
                .as_object()
                .ok_or("Missing bootstrap sign reference.")?;
            block
                .items
                .iter()
                .enumerate()
                .map(|(i, id)| loadings[i] * prior[id].as_f64().unwrap_or(0.0))
                .sum()
        } else {
            let pivot = (0..loadings.len())
                .max_by(|&a, &b| loadings[a].abs().total_cmp(&loadings[b].abs()))
                .unwrap();
            loadings[pivot]
        };
        if anchor < 0.0 {
            scores.column_mut(j).scale_mut(-1.0);
        }
    }
    fit = coefficients(model, &z, &scores, &targets)?;
    let measure_error = fit.residual.columns(0, p).norm_squared();
    let struct_error = fit.residual.columns(p, targets.len()).norm_squared();
    let overall_objective = fit.objective + (q - targets.len()) as f64;
    let fit_value = 1.0 - overall_objective / (p + q) as f64;
    let modeled_fit = 1.0 - fit.objective / (p + targets.len()) as f64;
    let mut parameters = Vec::new();
    let mut weights = serde_json::Map::new();
    let mut loadings = serde_json::Map::new();
    let mut paths = serde_json::Map::new();
    let mut r2 = serde_json::Map::new();
    let mut equations = Vec::new();
    for (j, block) in model.blocks.iter().enumerate() {
        let w = &bases[j].weights * (bases[j].u.transpose() * scores.column(j));
        let mut block_weights = serde_json::Map::new();
        let mut block_loadings = serde_json::Map::new();
        for (k, item) in block.items.iter().enumerate() {
            let loading = fit.loadings[(j, block.start + k)];
            block_weights.insert(item.clone(), json!(w[k]));
            block_loadings.insert(item.clone(), json!(loading));
            parameters
                .push(json!({"target":block.name,"term":block.item_names[k],"kind":"weight","estimate":w[k]}));
            parameters
                .push(json!({"target":block.name,"term":block.item_names[k],"kind":"loading","estimate":loading}));
        }
        weights.insert(block.id.clone(), Value::Object(block_weights));
        loadings.insert(block.id.clone(), Value::Object(block_loadings));
        if let Some(k) = targets.iter().position(|&i| i == j) {
            let mut incoming = serde_json::Map::new();
            for &source in &model.parents[j] {
                let src = &model.blocks[source];
                let value = fit.paths[(source, j)];
                parameters.push(
                    json!({"target":block.name,"term":src.name,"kind":"path","estimate":value}),
                );
                incoming.insert(src.id.clone(), json!(value));
            }
            paths.insert(block.id.clone(), Value::Object(incoming));
            let explained = 1.0 - fit.residual.column(p + k).norm_squared();
            r2.insert(block.id.clone(), json!(explained));
            equations.push(json!({"outcome":block.name,"r_squared":explained}));
        }
    }
    let nonzero = parameters
        .iter()
        .filter(|parameter| {
            parameter["estimate"]
                .as_f64()
                .is_some_and(|v| v.abs() > 1e-10)
        })
        .count();
    let indicator_cells = n as f64 * p as f64;
    let adjusted = (indicator_cells > nonzero as f64)
        .then(|| 1.0 - (1.0 - fit_value) * indicator_cells / (indicator_cells - nonzero as f64));
    let identity = Mat::identity(q, q);
    let total = (&identity - &fit.paths)
        .try_inverse()
        .ok_or("GSCA path system is singular.")?
        - identity;
    let mut effects = Vec::new();
    for source in 0..q {
        for target in 0..q {
            if total[(source, target)] != 0.0 || fit.paths[(source, target)] != 0.0 {
                effects.push(json!({"source":model.blocks[source].name,"target":model.blocks[target].name,
                "direct":fit.paths[(source,target)],"indirect":total[(source,target)]-fit.paths[(source,target)],
                "total":total[(source,target)]}));
            }
        }
    }
    Ok((
        json!({"algorithm":"gsca","iterations":iteration,"converged":true,
        "fit":{"fit":fit_value,"afit":adjusted,"fit_measurement":1.0-measure_error/p as f64,
            "fit_structural": (targets.len() as f64-struct_error)/q as f64,
            "modeled_fit":modeled_fit,"objective":overall_objective,"modeled_objective":fit.objective,"modeled_responses":p+targets.len()},
        "parameters":parameters,"equations":equations,"effects":effects,"loadings":loadings,"weights":weights,
        "diagram":{"structural":{"path_coefficients":paths,"r_squared":r2},"measurement":{"outer_loadings":loadings}},
        "notes":["Standardized reflective components. FIT and FITs include all components. Endogenous-equation fit is also shown separately."]}),
        scores,
    ))
}
