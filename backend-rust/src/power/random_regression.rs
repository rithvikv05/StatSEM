//! Exact distribution of squared sample multiple correlation under multivariate normal sampling.
use serde_json::{Value, json};
use statrs::function::beta::beta_reg;

pub(super) struct MultipleCorrelation {
    first: usize,
    weights: Vec<f64>,
    a: f64,
    b: f64,
}
impl MultipleCorrelation {
    pub(super) fn new(n: usize, p: usize, r2: f64) -> Result<Self, String> {
        let shape = (n - 1) as f64 / 2.0;
        let mode = ((shape - 1.0) * r2 / (1.0 - r2)).floor() as usize;
        if mode > 10_000_000 || (shape * r2).sqrt() / (1.0 - r2) > 50_000.0 {
            return Err("Distribution exceeds the supported numerical range".into());
        }
        // Mixing the conditional noncentral F over random predictor sums of squares
        // gives negative-binomial weights. Start at the mode to avoid underflow.
        let mut first = mode;
        let mut weights = vec![1.0];
        let mut w = 1.0;
        while first > 0 {
            w *= first as f64 / ((shape + first as f64 - 1.0) * r2);
            first -= 1;
            weights.push(w);
            if w < 1e-17 {
                break;
            }
        }
        weights.reverse();
        w = 1.0;
        let mut k = mode;
        while r2 > 0.0 {
            w *= (shape + k as f64) * r2 / (k + 1) as f64;
            weights.push(w);
            if w < 1e-17 {
                break;
            }
            k += 1;
        }
        let sum = weights.iter().sum::<f64>();
        for w in &mut weights {
            *w /= sum;
        }
        Ok(Self {
            first,
            weights,
            a: p as f64 / 2.0,
            b: (n - p - 1) as f64 / 2.0,
        })
    }
    pub(super) fn tail(&self, x: f64, upper: bool) -> f64 {
        self.weights
            .iter()
            .enumerate()
            .map(|(j, w)| {
                let a = self.a + (self.first + j) as f64;
                w * if upper {
                    beta_reg(self.b, a, 1.0 - x)
                } else {
                    beta_reg(a, self.b, x)
                }
            })
            .sum()
    }
}

struct LeeF {
    numerator_df: f64,
    denominator_df: f64,
    scale: f64,
    noncentrality: f64,
}

impl LeeF {
    fn new(n: usize, predictors: usize, rho_squared: f64) -> Result<Self, String> {
        // Match the first three cumulants of the numerator of the odds
        // transform of R² to a scaled noncentral chi-square.
        let p = predictors as f64;
        let v = (n - 1) as f64;
        let w = 1.0 / (1.0 - rho_squared);
        let a = v * (w - 1.0) + p;
        let b = v * (w * w - 1.0) + p;
        let c = v * (w.powi(3) - 1.0) + p;
        let discriminant = (v * (v - p) * w).sqrt() * (w - 1.0);
        let scale = c / (b + discriminant);
        let noncentrality = ((b / scale - a) / scale).max(0.0);
        let numerator_df = a / scale - noncentrality;
        if !(numerator_df > 0.0 && noncentrality.is_finite()) {
            return Err("Three-cumulant approximation is outside the supported range".into());
        }
        Ok(Self {
            numerator_df,
            denominator_df: (n - predictors - 1) as f64,
            scale,
            noncentrality,
        })
    }
}
enum Distribution {
    Multiple(MultipleCorrelation),
    Lee(LeeF),
    Pearson(super::pearson::Pearson),
    FisherZ { center: f64, inverse_se: f64 },
}
impl Distribution {
    fn tail(&self, x: f64, upper: bool) -> Result<f64, String> {
        Ok(match self {
            Self::Multiple(law) => law.tail(x, upper),
            Self::Lee(law) => {
                let statistic = x / (1.0 - x) * law.denominator_df / (law.numerator_df * law.scale);
                let cdf = crate::inference::noncentral_f_cdf(
                    statistic,
                    law.numerator_df,
                    law.denominator_df,
                    law.noncentrality,
                )?;
                if upper { 1.0 - cdf } else { cdf }
            }
            Self::Pearson(law) => law.tail(x, upper),
            Self::FisherZ { center, inverse_se } => {
                let z = (x.atanh() - center) * inverse_se;
                crate::inference::normal_cdf(if upper { -z } else { z })
            }
        })
    }
    fn critical(&self, alpha: f64, upper: bool) -> Result<f64, String> {
        let (mut lo, mut hi) = (
            if matches!(self, Self::Pearson(_) | Self::FisherZ { .. }) {
                -1.0
            } else {
                0.0
            },
            1.0,
        );
        for _ in 0..52 {
            let mid = (lo + hi) / 2.0;
            if (self.tail(mid, upper)? > alpha) == upper {
                lo = mid
            } else {
                hi = mid
            }
        }
        Ok((lo + hi) / 2.0)
    }
}

