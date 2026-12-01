//! Expected-information Wald power for a prespecified logistic or Poisson slope.
use crate::inference::{normal_cdf, normal_ppf};
use serde_json::{Value, json};

pub fn analyze(body: &Value) -> Result<Value, String> {
    if body["analysis_type"] != "sensitivity" {
        return fixed_effect(body);
    }
    let target = body["power"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v < 1.0)
        .ok_or("Target power must be between zero and one")?;
    let direction = match body["direction"].as_str().unwrap_or("increase") {
        "increase" => 1.0,
        "decrease" => -1.0,
        _ => return Err("Choose an increase or decrease in the ratio".into()),
    };
    let mut input = body.clone();
    input["analysis_type"] = json!("post_hoc");
    let mut evaluate = |magnitude: f64| {
        input["effect_size"] = json!((direction * magnitude).exp());
        fixed_effect(&input)
    };
    let mut result = evaluate(0.0)?;
    if result["achieved_power"].as_f64().unwrap_or(0.0) < target {
        // Wald power can peak and fall as a ratio moves away from one.
        // Search outward for the first bracket, then refine that crossing.
        let mut lower = 0.0;
        let mut upper = None;
        for step in 1..=256 {
            let magnitude = (step as f64 / 256.0) * 100.0_f64.ln();
            let Ok(candidate) = evaluate(magnitude) else {
                break;
            };
            if candidate["achieved_power"].as_f64().unwrap_or(0.0) >= target {
                upper = Some(magnitude);
                break;
            }
            lower = magnitude;
        }
        let mut upper = upper.ok_or(
            "No detectable ratio was found in the selected direction within the supported range",
        )?;
        for _ in 0..45 {
            let midpoint = (lower + upper) / 2.0;
            if evaluate(midpoint)?["achieved_power"]
                .as_f64()
                .unwrap_or(0.0)
                >= target
            {
                upper = midpoint;
            } else {
                lower = midpoint;
            }
        }
        result = evaluate(upper)?;
    }
    result["analysis_type"] = json!("sensitivity");
    result["target_power"] = json!(target);
    Ok(result)
}

