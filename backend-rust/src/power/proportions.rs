//! Large-sample power for independent proportions with separate integer allocations.
use crate::inference::{normal_cdf, normal_ppf};
use serde_json::{json, Value};

pub fn analyze(body: &Value) -> Result<Value, String> {
    let number = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let prob = |key: &str| {
        number(key).and_then(|v| {
            if v > 0.0 && v < 1.0 {
                Ok(v)
            } else {
                Err(format!("{key} must be strictly between zero and one"))
            }
        })
    };
    let p = prob("proportion_1")?;
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let mut q = if mode == "sensitivity" {
        p
    } else {
        prob("proportion_2")?
    };
    let pooled = match body["variance_method"].as_str().unwrap_or("pooled") {
        "pooled" => true,
        "unpooled" => false,
        _ => return Err("Choose pooled or unpooled variance".into()),
    };
    let correction = body["continuity"].as_bool().unwrap_or(false);
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Invalid alternative hypothesis".into()),
    };
    let target = if matches!(mode, "a_priori" | "criterion" | "sensitivity") {
        prob("power")?
    } else {
        0.5
    };
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        prob("alpha")?
    };
    if alpha >= 0.5 {
        return Err("Alpha must be below 0.5".into());
    }
    let critical = |alpha: f64| -normal_ppf(if two { alpha / 2.0 } else { alpha });
    let power_at = |a: usize, b: usize, q: f64, z: f64| {
        let (a, b) = (a as f64, b as f64);
        let pooled_p = (a * p + b * q) / (a + b);
        let inv = 1.0 / a + 1.0 / b;
        let se = (p * (1.0 - p) / a + q * (1.0 - q) / b).sqrt();
        let null_se = if pooled {
            (pooled_p * (1.0 - pooled_p) * inv).sqrt()
        } else {
            se
        };
        let threshold = z * null_se + if correction { 0.5 * inv } else { 0.0 };
        let difference = (q - p).abs();
        normal_cdf((difference - threshold) / se)
            + if two {
                normal_cdf((-difference - threshold) / se)
            } else {
                0.0
            }
    };
    let power = |a, b, q, alpha| power_at(a, b, q, critical(alpha));
    let (a, b) = if mode == "a_priori" {
        let ratio = number("allocation_ratio")?;
        if !(0.1..=10.0).contains(&ratio) {
            return Err("Allocation ratio must be between 0.1 and 10".into());
        }
        // The achieved allocation changes in steps. Evaluate feasible integer
        // pairs in order so the first qualifying allocation is returned.
        let second = |a: usize| (a as f64 * ratio).ceil() as usize;
        let z = critical(alpha);
        let a = (2..=1_000_000)
            .find(|&a| second(a) >= 2 && power_at(a, second(a), q, z) >= target)
            .ok_or("No qualifying allocation within the one-million group 1 limit")?;
        (a, second(a))
    } else {
        let count = |key: &str| {
            body[key]
                .as_u64()
                .filter(|v| (2..=10_000_000).contains(v))
                .map(|v| v as usize)
                .ok_or("Invalid group size")
        };
        let (a, b) = (count("group_1")?, count("group_2")?);
        if body["sample_size"].as_u64() != Some((a + b) as u64) {
            return Err("Group sizes must sum to total N".into());
        }
        (a, b)
    };
    match mode {
        "sensitivity" => {
            let mut lo = p;
            let mut hi = if body["direction"] == "decrease" {
                0.0
            } else {
                1.0
            };
            if power(a, b, hi, alpha) < target {
                return Err("Target is unattainable in this direction".into());
            }
            if power(a, b, p, alpha) < target {
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if power(a, b, mid, alpha) >= target {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                q = hi;
            }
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
            let diff = |x| {
                power(a, b, q, x)
                    - if mode == "criterion" {
                        target
                    } else {
                        1.0 - ratio * x
                    }
            };
            let (mut lo, mut hi) = (1e-9, 0.499999999);
            if diff(lo) > 0.0 || diff(hi) < 0.0 {
                return Err("Required alpha is outside the supported range".into());
            }
            for _ in 0..55 {
                let mid = (lo + hi) / 2.0;
                if diff(mid) >= 0.0 {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            alpha = hi
        }
        "post_hoc" | "a_priori" => {}
        _ => return Err("Unsupported analysis type".into()),
    }
    let achieved = power(a, b, q, alpha);
    Ok(
        json!({"test":"proportions_z","analysis_type":mode,"sample_size":a+b,"group_1":a,"group_2":b,"proportion_1":p,"proportion_2":q,"effect_size":q-p,"alpha":alpha,"target_power":body["power"],"achieved_power":achieved,"beta":1.0-achieved,"beta_alpha_ratio":body["beta_alpha_ratio"],"tails":if two{"two"}else{"one"},"critical_z":-normal_ppf(if two{alpha/2.0}else{alpha}),"variance_method":if pooled{"pooled"}else{"unpooled"},"continuity":correction,"method":"Independent-proportions z approximation","assumptions":"Independent binomial samples and adequate expected event and non-event counts in both groups."}),
    )
}
