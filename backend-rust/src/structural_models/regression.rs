use super::*;
use statrs::distribution::{ChiSquared, FisherSnedecor, StudentsT};

pub(super) fn fit(
    kind: &str,
    model: &Model,
    data: &Mat,
    settings: &Value,
    reference: Option<&Value>,
    report_cases: bool,
) -> Result<Value, String> {
    let path = kind.starts_with("path");
    let logistic = kind == "logistic-regression";
    let metric = settings["metric"]
        .as_str()
        .unwrap_or(if path { "centered" } else { "raw" });
    if !matches!(metric, "raw" | "centered" | "standardized") || (logistic && metric != "raw") {
        return Err("Select a supported scale for this estimator.".into());
    }
    let intercept = path || settings["intercept"].as_bool().unwrap_or(model.intercept);
    let n = data.nrows();
    let q = model.blocks.len();
    let mut scores = Mat::from_fn(n, q, |i, j| {
        let block = &model.blocks[j];
        (block.start..block.end)
            .map(|k| data[(i, k)] / block.items.len() as f64)
            .sum()
    });
    let raw_scores = (!model.interactions.is_empty()).then(|| scores.clone());
    let mut means = VecF::zeros(q);
    let mut scales = VecF::from_element(q, 1.0);
    if metric != "raw" {
        for (i, mut col) in scores.column_iter_mut().enumerate() {
            let mean = col.mean();
            col.add_scalar_mut(-mean);
            means[i] = mean;
            if metric == "standardized" {
                let sd = col.norm() / (n as f64 - 1.0).sqrt();
                if sd > 0.0 {
                    col.scale_mut(1.0 / sd);
                    scales[i] = sd;
                }
            }
        }
    }
    let mut probes = serde_json::Map::new();
    if let Some(raw) = &raw_scores {
        for &(_, moderator, _) in &model.interactions {
            let key = &model.blocks[moderator].id;
            probes.entry(key.clone()).or_insert_with(|| {
                if let Some(reference) = reference {
                    return reference["moderator_probes"][key].clone();
                }
                let col = raw.column(moderator);
                let min = col.min();
                let max = col.max();
                let mean = col.mean();
                let sd = col.map(|v| v - mean).norm() / (n as f64 - 1.0).sqrt();
                if col.iter().all(|v| *v == min || *v == max) {
                    json!([min, max])
                } else {
                    json!([mean - sd, mean, mean + sd])
                }
            });
        }
    }
    let mut moderation_coefficients = Vec::new();
    let mut parameters = Vec::new();
    let mut summaries = Vec::new();
    let mut edges = Mat::zeros(q, q);
    let mut graph_paths = serde_json::Map::new();
    let mut graph_r2 = serde_json::Map::new();
    let mut conditional = Vec::new();
    let mut case_results = Vec::new();
    for (target, parents) in model
        .parents
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.is_empty())
    {
        let interactions: Vec<_> = model
            .interactions
            .iter()
            .filter(|t| t.2 == target)
            .collect();
        let quadratics: Vec<_> = model.quadratics.iter().filter(|t| t.1 == target).collect();
        let names = &model.blocks;
        let mut design = Vec::new();
        let mut terms = Vec::new();
        if intercept {
            design.push(VecF::from_element(n, 1.0));
            terms.push(("Intercept".to_owned(), None));
        }
        for &parent in parents {
            design.push(scores.column(parent).into_owned());
            terms.push((names[parent].name.clone(), Some(parent)));
        }
        for &&(a, b, _) in &interactions {
            design.push(scores.column(a).component_mul(&scores.column(b)));
            terms.push((format!("{} × {}", names[a].name, names[b].name), None));
        }
        for &&(a, _) in &quadratics {
            design.push(scores.column(a).map(|v| v * v));
            terms.push((format!("{}²", names[a].name), None));
        }
        for &(source, _) in model.copulas.iter().filter(|entry| entry.1 == target) {
            design.push(copula_scores(&scores.column(source).into_owned())?);
            terms.push((format!("Gaussian copula · {}", names[source].name), None));
        }
        let k = design.len();
        if n <= k {
            return Err(format!(
                "'{}' needs more complete cases than coefficients.",
                names[target].name
            ));
        }
        let scaling = VecF::from_iterator(k, design.iter().map(|v| v.norm() / (n as f64).sqrt()));
        if scaling.iter().any(|v| !v.is_finite() || *v == 0.0) {
            return Err("A model predictor has no usable variance.".into());
        }
        let x = Mat::from_fn(n, k, |i, j| design[j][i] / scaling[j]);
        let y = scores.column(target).into_owned();
        let df = (n - k) as f64;
        let (scaled, variance, summary) = if logistic {
            logistic_fit(&x, &y, intercept)?
        } else {
            let (coefficients, bread) = least_squares(&x, &y)?;
            let residual = &y - &x * &coefficients;
            let sse = residual.norm_squared();
            let mean = y.mean();
            let baseline = if intercept {
                y.map(|v| v - mean).norm_squared()
            } else {
                y.norm_squared()
            };
            if y.map(|v| v - mean).norm_squared() <= 0.0
                || !sse.is_finite()
                || !baseline.is_finite()
            {
                return Err("The dependent variable must have positive finite variance.".into());
            }
            let nr = k - usize::from(intercept);
            let r2 = 1.0 - sse / baseline;
            let f_stat = (sse > 0.0).then(|| (baseline - sse).max(0.0) / nr as f64 / (sse / df));
            let p = f_stat.and_then(|f| FisherSnedecor::new(nr as f64, df).ok().map(|d| d.sf(f)));
            graph_r2.insert(names[target].id.clone(), json!(r2));
            (
                coefficients,
                bread * (sse / df),
                json!({"r_squared":r2,"adjusted_r_squared":1.0-(sse/df)/(baseline/(n-usize::from(intercept)) as f64),
                "sse":sse,"rmse":(sse/n as f64).sqrt(),"residual_standard_error":(sse/df).sqrt(),
                "f":f_stat,"model_p_value":p,"df_model":nr,"df_residual":df}),
            )
        };
        if report_cases && !path {
            let predicted = &x * &scaled;
            for i in 0..n {
                let value = if logistic {
                    sigmoid(predicted[i])
                } else {
                    predicted[i]
                };
                case_results.push(json!({"case":model.case_indices[i],"observed":y[i],"fitted":value,"residual":y[i]-value}));
            }
        }
        let b = scaled.component_div(&scaling);
        let v = Mat::from_fn(k, k, |i, j| variance[(i, j)] / scaling[i] / scaling[j]);
        let t = StudentsT::new(0.0, 1.0, df).map_err(|e| e.to_string())?;
        let normal = Normal::standard();
        let critical = if logistic {
            normal.inverse_cdf(0.975)
        } else {
            t.inverse_cdf(0.975)
        };
        let mut incoming = serde_json::Map::new();
        for (i, (term, source)) in terms.iter().enumerate() {
            let se = v[(i, i)].sqrt();
            let statistic = (se > 0.0).then(|| b[i] / se);
            let p = statistic.map(|z| {
                2.0 * if logistic {
                    normal.sf(z.abs())
                } else {
                    t.sf(z.abs())
                }
            });
            let standardized = source.filter(|_| !logistic).map(|source| {
                let x = scores.column(source);
                b[i] * x.map(|v| v - x.mean()).norm() / y.map(|v| v - y.mean()).norm()
            });
            let mut parameter = json!({"term":term,"target":names[target].name,"target_id":names[target].id,
                "source_id":source.map(|j|&names[j].id),"estimate":b[i],"standardized":standardized,
                "standard_error":se,"statistic":statistic,"p_value":p,"ci_lower":b[i]-critical*se,"ci_upper":b[i]+critical*se});
            if logistic {
                parameter["odds_ratio"] = json!(b[i].exp());
                parameter["odds_ratio_lower"] = json!((b[i] - critical * se).exp());
                parameter["odds_ratio_upper"] = json!((b[i] + critical * se).exp());
            }
            if !logistic && source.is_some() && intercept {
                let sum_sq = design[i].map(|v| v - design[i].mean()).norm_squared();
                let sigma2 = summary["sse"].as_f64().unwrap_or(0.0) / df;
                if sigma2 > 0.0 {
                    parameter["vif"] = json!(v[(i, i)] * sum_sq / sigma2);
                }
            }
            parameters.push(parameter);
            if let Some(j) = source {
                edges[(target, *j)] = b[i];
                incoming.insert(names[*j].id.clone(), json!(b[i]));
            }
        }
        for (idx, &&(a, moderator, _)) in interactions.iter().enumerate() {
            let a_index = parents.iter().position(|v| *v == a).unwrap() + usize::from(intercept);
            let term_index = parents.len() + usize::from(intercept) + idx;
            moderation_coefficients.push((a, moderator, target, b[term_index]));
            for raw_level in probes[&names[moderator].id]
                .as_array()
                .ok_or("Missing moderator probe values.")?
                .iter()
                .filter_map(Value::as_f64)
            {
                let level = (raw_level - means[moderator]) / scales[moderator];
                let slope = b[a_index] + level * b[term_index];
                let se = (v[(a_index, a_index)]
                    + 2.0 * level * v[(a_index, term_index)]
                    + level * level * v[(term_index, term_index)])
                    .max(0.0)
                    .sqrt();
                conditional.push(json!({"source":names[a].name,"target":names[target].name,"moderator":names[moderator].name,
                    "level":raw_level,"model_scale_level":level,"estimate":slope,"standard_error":se,"ci_lower":slope-critical*se,"ci_upper":slope+critical*se}));
            }
        }
        graph_paths.insert(names[target].id.clone(), Value::Object(incoming));
        let mut summary = summary;
        summary["outcome"] = json!(names[target].name);
        summaries.push(summary);
    }
    let mut effects = Vec::new();
    let mut conditional_indirect = Vec::new();
    if path {
        let identity = Mat::identity(q, q);
        let total = (&identity - &edges)
            .try_inverse()
            .ok_or("Path system is singular.")?
            - &identity;
        for i in 0..q {
            for j in 0..q {
                let indirect = total[(i, j)] - edges[(i, j)];
                if (i != j) && (total[(i, j)] != 0.0 || edges[(i, j)] != 0.0) {
                    effects.push(
                        json!({"source":model.blocks[j].name,"target":model.blocks[i].name,
                    "direct":edges[(i,j)],"indirect":indirect,"total":total[(i,j)]}),
                    );
                }
            }
        }
        let mut reachable = vec![vec![false; q]; q];
        for (target, parents) in model.parents.iter().enumerate() {
            for &parent in parents {
                reachable[parent][target] = true;
            }
        }
        for k in 0..q {
            for i in 0..q {
                for j in 0..q {
                    reachable[i][j] |= reachable[i][k] && reachable[k][j];
                }
            }
        }
        for i in 0..q {
            for j in 0..q {
                if model.parents[j].iter().any(|&via| reachable[i][via]) {
                    parameters.push(
                        json!({"term":model.blocks[i].name,"target":model.blocks[j].name,
                    "kind":"total_indirect","estimate":total[(j,i)]-edges[(j,i)]}),
                    );
                }
            }
        }
        for (moderator, block) in model.blocks.iter().enumerate() {
            let Some(levels) = probes.get(&block.id).and_then(Value::as_array) else {
                continue;
            };
            let mut fixed_reach = vec![vec![false; q]; q];
            for (target, parents) in model.parents.iter().enumerate() {
                for &source in parents {
                    if target != moderator && source != moderator {
                        fixed_reach[source][target] = true;
                    }
                }
            }
            for k in 0..q {
                for i in 0..q {
                    for j in 0..q {
                        fixed_reach[i][j] |= fixed_reach[i][k] && fixed_reach[k][j];
                    }
                }
            }
            let terms: Vec<_> = moderation_coefficients
                .iter()
                .filter_map(|&(a, m, target, coefficient)| {
                    if m == moderator && target != moderator {
                        Some((a, target, coefficient))
                    } else if a == moderator && target != moderator {
                        Some((m, target, coefficient))
                    } else {
                        None
                    }
                })
                .collect();
            for raw_level in levels.iter().filter_map(Value::as_f64) {
                let level = (raw_level - means[moderator]) / scales[moderator];
                let mut conditional_edges = edges.clone();
                conditional_edges.row_mut(moderator).fill(0.0);
                conditional_edges.column_mut(moderator).fill(0.0);
                for &(a, target, b) in &terms {
                    conditional_edges[(target, a)] += level * b;
                }
                let indirect = (&identity - &conditional_edges)
                    .try_inverse()
                    .ok_or("Conditional path system is singular.")?
                    - &identity
                    - &conditional_edges;
                for i in 0..q {
                    for j in 0..q {
                        if !terms.iter().any(|&(a, target, _)| {
                            (i == a && fixed_reach[target][j])
                                || (j == target && fixed_reach[i][a])
                                || (fixed_reach[i][a] && fixed_reach[target][j])
                        }) {
                            continue;
                        }
                        let parameter = json!({"term":model.blocks[i].name,"target":model.blocks[j].name,
                        "kind":"conditional_indirect","moderator":block.name,"level":raw_level,"estimate":indirect[(j,i)]});
                        conditional_indirect.push(parameter.clone());
                        parameters.push(parameter);
                    }
                }
            }
        }
    }
    Ok(
        json!({"algorithm":if path {"path_analysis"} else if logistic {"logistic_regression"} else {"linear_regression"},
        "metric":metric,"intercept":intercept,"parameters":parameters,"equations":summaries,"effects":effects,"conditional_effects":conditional,"conditional_indirect_effects":conditional_indirect,"moderator_probes":probes,"case_results":case_results,
        "diagram":{"structural":{"path_coefficients":graph_paths,"r_squared":graph_r2}},
        "notes": notes(model)}),
    )
}

