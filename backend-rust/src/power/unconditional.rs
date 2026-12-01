//! Unconditional exact test ordered by the observed risk difference.
use serde_json::{Value, json};
use statrs::distribution::{Binomial, Discrete, DiscreteCDF, Hypergeometric};

#[derive(Clone, Copy)]
enum Null {
    Difference(f64),
    RiskRatio(f64),
    OddsRatio(f64),
}

impl Null {
    fn second(self, p: f64) -> f64 {
        match self {
            Self::Difference(value) => p + value,
            Self::RiskRatio(value) => p * value,
            Self::OddsRatio(value) => value * p / (1.0 - p + value * p),
        }
    }

    fn domain(self) -> (f64, f64) {
        match self {
            Self::Difference(value) => ((-value).max(0.0), (1.0 - value).min(1.0)),
            Self::RiskRatio(value) => (0.0, (1.0 / value).min(1.0)),
            Self::OddsRatio(_) => (0.0, 1.0),
        }
    }

    fn derivatives(self, lo: f64, hi: f64) -> (f64, f64) {
        match self {
            Self::Difference(_) => (1.0, 0.0),
            Self::RiskRatio(value) => (value, 0.0),
            Self::OddsRatio(value) => {
                let denom = (1.0 - lo + value * lo).min(1.0 - hi + value * hi);
                (
                    value / denom.powi(2),
                    2.0 * value * (value - 1.0).abs() / denom.powi(3),
                )
            }
        }
    }
}

struct Region {
    first: u64,
    second: u64,
    lower: Option<f64>,
    upper: Option<f64>,
    null: Null,
}

impl Region {
    fn mass(&self, p: f64, q: f64, upper: bool) -> f64 {
        let Some(cutoff) = (if upper { self.upper } else { self.lower }) else {
            return 0.0;
        };
        let first = Binomial::new(p, self.first).unwrap();
        let second = Binomial::new(q, self.second).unwrap();
        (0..=self.first)
            .map(|x| {
                let boundary =
                    (self.null.second(x as f64 / self.first as f64) + cutoff) * self.second as f64;
                let threshold = if upper {
                    (boundary - 1e-10).ceil()
                } else {
                    (boundary + 1e-10).floor()
                } as i64;
                let probability = match (upper, threshold) {
                    (true, value) if value <= 0 => 1.0,
                    (false, value) if value >= self.second as i64 => 1.0,
                    (_, value) if value < 0 || value > self.second as i64 => 0.0,
                    (true, value) => second.sf((value - 1) as u64),
                    (false, value) => second.cdf(value as u64),
                };
                first.pmf(x) * probability
            })
            .sum()
    }

    fn equal_null_size(&self, alpha: f64, tighten: bool) -> Option<f64> {
        let total = self.first + self.second;
        // Conditioning on the total gives Bernstein coefficients of the
        // rejection probability as a function of the common probability.
        let coefficients: Vec<_> = (0..=total)
            .map(|m| {
                let distribution = Hypergeometric::new(total, self.first, m).unwrap();
                let low = m.saturating_sub(self.second);
                let high = m.min(self.first);
                (low..=high)
                    .filter(|&x| {
                        let score =
                            (m - x) as f64 / self.second as f64 - x as f64 / self.first as f64;
                        self.lower.is_some_and(|limit| score <= limit + 1e-12)
                            || self.upper.is_some_and(|limit| score >= limit - 1e-12)
                    })
                    .map(|x| distribution.pmf(x))
                    .sum::<f64>()
            })
            .collect();
        bernstein_size(coefficients, alpha, tighten)
    }

