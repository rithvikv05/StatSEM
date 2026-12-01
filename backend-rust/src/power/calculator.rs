use crate::inference;
use serde_json::{Value, json};
use statrs::distribution::{
    Beta, Binomial, ContinuousCDF, DiscreteCDF, Exp, Gamma, Hypergeometric, Normal, Poisson,
    Uniform,
};

pub(super) fn calculate(body: &Value) -> Result<Value, String> {
    let read = |key: &str| {
        body[key]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("Enter {key}"))
    };
    let df = |key: &str| {
        read(key).and_then(|value| {
            if (1.0..=100_000.0).contains(&value) {
                Ok(value)
            } else {
                Err("Degrees of freedom must be between 1 and 100,000".into())
            }
        })
    };
    let nc = |maximum: f64, signed: bool| {
        let value = body["noncentrality"].as_f64().unwrap_or(0.0);
        if ((if signed { -maximum } else { 0.0 })..=maximum).contains(&value) {
            Ok(value)
        } else {
            Err("Noncentrality is outside the supported range")
        }
    };
    let family = body["family"].as_str().ok_or("Choose a distribution")?;
    type Probability = Box<dyn Fn(f64, bool) -> Result<f64, String>>;
    let (lower, mut upper, discrete, probability): (f64, f64, bool, Probability) = match family {
        "normal" => {
            let law = Normal::new(read("mean")?, read("sd")?).map_err(|e| e.to_string())?;
            (
                f64::NEG_INFINITY,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| Ok(if sf { law.sf(x) } else { law.cdf(x) })),
            )
        }
        "t" => {
            let degrees = df("df1")?;
            let delta = nc(60.0, true)?;
            (
                f64::NEG_INFINITY,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| {
                    if delta == 0.0 {
                        return Ok(inference::student_t_cdf(if sf { -x } else { x }, degrees));
                    }
                    Ok(if sf {
                        super::noncentral_t_upper(x, degrees, delta)
                    } else {
                        super::noncentral_t_upper(-x, degrees, -delta)
                    })
                }),
            )
        }
        "f" => {
            let (a, b, delta) = (df("df1")?, df("df2")?, nc(100_000.0, false)?);
            (
                0.0,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| {
                    let cdf = if x <= 0.0 {
                        0.0
                    } else {
                        inference::noncentral_f_cdf(x, a, b, delta)?
                    };
                    Ok(if sf { 1.0 - cdf } else { cdf })
                }),
            )
        }
        "chi_square" => {
            let (degrees, delta) = (df("df1")?, nc(100_000.0, false)?);
            (
                0.0,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| {
                    let tail = if x <= 0.0 {
                        1.0
                    } else {
                        super::chi_square_tail(x, degrees, delta)?
                    };
                    Ok(if sf { tail } else { 1.0 - tail })
                }),
            )
        }
        "pearson_r" | "multiple_r2" => {
            let n = body["sample_size"]
                .as_u64()
                .filter(|n| (3..=100_000).contains(n))
                .ok_or("Enter a sample size from 3 to 100,000")? as usize;
            if family == "pearson_r" {
                let rho = read("correlation")?;
                if rho.abs() >= 1.0 {
                    return Err("Population correlation must be strictly between −1 and 1".into());
                }
                let law = super::pearson::Pearson::new(n, rho);
                (
                    -1.0,
                    1.0,
                    false,
                    Box::new(move |x, sf| {
                        Ok(if x <= -1.0 {
                            f64::from(sf)
                        } else if x >= 1.0 {
                            f64::from(!sf)
                        } else {
                            law.tail(x, sf)
                        })
                    }),
                )
            } else {
                let rho_squared = read("population_r2")?;
                let predictors = body["predictors"]
                    .as_u64()
                    .filter(|p| (1..=100).contains(p))
                    .ok_or("Enter between 1 and 100 predictors")?
                    as usize;
                if !((0.0..1.0).contains(&rho_squared) && n > predictors + 1) {
                    return Err("R² must be in [0, 1) and sample size must exceed the predictor count plus one".into());
                }
                let law =
                    super::random_regression::MultipleCorrelation::new(n, predictors, rho_squared)?;
                (
                    0.0,
                    1.0,
                    false,
                    Box::new(move |x, sf| {
                        Ok(if x <= 0.0 {
                            f64::from(sf)
                        } else if x >= 1.0 {
                            f64::from(!sf)
                        } else {
                            law.tail(x, sf)
                        })
                    }),
                )
            }
        }
        "beta" => {
            let law = Beta::new(read("shape_a")?, read("shape_b")?).map_err(|e| e.to_string())?;
            (
                0.0,
                1.0,
                false,
                Box::new(move |x, sf| Ok(if sf { law.sf(x) } else { law.cdf(x) })),
            )
        }
        "gamma" => {
            let law = Gamma::new(read("shape_a")?, read("rate")?).map_err(|e| e.to_string())?;
            (
                0.0,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| Ok(if sf { law.sf(x) } else { law.cdf(x) })),
            )
        }
        "exponential" => {
            let law = Exp::new(read("rate")?).map_err(|e| e.to_string())?;
            (
                0.0,
                f64::INFINITY,
                false,
                Box::new(move |x, sf| Ok(if sf { law.sf(x) } else { law.cdf(x) })),
            )
        }
        "uniform" => {
            let (left, right) = (read("minimum")?, read("maximum")?);
            let law = Uniform::new(left, right).map_err(|e| e.to_string())?;
            (
                left,
                right,
                false,
                Box::new(move |x, sf| Ok(if sf { law.sf(x) } else { law.cdf(x) })),
            )
        }
        "hypergeometric" => {
            let count = |key: &str| {
                body[key]
                    .as_u64()
                    .filter(|value| *value <= 1_000_000)
                    .ok_or("Enter whole counts up to one million")
            };
            let (population, successes, draws) =
                (count("population")?, count("successes")?, count("trials")?);
            let law =
                Hypergeometric::new(population, successes, draws).map_err(|e| e.to_string())?;
            let minimum = draws.saturating_sub(population - successes) as f64;
            let maximum = successes.min(draws) as f64;
            (
                minimum,
                maximum,
                true,
                Box::new(move |x, sf| {
                    Ok(if x < minimum {
                        f64::from(sf)
                    } else if x >= maximum {
                        f64::from(!sf)
                    } else if sf {
                        law.sf(x as u64)
                    } else {
                        law.cdf(x as u64)
                    })
                }),
            )
        }
        "binomial" => {
            let n = body["trials"]
                .as_u64()
                .filter(|n| *n <= 1_000_000)
                .ok_or("Enter 0 to 1,000,000 trials")?;
            let law = Binomial::new(read("event_probability")?, n).map_err(|e| e.to_string())?;
            (
                0.0,
                n as f64,
                true,
                Box::new(move |x, sf| {
                    Ok(if x < 0.0 {
                        f64::from(sf)
                    } else if sf {
                        law.sf(x as u64)
                    } else {
                        law.cdf(x as u64)
                    })
                }),
            )
        }
        "poisson" => {
            let rate = read("mean")?;
            if !(0.0..=1_000_000.0).contains(&rate) || rate == 0.0 {
                return Err("Mean must be positive and at most one million".into());
            }
            let law = Poisson::new(rate).map_err(|e| e.to_string())?;
            (
                0.0,
                f64::INFINITY,
                true,
                Box::new(move |x, sf| {
                    Ok(if x < 0.0 {
                        f64::from(sf)
                    } else if sf {
                        law.sf(x as u64)
                    } else {
                        law.cdf(x as u64)
                    })
                }),
            )
        }
        _ => return Err("Unknown distribution".into()),
    };
    let operation = body["operation"].as_str().unwrap_or("probability");
    let value = read("value")?;
    match operation {
        "probability" => {
            Ok(json!({"cdf":probability(value,false)?,"upper_tail":probability(value,true)?}))
        }
        "quantile" => {
            if !(1e-10..=1.0 - 1e-10).contains(&value) {
                return Err("Quantile probability must be inside the supported range".into());
            }
            let upper_tail = value > 0.5;
            let meets = |x| -> Result<bool, String> {
                Ok(if upper_tail {
                    probability(x, true)? <= 1.0 - value
                } else {
                    probability(x, false)? >= value
                })
            };
            let mut lo = if lower.is_finite() {
                if discrete { lower - 1.0 } else { lower }
            } else {
                -1.0
            };
            if !lower.is_finite() {
                while meets(lo)? {
                    lo *= 2.0;
                    if lo < -1e15 {
                        return Err("Quantile is outside the supported range".into());
                    }
                }
            }
            if !upper.is_finite() {
                upper = 1.0;
                while !meets(upper)? {
                    upper *= 2.0;
                    if upper > 1e15 {
                        return Err("Quantile is outside the supported range".into());
                    }
                }
            }
            for _ in 0..80 {
                let mid = if discrete {
                    ((lo + upper) / 2.0).floor()
                } else {
                    (lo + upper) / 2.0
                };
                if mid == lo || mid == upper {
                    break;
                }
                if meets(mid)? {
                    upper = mid;
                } else {
                    lo = mid;
                }
            }
            Ok(json!({"quantile":upper}))
        }
        _ => Err("Unknown calculator operation".into()),
    }
}
