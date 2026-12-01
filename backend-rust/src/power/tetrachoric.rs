use crate::inference::{normal_cdf, normal_ppf};
use serde_json::{Value, json};
use std::f64::consts::TAU;

// Plackett's identity with correlation = sin(theta).
fn kernel(a: f64, b: f64, theta: f64) -> f64 {
    (-0.5 * (a * a + ((b - theta.sin() * a) / theta.cos()).powi(2))).exp() / TAU
}

fn joint_probability(independent: f64, a: f64, b: f64, r: f64) -> f64 {
    let angle = r.asin();
    let steps = 256;
    let sum = (0..=steps)
        .map(|i| {
            let weight = if i == 0 || i == steps {
                1.0
            } else if i % 2 == 0 {
                2.0
            } else {
                4.0
            };
            weight * kernel(a, b, angle * (i as f64) / (steps as f64))
        })
        .sum::<f64>();
    independent + sum * angle / (3.0 * steps as f64)
}

fn bonett_price_scale(p: f64, q: f64, [a, b, c, d]: [f64; 4]) -> (f64, f64, f64) {
    let smallest = p.min(q).min(1.0 - p).min(1.0 - q);
    let exponent = (1.0 - (p - q).abs() / 5.0 - (0.5 - smallest).powi(2)) / 2.0;
    (exponent, a.ln() + d.ln() - b.ln() - c.ln(), 1.0 / a + 1.0 / b + 1.0 / c + 1.0 / d)
}

fn bonett_price_angle(scaled_log_odds: f64) -> f64 {
    std::f64::consts::PI / (1.0 + scaled_log_odds.exp())
}

fn moments(p: f64, q: f64, r: f64, bonett_price: bool) -> Result<(f64, f64), String> {
    let (a, b) = (normal_ppf(p), normal_ppf(q));
    let joint = joint_probability(p * q, a, b, r);
    let scale = ((1.0 - r) * (1.0 + r)).sqrt();
    let density = kernel(a, b, r.asin()) / scale;
    let dp = normal_cdf((b - r * a) / scale);
    let dq = normal_cdf((a - r * b) / scale);
    let cells = [
        (joint, 1.0, 1.0),
        (p - joint, 1.0, 0.0),
        (q - joint, 0.0, 1.0),
        (1.0 - p - q + joint, 0.0, 0.0),
    ];
    if cells.iter().any(|(v, _, _)| *v < 1e-14) {
        return Err("Expected table cells are too sparse for a stable Wald approximation".into());
    }
    if bonett_price {
        let (exponent, log_odds, variance) = bonett_price_scale(p, q, cells.map(|cell| cell.0));
        let scaled = exponent * log_odds;
        let angle = bonett_price_angle(scaled);
        let derivative = angle * exponent * angle.sin() / (1.0 + (-scaled).exp());
        return Ok((angle.cos(), derivative.powi(2) * variance));
    }
    let v = cells
        .iter()
        .map(|(mass, x, y)| {
            mass * ((x * y - joint - dp * (x - p) - dq * (y - q)) / density).powi(2)
        })
        .sum::<f64>();
    if !v.is_finite() || v <= 0.0 {
        return Err("Could not evaluate the tetrachoric variance".into());
    }
    Ok((r, v))
}