    fn size(&self, alpha: f64, tighten: bool) -> Option<f64> {
        if matches!(
            self.null,
            Null::Difference(0.0) | Null::RiskRatio(1.0) | Null::OddsRatio(1.0)
        ) {
            return self.equal_null_size(alpha, tighten);
        }
        let clamp = |p: f64| self.null.second(p).clamp(0.0, 1.0);
        let mass = |p| self.mass(p, clamp(p), true) + self.mass(p, clamp(p), false);
        let (lo, hi) = self.null.domain();
        let mut intervals = vec![(lo, hi, mass(lo), mass(hi))];
        let mut bound: f64 = 0.0;
        let mut best: f64 = 0.0;
        while let Some((lo, hi, left, right)) = intervals.pop() {
            // Each upper-tail event decreases in p and increases in q.
            // The lower tail has the opposite monotonicity.
            let monotone = self.mass(lo, clamp(hi), true) + self.mass(hi, clamp(lo), false);
            // Two derivatives of the multi-affine Bernoulli expectation
            // give ordered pairs of variables and a second difference in
            // [-2, 2]. Bound the interpolation error by M * width² / 8.
            let (slope, curvature) = self.null.derivatives(lo, hi);
            let chain = self.first as f64 + self.second as f64 * slope;
            let second_derivative = 2.0 * chain * chain + self.second as f64 * curvature;
            let interpolation = left.max(right) + second_derivative * (hi - lo).powi(2) / 8.0;
            let upper = monotone.min(interpolation);
            let mid = (lo + hi) / 2.0;
            let middle = mass(mid);
            best = best.max(left).max(middle).max(right);
            if best > alpha {
                return None;
            }
            if upper <= alpha && (!tighten || upper <= best + 0.0001) {
                bound = bound.max(upper);
            } else if hi - lo <= 0.0000001 {
                if upper > alpha {
                    return None;
                }
                bound = bound.max(upper);
            } else {
                intervals.push((lo, mid, left, middle));
                intervals.push((mid, hi, middle, right));
            }
        }
        Some(bound.min(alpha))
    }
}

fn bernstein_size(coefficients: Vec<f64>, alpha: f64, tighten: bool) -> Option<f64> {
    let total = coefficients.len() - 1;
    let mut pending = vec![(coefficients, 0)];
    let mut bound: f64 = 0.0;
    let mut best: f64 = 0.0;
    while let Some((mut coefficients, depth)) = pending.pop() {
        best = best.max(coefficients[0]).max(coefficients[total]);
        if best > alpha {
            return None;
        }
        let upper = coefficients.iter().copied().fold(0.0, f64::max);
        if upper <= alpha && (!tighten || upper <= best + 0.0001 || depth >= 20) {
            bound = bound.max(upper);
            continue;
        }
        if depth >= 20 {
            return None;
        }
        let mut left = Vec::with_capacity(total + 1);
        let mut right = Vec::with_capacity(total + 1);
        // De Casteljau subdivision preserves the polynomial and bounds
        // it on each half by that half's maximum coefficient.
        for width in (1..=total + 1).rev() {
            left.push(coefficients[0]);
            right.push(coefficients[width - 1]);
            for i in 0..width - 1 {
                coefficients[i] = (coefficients[i] + coefficients[i + 1]) / 2.0;
            }
        }
        right.reverse();
        pending.push((left, depth + 1));
        pending.push((right, depth + 1));
    }
    Some(bound)
}