fn notes(model: &Model) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if !model.interactions.is_empty() || !model.quadratics.is_empty() {
        notes.push("Linear effect decomposition uses zero on the selected data scale. Conditional indirect effects hold the named moderator fixed and other moderators and quadratic derivatives at their zero reference.");
    }
    if !model.copulas.is_empty() {
        notes.push("Copula terms use the F4 empirical rank normal transform. Use continuous, nonnormal predictors. Prefer case-bootstrap intervals for inference with generated regressors.");
    }
    notes
}

fn sigmoid(v: f64) -> f64 {
    if v >= 0.0 {
        1.0 / (1.0 + (-v).exp())
    } else {
        v.exp() / (1.0 + v.exp())
    }
}

fn logistic_fit(x: &Mat, y: &VecF, intercept: bool) -> Result<(VecF, Mat, Value), String> {
    if y.iter().any(|v| *v != 0.0 && *v != 1.0) || !(0.0 < y.mean() && y.mean() < 1.0) {
        return Err("Logistic regression needs both outcome classes, coded 0 and 1.".into());
    }
    least_squares(x, y)?;
    let ll = |eta: &VecF| {
        eta.iter()
            .zip(y)
            .map(|(&e, &v)| {
                let signed = if v == 1.0 { -e } else { e };
                -signed.max(0.0) - (-signed.abs()).exp().ln_1p()
            })
            .sum::<f64>()
    };
    let k = x.ncols();
    let mut b = VecF::zeros(k);
    if intercept {
        b[0] = (y.mean() / (1.0 - y.mean())).ln();
    }
    for iteration in 0..1000 {
        let eta = x * &b;
        let pr = eta.map(sigmoid);
        let weights = eta.map(|v| {
            let u = (-v.abs()).exp();
            u / (1.0 + u).powi(2)
        });
        let grad = x.transpose() * (y - &pr);
        let info = x.transpose() * Mat::from_fn(x.nrows(), k, |i, j| weights[i] * x[(i, j)]);
        let eigen = info.clone().symmetric_eigen().eigenvalues;
        if eigen.min() <= 1e-10 * eigen.max()
            || eigen.min() < 1e-8
            || eta.amax() > 500.0
            || eta
                .iter()
                .zip(y.iter())
                .all(|(&e, &v)| if v == 1.0 { e > 0.0 } else { e < 0.0 })
        {
            return Err("Logistic estimates are unstable or the classes are separated.".into());
        }
        let fac = info
            .cholesky()
            .ok_or("Logistic information matrix is singular.")?;
        let step = fac.solve(&grad);
        let value = ll(&eta);
        if grad.amax() < 1e-8 && step.amax() < 1e-6 {
            let mean = y.mean();
            let null = if intercept {
                (y.len() as f64) * (mean * mean.ln() + (1.0 - mean) * (1.0 - mean).ln())
            } else {
                -(y.len() as f64) * 2.0_f64.ln()
            };
            let lr = (2.0 * (value - null)).max(0.0);
            let df = k - usize::from(intercept);
            return Ok((
                b,
                fac.inverse(),
                json!({"log_likelihood":value,"null_log_likelihood":null,"deviance":-2.0*value,
                "aic":2.0*k as f64-2.0*value,"bic":(y.len() as f64).ln()*k as f64-2.0*value,
                "mcfadden_r_squared":1.0-value/null,"likelihood_ratio":lr,"df_model":df,
                "model_p_value":ChiSquared::new(df as f64).ok().map(|d|d.sf(lr)),
                "accuracy":pr.iter().zip(y).filter(|(p,y)|(**p>=0.5)==(**y==1.0)).count() as f64/y.len() as f64,
                "iterations":iteration}),
            ));
        }
        let mut scale = 1.0;
        loop {
            let candidate = &b + scale * &step;
            let next = ll(&(x * &candidate));
            if next.is_finite() && next >= value - 1e-12 {
                b = candidate;
                break;
            }
            scale *= 0.5;
            if scale < 1e-12 {
                return Err("Logistic optimizer could not improve the likelihood.".into());
            }
        }
    }
    Err("Logistic regression did not converge.".into())
}

