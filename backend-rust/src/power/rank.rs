//! Lehmann normal approximation for continuous location-shift alternatives.
use crate::inference::{normal_cdf, normal_ppf};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
enum Parent {
    Normal,
    Laplace,
    Logistic,
    Uniform,
}

impl Parent {
    fn density_cdf(self, x: f64) -> (f64, f64) {
        match self {
            Self::Normal => (
                (-0.5 * x * x).exp() / (2.0 * std::f64::consts::PI).sqrt(),
                normal_cdf(x),
            ),
            Self::Laplace => {
                let k = std::f64::consts::SQRT_2;
                let tail = 0.5 * (-k * x.abs()).exp();
                (k * tail, if x < 0.0 { tail } else { 1.0 - tail })
            }
            Self::Logistic => {
                let k = std::f64::consts::PI / 3_f64.sqrt();
                let t = (-k * x.abs()).exp();
                (
                    k * t / (1.0 + t).powi(2),
                    if x < 0.0 {
                        t / (1.0 + t)
                    } else {
                        1.0 / (1.0 + t)
                    },
                )
            }
            Self::Uniform => {
                let a = 3_f64.sqrt();
                (
                    if x.abs() <= a { 0.5 / a } else { 0.0 },
                    ((x / a + 1.0) * 0.5).clamp(0.0, 1.0),
                )
            }
        }
    }
}

struct Moments {
    p: f64,
    q: f64,
    pair_cov: f64,
    sign_cov: f64,
    other_pair_cov: f64,
    third: f64,
}

impl Moments {
    fn new(parent: Parent, d: f64, independent: bool, relative_sd: f64) -> Self {
        let p = parent.density_cdf(d).1;
        let shift = if independent { d } else { 2.0 * d };
        let limit = match parent {
            Parent::Normal => 12.0,
            Parent::Uniform => 3_f64.sqrt(),
            _ => 32.0,
        };
        let scale = if independent { relative_sd } else { 1.0 };
        let mut cuts = vec![
            -limit,
            limit,
            0.0,
            -d,
            -shift / scale,
            (-3_f64.sqrt() - shift) / scale,
            (3_f64.sqrt() - shift) / scale,
        ];
        cuts.retain(|x| x.abs() <= limit);
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        // Composite Simpson quadrature split at density, sign and CDF boundaries.
        // Integrate centered products in a second pass to preserve small variances.
        let integrate = |center: Option<f64>| {
            let mut sum = [0.0; 2];
            for interval in cuts.windows(2) {
                let (a, b) = (interval[0], interval[1]);
                let panels = 2 * ((b - a) * 40.0).ceil().max(1.0) as usize;
                let h = (b - a) / panels as f64;
                let sign = if (a + b) / 2.0 > -d { 1.0 } else { 0.0 };
                for i in 0..=panels {
                    let x = if i == panels { b } else { a + i as f64 * h };
                    let (density, _) = parent.density_cdf(x);
                    let c = parent.density_cdf(x * scale + shift).1;
                    let weight = if i == 0 || i == panels {
                        1.0
                    } else if i % 2 == 0 {
                        2.0
                    } else {
                        4.0
                    };
                    let w = density * weight * h / 3.0;
                    if let Some(q) = center {
                        sum[0] += w * (c - q).powi(2);
                        sum[1] += w * (sign - p) * (c - q);
                    } else {
                        sum[0] += w * c;
                    }
                }
            }
            sum
        };
        let q = integrate(None)[0].clamp(0.0, 1.0);
        let [pair_cov, sign_cov] = integrate(Some(q));
        let other_pair_cov = if independent && relative_sd != 1.0 {
            // Reversing the groups complements the event and preserves its
            // centered second moment. Use the reciprocal scale for that arm.
            Self::reversed_covariance(parent, d, relative_sd, q, limit)
        } else {
            pair_cov
        };
        Self {
            p,
            q,
            pair_cov,
            sign_cov,
            other_pair_cov,
            third: pair_cov + q * q,
        }
    }