pub fn effect_size(body: &Value) -> Result<Value, String> {
    let input = body["cells"].as_array().filter(|values| values.len() == 4)
        .ok_or("Enter all four table cells")?;
    let mut cells = [0.0; 4];
    for (cell, value) in cells.iter_mut().zip(input) {
        *cell = value.as_f64().filter(|value| *value >= 0.0).ok_or("Table cells must be nonnegative")?;
    }
    let total: f64 = cells.iter().sum();
    let counts = match body["table_input"].as_str() {
        Some("probabilities") if cells.iter().all(|p| *p >= 1e-10) && (total - 1.0).abs() <= 1e-8 => {
            cells = cells.map(|p| p / total);
            false
        }
        Some("probabilities") => return Err("Enter four positive probabilities that sum to one".into()),
        Some("counts") if (1.0..=1_000_000.0).contains(&total) && cells.iter().all(|v| v.fract() == 0.0) => {
            cells = cells.map(|n| (n + 0.5) / (total + 2.0));
            true
        }
        Some("counts") => return Err("Enter whole counts with a total between 1 and 1,000,000".into()),
        _ => return Err("Choose probabilities or observed counts".into()),
    };
    let [_, p01, p10, p11] = cells;
    let (p, q) = (p10 + p11, p01 + p11);
    let (a, b) = (normal_ppf(p), normal_ppf(q));
    let (mut lower, mut upper) = (-1.0, 1.0);
    for _ in 0..53 {
        let r = (lower + upper) * 0.5;
        if joint_probability(p * q, a, b, r) < p11 {
            lower = r;
        } else {
            upper = r;
        }
    }
    let r = (lower + upper) * 0.5;
    if r.abs() >= 1.0 || (joint_probability(p * q, a, b, r) - p11).abs() > 1e-10 {
        return Err("The table is too close to a degenerate latent correlation".into());
    }
    let (exponent, log_odds, variance) = bonett_price_scale(p, q, cells);
    let approximate = bonett_price_angle(exponent * log_odds).cos();
    let mut result = json!({
        "correlation": r, "approximate_correlation": approximate,
        "proportion_1": p, "proportion_2": q, "effect_size": r
    });
    if counts {
        let confidence = body["confidence"].as_f64().filter(|level| *level > 0.0 && *level < 1.0)
            .ok_or("Confidence level must be between zero and one")?;
        let position = body["position"].as_f64().filter(|value| (0.0..=1.0).contains(value))
            .ok_or("Interval position must be between zero and one")?;
        let critical = -normal_ppf((1.0 - confidence) * 0.5);
        let (se, low, high) = match body["tetrachoric_method"].as_str() {
            Some("bonett_price") => {
                let angle = bonett_price_angle(exponent * log_odds);
                let se_log_odds = (variance / (total + 2.0)).sqrt();
                let width = critical * se_log_odds;
                let se = angle * exponent * angle.sin() * se_log_odds / (1.0 + (-exponent * log_odds).exp());
                (se, bonett_price_angle(exponent * (log_odds - width)).cos(),
                    bonett_price_angle(exponent * (log_odds + width)).cos())
            }
            Some("exact") | None => {
                let se = (moments(p, q, r, false)?.1 / total).sqrt();
                (se, (r - critical * se).max(-1.0), (r + critical * se).min(1.0))
            }
            _ => return Err("Unknown tetrachoric approximation".into()),
        };
        let selected = low + (high - low) * position;
        result["effect_size"] = json!(if selected.abs() < 1.0 { Some(selected) } else { None });
        result["standard_error"] = json!(se);
        result["lower"] = json!(low);
        result["upper"] = json!(high);
        result["sample_size"] = json!(total as usize);
    }
    Ok(result)
}
pub fn analyze(body: &Value) -> Result<Value, String> {
    if body["analysis_type"] != "sensitivity" {
        return fixed_effect(body);
    }
    let null = body["null_correlation"]
        .as_f64()
        .filter(|v| v.abs() < 1.0)
        .ok_or("Enter a null latent correlation strictly between −1 and 1")?;
    let target = body["power"]
        .as_f64()
        .filter(|v| *v > 0.0 && *v < 1.0)
        .ok_or("Target power must be between zero and one")?;
    let boundary = match body["direction"].as_str().unwrap_or("increase") {
        "increase" => 1.0,
        "decrease" => -1.0,
        _ => return Err("Choose a sensitivity direction".into()),
    };
    let mut payload = body.clone();
    payload["analysis_type"] = json!("post_hoc");
    let mut evaluate = |fraction: f64| {
        payload["effect_size"] = json!(null + fraction * (boundary - null));
        fixed_effect(&payload)
    };
    let mut result = evaluate(0.0)?;
    if result["achieved_power"].as_f64().unwrap_or(0.0) < target {
        let mut lower = 0.0;
        let mut upper = None;
        for step in 1..=256 {
            let fraction = step as f64 / 257.0;
            let Ok(candidate) = evaluate(fraction) else {
                break;
            };
            if candidate["achieved_power"].as_f64().unwrap_or(0.0) >= target {
                upper = Some(fraction);
                break;
            }
            lower = fraction;
        }
        let mut upper = upper.ok_or("No detectable correlation was found in the selected direction within the stable Wald range")?;
        for _ in 0..45 {
            let midpoint = (lower + upper) / 2.0;
            if evaluate(midpoint)?["achieved_power"]
                .as_f64()
                .unwrap_or(0.0)
                >= target
            {
                upper = midpoint;
            } else {
                lower = midpoint;
            }
        }
        result = evaluate(upper)?;
    }
    result["analysis_type"] = json!("sensitivity");
    result["target_power"] = json!(target);
    Ok(result)
}

fn fixed_effect(body: &Value) -> Result<Value, String> {
    let param = |key: &str| body[key].as_f64().ok_or_else(|| format!("Enter {key}"));
    let (p, q) = (param("proportion_1")?, param("proportion_2")?);
    let (null, alt) = (param("null_correlation")?, param("effect_size")?);
    if !(p > 0.0 && p < 1.0 && q > 0.0 && q < 1.0 && null.abs() < 1.0 && alt.abs() < 1.0) {
        return Err("Enter interior marginal probabilities and correlations".into());
    }
    let approximate = match body["tetrachoric_method"].as_str().unwrap_or("exact") {
        "exact" => false,
        "bonett_price" => true,
        _ => return Err("Unknown tetrachoric approximation".into()),
    };
    let (null_stat, v0) = moments(p, q, null, approximate)?;
    let (alt_stat, v1) = moments(p, q, alt, approximate)?;
    let mut result = super::glm::wald_plan(
        body,
        alt,
        (alt_stat - null_stat).abs() / v0.sqrt(),
        (v1 / v0).sqrt(),
        if approximate {
            "Tetrachoric correlation · Bonett–Price approximation"
        } else {
            "Tetrachoric correlation · asymptotic Wald test"
        },
        "Independent pairs of binary responses generated by thresholding a bivariate normal distribution. Marginal probabilities are estimated.",
    )?;
    let se = (v0 / result["sample_size"].as_f64().unwrap()).sqrt();
    let width = se * result["critical_z"].as_f64().unwrap();
    let two = result["tails"] == "two";
    result["standard_error"] = json!(se);
    result["lower_critical"] = json!((two || alt < null).then_some(null_stat - width));
    result["upper_critical"] = json!((two || alt >= null).then_some(null_stat + width));
    result["null_value"] = json!(null);
    if approximate {
        result["null_statistic"] = json!(null_stat);
        result["alternative_statistic"] = json!(alt_stat);
    }
    Ok(result)
}