fn fixed_effect(body: &Value) -> Result<Value, String> {
    let num = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let positive = |key: &str| {
        num(key).and_then(|v| {
            if v > 0.0 {
                Ok(v)
            } else {
                Err(format!("{key} must be positive"))
            }
        })
    };
    let logistic = body["test"] == "logistic_power";
    let baseline = positive("baseline")?;
    if logistic && baseline >= 1.0 {
        return Err("Baseline probability must be below one".into());
    }
    let exposure = if logistic { 1.0 } else { positive("exposure")? };
    let adjustment = num("other_r2")?;
    if !(0.0..1.0).contains(&adjustment) {
        return Err("Other-predictor R² must be in [0,1)".into());
    }
    let beta = positive("effect_size")?.ln();
    let method = body["procedure"].as_str().unwrap_or("corrected");
    if !matches!(
        method,
        "corrected" | "wald" | "expected_wald" | "expected_lr"
    ) && !(method == "signorini" && !logistic)
        && !(method == "hsieh" && logistic)
    {
        return Err("Unsupported regression power method".into());
    }
    let law = body["predictor_law"].as_str().unwrap_or("normal");
    if !matches!(
        law,
        "normal" | "binary" | "uniform" | "exponential" | "poisson" | "lognormal" | "empirical"
    ) {
        return Err("Unknown predictor distribution".into());
    }
    let binary = law == "binary";
    let logit = if logistic {
        baseline.ln() - (-baseline).ln_1p()
    } else {
        baseline.ln()
    };
    let response = |x| {
        let eta: f64 = logit + beta * x;
        if logistic {
            let v = (-eta.abs()).exp();
            let p = if eta >= 0.0 {
                1.0 / (1.0 + v)
            } else {
                v / (1.0 + v)
            };
            (p, v / (1.0 + v).powi(2))
        } else {
            let rate = eta.exp();
            (rate, rate)
        }
    };
    if method == "hsieh" {
        let (shift, spread) = match law {
            "binary" => {
                let b = num("binary_probability")?;
                if !(0.0 < b && b < 1.0) {
                    return Err("Predictor prevalence must be between zero and one".into());
                }
                let p1 = baseline;
                let p2 = response(1.0).0;
                let pooled = (1.0 - b) * p1 + b * p2;
                let null_var = pooled * (1.0 - pooled) / (b * (1.0 - b));
                let alt_var = p1 * (1.0 - p1) / (1.0 - b) + p2 * (1.0 - p2) / b;
                (
                    (p2 - p1).abs() / null_var.sqrt(),
                    (alt_var / null_var).sqrt(),
                )
            }
            "normal" => {
                let p = response(num("predictor_mean")?).0;
                (
                    beta.abs() * positive("predictor_sd")? * (p * (1.0 - p)).sqrt(),
                    1.0,
                )
            }
            _ => return Err("Hsieh planning requires a binary or normal predictor".into()),
        };
        return wald_plan(
            body,
            beta.exp(),
            shift * (1.0 - adjustment).sqrt(),
            spread,
            "Hsieh logistic approximation",
            "Independent observations with a binary or normally distributed predictor.",
        );
    }
    let expected_test = matches!(method, "expected_wald" | "expected_lr");
    if expected_test && body["tails"] == "one" {
        return Err(
            "The expected-data chi-square methods use a two-sided coefficient alternative".into(),
        );
    }
    if method == "expected_lr" && adjustment != 0.0 {
        return Err("Expected-data likelihood ratio requires zero R² with other predictors or a joint covariate model".into());
    }
    let x_log_x = |x: f64| if x == 0.0 { 0.0 } else { x * x.ln() };
    let entropy = |mean: f64| x_log_x(mean) + if logistic { x_log_x(1.0 - mean) } else { 0.0 };
    let empirical = if law == "empirical" {
        let values = body["predictor_values"]
            .as_array()
            .filter(|items| (2..=1000).contains(&items.len()))
            .ok_or("Enter 2 to 1,000 predictor values")?;
        let values = values
            .iter()
            .map(|item| {
                item.as_f64()
                    .filter(|value| value.is_finite())
                    .ok_or("Enter numeric predictor values")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let weights = if let Some(weights) = body["predictor_weights"].as_array() {
            if weights.len() != values.len() {
                return Err("Enter one weight per predictor value".into());
            }
            weights
                .iter()
                .map(|item| {
                    item.as_f64()
                        .filter(|value| *value >= 0.0 && value.is_finite())
                        .ok_or("Enter finite nonnegative predictor weights")
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            vec![1.0; values.len()]
        };
        let total: f64 = weights.iter().sum();
        if total <= 0.0 || !total.is_finite() {
            return Err("Predictor weights must sum to a positive finite value".into());
        }
        let distribution = values
            .into_iter()
            .zip(weights.into_iter().map(|w| w / total))
            .filter(|(_, mass)| *mass > 0.0)
            .collect::<Vec<_>>();
        Some(distribution)
    } else {
        None
    };
    let (mean, var, information, mean_entropy) = if binary {
        let p = num("binary_probability")?;
        if !(0.0 < p && p < 1.0) {
            return Err("Predictor prevalence must be between zero and one".into());
        }
        let (m0, w0) = response(0.0);
        let (m1, w1) = response(1.0);
        let v1 = 1.0 / ((1.0 - p) * w0) + 1.0 / (p * w1);
        (
            (1.0 - p) * m0 + p * m1,
            p * (1.0 - p),
            1.0 / v1,
            (1.0 - p) * entropy(m0) + p * entropy(m1),
        )
    } else {
        let (mu, sd) = match law {
            "empirical" => {
                let points = empirical.as_ref().unwrap();
                let mean: f64 = points.iter().map(|(x, mass)| x * mass).sum();
                let variance: f64 = points
                    .iter()
                    .map(|(x, mass)| mass * (x - mean).powi(2))
                    .sum();
                if variance <= 0.0 || !variance.is_finite() {
                    return Err("Weighted predictor variance must be positive and finite".into());
                }
                (mean, variance.sqrt())
            }
            "normal" | "lognormal" => (num("predictor_mean")?, positive("predictor_sd")?),
            "uniform" => {
                let (lo, hi) = (num("lower_x")?, num("upper_x")?);
                if lo >= hi {
                    return Err("Upper predictor bound must exceed the lower bound".into());
                }
                ((lo + hi) / 2.0, (hi - lo) / 12.0_f64.sqrt())
            }
            "exponential" => {
                let scale = 1.0 / positive("rate_x")?;
                (scale, scale)
            }
            _ => {
                let mean = positive("rate_x")?;
                (mean, mean.sqrt())
            }
        };
        let variance = if law == "lognormal" {
            (2.0 * mu + sd * sd).exp() * (sd * sd).exp_m1()
        } else {
            sd * sd
        };
        if !logistic && law == "lognormal" && beta > 0.0 {
            return Err("Positive slopes have infinite expected rates with an unbounded lognormal predictor".into());
        }
        if !logistic && matches!(law, "normal" | "poisson" | "exponential") {
            let (log_mean, tilted_variance, tilted_mean) = match law {
                "normal" => (
                    beta * mu + 0.5 * (beta * sd).powi(2),
                    variance,
                    mu + beta * variance,
                ),
                "poisson" => (mu * beta.exp_m1(), mu * beta.exp(), mu * beta.exp()),
                _ => {
                    let t = beta * mu;
                    if t >= 1.0 {
                        return Err("The Poisson rate has an infinite expectation for this exponential predictor and slope".into());
                    }
                    (-(-t).ln_1p(), variance / (1.0 - t).powi(2), mu / (1.0 - t))
                }
            };
            let rate = (logit + log_mean).exp();
            (
                rate,
                variance,
                rate * tilted_variance,
                rate * (logit + beta * tilted_mean),
            )
        } else {
            let centre = if law == "lognormal" {
                (mu + sd * sd / 2.0).exp()
            } else {
                mu
            };
            let mut sums = [0.0; 5];
            let mut accumulate = |x: f64, mass: f64| {
                let dx = x - centre;
                let (p, w) = response(x);
                for (sum, value) in sums.iter_mut().zip([
                    p,
                    w,
                    w * dx,
                    w * dx * dx,
                    if method == "expected_lr" {
                        entropy(p)
                    } else {
                        0.0
                    },
                ]) {
                    *sum += mass * value;
                }
            };
            if let Some(points) = empirical.as_ref() {
                for &(value, mass) in points {
                    accumulate(value, mass);
                }
            } else if law == "poisson" {
                if mu > 1000.0 {
                    return Err("Poisson predictor mean exceeds the quadrature range".into());
                }
                use statrs::distribution::{Discrete, Poisson};
                let poisson = Poisson::new(mu).map_err(|_| "Invalid Poisson mean")?;
                let limit = (mu + 15.0 * sd + 40.0).ceil() as u64;
                for k in 0..=limit {
                    accumulate(k as f64, poisson.pmf(k));
                }
            } else {
                if law == "lognormal" && sd > 2.5 {
                    return Err("Log-scale SD exceeds the integration range of 2.5".into());
                }
                if law != "lognormal" && (beta * sd).abs() > 20.0 {
                    return Err(
                        "Absolute standardized slopes above 20 exceed the integration range".into(),
                    );
                }
                let (left, right) = match law {
                    "uniform" => (-3.0_f64.sqrt(), 3.0_f64.sqrt()),
                    "exponential" => (0.0, 46.0),
                    _ => (-12.0, 12.0),
                };
                let step = (right - left) / 3200.0;
                for i in 0..=3200 {
                    let z = left + i as f64 * step;
                    let (x, density) = match law {
                        "uniform" => (mu + sd * z, 1.0 / (right - left)),
                        "exponential" => (mu * z, (-z).exp()),
                        _ => (
                            if law == "normal" {
                                mu + sd * z
                            } else {
                                (mu + sd * z).exp()
                            },
                            (-z * z / 2.0).exp() / std::f64::consts::TAU.sqrt(),
                        ),
                    };
                    let weight = if i == 0 || i == 3200 {
                        1.0
                    } else if i % 2 == 0 {
                        2.0
                    } else {
                        4.0
                    };
                    accumulate(x, density * weight * step / 3.0);
                }
            }
            let [m, w, wx, wxx, relative_entropy] = sums;
            (m, variance, wxx - wx * wx / w, relative_entropy)
        }
    };
    if expected_test {
        let per_case = exposure
            * if method == "expected_lr" {
                (2.0 * (mean_entropy - entropy(mean))).max(0.0)
            } else {
                beta.powi(2) * information * (1.0 - adjustment)
            };
        if !per_case.is_finite() || information <= 0.0 || !information.is_finite() {
            return Err("Insufficient expected information for this design".into());
        }
        let label = if method == "expected_lr" {
            "Expected-data likelihood-ratio approximation"
        } else {
            "Expected-information Wald chi-square approximation"
        };
        // The square of a unit-variance shifted normal is noncentral chi-square with one df.
        let mut result = wald_plan(
            body,
            beta.exp(),
            per_case.sqrt(),
            1.0,
            label,
            "Power from the expected responses under the specified predictor distribution and a noncentral chi-square reference.",
        )?;
        let z = result["critical_z"]
            .take()
            .as_f64()
            .ok_or("Missing chi-square critical value")?;
        result["critical_chi_square"] = json!(z * z);
        result["df1"] = json!(1);
        result["noncentrality"] = json!(per_case * result["sample_size"].as_f64().unwrap_or(0.0));
        result["tails"] = json!("upper");
        return Ok(result);
    }
    let v1 = 1.0 / information;
    let v0 = 1.0 / (var * if logistic { mean * (1.0 - mean) } else { mean });
    let v_null = 1.0 / (baseline * var);
    let correction = if law == "lognormal" {
        0.75
    } else if logistic && binary {
        0.85
    } else {
        1.0
    };
    let (shift_per_case, spread) = match method {
        "wald" => (beta.abs() / v1.sqrt(), 1.0),
        "corrected" => (
            beta.abs() / v1.sqrt(),
            (1.0 + correction * (v0 / v1 - 1.0)).sqrt(),
        ),
        _ => (beta.abs() / v_null.sqrt(), (v1 / v_null).sqrt()),
    };
    if !(spread > 0.0
        && spread.is_finite()
        && shift_per_case.is_finite()
        && information.is_finite()
        && information > 0.0)
    {
        return Err("Insufficient information to estimate the slope with these inputs".into());
    }
    let method = match method {
        "corrected" => "Demidenko, variance corrected",
        "wald" => "Demidenko, uncorrected",
        _ => "Signorini, null variance",
    };
    wald_plan(
        body,
        beta.exp(),
        shift_per_case * (exposure * (1.0 - adjustment)).sqrt(),
        spread,
        method,
        "Independent observations and the specified predictor distribution. Power uses a large-sample Wald approximation.",
    )
}

pub(super) fn wald_plan(
    body: &Value,
    effect: f64,
    shift_per_case: f64,
    spread: f64,
    method: &str,
    assumptions: &str,
) -> Result<Value, String> {
    let num = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Invalid alternative hypothesis".into()),
    };
    let power = |n: usize, alpha: f64| {
        let shift = shift_per_case * (n as f64).sqrt();
        let z = normal_ppf(1.0 - if two { alpha / 2.0 } else { alpha });
        normal_cdf((shift - z) / spread)
            + if two {
                normal_cdf((-shift - z) / spread)
            } else {
                0.0
            }
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        num("alpha")?
    };
    if !(0.0 < alpha && alpha < 0.5) {
        return Err("Alpha must be between zero and 0.5".into());
    }
    let target = if matches!(mode, "criterion" | "a_priori") {
        num("power")?
    } else {
        0.5
    };
    if !(0.0 < target && target < 1.0) {
        return Err("Target power must be between zero and one".into());
    }
    let n = if mode == "a_priori" {
        let (mut lo, mut hi) = (2, 1_000_000);
        if power(hi, alpha) < target {
            return Err("No qualifying sample through one million".into());
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if power(mid, alpha) >= target {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        lo
    } else {
        body["sample_size"]
            .as_u64()
            .filter(|n| (2..=1_000_000).contains(n))
            .ok_or("Invalid sample size")? as usize
    };
    if matches!(mode, "criterion" | "compromise") {
        let ratio = if mode == "compromise" {
            {
                let v = num("beta_alpha_ratio")?;
                if v <= 0.0 {
                    return Err("Beta/alpha ratio must be positive".into());
                }
                v
            }
        } else {
            0.0
        };
        let diff = |a| {
            power(n, a)
                - if mode == "criterion" {
                    target
                } else {
                    1.0 - ratio * a
                }
        };
        let (mut lo, mut hi) = (1e-9, 0.499999999);
        if diff(lo) > 0.0 || diff(hi) < 0.0 {
            return Err("Required alpha is outside the supported range".into());
        }
        for _ in 0..55 {
            let mid = (lo + hi) / 2.0;
            if diff(mid) >= 0.0 { hi = mid } else { lo = mid }
        }
        alpha = hi;
    } else if !matches!(mode, "a_priori" | "post_hoc") {
        return Err("Unsupported regression planning mode".into());
    }
    let achieved = power(n, alpha);
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"sample_size":n,"effect_size":effect,"alpha":alpha,"beta":1.0-achieved,"achieved_power":achieved,"target_power":body["power"],"beta_alpha_ratio":body["beta_alpha_ratio"],"tails":if two{"two"}else{"one"},"critical_z":normal_ppf(1.0-if two{alpha/2.0}else{alpha}),"method":method,"assumptions":assumptions}),
    )
}