    fn reversed_covariance(parent: Parent, shift: f64, scale: f64, mean: f64, limit: f64) -> f64 {
        let mut cuts = [
            -limit,
            limit,
            0.0,
            -shift,
            -shift - scale * 3_f64.sqrt(),
            -shift + scale * 3_f64.sqrt(),
        ];
        cuts.sort_by(f64::total_cmp);
        let mut variance = 0.0;
        for interval in cuts.windows(2) {
            let (left, right) = (interval[0].max(-limit), interval[1].min(limit));
            if right <= left {
                continue;
            }
            let steps = 2 * ((right - left) * 80.0).ceil() as usize;
            let step = (right - left) / steps as f64;
            for i in 0..=steps {
                let x = left + i as f64 * step;
                let density = parent.density_cdf(x).0;
                let conditional = parent.density_cdf((x + shift) / scale).1;
                let weight = if i == 0 || i == steps {
                    1.0
                } else if i % 2 == 0 {
                    2.0
                } else {
                    4.0
                };
                variance += weight * density * (conditional - mean).powi(2) * step / 3.0;
            }
        }
        variance
    }

    fn power(&self, a: usize, b: usize, alpha: f64, two: bool, correct: bool) -> f64 {
        let n = a as f64;
        let (delta, var, null_var) = if b > 0 {
            let m = b as f64;
            (
                n * m * (self.q - 0.5),
                n * m
                    * (self.q * (1.0 - self.q)
                        + (n - 1.0) * self.pair_cov
                        + (m - 1.0) * self.other_pair_cov),
                n * m * (n + m + 1.0) / 12.0,
            )
        } else {
            let pairs = n * (n - 1.0) / 2.0;
            (
                n * (self.p - 0.5) + pairs * (self.q - 0.5),
                n * self.p * (1.0 - self.p)
                    + pairs * self.q * (1.0 - self.q)
                    + 4.0 * pairs * self.sign_cov
                    + 2.0 * pairs * (n - 2.0) * self.pair_cov,
                n * (n + 1.0) * (2.0 * n + 1.0) / 24.0,
            )
        };
        let cutoff = -normal_ppf(alpha / if two { 2.0 } else { 1.0 }) * null_var.sqrt()
            + if correct { 0.5 } else { 0.0 };
        if var <= 0.0 {
            return f64::from(delta > cutoff);
        }
        normal_cdf((delta - cutoff) / var.sqrt())
            + if two {
                normal_cdf((-delta - cutoff) / var.sqrt())
            } else {
                0.0
            }
    }
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let independent = body["test"] == "mann_whitney";
    let parent_name = body["parent"].as_str().unwrap_or("normal");
    let parent = match parent_name {
        "normal" => Parent::Normal,
        "logistic" => Parent::Logistic,
        "laplace" => Parent::Laplace,
        "uniform" => Parent::Uniform,
        _ => return Err("Unsupported parent distribution".into()),
    };
    let relative_sd = if independent && !body["relative_sd"].is_null() {
        body["relative_sd"]
            .as_f64()
            .filter(|v| (0.1..=10.0).contains(v))
            .ok_or("Relative SD must be between 0.1 and 10")?
    } else {
        1.0
    };
    let efficiency = match body["rank_method"].as_str().unwrap_or("lehmann") {
        "lehmann" | "manual" => None,
        "are" if relative_sd == 1.0 => Some(if body["rank_efficiency"].is_null() {
            match parent {
                Parent::Normal => 3.0 / std::f64::consts::PI,
                Parent::Logistic => std::f64::consts::PI.powi(2) / 9.0,
                Parent::Laplace => 1.5,
                Parent::Uniform => 1.0,
            }
        } else {
            body["rank_efficiency"]
                .as_f64()
                .filter(|v| (0.75..=5.0).contains(v))
                .ok_or("Efficiency must be between 0.75 and 5")?
        }),
        _ => {
            return Err("The efficiency approximation requires equal scales".into());
        }
    };
    let correct = efficiency.is_none() && body["continuity"].as_bool().unwrap_or(false);
    let two = match body["tails"].as_str().unwrap_or("two") {
        "one" => false,
        "two" => true,
        _ => return Err("Choose one or two tails".into()),
    };
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let number = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let manual = body["rank_method"] == "manual";
    if manual && mode == "sensitivity" {
        return Err(
            "Sensitivity requires a parent distribution or the efficiency approximation".into(),
        );
    }
    let manual_moments = if manual {
        let moment = |key: &str| {
            number(key).and_then(|value| {
                if (0.0..=1.0).contains(&value) {
                    Ok(value)
                } else {
                    Err(format!("{key} must be between zero and one"))
                }
            })
        };
        let (p, q, third) = if independent {
            let q = moment("moment_p1")?;
            (0.5, q, moment("moment_p2")?)
        } else {
            (
                moment("moment_p1")?,
                moment("moment_p2")?,
                moment("moment_p3")?,
            )
        };
        let reverse = if independent {
            moment("moment_p3")?
        } else {
            third
        };
        if third < q * q - 1e-12 || reverse < q * q - 1e-12 || third > q || reverse > q {
            return Err("Each conditional second moment must lie between the square of its mean and its mean".into());
        }
        let cross = if independent {
            p * q
        } else {
            moment("moment_joint")?
        };
        let cross_bound = (p * (1.0 - p) * (third - q * q).max(0.0)).sqrt();
        if cross < (p + q - 1.0).max(0.0)
            || cross > p.min(q)
            || (cross - p * q).abs() > cross_bound + 1e-12
        {
            return Err(
                "The joint sign and sum probability is incompatible with the other moments".into(),
            );
        }
        if (if independent { q } else { p.min(q) }) < 0.5 {
            return Err("Enter moments for the positive shift direction".into());
        }
        Some(Moments {
            p,
            q,
            third,
            pair_cov: (third - q * q).max(0.0),
            other_pair_cov: (reverse - q * q).max(0.0),
            sign_cov: cross - p * q,
        })
    } else {
        None
    };
    let size = |key: &str| {
        body[key]
            .as_u64()
            .filter(|v| (2..=1_000_000).contains(v))
            .map(|v| v as usize)
            .ok_or("Invalid sample size")
    };
    let mut d = if manual || mode == "sensitivity" {
        0.0
    } else {
        number("effect_size")?
    };
    if !(0.0..=10.0).contains(&d) {
        return Err("Enter a standardized shift between zero and 10".into());
    }
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        number("alpha")?
    };
    if !(alpha > 0.0 && alpha < 0.5) {
        return Err("Alpha must be between zero and 0.5".into());
    }
    let target = if matches!(mode, "sensitivity" | "criterion" | "a_priori") {
        Some(
            body["power"]
                .as_f64()
                .filter(|v| *v > 0.0 && *v < 1.0)
                .ok_or("Invalid target power")?,
        )
    } else {
        None
    };
    let evaluate =
        |moments: &Moments, d: f64, a: usize, b: usize, alpha: f64| -> Result<f64, String> {
            let Some(k) = efficiency else {
                return Ok(moments.power(a, b, alpha, two, correct));
            };
            let effective_n = if independent {
                k * a as f64 * b as f64 / (a + b) as f64
            } else {
                k * a as f64
            };
            let delta = d * effective_n.sqrt();
            let df = k * (a + b) as f64 - if independent { 2.0 } else { 1.0 };
            if two {
                super::inference::regression_power(1.0, df, delta * delta, alpha)
            } else {
                Ok(super::one_sided_t_power(df, delta, alpha))
            }
        };
    let mut moments =
        manual_moments.unwrap_or_else(|| Moments::new(parent, d, independent, relative_sd));
    let mut curve = Vec::new();
    let (a, b) = if mode == "a_priori" {
        if !manual && d == 0.0 {
            return Err("Sample size planning requires a nonzero shift".into());
        }
        let ratio = if independent {
            number("allocation_ratio")?
        } else {
            1.0
        };
        if !(0.1..=10.0).contains(&ratio) {
            return Err("Invalid group allocation ratio".into());
        }
        let second = |n: usize| {
            if independent {
                (n as f64 * ratio).ceil() as usize
            } else {
                0
            }
        };
        let minimum = if independent {
            (2..).find(|n| second(*n) >= 2).unwrap()
        } else {
            2
        };
        let mut lo = minimum;
        let mut hi = minimum;
        let cap = if independent {
            (1_000_000.0 / (1.0 + ratio)).floor() as usize
        } else {
            1_000_000
        };
        while evaluate(&moments, d, hi, second(hi), alpha)? < target.unwrap() {
            if hi == cap {
                return Err("Required sample exceeds one million".into());
            }
            hi = (hi * 2).min(cap);
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if evaluate(&moments, d, mid, second(mid), alpha)? >= target.unwrap() {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        for pct in [50, 75, 100, 125, 150] {
            let n = (lo * pct / 100).clamp(minimum, cap);
            let total = n + second(n);
            if curve
                .last()
                .is_some_and(|v: &Value| v["sample_size"] == total)
            {
                continue;
            }
            curve
                .push(json!({"sample_size":total,"power":evaluate(&moments,d,n,second(n),alpha)?}));
        }
        (lo, second(lo))
    } else {
        let total = size("sample_size")?;
        let (a, b) = if independent {
            (size("group_1")?, size("group_2")?)
        } else {
            (total, 0)
        };
        if a + b != total {
            return Err("Group sizes must add to the total".into());
        }
        if mode != "post_hoc" {
            let sensitivity = mode == "sensitivity";
            let ratio = if mode == "compromise" {
                number("beta_alpha_ratio")?
            } else {
                1.0
            };
            if !matches!(mode, "sensitivity" | "criterion" | "compromise") || ratio <= 0.0 {
                return Err("Invalid analysis settings".into());
            }
            let residual = |x| -> Result<f64, String> {
                let value = if sensitivity {
                    evaluate(
                        &Moments::new(parent, x, independent, relative_sd),
                        x,
                        a,
                        b,
                        alpha,
                    )?
                } else {
                    evaluate(&moments, d, a, b, x)?
                };
                Ok(value - target.unwrap_or(1.0 - ratio * x))
            };
            let (mut lo, mut hi) = if sensitivity {
                (0.0, 10.0)
            } else {
                (1e-9, 0.499999999)
            };
            if residual(hi)? < 0.0 {
                return Err("Target is outside the supported range".into());
            }
            if residual(lo)? >= 0.0 {
                if sensitivity {
                    hi = lo;
                } else {
                    return Err("Target is outside the supported alpha range".into());
                }
            }
            for _ in 0..50 {
                let mid = (lo + hi) / 2.0;
                if residual(mid)? < 0.0 {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            if sensitivity {
                d = hi;
                moments = Moments::new(parent, d, independent, relative_sd);
            } else {
                alpha = hi;
            }
        }
        (a, b)
    };
    let power = evaluate(&moments, d, a, b, alpha)?;
    let df = efficiency.map(|k| k * (a + b) as f64 - if independent { 2.0 } else { 1.0 });
    let tail = alpha / if two { 2.0 } else { 1.0 };
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"sample_size":a+b,"group_1":independent.then_some(a),"group_2":independent.then_some(b),
        "critical_z":efficiency.is_none().then(||-normal_ppf(tail)),"critical_t":df.map(|v|super::critical_t(v,tail)),"df2":df,"efficiency":efficiency,"effect_size":(!manual).then_some(d),"achieved_power":power,"alpha":alpha,"beta":1.0-power,
        "target_power":target,"beta_alpha_ratio":body["beta_alpha_ratio"],"curve":curve,"tails":if two{"two"}else{"one"},
        "parent":(!manual).then_some(parent_name),"relative_sd":independent.then_some(relative_sd),"continuity":correct,"method":if efficiency.is_some() {"Asymptotic relative efficiency approximation"} else if manual {"Normal approximation with supplied rank moments"} else {"Lehmann normal approximation"},"assumptions":"Continuous symmetric parent distributions. The null uses a common distribution. For independent groups, d uses the group 1 SD and relative SD under the alternative is group 2 SD divided by group 1 SD.",
        "moments":if efficiency.is_some() {Value::Null} else if independent {json!({"p1":moments.q,"p2":moments.third,"p3":moments.other_pair_cov + moments.q * moments.q})} else if manual {json!({"p1":moments.p,"p2":moments.q,"p3":moments.third,"joint":moments.sign_cov+moments.p*moments.q})} else {json!({"p1":moments.p,"p2":moments.q,"p3":moments.third})}}),
    )
}
