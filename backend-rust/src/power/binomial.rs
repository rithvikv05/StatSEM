//! Exact binomial rejection regions. Cutoffs are inclusive success counts.
use serde_json::{json, Value};
use statrs::distribution::{Binomial, DiscreteCDF};

fn bounds(n: u64, p: f64, lower_budget: f64, upper_budget: f64) -> (i64, u64) {
    let law = Binomial::new(p, n).unwrap();
    // Find the first count with CDF above budget, and the first with upper tail within budget.
    let first = |predicate: &dyn Fn(u64) -> bool| {
        let (mut lo, mut hi) = (0, n + 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if predicate(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    };
    let lower = if lower_budget == 0.0 {
        -1
    } else {
        first(&|k| law.cdf(k) > lower_budget) as i64 - 1
    };
    let upper = if upper_budget == 0.0 {
        n + 1
    } else {
        first(&|k| k > 0 && law.sf(k - 1) <= upper_budget)
    };
    (lower, upper)
}

fn tails(n: u64, p: f64, lo: i64, hi: u64) -> (f64, f64) {
    let law = Binomial::new(p, n).unwrap();
    (
        if lo >= 0 { law.cdf(lo as u64) } else { 0.0 },
        if hi <= n { law.sf(hi - 1) } else { 0.0 },
    )
}

fn rejection_region(
    n: u64,
    p0: f64,
    alpha: f64,
    two: bool,
    decrease: bool,
    balancing: &str,
) -> (i64, u64, f64) {
    let (l, u) = if two {
        (alpha / 2.0, alpha / 2.0)
    } else if decrease {
        (alpha, 0.0)
    } else {
        (0.0, alpha)
    };
    let (mut lo, mut hi) = bounds(n, p0, l, u);
    if two && balancing == "minor" {
        let (left, right) = tails(n, p0, lo, hi);
        if !decrease {
            hi = bounds(n, p0, 0.0, alpha - left).1;
        } else {
            lo = bounds(n, p0, alpha - right, 0.0).0;
        }
    }
    if two && balancing == "closest" {
        loop {
            let (left, right) = tails(n, p0, lo, hi);
            let next_left = tails(n, p0, lo + 1, hi).0;
            let next_right = if hi > 1 {
                tails(n, p0, lo, hi - 1).1
            } else {
                1.0
            };
            if next_left + right <= alpha
                && (next_left - left <= next_right - right || left + next_right > alpha)
            {
                lo += 1;
            } else if left + next_right <= alpha {
                hi -= 1;
            } else {
                break;
            }
        }
    }
    let (left, right) = tails(n, p0, lo, hi);
    (lo, hi, left + right)
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let generic = body["test"] == "binomial_generic";
    let sign = body["test"] == "exact_sign";
    let p0 = if sign {
        0.5
    } else {
        body["null_probability"]
            .as_f64()
            .ok_or("Enter the null probability")?
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let sensitivity = mode == "sensitivity";
    let lower_direction = match body["direction"].as_str().unwrap_or("increase") {
        "increase" => false,
        "decrease" => true,
        _ => return Err("Invalid sensitivity direction".into()),
    };
    let mut g = if sensitivity {
        0.0
    } else if generic {
        body["effect_size"]
            .as_f64()
            .ok_or("Enter the alternative event probability")?
            - p0
    } else {
        body["effect_size"]
            .as_f64()
            .ok_or("Enter the signed difference in probability")?
    };
    let decrease = if sensitivity {
        lower_direction
    } else {
        g < 0.0
    };
    if !(0.0 < p0 && p0 < 1.0 && (0.0..=1.0).contains(&(p0 + g))) {
        return Err("Check null and alternative probabilities".into());
    }
    let alpha = body["alpha"].as_f64().ok_or("Enter alpha")?;
    if !(0.0 < alpha && alpha < 0.5) {
        return Err("Alpha must be between zero and 0.5".into());
    }
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Choose one or two tails".into()),
    };
    let balancing = body["balancing"].as_str().unwrap_or("equal");
    if !["equal", "minor", "closest"].contains(&balancing) {
        return Err("Unsupported tail allocation".into());
    }
    let evaluate = |n, p1| {
        let (lo, hi, actual) = rejection_region(n, p0, alpha, two, decrease, balancing);
        let (a, b) = tails(n, p1, lo, hi);
        (a + b, actual, lo, hi)
    };
    let n = match mode {
        "post_hoc" | "sensitivity" => body["sample_size"]
            .as_u64()
            .filter(|n| (1..=1_000_000).contains(n))
            .ok_or("Invalid sample size")?,
        "a_priori" => {
            let target = body["power"]
                .as_f64()
                .filter(|p| 0.0 < *p && *p < 1.0)
                .ok_or("Invalid target power")?;
            if g == 0.0 && target > alpha {
                return Err("The null effect cannot attain target power above alpha".into());
            }
            // Discreteness makes power non-monotone in N. Search successive integer designs.
            (1..=100_000)
                .find(|&n| evaluate(n, p0 + g).0 >= target)
                .ok_or("Required sample exceeds the exact search limit of 100,000")?
        }
        _ => {
            return Err(
                "This exact design supports a priori, post hoc and sensitivity analysis".into(),
            )
        }
    };
    if sensitivity {
        let target = body["power"]
            .as_f64()
            .filter(|p| 0.0 < *p && *p < 1.0)
            .ok_or("Invalid target power")?;
        let (_, _, left, right) = evaluate(n, p0);
        let power_at = |fraction: f64| {
            let p = if decrease {
                p0 * (1.0 - fraction)
            } else {
                p0 + (1.0 - p0) * fraction
            };
            let (a, b) = tails(n, p, left, right);
            a + b
        };
        if power_at(1.0) < target {
            return Err("Target power is unattainable in this direction".into());
        }
        if power_at(0.0) < target {
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..60 {
                let mid = (lo + hi) / 2.0;
                if power_at(mid) < target {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            g = if decrease { -p0 * hi } else { (1.0 - p0) * hi };
        }
    }
    let p1 = p0 + g;
    let (power, actual, lo, hi) = evaluate(n, p1);
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"effect_size":if generic {p1} else {g},"null_probability":p0,
        "alternative_probability":p1,"tails":if two {"two"}else{"one"},"balancing":balancing,"sample_size":n,
        "alpha":alpha,"actual_alpha":actual,"target_power":body["power"],"achieved_power":power,
        "lower_critical":(lo>=0).then_some(lo),"upper_critical":(hi<=n).then_some(hi)}),
    )
}

/// Average conditional sign-test rejection probabilities over the discordance count.
pub fn mcnemar(body: &Value) -> Result<Value, String> {
    use statrs::distribution::Discrete;
    let odds = body["effect_size"]
        .as_f64()
        .filter(|v| (1e-6..=1e6).contains(v))
        .ok_or("Odds ratio must be between 0.000001 and 1000000")?;
    let discord = body["discordance"]
        .as_f64()
        .filter(|v| (1e-6..=1.0 - 1e-6).contains(v))
        .ok_or("Enter a discordant-pair probability between 0.000001 and 0.999999")?;
    let alpha = body["alpha"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v < 0.5)
        .ok_or("Invalid alpha")?;
    let two = match body["tails"].as_str().unwrap_or("two") {
        "one" => false,
        "two" => true,
        _ => return Err("Choose one or two tails".into()),
    };
    let balancing = body["balancing"].as_str().unwrap_or("equal");
    if !["equal", "minor", "closest"].contains(&balancing) {
        return Err("Invalid tail allocation".into());
    }
    let fast = body["fixed_discordance"].as_bool().unwrap_or(false);
    let probability = odds / (1.0 + odds);
    let mut cache = std::collections::HashMap::new();
    let mut conditional = |d: u64| {
        *cache.entry(d).or_insert_with(|| {
            if d == 0 {
                return (0.0, 0.0);
            }
            let (lo, hi, size) = rejection_region(d, 0.5, alpha, two, odds < 1.0, balancing);
            let (left, right) = tails(d, probability, lo, hi);
            (left + right, size)
        })
    };
    let mut at = |n: u64| {
        if fast {
            return conditional((n as f64 * discord).round() as u64);
        }
        let dist = Binomial::new(discord, n).unwrap();
        let center = (((n + 1) as f64 * discord).floor() as u64).min(n);
        let mass = dist.pmf(center);
        let (p, a) = conditional(center);
        let (mut power, mut size, mut total) = (p * mass, a * mass, mass);
        for upwards in [true, false] {
            let (mut k, mut w) = (center, mass);
            loop {
                if upwards {
                    if k == n {
                        break;
                    }
                    w *= (n - k) as f64 / (k + 1) as f64 * discord / (1.0 - discord);
                    k += 1;
                } else {
                    if k == 0 {
                        break;
                    }
                    w *= k as f64 / (n - k + 1) as f64 * (1.0 - discord) / discord;
                    k -= 1;
                }
                if w < 1e-20 {
                    break;
                }
                let (p, a) = conditional(k);
                power += w * p;
                size += w * a;
                total += w;
            }
        }
        (power / total, size / total)
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let n = match mode {
        "post_hoc" => body["sample_size"]
            .as_u64()
            .filter(|n| (1..=1_000_000).contains(n))
            .ok_or("Invalid pair count")?,
        "a_priori" => {
            let target = body["power"]
                .as_f64()
                .filter(|p| *p > 0.0 && *p < 1.0)
                .ok_or("Invalid target power")?;
            if odds == 1.0 {
                return Err("Sample size planning requires a non-null odds ratio".into());
            }
            (1..=100_000)
                .find(|n| at(*n).0 >= target)
                .ok_or("Required sample exceeds the exact search limit")?
        }
        _ => return Err("McNemar planning supports a priori and post hoc calculations".into()),
    };
    let (power, size) = at(n);
    Ok(
        json!({"test":"mcnemar","analysis_type":mode,"sample_size":n,"effect_size":odds,"discordance":discord,"alpha":alpha,"actual_alpha":size,"achieved_power":power,"target_power":body["power"],"balancing":balancing,"tails":if two{"two"}else{"one"},
    "p12":discord*probability,"p21":discord*(1.0-probability),"method":if fast{"Fixed discordance count approximation"}else{"Exact unconditional McNemar power"},
    "assumptions":if fast{"The expected number of discordant pairs is rounded to the nearest whole pair."}else{"Independent pairs with a binomial discordance count."}}),
    )
}
