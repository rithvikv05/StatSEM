use serde_json::{Value, json};

pub(super) fn calculate(body: &Value) -> Result<Value, String> {
    let mut design = body["design"].clone();
    let test = design["test"]
        .as_str()
        .ok_or("Choose a statistical design")?;
    if matches!(test, "distribution" | "power_curve" | "cbsem" | "pls_sem") {
        return Err("This design requires its built-in planning curve".into());
    }
    let sizes = body["sample_sizes"]
        .as_array()
        .filter(|sizes| (2..=12).contains(&sizes.len()))
        .ok_or("Enter between two and twelve sample sizes")?;
    let mut sizes: Vec<_> = sizes
        .iter()
        .map(|n| {
            n.as_u64()
                .filter(|v| (2..=1_000_000).contains(v))
                .ok_or("Sample sizes must be between 2 and one million")
        })
        .collect::<Result<_, _>>()?;
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.len() < 2 {
        return Err("Enter at least two distinct sample sizes".into());
    }
    let allocation = body["allocation_ratio"]
        .as_f64()
        .filter(|v| (0.1..=10.0).contains(v));
    if !body["allocation_ratio"].is_null() && allocation.is_none() {
        return Err("Allocation ratio must be from 0.1 to 10".into());
    }
    design["analysis_type"] = json!("post_hoc");
    let series = if let Some(parameter) = body["parameter"].as_str() {
        if !matches!(
            parameter,
            "alpha" | "effect_size" | "wilks_lambda" | "population_trace" | "proportion_2"
        ) || design[parameter].as_f64().is_none()
        {
            return Err("Choose an input used by this design".into());
        }
        let values = body["values"]
            .as_array()
            .filter(|values| (2..=5).contains(&values.len()))
            .ok_or("Enter two to five series values")?;
        let mut selected = Vec::new();
        for value in values {
            let value = value.as_f64().ok_or("Enter numeric series values")?;
            if selected.contains(&value) {
                return Err("Series values must be distinct".into());
            }
            selected.push(value);
        }
        selected
            .into_iter()
            .map(|value| Some((parameter, value)))
            .collect::<Vec<_>>()
    } else {
        vec![None]
    };
    let mut curves = Vec::with_capacity(series.len());
    for variation in series {
        if let Some((key, value)) = variation {
            design[key] = json!(value);
        }
        let mut points = Vec::with_capacity(sizes.len());
        for &n in &sizes {
            design["sample_size"] = json!(n);
            if let Some(ratio) = allocation {
                let first = ((n as f64 / (1.0 + ratio)).round() as u64).clamp(1, n - 1);
                design["group_1"] = json!(first);
                design["group_2"] = json!(n - first);
            }
            let result = super::analyze(&design).map_err(|error| {
                if let Some((key, value)) = variation {
                    format!("{key} = {value}, N = {n}: {error}")
                } else {
                    format!("N = {n}: {error}")
                }
            })?;
            let power = result["achieved_power"]
                .as_f64()
                .ok_or("This test did not return achieved power")?;
            points.push(json!({"sample_size":n,"power":power,"group_1":result["group_1"], "group_2":result["group_2"]}));
        }
        curves.push(json!({"parameter":variation.map(|(key,_)|key),"value":variation.map(|(_,value)|value),"points":points}));
    }
    Ok(json!({"curve":curves[0]["points"],"series":curves}))
}