// Integrate the clipped CR-FDH fitted line over the unit square exactly.
fn frontier(x: &[f64], y: &[f64]) -> Result<(Vec<f64>, Vec<f64>, f64, f64, f64, f64), String> {
    let (px, py, _, ce) = crate::nca::ceiling(x, y)?;
    let count = px.len() as f64;
    let xm = px.iter().sum::<f64>() / count;
    let ym = py.iter().sum::<f64>() / count;
    let sq = px.iter().map(|v| (v - xm).powi(2)).sum::<f64>();
    let slope = if sq > 0.0 {
        px.iter()
            .zip(&py)
            .map(|(x, y)| (x - xm) * (y - ym))
            .sum::<f64>()
            / sq
    } else {
        0.0
    };
    let intercept = ym - slope * xm;
    let mut cut = vec![0.0, 1.0];
    if slope > 0.0 {
        cut.extend(
            [-intercept / slope, (1.0 - intercept) / slope]
                .into_iter()
                .filter(|v| *v > 0.0 && *v < 1.0),
        );
    }
    cut.sort_by(f64::total_cmp);
    let value = |x: f64| (intercept + slope * x).clamp(0.0, 1.0);
    let integral = cut
        .windows(2)
        .map(|a| (a[1] - a[0]) * (value(a[0]) + value(a[1])) / 2.0)
        .sum::<f64>();
    Ok((
        px,
        py,
        ce,
        (1.0 - integral).clamp(0.0, 1.0),
        slope,
        intercept,
    ))
}

