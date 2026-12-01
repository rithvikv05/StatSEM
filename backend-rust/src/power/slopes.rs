//! Fixed-design simple regression slope tests with independent normal residuals.
use super::{critical_t, inference, one_sided_t_power};
use serde_json::{json, Value};

pub fn analyze(body: &Value) -> Result<Value, String> {
    let intercept = body["test"] == "intercept_two";
    let two_groups = intercept || body["test"] == "slope_two";
    let rank = if intercept {
        3
    } else if two_groups {
        4
    } else {
        2
    };
    let number = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let positive = |key: &str| {
        number(key).and_then(|v| {
            if v > 0.0 {
                Ok(v)
            } else {
                Err(format!("{key} must be positive"))
            }
        })
    };
    let sx = positive("predictor_sd")?;
    let sx2 = if two_groups {
        positive("predictor_sd_2")?
    } else {
        sx
    };
    let sy = positive(if two_groups {
        "residual_sd"
    } else {
        "outcome_sd"
    })?;
    let null = if two_groups {
        0.0
    } else {
        number("null_slope")?
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let sensitivity = mode == "sensitivity";
    let effect = if sensitivity {
        null
    } else {
        number("effect_size")?
    };
    if two_groups && effect < 0.0 {
        return Err("Enter the absolute difference between groups".into());
    }
    let residual = if two_groups {
        sy
    } else {
        let r = effect * sx / sy;
        if r.abs() >= 1.0 {
            return Err(
                "The slope and marginal SDs must imply a correlation strictly between −1 and 1"
                    .into(),
            );
        }
        sy * ((1.0 - r) * (1.0 + r)).sqrt()
    };
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Invalid alternative hypothesis".into()),
    };
    let target = if matches!(mode, "a_priori" | "criterion" | "sensitivity") {
        let value = number("power")?;
        if !(0.0 < value && value < 1.0) {
            return Err("Target power must be between zero and one".into());
        }
        value
    } else {
        0.0
    };
    let alpha_input = if matches!(mode, "compromise" | "criterion") {
        0.05
    } else {
        number("alpha")?
    };
    if !(0.0 < alpha_input && alpha_input < 0.5) {
        return Err("Alpha must be between zero and 0.5".into());
    }
    let mean_difference = if intercept {
        number("predictor_mean")? - number("predictor_mean_2")?
    } else {
        0.0
    };
    let standard_error = |a: usize, b: usize| {
        let (a, b) = (a as f64, b as f64);
        if intercept {
            residual
                * (1.0 / a + 1.0 / b + mean_difference.powi(2) / (a * sx * sx + b * sx2 * sx2))
                    .sqrt()
        } else if two_groups {
            residual * (1.0 / (a * sx * sx) + 1.0 / (b * sx2 * sx2)).sqrt()
        } else {
            residual / (sx * a.sqrt())
        }
    };
    let parameters = |a: usize, b: usize| {
        (
            (a + b - rank) as f64,
            (effect - null) / standard_error(a, b),
        )
    };
    let power = |df, delta: f64, alpha| {
        if two {
            inference::regression_power(1.0, df, delta * delta, alpha)
        } else {
            Ok(one_sided_t_power(df, delta.abs(), alpha))
        }
    };
    let count = |key: &str| {
        body[key]
            .as_u64()
            .filter(|v| (1..=1_000_000).contains(v))
            .map(|v| v as usize)
            .ok_or_else(|| format!("Invalid {key}"))
    };
    let (a, b) = if mode == "a_priori" {
        let ratio = if two_groups {
            positive("allocation_ratio")?
        } else {
            1.0
        };
        if !(0.1..=10.0).contains(&ratio) {
            return Err("Allocation ratio must be between 0.1 and 10".into());
        }
        let groups = |n| {
            if two_groups {
                let a = (n as f64 / (1.0 + ratio)).round() as usize;
                (a, n - a)
            } else {
                (n, 0)
            }
        };
        let qualifies = |n| -> Result<bool, String> {
            let (a, b) = groups(n);
            if a < 2 || (two_groups && b < 2) || n <= rank {
                return Ok(false);
            }
            let (df, d) = parameters(a, b);
            Ok(power(df, d, alpha_input)? >= target)
        };
        let (mut lo, mut hi) = (3, 4);
        while !qualifies(hi)? {
            if hi >= 1_000_000 {
                return Err("Required sample exceeds one million".into());
            }
            hi = (2 * hi).min(1_000_000);
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if qualifies(mid)? {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        groups(lo)
    } else if two_groups {
        let (a, b) = (count("group_1")?, count("group_2")?);
        if a < 2 || b < 2 || a + b <= rank || count("sample_size")? != a + b {
            return Err("Check sample sizes for the two regressions".into());
        }
        (a, b)
    } else {
        let n = count("sample_size")?;
        if n < 3 {
            return Err("Simple regression requires at least three observations".into());
        }
        (n, 0)
    };
    let (df, mut delta) = parameters(a, b);
    let mut slope = effect;
    let mut alpha = alpha_input;
    match mode {
        "sensitivity" => {
            let mut high = 1.0;
            while power(df, high, alpha)? < target {
                high *= 2.0;
                if high > 1000.0 {
                    return Err("Detectable noncentrality exceeds the supported range".into());
                }
            }
            let mut low = 0.0;
            for _ in 0..55 {
                let mid = (low + high) / 2.0;
                if power(df, mid, alpha)? >= target {
                    high = mid
                } else {
                    low = mid
                }
            }
            delta = if target <= alpha { 0.0 } else { high };
            if two_groups {
                slope = delta * standard_error(a, b);
            } else {
                if body["direction"] == "decrease" {
                    delta = -delta;
                }
                let r0 = null * sx / sy;
                let k = delta / (a as f64).sqrt();
                slope = (r0 + k * (1.0 + k * k - r0 * r0).sqrt()) / (1.0 + k * k) * sy / sx;
            }
        }
        "compromise" | "criterion" => {
            let ratio = if mode == "compromise" {
                positive("beta_alpha_ratio")?
            } else {
                0.0
            };
            let diff = |v| {
                power(df, delta, v).map(|p| {
                    p - if mode == "compromise" {
                        1.0 - ratio * v
                    } else {
                        target
                    }
                })
            };
            let (mut lo, mut hi) = (1e-9, 0.499999999);
            if diff(lo)? > 0.0 || diff(hi)? < 0.0 {
                return Err("Required alpha is outside the supported range".into());
            }
            for _ in 0..55 {
                let mid = (lo + hi) / 2.0;
                if diff(mid)? >= 0.0 {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            alpha = hi;
        }
        "a_priori" | "post_hoc" => {}
        _ => return Err("Unsupported planning mode".into()),
    }
    let achieved = power(df, delta, alpha)?;
    let critical = critical_t(df, if two { alpha / 2.0 } else { alpha });
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"sample_size":a+b,"group_1":two_groups.then_some(a),
    "group_2":two_groups.then_some(b),"effect_size":slope,"alpha":alpha,"df2":df,"noncentrality":delta,
    "achieved_power":achieved,"target_power":body["power"],"beta":1.0-achieved,"beta_alpha_ratio":body["beta_alpha_ratio"],
    "critical_t":if two {critical} else {critical.copysign(delta)},"tails":body["tails"],
    "assumptions":if intercept {"Parallel regression lines, fixed predictors, independent normal errors and common residual variance."}else{"Fixed predictor values, independent normal errors and common residual variance."}}),
    )
}
