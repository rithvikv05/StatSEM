//! Dunn–Clark Fisher-z contrasts for correlations measured on the same participants.
use crate::inference::{normal_cdf, normal_ppf};
use serde_json::{json, Value};

pub fn analyze(body: &Value) -> Result<Value, String> {
    let number = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let corr = |key: &str| {
        number(key).and_then(|r| {
            if r.abs() < 1.0 {
                Ok(r)
            } else {
                Err(format!("{key} must lie strictly between −1 and 1"))
            }
        })
    };
    let x = corr("correlation_ab")?;
    let bc = corr("correlation_bc")?;
    let shared = body["test"] == "dependent_shared";
    let (ac, ad, bd) = if shared {
        (0.0, 0.0, 0.0)
    } else {
        (
            corr("correlation_ac")?,
            corr("correlation_ad")?,
            corr("correlation_bd")?,
        )
    };
    // Schur complement gives the feasible interval for the second correlation.
    let (centre, radius) = if shared {
        (x * bc, ((1.0 - x * x) * (1.0 - bc * bc)).sqrt())
    } else {
        let conditional =
            |a: f64, b: f64, c: f64, d: f64| (a * c + b * d - x * (a * d + b * c)) / (1.0 - x * x);
        let vc = 1.0 - conditional(ac, bc, ac, bc);
        let vd = 1.0 - conditional(ad, bd, ad, bd);
        if vc <= 0.0 || vd <= 0.0 {
            return Err("The supplied correlations do not form a valid correlation matrix".into());
        }
        (conditional(ac, bc, ad, bd), (vc * vd).sqrt())
    };
    let (lower, upper) = ((centre - radius).max(-1.0), (centre + radius).min(1.0));
    let variance = |y: f64| {
        let (a, b, c, d) = if shared {
            (1.0, y, x, bc)
        } else {
            (ac, ad, bc, bd)
        };
        let covariance = (a * d + b * c - x * (a * b + c * d) - y * (a * c + b * d)
            + 0.5 * x * y * (a * a + b * b + c * c + d * d))
            / ((1.0 - x * x) * (1.0 - y * y));
        2.0 * (1.0 - covariance)
    };
    let v0 = variance(x);
    if v0 <= 0.0 {
        return Err("Null contrast variance must be positive".into());
    }
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let mut y = if mode == "sensitivity" {
        x
    } else {
        corr("effect_size")?
    };
    if y < lower - 1e-14 || y > upper + 1e-14 || variance(y) <= 0.0 {
        return Err("The supplied correlations do not form a valid alternative model".into());
    }
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Choose one or two tails".into()),
    };
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        number("alpha")?
    };
    if !(0.0 < alpha && alpha < 0.5) {
        return Err("Enter alpha between zero and 0.5".into());
    }
    let target = if matches!(mode, "a_priori" | "criterion" | "sensitivity") {
        number("power")?
    } else {
        0.5
    };
    if !(0.0 < target && target < 1.0) {
        return Err("Enter target power between zero and one".into());
    }
    let power = |n: usize, y: f64, alpha: f64| {
        let shift = (x.atanh() - y.atanh()).abs() * (((n - 3) as f64) / v0).sqrt();
        let sd = (variance(y) / v0).sqrt();
        let z = normal_ppf(1.0 - if two { alpha / 2.0 } else { alpha });
        normal_cdf((shift - z) / sd)
            + if two {
                normal_cdf((-shift - z) / sd)
            } else {
                0.0
            }
    };
    let n = if mode == "a_priori" {
        let (mut lo, mut hi) = (4, 1_000_000);
        if power(hi, y, alpha) < target {
            return Err("No qualifying sample through one million".into());
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if power(mid, y, alpha) >= target {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        lo
    } else {
        body["sample_size"]
            .as_u64()
            .filter(|n| (4..=1_000_000).contains(n))
            .ok_or("Enter 4 to 1,000,000 participants")? as usize
    };
    match mode {
        "sensitivity" if target > alpha => {
            let limit = if body["direction"] == "decrease" {
                lower
            } else {
                upper
            };
            let (mut lo, mut hi) = (x, x + (limit - x) * (1.0 - 1e-12));
            if power(n, hi, alpha) < target {
                return Err("No detectable correlation in the selected direction within the feasible matrix range".into());
            }
            for _ in 0..55 {
                let mid = (lo + hi) / 2.0;
                if power(n, mid, alpha) >= target {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            y = hi;
        }
        "criterion" | "compromise" => {
            let ratio = if mode == "compromise" {
                let v = number("beta_alpha_ratio")?;
                if v <= 0.0 {
                    return Err("Beta/alpha ratio must be positive".into());
                }
                v
            } else {
                0.0
            };
            let diff = |a| {
                power(n, y, a)
                    - if mode == "criterion" {
                        target
                    } else {
                        1.0 - ratio * a
                    }
            };
            let (mut lo, mut hi) = (1e-9, 0.499999999);
            if diff(lo) > 0.0 || diff(hi) < 0.0 {
                return Err("Required alpha exceeds supported bounds".into());
            }
            for _ in 0..55 {
                let mid = (lo + hi) / 2.0;
                if diff(mid) >= 0.0 {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            alpha = hi;
        }
        "post_hoc" | "a_priori" | "sensitivity" => {}
        _ => return Err("Unknown planning mode".into()),
    }
    let achieved = power(n, y, alpha);
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"sample_size":n,"effect_size":y,"alpha":alpha,
    "achieved_power":achieved,"beta":1.0-achieved,"target_power":body["power"],"beta_alpha_ratio":body["beta_alpha_ratio"],
    "tails":if two{"two"}else{"one"},"critical_z":normal_ppf(1.0-if two{alpha/2.0}else{alpha}),
    "method":"Dunn–Clark dependent correlation comparison","assumptions":"Both correlations are measured on the same independent multivariate normal observations."}),
    )
}
