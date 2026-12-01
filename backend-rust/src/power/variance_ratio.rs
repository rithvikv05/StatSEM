//! Power of the independent normal-sample F test for a variance ratio.
use serde_json::{json, Value};
use statrs::distribution::{ChiSquared, ContinuousCDF, FisherSnedecor};

struct Fit {
    power: f64,
    lower: Option<f64>,
    upper: Option<f64>,
}

fn fit(a: usize, b: usize, ratio: f64, alpha: f64, two: bool) -> Result<Fit, String> {
    if b == 0 {
        let dist = ChiSquared::new((a - 1) as f64).map_err(|e| e.to_string())?;
        return rejection_probability(&dist, ratio, alpha, two);
    }
    let dist = FisherSnedecor::new((a - 1) as f64, (b - 1) as f64).map_err(|e| e.to_string())?;
    rejection_probability(&dist, ratio, alpha, two)
}

fn rejection_probability<D: ContinuousCDF<f64, f64>>(
    dist: &D,
    ratio: f64,
    alpha: f64,
    two: bool,
) -> Result<Fit, String> {
    let tail = if two { alpha / 2.0 } else { alpha };
    let lower = (two || ratio < 1.0).then(|| dist.inverse_cdf(tail));
    let upper = (two || ratio >= 1.0).then(|| dist.inverse_cdf(1.0 - tail));
    let power =
        lower.map_or(0.0, |x| dist.cdf(x / ratio)) + upper.map_or(0.0, |x| dist.sf(x / ratio));
    if !power.is_finite() {
        return Err("Variance-ratio power could not be evaluated".into());
    }
    Ok(Fit {
        power,
        lower,
        upper,
    })
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let single = body["test"] == "variance_one";
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let two = match body["tails"].as_str().unwrap_or("two") {
        "one" => false,
        "two" => true,
        _ => return Err("Choose one or two tails".into()),
    };
    let input = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let mut ratio = if mode == "sensitivity" {
        1.0
    } else {
        input("effect_size")?
    };
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        input("alpha")?
    };
    if ratio <= 0.0 || !(0.0 < alpha && alpha < 0.5) {
        return Err("Enter a positive variance ratio and alpha between 0 and 0.5".into());
    }
    let target = if matches!(mode, "a_priori" | "criterion" | "sensitivity") {
        let value = input("power")?;
        if !(value > 0.0 && value < 1.0) {
            return Err("Power must be between zero and one".into());
        }
        Some(value)
    } else {
        None
    };
    let mut curve = Vec::new();
    let (a, b) = if mode == "a_priori" {
        if (0.999..=1.001).contains(&ratio) {
            return Err("Use an alternative variance ratio outside [0.999, 1.001]".into());
        }
        let allocation = if single {
            1.0
        } else {
            input("allocation_ratio")?
        };
        if !(0.1..=10.0).contains(&allocation) {
            return Err("Allocation ratio must be between 0.1 and 10".into());
        }
        let groups = |n: usize| {
            if single {
                return (n, 0);
            }
            let first = ((n as f64 / (1.0 + allocation)).round() as usize).clamp(2, n - 2);
            (first, n - first)
        };
        let evaluate = |n| {
            let (a, b) = groups(n);
            fit(a, b, ratio, alpha, two)
        };
        let minimum = if single { 2 } else { 4 };
        let mut lo = minimum;
        let mut hi = minimum;
        while evaluate(hi)?.power < target.unwrap() {
            if hi == 1_000_000 {
                return Err("Required sample exceeds one million".into());
            }
            hi = (hi * 2).min(1_000_000);
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if evaluate(mid)?.power >= target.unwrap() {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        for percent in [50, 75, 100, 125, 150] {
            let n = (lo * percent / 100).clamp(minimum, 1_000_000);
            if curve
                .last()
                .is_some_and(|row: &Value| row["sample_size"] == n)
            {
                continue;
            }
            curve.push(json!({"sample_size":n,"power":evaluate(n)?.power}));
        }
        groups(lo)
    } else {
        let group = |key: &str| {
            body[key]
                .as_u64()
                .filter(|n| (2..=1_000_000).contains(n))
                .map(|n| n as usize)
                .ok_or("Invalid group size")
        };
        let (a, b) = if single {
            (group("sample_size")?, 0)
        } else {
            (group("group_1")?, group("group_2")?)
        };
        if a + b > 1_000_000 || body["sample_size"].as_u64() != Some((a + b) as u64) {
            return Err("Check total and group sample sizes".into());
        }
        if mode != "post_hoc" {
            let sensitivity = mode == "sensitivity";
            let tradeoff = if mode == "compromise" {
                input("beta_alpha_ratio")?
            } else {
                1.0
            };
            if !matches!(mode, "sensitivity" | "compromise" | "criterion") || tradeoff <= 0.0 {
                return Err("Invalid power analysis settings".into());
            }
            let residual = |v| -> Result<f64, String> {
                let (r, level) = if sensitivity { (v, alpha) } else { (ratio, v) };
                Ok(fit(a, b, r, level, two)?.power - target.unwrap_or(1.0 - tradeoff * level))
            };
            let (mut lo, mut hi) = if sensitivity {
                (1.0, 2.0)
            } else {
                (1e-9, 0.499999999)
            };
            while sensitivity && residual(hi)? < 0.0 && hi < 1e15 {
                hi *= 2.0;
            }
            if residual(lo)? > 1e-12 || residual(hi)? < 0.0 {
                return Err("Requested power lies outside the search range".into());
            }
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if residual(mid)? < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            if sensitivity {
                ratio = hi;
            } else {
                alpha = hi;
            }
        }
        (a, b)
    };
    let result = fit(a, b, ratio, alpha, two)?;
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"tails":if two {"two"} else {"one"},"sample_size":a+b,
        "group_1":(!single).then_some(a),"group_2":(!single).then_some(b),"df1":a-1,"df2":b.checked_sub(1),"effect_size":ratio,"alpha":alpha,"target_power":target,
        "beta_alpha_ratio":body["beta_alpha_ratio"],"beta":1.0-result.power,"achieved_power":result.power,
        "lower_critical":result.lower,"upper_critical":result.upper,"curve":curve}),
    )
}