fn ordered_equality(
    a: u64,
    b: u64,
    p: f64,
    q: f64,
    alpha: f64,
    two: bool,
    ordering: &str,
    report: bool,
) -> (f64, f64) {
    let total = a + b;
    let mut tables = Vec::new();
    let first = Binomial::new(p, a).unwrap();
    let second = Binomial::new(q, b).unwrap();
    let log_term = |count: u64| {
        if count == 0 {
            0.0
        } else {
            count as f64 * (count as f64).ln()
        }
    };
    for m in 0..=total {
        let law = Hypergeometric::new(total, a, m).unwrap();
        for x in m.saturating_sub(b)..=m.min(a) {
            let y = m - x;
            let (r, s) = (x as f64 / a as f64, y as f64 / b as f64);
            let combined = m as f64 / total as f64;
            let inverse = 1.0 / a as f64 + 1.0 / b as f64;
            let delta = s - r;
            let directed = if two {
                delta.abs()
            } else if q >= p {
                delta
            } else {
                -delta
            };
            let score = if ordering == "likelihood" {
                if directed <= 0.0 {
                    0.0
                } else {
                    2.0 * (log_term(x)
                        + log_term(y)
                        + log_term(a - x)
                        + log_term(b - y)
                        + log_term(total)
                        - log_term(a)
                        - log_term(b)
                        - log_term(m)
                        - log_term(total - m))
                    .max(0.0)
                }
            } else {
                let variance = match ordering {
                    "unpooled" | "unpooled_cc" => {
                        r * (1.0 - r) / a as f64 + s * (1.0 - s) / b as f64
                    }
                    "t" => {
                        (a as f64 * r * (1.0 - r) + b as f64 * s * (1.0 - s)) * inverse
                            / (total - 2).max(1) as f64
                    }
                    _ => combined * (1.0 - combined) * inverse,
                };
                let change = directed
                    - if ordering.ends_with("_cc") {
                        0.5 * inverse
                    } else {
                        0.0
                    };
                if change <= 0.0 {
                    0.0
                } else if variance == 0.0 {
                    f64::INFINITY
                } else {
                    change / variance.sqrt()
                }
            };
            if score > 0.0 {
                tables.push((score, m as usize, law.pmf(x), first.pmf(x) * second.pmf(y)));
            }
        }
    }
    tables.sort_unstable_by(|x, y| y.0.total_cmp(&x.0));
    let mut ends = Vec::new();
    for index in 1..=tables.len() {
        if index == tables.len()
            || (tables[index].0 != tables[index - 1].0
                && (tables[index].0 - tables[index - 1].0).abs() > 1e-11)
        {
            ends.push(index);
        }
    }
    let coefficients = |end| {
        let mut weights = vec![0.0; total as usize + 1];
        for &(_, m, weight, _) in &tables[..end] {
            weights[m] += weight;
        }
        weights
    };
    let (mut lo, mut hi) = (0, ends.len());
    let mut size = 0.0;
    while lo < hi {
        let mid = (lo + hi) / 2;
        if let Some(bound) = bernstein_size(coefficients(ends[mid]), alpha, false) {
            size = bound;
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo == 0 {
        return (0.0, 0.0);
    }
    let end = ends[lo - 1];
    if report {
        size = bernstein_size(coefficients(end), alpha, true).unwrap_or(size);
    }
    (tables[..end].iter().map(|table| table.3).sum(), size)
}

fn evaluate(
    a: u64,
    b: u64,
    p: f64,
    q: f64,
    null: Null,
    alpha: f64,
    two: bool,
    report_bound: bool,
) -> (f64, f64) {
    let increasing = q >= null.second(p);
    let mut scores: Vec<_> = (0..=a)
        .flat_map(|x| {
            (0..=b).map(move |y| {
                let delta = y as f64 / b as f64 - null.second(x as f64 / a as f64);
                if two {
                    delta.abs()
                } else if increasing {
                    delta
                } else {
                    -delta
                }
            })
        })
        .collect();
    scores.sort_unstable_by(f64::total_cmp);
    scores.dedup_by(|left, right| (*left - *right).abs() <= 1e-13);
    let region = |score: f64| Region {
        first: a,
        second: b,
        lower: (two || !increasing).then_some(-score),
        upper: (two || increasing).then_some(score),
        null,
    };
    let mut lo = 0;
    let mut hi = scores.len();
    let mut size = 0.0;
    while lo < hi {
        let mid = (lo + hi) / 2;
        if scores[mid] > 1e-12 {
            if let Some(bound) = region(scores[mid]).size(alpha, false) {
                size = bound;
                hi = mid;
                continue;
            }
        }
        lo = mid + 1;
    }
    if lo == scores.len() {
        return (0.0, 0.0);
    }
    let rejection = region(scores[lo]);
    if report_bound {
        size = rejection.size(alpha, true).unwrap_or(size);
    }
    (
        rejection.mass(p, q, true) + rejection.mass(p, q, false),
        size,
    )
}

fn approximate(
    a: u64,
    b: u64,
    p: f64,
    q: f64,
    null: Null,
    z: f64,
    two: bool,
) -> Result<f64, String> {
    // Fit the constrained null to expected counts under the alternative.
    let loglik = |observed: f64, expected: f64| {
        let expected = expected.clamp(1e-15, 1.0 - 1e-15);
        observed * expected.ln() + (1.0 - observed) * (-expected).ln_1p()
    };
    let (mut lo, mut hi) = null.domain();
    let likelihood = |u| a as f64 * loglik(p, u) + b as f64 * loglik(q, null.second(u));
    for _ in 0..48 {
        let left = lo + (hi - lo) / 3.0;
        let right = hi - (hi - lo) / 3.0;
        if likelihood(left) > likelihood(right) {
            hi = right;
        } else {
            lo = left;
        }
    }
    let p0 = (lo + hi) / 2.0;
    let q0 = null.second(p0).clamp(0.0, 1.0);
    let variance = |u: f64, v: f64| {
        let (slope, _) = null.derivatives(u, u);
        slope.powi(2) * u * (1.0 - u) / a as f64 + v * (1.0 - v) / b as f64
    };
    let spread = variance(p, q).sqrt();
    if spread == 0.0 {
        return Err("Normal approximation requires nonzero variance under the alternative".into());
    }
    let threshold = z * variance(p0, q0).sqrt();
    let shift = (q - null.second(p)).abs();
    let cdf = crate::inference::normal_cdf;
    Ok(cdf((shift - threshold) / spread)
        + if two {
            cdf((-shift - threshold) / spread)
        } else {
            0.0
        })
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let probability = |key: &str| {
        body[key]
            .as_f64()
            .filter(|p| (0.0..=1.0).contains(p))
            .ok_or("Enter event probabilities between zero and one")
    };
    let (p, q) = (probability("proportion_1")?, probability("proportion_2")?);
    let kind = body["null_measure"].as_str().unwrap_or("difference");
    let null = match kind {
        "difference" => Null::Difference(
            body["null_difference"]
                .as_f64()
                .filter(|v| v.abs() < 1.0)
                .ok_or("Enter a null difference strictly between −1 and 1")?,
        ),
        "risk_ratio" | "odds_ratio" => {
            let ratio = body["null_ratio"]
                .as_f64()
                .filter(|v| (0.01..=100.0).contains(v))
                .ok_or("Enter a null ratio between 0.01 and 100")?;
            if kind == "risk_ratio" {
                Null::RiskRatio(ratio)
            } else {
                Null::OddsRatio(ratio)
            }
        }
        _ => return Err("Choose a difference, risk ratio or odds ratio".into()),
    };
    let ordering = body["exact_ordering"].as_str().unwrap_or("raw");
    if !matches!(
        ordering,
        "raw" | "pooled" | "pooled_cc" | "unpooled" | "unpooled_cc" | "likelihood" | "t"
    ) {
        return Err("Choose a supported exact table ordering".into());
    }
    if ordering != "raw"
        && !matches!(
            null,
            Null::Difference(0.0) | Null::RiskRatio(1.0) | Null::OddsRatio(1.0)
        )
    {
        return Err("This table ordering requires an equality null".into());
    }
    let alpha = body["alpha"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v < 0.5)
        .ok_or("Invalid alpha")?;
    let two = match body["tails"].as_str().unwrap_or("two") {
        "two" => true,
        "one" => false,
        _ => return Err("Choose one or two tails".into()),
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let switch_after = if body["exact_through"].is_null() {
        None
    } else {
        Some(
            body["exact_through"]
                .as_u64()
                .filter(|n| (0..=120).contains(n))
                .ok_or("Choose an exact search cutoff between 0 and 120")?,
        )
    };
    let z = -crate::inference::normal_ppf(if two { alpha / 2.0 } else { alpha });
    let exact_power = |a, b, tighten| {
        if ordering == "raw" {
            evaluate(a, b, p, q, null, alpha, two, tighten)
        } else {
            ordered_equality(a, b, p, q, alpha, two, ordering, tighten)
        }
    };
    let (a, b, power, size) = match mode {
        "post_hoc" => {
            let count = |key: &str| {
                body[key]
                    .as_u64()
                    .filter(|v| (1..=1_000_000).contains(v))
                    .ok_or("Enter group sizes between 1 and one million")
            };
            let (a, b) = (count("group_1")?, count("group_2")?);
            if body["sample_size"].as_u64() != Some(a + b) {
                return Err("Group sizes must sum to total N".into());
            }
            if switch_after.is_some_and(|n| a + b > n) {
                (a, b, approximate(a, b, p, q, null, z, two)?, None)
            } else {
                if a > 200 || b > 200 {
                    return Err("Exact post hoc power supports at most 200 per group. Select a normal approximation cutoff for larger sizes".into());
                }
                let (power, size) = exact_power(a, b, true);
                (a, b, power, Some(size))
            }
        }
        "a_priori" => {
            let target = body["power"]
                .as_f64()
                .filter(|v| *v > alpha && *v < 1.0)
                .ok_or("Target power must exceed alpha and be below one")?;
            let ratio = body["allocation_ratio"]
                .as_f64()
                .filter(|v| (0.1..=10.0).contains(v))
                .ok_or("Invalid allocation ratio")?;
            if (q - null.second(p)).abs() < 1e-12 {
                return Err("Choose an alternative difference distinct from the null".into());
            }
            let allocation = |n| {
                let a = ((n as f64 / (1.0 + ratio)).round() as u64).clamp(1, n - 1);
                (a, n - a)
            };
            let limit = switch_after.unwrap_or(120);
            let exact = (2..=limit).find_map(|n| {
                let (a, b) = allocation(n);
                let (power, _) = exact_power(a, b, false);
                (power >= target).then(|| {
                    let (power, size) = exact_power(a, b, true);
                    (a, b, power, Some(size))
                })
            });
            if let Some(result) = exact {
                result
            } else if switch_after.is_some() {
                let power_at = |n| {
                    let (a, b) = allocation(n);
                    approximate(a, b, p, q, null, z, two)
                };
                let mut lo = (limit + 1).max(2);
                let mut hi = 1_000_000;
                if power_at(hi)? < target {
                    return Err("No qualifying allocation through one million participants".into());
                }
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if power_at(mid)? >= target {
                        hi = mid;
                    } else {
                        lo = mid + 1;
                    }
                }
                let (a, b) = allocation(lo);
                (a, b, power_at(lo)?, None)
            } else {
                return Err("No qualifying exact allocation through 120 participants".into());
            }
        }
        _ => {
            return Err(
                "The unconditional exact test supports a priori and post hoc analysis".into(),
            );
        }
    };
    Ok(json!({
        "test": "proportions_unconditional", "analysis_type": mode, "sample_size": a + b,
        "group_1": a, "group_2": b, "proportion_1": p, "proportion_2": q,
        "null_difference": if kind=="difference" {body["null_difference"].clone()} else {Value::Null},
        "null_ratio": if kind!="difference" {body["null_ratio"].clone()} else {Value::Null}, "null_measure":kind, "alpha": alpha, "size_upper_bound": size,
        "tails": if two { "two" } else { "one" }, "achieved_power": power,
        "target_power": body["power"], "method": if size.is_some() {"Exact unconditional two-proportion test"} else {"Two-proportion normal approximation"},
        "exact_through":switch_after, "exact_ordering":size.and(Some(ordering)),
        "assumptions": if size.is_none() {"Independent binomial samples with adequate expected counts. Normal approximation uses an expected-count constrained null and delta-method variance."} else {"Independent binomial samples. The rejection region uses the selected table ordering. Null size is bounded over all feasible event probabilities."}
    }))
}