pub(super) fn nca(model: &Model, permutation: bool, options: &Value) -> Result<Value, String> {
    let seed = integer(options, "seed", 42, 0, u64::MAX)?;
    let repetitions = if permutation {
        integer(options, "samples", 500, 100, 10000)?
    } else {
        0
    };
    let levels = integer(options, "levels", 10, 2, 100)?;
    let mut rng = crate::rng::Pcg64::from_optional_seed(Some(seed))?;
    let (target, parents) = model
        .parents
        .iter()
        .enumerate()
        .find(|(_, p)| !p.is_empty())
        .ok_or("Choose a regression outcome.")?;
    let unit = |column: usize| {
        let v = model.data.column(column);
        let min = v.min();
        let width = v.max() - min;
        if !width.is_finite() || width <= 0.0 {
            return Err("NCA requires a positive finite range for each variable.".to_owned());
        }
        Ok((
            v.iter().map(|x| (x - min) / width).collect::<Vec<_>>(),
            min,
            width,
        ))
    };
    let (y, ymin, ywidth) = unit(model.blocks[target].start)?;
    let mut results = Vec::new();
    for &parent in parents {
        let (x, xmin, xwidth) = unit(model.blocks[parent].start)?;
        let (px, py, ce, cr, slope, intercept) = frontier(&x, &y)?;
        let original_slope = slope * ywidth / xwidth;
        let original_intercept = ymin + ywidth * intercept - original_slope * xmin;
        let accuracy = x
            .iter()
            .zip(&y)
            .filter(|&(x, y)| *y <= intercept + slope * x + 1e-10)
            .count() as f64
            / y.len() as f64;
        let bottleneck:Vec<_>=(0..=levels).map(|level| {
            let at=level as f64/levels as f64;
            let ce_required=if at==0.0 {Some(0.0)}else{px.iter().zip(&py).find(|(_,y)|**y>=at).map(|(x,_)|*x)};
            let cr_required=if at<=intercept || at==0.0 {Some(0.0)}
                else if slope>0.0 && at<=intercept+slope {Some((at-intercept)/slope)} else {None};
            json!({"outcome_level_pct":100.0*at,"outcome_value":ymin+ywidth*at,
                "ce_required_predictor_pct":ce_required.map(|v|100.0*v),"cr_required_predictor_pct":cr_required.map(|v|100.0*v)})
        }).collect();
        let mut exceed = 0;
        let mut exceed_cr = 0;
        for _ in 0..repetitions {
            let shuffled: Vec<_> = rng.permutation(y.len()).into_iter().map(|i| y[i]).collect();
            let (_, _, null_ce, null_cr, _, _) = frontier(&x, &shuffled)?;
            if null_ce + 1e-12 >= ce {
                exceed += 1;
            }
            if null_cr + 1e-12 >= cr {
                exceed_cr += 1;
            }
        }
        results.push(
            json!({"predictor":model.blocks[parent].name,"outcome":model.blocks[target].name,
            "effect_size_d":ce,"cr_effect_size_d":cr,"ce_accuracy":1.0,"cr_accuracy":accuracy,
            "slope":original_slope,"intercept":original_intercept,"bottleneck_table":bottleneck,
            "ce_p_value":permutation.then(||(exceed+1) as f64/(repetitions+1) as f64),
            "cr_p_value":permutation.then(||(exceed_cr+1) as f64/(repetitions+1) as f64)}),
        );
    }
    Ok(
        json!({"algorithm":if permutation {"regression_nca_permutation"}else{"regression_nca"},
        "relationships":results,"permutations":repetitions,"seed":seed}),
    )
}
