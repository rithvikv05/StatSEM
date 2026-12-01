//! Unconditional power of Fisher's conditional test for two binomial samples.
use serde_json::{json, Value};
use statrs::distribution::{Binomial, Discrete};

fn binomial_masses(n: usize, p: f64) -> Vec<f64> {
    if p == 0.0 || p == 1.0 {
        let mut masses = vec![0.0; n + 1];
        masses[if p == 0.0 { 0 } else { n }] = 1.0;
        return masses;
    }
    let law = Binomial::new(p, n as u64).unwrap();
    (0..=n).map(|k| law.pmf(k as u64)).collect()
}

#[derive(Clone, Copy)]
enum Ordering {
    Fisher,
    Pearson,
    Likelihood,
}

impl Ordering {
    fn score(self, x: usize, total: usize, a: usize, b: usize, weight: f64) -> f64 {
        let expected = total as f64 * a as f64 / (a + b) as f64;
        match self {
            // Use the negative mass directly to avoid logarithms of zero.
            Self::Fisher => -weight,
            // Within a fixed margin the Pearson statistic is proportional
            // to the squared deviation of a single cell from its expectation.
            Self::Pearson => (x as f64 - expected).abs(),
            Self::Likelihood => {
                let y = total - x;
                let ey = total as f64 - expected;
                [
                    (x, expected),
                    (a - x, a as f64 - expected),
                    (y, ey),
                    (b - y, b as f64 - ey),
                ]
                .into_iter()
                .filter(|(count, _)| *count > 0)
                .map(|(count, e)| count as f64 * (count as f64 / e).ln())
                .sum()
            }
        }
    }
}
fn power(a: usize, b: usize, p: f64, q: f64, alpha: f64, two: bool, ordering: Ordering) -> f64 {
    let first = binomial_masses(a, p);
    let second = binomial_masses(b, q);
    let mut power = 0.0;
    let mut weights = vec![0.0; a.min(b) + 1];
    for total in 1..a + b {
        let low = total.saturating_sub(b);
        let high = total.min(a);
        let mode = ((total + 1) * (a + 1) / (a + b + 2)).clamp(low, high);
        // Conditional hypergeometric weights, scaled by the modal weight.
        weights[mode - low] = 1.0;
        let mut sum = 1.0;
        for x in mode..high {
            weights[x + 1 - low] = weights[x - low] * (a - x) as f64 * (total - x) as f64
                / ((x + 1) as f64 * (b - (total - x) + 1) as f64);
            sum += weights[x + 1 - low];
        }
        for x in (low + 1..=mode).rev() {
            weights[x - 1 - low] = weights[x - low] * x as f64 * (b - (total - x)) as f64
                / ((a - x + 1) as f64 * (total - x + 1) as f64);
            sum += weights[x - 1 - low];
        }
        let mut budget = alpha * sum;
        let (mut left, mut right) = (low, high);
        while left < right {
            let (wl, wr) = (weights[left - low], weights[right - low]);
            // Include both equal-probability tables in the two-sided p-value.
            let (sl, sr) = if two {
                (
                    ordering.score(left, total, a, b, wl),
                    ordering.score(right, total, a, b, wr),
                )
            } else {
                (0.0, 0.0)
            };
            let tie = two && (sl - sr).abs() <= 1e-12 * sl.abs().max(sr.abs());
            let take_left = if two { sl > sr || tie } else { p <= q };
            let take_right = !take_left || tie;
            let cost = if tie {
                wl + wr
            } else if take_left {
                wl
            } else {
                wr
            };
            if cost > budget + alpha * sum * 1e-12 {
                break;
            }
            budget -= cost;
            if take_left {
                power += first[left] * second[total - left];
                left += 1;
            }
            if take_right {
                power += first[right] * second[total - right];
                right -= 1;
            }
        }
    }
    power.clamp(0.0, 1.0)
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let probability = |key: &str| {
        body[key]
            .as_f64()
            .filter(|p| (0.0..=1.0).contains(p))
            .ok_or("Enter group probabilities between zero and one")
    };
    let (p, q) = (probability("proportion_1")?, probability("proportion_2")?);
    let alpha = body["alpha"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v < 0.5)
        .ok_or("Invalid alpha")?;
    let two = match body["tails"].as_str().unwrap_or("two") {
        "one" => false,
        "two" => true,
        _ => return Err("Choose one or two tails".into()),
    };
    let name = body["ordering"].as_str().unwrap_or("fisher");
    let ordering = match name {
        "fisher" => Ordering::Fisher,
        "pearson" => Ordering::Pearson,
        "likelihood" => Ordering::Likelihood,
        _ => return Err("Unknown exact-test table ordering".into()),
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let (a, b, achieved) = match mode {
        "post_hoc" => {
            let count = |key: &str| {
                body[key]
                    .as_u64()
                    .filter(|v| (1..=20_000).contains(v))
                    .map(|v| v as usize)
                    .ok_or("Invalid group size")
            };
            let (a, b) = (count("group_1")?, count("group_2")?);
            if body["sample_size"].as_u64() != Some((a + b) as u64) {
                return Err("Group sizes must sum to total N".into());
            }
            if a * b > 10_000_000 {
                return Err("Exact enumeration exceeds ten million tables".into());
            }
            (a, b, power(a, b, p, q, alpha, two, ordering))
        }
        "a_priori" => {
            let target = body["power"]
                .as_f64()
                .filter(|p| *p > 0.0 && *p < 1.0)
                .ok_or("Invalid target power")?;
            if p == q {
                return Err("Choose distinct event probabilities for sample-size planning".into());
            }
            let ratio = body["allocation_ratio"]
                .as_f64()
                .filter(|v| (0.1..=10.0).contains(v))
                .ok_or("Invalid allocation ratio")?;
            let mut found = None;
            for n in 2..=1000 {
                let a = ((n as f64 / (1.0 + ratio)).round() as usize).clamp(1, n - 1);
                let b = n - a;
                let value = power(a, b, p, q, alpha, two, ordering);
                if value >= target {
                    found = Some((a, b, value));
                    break;
                }
            }
            found.ok_or(
                "No qualifying design within the exact planning limit of 1000 participants",
            )?
        }
        _ => return Err("Fisher planning supports a priori and post hoc analysis".into()),
    };
    Ok(
        json!({"test":"fisher_exact","analysis_type":mode,"sample_size":a+b,"group_1":a,"group_2":b,"proportion_1":p,"proportion_2":q,"alpha":alpha,"tails":if two{"two"}else{"one"},"achieved_power":achieved,"target_power":body["power"],"method":"Exact unconditional power of Fisher’s test","ordering":if two {Some(name)}else{None},"assumptions":"Independent binomial samples. Rejection regions condition on the total number of successes."}),
    )
}