pub fn analyze(body: &Value) -> Result<Value, String> {
    let approximate = body["test"] == "pearson_z";
    let pearson = approximate || body["test"] == "pearson_exact";
    let lee = !pearson && body["r2_method"] == "lee";
    let minimum_n = if approximate { 4 } else { 3 };
    let number = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let prob = |key: &str| {
        number(key).and_then(|v| {
            if (pearson && v.abs() < 1.0) || (!pearson && (0.0..1.0).contains(&v)) {
                Ok(v)
            } else {
                Err(format!("Invalid population parameter for {key}"))
            }
        })
    };
    let predictors = if pearson {
        1
    } else {
        body["predictors"]
            .as_u64()
            .filter(|n| (1..=100).contains(n))
            .ok_or("Enter 1–100 predictors")? as usize
    };
    let distribution = |n, r| {
        if approximate {
            Ok(Distribution::FisherZ {
                center: f64::atanh(r),
                inverse_se: ((n - 3) as f64).sqrt(),
            })
        } else if pearson {
            Ok(Distribution::Pearson(super::pearson::Pearson::new(n, r)))
        } else if lee {
            LeeF::new(n, predictors, r).map(Distribution::Lee)
        } else {
            MultipleCorrelation::new(n, predictors, r).map(Distribution::Multiple)
        }
    };
    let null = prob(if pearson {
        "null_correlation"
    } else {
        "null_r2"
    })?;
    let mode = body["analysis_type"].as_str().unwrap_or("a_priori");
    let mut alt = if mode == "sensitivity" {
        null
    } else {
        prob("effect_size")?
    };
    let increase = if mode == "sensitivity" {
        body["direction"] != "decrease"
    } else {
        alt >= null
    };
    let two = match body["tails"].as_str().unwrap_or("one") {
        "two" => true,
        "one" => false,
        _ => return Err("Invalid tail selection".into()),
    };
    let mut alpha = if matches!(mode, "criterion" | "compromise") {
        0.05
    } else {
        number("alpha")?
    };
    if !(0.0 < alpha && alpha < 0.5) {
        return Err("Alpha must be between zero and 0.5".into());
    }
    let target = if matches!(mode, "criterion" | "a_priori" | "sensitivity") {
        number("power")?
    } else {
        0.5
    };
    if !(0.0 < target && target < 1.0) {
        return Err("Target power must be between zero and one".into());
    }
    let limits = |dist: &Distribution, alpha: f64| -> Result<(Option<f64>, Option<f64>), String> {
        let tail = if two { alpha / 2.0 } else { alpha };
        Ok((
            (!increase || two)
                .then(|| dist.critical(tail, false))
                .transpose()?,
            (increase || two)
                .then(|| dist.critical(tail, true))
                .transpose()?,
        ))
    };
    let power = |dist: &Distribution, (l, u): (Option<f64>, Option<f64>)| -> Result<f64, String> {
        Ok(l.map(|x| dist.tail(x, false)).transpose()?.unwrap_or(0.0)
            + u.map(|x| dist.tail(x, true)).transpose()?.unwrap_or(0.0))
    };
    let n = if mode == "a_priori" {
        if null == alt && target > alpha {
            return Err("Equal squared correlations cannot attain target power above alpha".into());
        }
        let qualifies = |n| -> Result<bool, String> {
            let bounds = limits(&distribution(n, null)?, alpha)?;
            Ok(power(&distribution(n, alt)?, bounds)? >= target)
        };
        let mut lo = (predictors + 2).max(minimum_n);
        let mut hi = lo;
        while !qualifies(hi)? {
            if hi >= 100_000 {
                return Err("Required sample exceeds 100,000".into());
            }
            hi = (2 * hi).min(100_000);
        }
        while lo < hi {
            let mid = (lo + hi) / 2;
            if qualifies(mid)? {
                hi = mid
            } else {
                lo = mid + 1
            }
        }
        lo
    } else {
        body["sample_size"]
            .as_u64()
            .filter(|n| *n >= (predictors + 2).max(minimum_n) as u64 && *n <= 100_000)
            .ok_or("Enter N greater than predictors + 1 and at most 100,000")? as usize
    };
    let h0 = distribution(n, null)?;
    if mode == "sensitivity" {
        let bounds = limits(&h0, alpha)?;
        let at = |v| distribution(n, v).and_then(|d| power(&d, bounds));
        let mut hi = if increase {
            (1.0 + null) / 2.0
        } else if pearson {
            (null - 1.0) / 2.0
        } else {
            0.0
        };
        if target > alpha {
            while at(hi)? < target {
                if (!increase && !pearson) || hi.abs() >= 1.0 - 1e-10 {
                    return Err("Target power is unattainable in this direction".into());
                }
                hi = ((if increase { 1.0 } else { -1.0 }) + hi) / 2.0;
            }
            let mut lo = null;
            for _ in 0..50 {
                let mid = (lo + hi) / 2.0;
                if at(mid)? >= target {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            alt = hi;
        }
    } else if matches!(mode, "criterion" | "compromise") {
        let h1 = distribution(n, alt)?;
        let ratio = if mode == "compromise" {
            let v = number("beta_alpha_ratio")?;
            if v <= 0.0 {
                return Err("Enter a positive beta/alpha ratio".into());
            }
            v
        } else {
            0.0
        };
        let diff = |a| -> Result<f64, String> {
            Ok(power(&h1, limits(&h0, a)?)?
                - if mode == "criterion" {
                    target
                } else {
                    1.0 - ratio * a
                })
        };
        let (mut lo, mut hi) = (1e-9, 0.499999999);
        if diff(lo)? > 0.0 || diff(hi)? < 0.0 {
            return Err("Required alpha exceeds supported bounds".into());
        }
        for _ in 0..45 {
            let mid = (lo + hi) / 2.0;
            if diff(mid)? >= 0.0 {
                hi = mid
            } else {
                lo = mid
            }
        }
        alpha = hi;
    } else if !matches!(mode, "post_hoc" | "a_priori") {
        return Err("Unknown analysis type".into());
    }
    let bounds = limits(&h0, alpha)?;
    let achieved = power(&distribution(n, alt)?, bounds)?;
    Ok(
        json!({"test":body["test"],"analysis_type":mode,"alpha":alpha,"sample_size":n,"achieved_power":achieved,"effect_size":alt,"null_value":null,"null_r2":(!pearson).then_some(null),"target_power":body["power"],"beta":1.0-achieved,"beta_alpha_ratio":body["beta_alpha_ratio"],"lower_critical":bounds.0,"upper_critical":bounds.1,"tails":if two{"two"}else{"one"},"method":if approximate {"Fisher z approximation for Pearson correlation"} else if pearson {"Exact bivariate-normal Pearson correlation"} else if lee {"Lee three-cumulant F approximation"} else {"Exact random-predictor multiple correlation"},"assumptions":"Independent multivariate normal observations with a positive definite population covariance matrix."}),
    )
}
