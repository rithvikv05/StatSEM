use super::{chi_square_tail, inference};
use serde_json::{Value, json};
use statrs::distribution::{ContinuousCDF, FisherSnedecor, Normal};

const MAX_SAMPLE: usize = 1_000_000;

pub(super) fn supports(test: &str) -> bool {
    matches!(
        test,
        "cbsem"
            | "pls_sem"
            | "ancova"
            | "manova"
            | "mancova"
            | "manova_special"
            | "manova_between"
            | "manova_within"
            | "manova_interaction"
    )
}

fn count(body: &Value, key: &str, label: &str, min: usize, max: usize) -> Result<usize, String> {
    body[key]
        .as_u64()
        .and_then(|value| usize::try_from(value).ok())
        .filter(|value| (min..=max).contains(value))
        .ok_or_else(|| format!("{label} must be a whole number between {min} and {max}"))
}

fn required(body: &Value, key: &str, label: &str) -> Result<f64, String> {
    body[key]
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("Enter a valid {label}"))
}

fn chi_critical(df: f64, noncentrality: f64, alpha: f64) -> Result<f64, String> {
    if noncentrality == 0.0 {
        return super::chi_square_critical(df, alpha);
    }
    let mut low = 0.0;
    let mut high = df + noncentrality + 1.0;
    while chi_square_tail(high, df, noncentrality)? > alpha {
        high *= 2.0;
    }
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if mid == low || mid == high {
            break;
        }
        if chi_square_tail(mid, df, noncentrality)? > alpha {
            low = mid;
        } else {
            high = mid;
        }
    }
    Ok(high)
}

struct Point {
    power: f64,
    noncentrality: f64,
    null_noncentrality: Option<f64>,
    critical: f64,
    df1: Option<f64>,
    df2: Option<f64>,
}

pub(super) fn plan(body: &Value, test: &str) -> Result<Value, String> {
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let inverse_alpha = matches!(mode, "criterion" | "compromise");
    let mut alpha = if inverse_alpha || body["alpha"].is_null() {
        0.05
    } else {
        required(body, "alpha", "significance level")?
    };
    let target = if body["power"].is_null() {
        0.8
    } else {
        required(body, "power", "target power")?
    };
    if !(1e-9..0.5).contains(&alpha)
        || target <= 0.0
        || target >= 1.0
        || (mode == "a_priori" && target <= alpha)
    {
        return Err("Alpha must be at least 0.000000001 and below 0.5. Target power must exceed alpha and be below 1".into());
    }

    let statistic = body["manova_statistic"].as_str().unwrap_or("wilks");
    let algorithm = body["manova_algorithm"].as_str().unwrap_or("os");
    let mut transform = (1.0, 1.0);
    let (groups, minimum, critical_key, method, assumptions, mut effect, evaluate): (
        usize,
        usize,
        &str,
        &str,
        &str,
        f64,
        Box<dyn Fn(usize, f64, f64) -> Result<Point, String>>,
    ) = match test {
        "cbsem" => {
            let df = count(
                body,
                "degrees_of_freedom",
                "Model degrees of freedom",
                1,
                10_000,
            )? as f64;
            let null = required(body, "null_rmsea", "null RMSEA")?;
            let alternative = required(body, "alternative_rmsea", "alternative RMSEA")?;
            if null < 0.0 || alternative <= null || alternative > 1.0 {
                return Err("RMSEA must satisfy 0 ≤ null RMSEA < alternative RMSEA ≤ 1".into());
            }
            let evaluate = move |n: usize, alpha: f64, _: f64| {
                let scale = (n - 1) as f64 * df;
                let null_noncentrality = scale * null.powi(2);
                let noncentrality = scale * alternative.powi(2);
                let critical = chi_critical(df, null_noncentrality, alpha)?;
                Ok(Point {
                    power: chi_square_tail(critical, df, noncentrality)?,
                    noncentrality,
                    null_noncentrality: Some(null_noncentrality),
                    critical,
                    df1: Some(df),
                    df2: None,
                })
            };
            (
                1,
                2,
                "critical_chi_square",
                "RMSEA close-fit test",
                "Asymptotic global model-fit power for the specified model degrees of freedom. Check model identification and estimation requirements separately.",
                alternative,
                Box::new(evaluate),
            )
        }
        "pls_sem" => {
            let effect = required(
                body,
                "effect_size",
                "minimum absolute standardized path coefficient",
            )?;
            if effect <= 0.0 || effect > 10.0 {
                return Err("Absolute standardized path coefficient must be greater than zero and at most 10".into());
            }
            let normal = Normal::standard();
            let critical = normal.inverse_cdf(1.0 - alpha);
            let evaluate = move |n: usize, _: f64, _: f64| {
                let noncentrality = effect * (n as f64).sqrt();
                Ok(Point {
                    power: normal.cdf(noncentrality - critical),
                    noncentrality,
                    null_noncentrality: None,
                    critical,
                    df1: None,
                    df2: None,
                })
            };
            (
                1,
                2,
                "critical_z",
                "Inverse square root method",
                "Approximate power for a prespecified direction at the smallest path of interest. Model-specific or bootstrap power can differ.",
                effect,
                Box::new(evaluate),
            )
        }
        _ => {
            let groups = count(
                body,
                "groups",
                "Groups",
                if test == "manova_within" { 1 } else { 2 },
                50,
            )?;
            let covariates = if test.starts_with("manova") {
                0
            } else {
                count(body, "covariates", "Covariates", 1, 50)?
            };
            let multivariate = test != "ancova";
            let repeated = matches!(
                test,
                "manova_within" | "manova_between" | "manova_interaction"
            );
            let measurements = if repeated {
                count(body, "measurements", "Repeated occasions", 2, 30)?
            } else {
                1
            };
            let outcomes = if multivariate {
                let variables = count(
                    body,
                    "outcomes",
                    "Outcomes",
                    if repeated { 1 } else { 2 },
                    30,
                )?;
                if matches!(test, "manova_within" | "manova_interaction") {
                    variables * (measurements - 1)
                } else {
                    variables
                }
            } else {
                1
            };
            let rank = groups + covariates;
            let a = outcomes as f64;
            let c = match test {
                "manova_special" => count(body, "degrees_of_freedom", "Effect df", 1, groups - 1)?,
                "manova_within" => 1,
                _ => groups - 1,
            } as f64;
            let df1 = a * c;
            let scale = if a > 1.0 && c > 1.0 {
                ((df1.powi(2) - 4.0) / (a.powi(2) + c.powi(2) - 5.0)).sqrt()
            } else {
                1.0
            };
            let root_count = a.min(c);
            transform = (scale, root_count);
            if multivariate
                && (!matches!(statistic, "wilks" | "pillai" | "hlt1" | "hlt2")
                    || !matches!(algorithm, "os" | "mp"))
            {
                return Err("Choose a supported multivariate statistic and approximation".into());
            }
            let effect = if mode == "sensitivity" {
                0.0
            } else if multivariate {
                if statistic == "wilks" {
                    let wilks = required(body, "wilks_lambda", "population Wilks’ lambda")?;
                    if wilks <= 0.0 || wilks >= 1.0 {
                        return Err("Population Wilks’ lambda must be between zero and one".into());
                    }
                    (-wilks.ln() / scale).exp_m1()
                } else {
                    let trace = required(body, "population_trace", "population trace")?;
                    if trace <= 0.0 || (statistic == "pillai" && trace >= root_count) {
                        return Err("Use a positive trace. Pillai’s trace must be below the number of roots".into());
                    }
                    if statistic == "pillai" {
                        trace / (root_count - trace)
                    } else {
                        trace / root_count
                    }
                }
            } else {
                let f = required(body, "effect_size", "adjusted Cohen’s f")?;
                if f <= 0.0 || f > 10.0 {
                    return Err(
                        "Adjusted Cohen’s f must be greater than zero and at most 10".into(),
                    );
                }
                f
            };
            let evaluate = move |n: usize, alpha: f64, effect: f64| {
                let residual_df = (n - rank) as f64;
                let (df2, noncentrality) = if multivariate {
                    let df2 = match statistic {
                        "pillai" => root_count * (residual_df - a + root_count),
                        "hlt1" => root_count * (residual_df - a - 1.0) + 2.0,
                        "hlt2" if root_count > 1.0 => {
                            let g = (residual_df.powi(2) - residual_df * (2.0 * a + 3.0)
                                + a * (a + 3.0))
                                / (residual_df * (c + a + 1.0) - (c + 2.0 * a + a * a - 1.0));
                            4.0 + (df1 + 2.0) * g
                        }
                        _ => scale * (residual_df - (a - c + 1.0) / 2.0) - (df1 - 2.0) / 2.0,
                    };
                    let multiplier = if algorithm == "os" {
                        n as f64
                            * if statistic == "wilks" {
                                scale
                            } else {
                                root_count
                            }
                    } else if statistic == "hlt2" && root_count > 1.0 {
                        root_count * df2 * (residual_df - a - 1.0) / (df2 - 2.0)
                    } else {
                        df2
                    };
                    (df2, multiplier * effect)
                } else {
                    (residual_df, n as f64 * effect.powi(2))
                };
                let critical = FisherSnedecor::new(df1, df2)
                    .map_err(|err| err.to_string())?
                    .inverse_cdf(1.0 - alpha);
                let power = inference::regression_power(df1, df2, noncentrality, alpha)?;
                Ok(Point {
                    power,
                    noncentrality,
                    null_noncentrality: None,
                    critical,
                    df1: Some(df1),
                    df2: Some(df2),
                })
            };
            let method = if multivariate {
                if algorithm == "mp" {
                    "Multivariate F approximation · Muller–Peterson"
                } else {
                    "Multivariate F approximation · O’Brien–Shieh"
                }
            } else {
                "Fixed-effects omnibus F test"
            };
            let assumptions = match test {
                "manova_special" => {
                    "Balanced independent cells and a common residual covariance matrix. The effect size describes only the tested contrast."
                }
                "manova_between" => {
                    "Balanced independent groups. The response vector contains each outcome averaged across occasions. Supply the population statistic for that between-group effect."
                }
                "manova_within" => {
                    "The response vector contains linearly independent within-subject contrasts for each outcome. The effect size describes the mean contrast profile across balanced groups."
                }
                "manova_interaction" => {
                    "The response vector contains the within-subject contrasts for each outcome. The effect size describes group differences in that profile. Groups share a residual covariance matrix."
                }
                "ancova" => {
                    "Equal groups, common residual variance and covariate slopes. Use the group effect adjusted for covariates under the planned design."
                }
                "mancova" => {
                    "Equal groups and common residual covariance and covariate slopes. Use a population statistic for the group effect adjusted for covariates."
                }
                _ => {
                    "Equal groups, independent observations and a common residual covariance matrix. Power uses a population statistic for the omnibus group effect."
                }
            };
            (
                groups,
                (rank
                    + outcomes
                    + if multivariate && statistic == "hlt2" && root_count > 1.0 {
                        2
                    } else {
                        0
                    })
                .div_ceil(groups)
                .max(2),
                "critical_f",
                method,
                assumptions,
                effect,
                Box::new(evaluate),
            )
        }
    };

    // Search in allocation units so every candidate obeys equal group sizes.
    let limit = MAX_SAMPLE / groups;
    let low = if mode == "a_priori" {
        let mut high = minimum;
        while evaluate(high * groups, alpha, effect)?.power < target {
            if high == limit {
                return Err("Required sample size exceeds one million observations".into());
            }
            high = (high * 2).min(limit);
        }
        let mut low = minimum;
        while low < high {
            let mid = low + (high - low) / 2;
            if evaluate(mid * groups, alpha, effect)?.power < target {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    } else {
        let n = count(
            body,
            "sample_size",
            "Sample size",
            minimum * groups,
            MAX_SAMPLE,
        )?;
        if n % groups != 0 {
            return Err("Sample size must divide evenly among the groups".into());
        }
        let ratio = if mode == "compromise" {
            let value = required(body, "beta_alpha_ratio", "beta/alpha ratio")?;
            if value <= 0.0 {
                return Err("Beta/alpha ratio must be positive".into());
            }
            value
        } else {
            0.0
        };
        if inverse_alpha || mode == "sensitivity" {
            let difference = |x| -> Result<f64, String> {
                let point = if inverse_alpha {
                    evaluate(n, x, effect)?
                } else {
                    evaluate(n, alpha, x)?
                };
                Ok(point.power
                    - if mode == "compromise" {
                        1.0 - ratio * x
                    } else {
                        target
                    })
            };
            let (mut lower, mut upper) = if inverse_alpha {
                (1e-9, 0.499999999)
            } else {
                (0.0, 1.0)
            };
            if !inverse_alpha && difference(lower)? >= 0.0 {
                upper = lower;
            } else {
                if !inverse_alpha {
                    while difference(upper)? < 0.0 && upper < 100.0 {
                        upper = (2.0 * upper).min(100.0);
                    }
                }
                if difference(upper)? < 0.0 || difference(lower)? > 0.0 {
                    return Err("Requested result exceeds the supported range".into());
                }
                for _ in 0..52 {
                    let mid = (lower + upper) / 2.0;
                    if difference(mid)? >= 0.0 {
                        upper = mid;
                    } else {
                        lower = mid;
                    }
                }
            }
            if inverse_alpha {
                alpha = upper;
            } else {
                effect = upper;
            }
        } else if mode != "post_hoc" {
            return Err("Unsupported analysis mode".into());
        }
        n / groups
    };
    let sample_size = low * groups;
    let point = evaluate(sample_size, alpha, effect)?;
    let mut curve = Vec::new();
    let mut last = 0;
    let mut curve_units: Vec<_> = [50, 65, 80, 90, 100, 110, 125, 140, 160]
        .into_iter()
        .map(|percent| (low * percent / 100).clamp(minimum, limit))
        .collect();
    if low > minimum {
        curve_units.push(low - 1);
        curve_units.sort_unstable();
    }
    for unit in curve_units {
        if mode == "a_priori" && unit > last {
            let n = unit * groups;
            // A large extrapolated sample can exceed the distribution evaluator's range.
            if let Ok(value) = evaluate(n, alpha, effect) {
                curve.push(json!({"sample_size": n, "power": value.power}));
            }
            last = unit;
        }
    }

    let mut result = json!({
        "test": test, "analysis_type": mode, "method": method, "assumptions": assumptions,
        "alpha": alpha, "target_power": matches!(mode, "a_priori" | "sensitivity" | "criterion").then_some(target),
        "beta_alpha_ratio": body["beta_alpha_ratio"], "effect_size": effect,
        "sample_size": sample_size, "per_group": (groups > 1).then_some(low),
        "achieved_power": point.power, "beta": 1.0 - point.power, "curve": curve,
        "df1": point.df1, "df2": point.df2, "noncentrality": point.noncentrality,
        "null_noncentrality": point.null_noncentrality,
        "tails": if test == "pls_sem" { "one" } else { "upper" },
    });
    result[critical_key] = json!(point.critical);
    if test == "cbsem" {
        result["null_rmsea"] = body["null_rmsea"].clone();
        result["alternative_rmsea"] = body["alternative_rmsea"].clone();
    }
    if matches!(
        test,
        "manova"
            | "mancova"
            | "manova_special"
            | "manova_between"
            | "manova_within"
            | "manova_interaction"
    ) {
        let (scale, root_count) = transform;
        let population = match statistic {
            "wilks" => (1.0 + effect).powf(-scale),
            "pillai" => root_count * effect / (1.0 + effect),
            _ => root_count * effect,
        };
        result["manova_statistic"] = json!(statistic);
        result["manova_algorithm"] = json!(algorithm);
        if statistic == "wilks" {
            result["wilks_lambda"] = if mode == "sensitivity" {
                json!(population)
            } else {
                body["wilks_lambda"].clone()
            };
        } else {
            result["population_trace"] = if mode == "sensitivity" {
                json!(population)
            } else {
                body["population_trace"].clone()
            };
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::analyze;
    use serde_json::json;

    #[test]
    fn minimums_match_independent_scipy_distribution_references() {
        // scipy.stats: ncx2.isf/sf, f.isf/ncf.sf, and norm.isf/cdf.
        let cases = [
            (
                json!({"test":"cbsem","degrees_of_freedom":20,"null_rmsea":0.05,"alternative_rmsea":0.08}),
                434,
                1,
                0.8003668622251255,
                0.7994089426734399,
            ),
            (
                json!({"test":"pls_sem","effect_size":0.20}),
                155,
                1,
                0.8009798351274375,
                0.7987265089855933,
            ),
            (
                json!({"test":"ancova","groups":3,"covariates":2,"effect_size":0.25}),
                159,
                3,
                0.8047826440856002,
                0.7966224647487412,
            ),
            (
                json!({"test":"manova","groups":3,"outcomes":3,"wilks_lambda":0.8}),
                63,
                3,
                0.8155764592587846,
                0.7916054898059403,
            ),
            (
                json!({"test":"mancova","groups":3,"outcomes":3,"covariates":2,"wilks_lambda":0.8}),
                63,
                3,
                0.8147126018009109,
                0.7906010394115754,
            ),
        ];
        for (request, expected_n, group_size, expected_power, previous_power) in cases {
            let result = analyze(&request).unwrap();
            assert_eq!(result["sample_size"], expected_n, "{request}");
            let power = result["achieved_power"].as_f64().unwrap();
            assert!((power - expected_power).abs() < 1e-8, "{request}: {power}");
            let previous = result["curve"]
                .as_array()
                .unwrap()
                .iter()
                .find(|point| point["sample_size"] == expected_n - group_size)
                .unwrap();
            let power = previous["power"].as_f64().unwrap();
            assert!((power - previous_power).abs() < 1e-8, "{request}: {power}");
        }
    }

    #[test]
    fn validates_designs_and_handles_exact_fit_and_rank_one_wilks() {
        let fit = analyze(&json!({"test":"cbsem","degrees_of_freedom":20,"null_rmsea":0.0,"alternative_rmsea":0.08})).unwrap();
        assert_eq!(fit["null_noncentrality"], json!(0.0));
        assert!((fit["critical_chi_square"].as_f64().unwrap() - 31.4104328442309).abs() < 1e-8);
        let wilks =
            analyze(&json!({"test":"manova","groups":2,"outcomes":3,"wilks_lambda":0.8})).unwrap();
        let n = wilks["sample_size"].as_f64().unwrap();
        assert_eq!(wilks["df2"], json!(n - 4.0));
        assert!((wilks["noncentrality"].as_f64().unwrap() - n * 0.25).abs() < 1e-10);

        for request in [
            json!({"test":"cbsem","degrees_of_freedom":0,"null_rmsea":0.05,"alternative_rmsea":0.08}),
            json!({"test":"cbsem","degrees_of_freedom":20,"null_rmsea":0.08,"alternative_rmsea":0.05}),
            json!({"test":"ancova","groups":3,"covariates":1.5,"effect_size":0.25}),
            json!({"test":"mancova","groups":3,"outcomes":3,"covariates":2,"wilks_lambda":1.0}),
            json!({"test":"pls_sem","effect_size":0.00001}),
            json!({"test":"pls_sem","effect_size":0.20,"analysis_type":"post_hoc","sample_size":150}),
        ] {
            assert!(analyze(&request).is_err(), "{request}");
        }
    }
}
