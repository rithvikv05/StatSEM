use nalgebra::DMatrix;
use serde_json::{json, Value};
use statsem_engine::structural_models::run;

fn columns(values: &[&str]) -> Vec<String> {
    values.iter().map(|s| s.to_string()).collect()
}
fn close(value: &Value, expected: f64, tol: f64) {
    let actual = value.as_f64().expect("Missing number");
    assert!(
        (actual - expected).abs() < tol,
        "{actual} != {expected} (within {tol})"
    );
}
fn estimate<'a>(result: &'a Value, target: &str, term: &str) -> &'a Value {
    result["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| {
            row["target"] == target && row["term"] == term && row["kind"] != "total_indirect"
        })
        .unwrap()
}
fn two_nodes() -> Value {
    json!({"constructs":[{"id":"x","indicators":["x"]},{"id":"y","indicators":["y"]}],"paths":[{"from":"x","to":"y"}]})
}

#[test]
fn regression_matches_closed_form_and_bootstrap_is_reproducible() {
    let columns = columns(&["x", "y"]);
    let mut rows: Vec<_> = (-2..=2)
        .flat_map(|x| [-1, 1].map(|e| vec![json!(x), json!(3 + 2 * x + e)]))
        .collect();
    rows.push(vec![json!(-99), json!(12)]);
    let fit = run(
        "linear-regression",
        &columns,
        &rows,
        &two_nodes(),
        &Value::Null,
        &Value::Null,
    )
    .unwrap();
    close(&estimate(&fit, "y", "x")["estimate"], 2.0, 1e-12);
    close(&estimate(&fit, "y", "Intercept")["estimate"], 3.0, 1e-12);
    close(&estimate(&fit, "y", "x")["standard_error"], 0.25, 1e-12);
    close(&estimate(&fit, "y", "x")["vif"], 1.0, 1e-12);
    close(&fit["equations"][0]["r_squared"], 8.0 / 9.0, 1e-12);
    assert_eq!(fit["dropped_rows"], 1);
    let options = json!({"samples":100,"seed":17});
    let first = run(
        "regression-bootstrap",
        &columns,
        &rows,
        &two_nodes(),
        &Value::Null,
        &options,
    )
    .unwrap();
    assert_eq!(
        first,
        run(
            "regression-bootstrap",
            &columns,
            &rows,
            &two_nodes(),
            &Value::Null,
            &options
        )
        .unwrap()
    );
    assert_eq!(first["successful_samples"], 100);
    assert!(first["parameters"][1]["ci_lower"].as_f64().unwrap() < 2.0);
    assert!(run(
        "linear-regression",
        &columns,
        &rows,
        &two_nodes(),
        &json!({"missing_treatment":"none"}),
        &Value::Null
    )
    .is_err());
}

#[test]
fn logistic_matches_grouped_binomial_mle_and_rejects_separation() {
    let cols = columns(&["x", "y"]);
    let mut rows: Vec<_> = (0..2)
        .flat_map(|x| (0..8).map(move |i| vec![json!(x), json!(u8::from(i < 2 + 4 * x))]))
        .collect();
    let result = run(
        "logistic-regression",
        &cols,
        &rows,
        &two_nodes(),
        &Value::Null,
        &Value::Null,
    )
    .unwrap();
    close(
        &estimate(&result, "y", "x")["estimate"],
        2.0 * 3_f64.ln(),
        1e-8,
    );
    close(
        &estimate(&result, "y", "x")["standard_error"],
        (4.0_f64 / 3.0).sqrt(),
        1e-8,
    );
    close(&estimate(&result, "y", "x")["odds_ratio"], 9.0, 1e-7);
    close(&result["equations"][0]["accuracy"], 0.75, 1e-12);
    for row in &mut rows {
        row[1] = row[0].clone();
    }
    assert!(run(
        "logistic-regression",
        &cols,
        &rows,
        &two_nodes(),
        &Value::Null,
        &Value::Null
    )
    .unwrap_err()
    .contains("separated"));
}

#[test]
fn observed_path_models_handle_equal_weights_moderation_and_controls() {
    let cols = columns(&["x1", "x2", "z", "m", "y", "control"]);
    let mut rows = Vec::new();
    for x in -3..=3 {
        for z in [-1, 1] {
            for control in [-1, 1] {
                for err in [-1, 1] {
                    for err_y in [-1, 1] {
                        let m = 2 * x + z + 3 * x * z + control + err;
                        let y = 4 * x + 2 * m + control + err_y;
                        rows.push(vec![
                            json!(x - 1),
                            json!(x + 1),
                            json!(z),
                            json!(m),
                            json!(y),
                            json!(control),
                        ]);
                    }
                }
            }
        }
    }
    let spec = json!({"constructs":[{"id":"x","indicators":["x1","x2"]},{"id":"m","indicators":["m"]},
        {"id":"z","indicators":["z"]},{"id":"y","indicators":["y"]},{"id":"control","indicators":["control"],"is_control":true}],
        "paths":[{"from":"x","to":"m"},{"from":"x","to":"y"},{"from":"m","to":"y"},{"from":"control","to":"m"},{"from":"control","to":"y"}],
        "moderating_effects":[{"source":"x","moderator":"z","target":"m"}]});
    let result = run(
        "path-analysis",
        &cols,
        &rows,
        &spec,
        &Value::Null,
        &Value::Null,
    )
    .unwrap();
    close(&estimate(&result, "m", "x × z")["estimate"], 3.0, 1e-12);
    close(&estimate(&result, "y", "m")["estimate"], 2.0, 1e-12);
    close(&result["conditional_effects"][0]["estimate"], -1.0, 1e-12);
    close(
        &result["conditional_indirect_effects"][0]["estimate"],
        -2.0,
        1e-12,
    );
    close(
        &result["conditional_indirect_effects"][1]["estimate"],
        10.0,
        1e-12,
    );
    let x_to_y = result["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["source"] == "x" && p["target"] == "y")
        .unwrap();
    close(&x_to_y["indirect"], 4.0, 1e-12);
    let boot = run(
        "path-bootstrap",
        &cols,
        &rows,
        &spec,
        &Value::Null,
        &json!({"samples":100}),
    )
    .unwrap();
    assert_eq!(boot["successful_samples"], 100);
    assert!(boot["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["kind"] == "total_indirect" && p["ci_lower"].is_number()));
    let ci = boot["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "conditional_indirect" && p["level"] == json!(1.0))
        .unwrap();
    assert!(ci["ci_lower"].as_f64().unwrap() < 10.0 && ci["ci_upper"].as_f64().unwrap() > 10.0);
    for row in &mut rows {
        row[5] = Value::Null;
    }
    let without = run(
        "path-analysis",
        &cols,
        &rows,
        &spec,
        &json!({"use_controls":false}),
        &Value::Null,
    )
    .unwrap();
    assert_eq!(without["dropped_rows"], 0);
    assert!(without["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .all(|p| p["term"] != "control"));
}

#[test]
fn gsca_organizational_identification_agrees_with_independent_constrained_optimizer() {
    let corr: Vec<f64> = include_str!("fixtures/gsca-oi-correlation.csv")
        .lines()
        .flat_map(|l| l.split(','))
        .map(|v| v.parse().unwrap())
        .collect();
    let l = DMatrix::from_row_slice(21, 21, &corr)
        .cholesky()
        .unwrap()
        .l();
    let rows: Vec<_> = (0..305)
        .map(|i| {
            (0..21)
                .map(|j| {
                    json!(if i < 42 {
                        l[(j, i / 2)] * if i % 2 == 0 { 1.0 } else { -1.0 }
                    } else {
                        0.0
                    })
                })
                .collect()
        })
        .collect();
    let cols: Vec<_> = (0..21).map(|i| format!("x{i}")).collect();
    let spec = json!({"constructs":[{"id":"OP","indicators":cols[0..8]},{"id":"OI","indicators":cols[8..14]},
        {"id":"ACJ","indicators":cols[14..18]},{"id":"ACL","indicators":cols[18..21]}],
        "paths":[{"from":"OP","to":"OI"},{"from":"OI","to":"ACJ"},{"from":"OI","to":"ACL"}]});
    let result = run(
        "gsca",
        &cols,
        &rows,
        &spec,
        &json!({"tolerance":1e-11}),
        &Value::Null,
    )
    .unwrap();
    close(
        &result["fit"]["modeled_objective"],
        10.613625853675362,
        1e-8,
    );
    close(&result["fit"]["modeled_fit"], 0.5577655894301932, 1e-9);
    close(
        &estimate(&result, "OI", "OP")["estimate"],
        0.3605379614745432,
        1e-5,
    );
    close(
        &estimate(&result, "ACJ", "OI")["estimate"],
        0.6137731040055088,
        1e-5,
    );
    close(
        &estimate(&result, "ACL", "OI")["estimate"],
        -0.40406018259214066,
        1e-5,
    );
    assert!(run(
        "gsca",
        &cols,
        &rows,
        &spec,
        &json!({"max_iterations":1}),
        &Value::Null
    )
    .is_err());
}

#[test]
fn gsca_bootstrap_aligns_signs_and_nca_permutation_is_deterministic() {
    let cols = columns(&["x", "y"]);
    let rows: Vec<_> = (1..=20).map(|i| vec![json!(i), json!(i)]).collect();
    let options = json!({"samples":100,"seed":2});
    let output = run(
        "gsca-bootstrap",
        &cols,
        &rows,
        &two_nodes(),
        &Value::Null,
        &options,
    )
    .unwrap();
    assert_eq!(output["successful_samples"], 100);
    close(&estimate(&output, "y", "x")["ci_lower"], 1.0, 1e-12);
    let first = run(
        "regression-nca-permutation",
        &cols,
        &rows,
        &two_nodes(),
        &Value::Null,
        &options,
    )
    .unwrap();
    close(
        &first["relationships"][0]["effect_size_d"],
        10.0 / 19.0,
        1e-12,
    );
    assert_eq!(
        first,
        run(
            "regression-nca-permutation",
            &cols,
            &rows,
            &two_nodes(),
            &Value::Null,
            &options
        )
        .unwrap()
    );
    assert!(first["relationships"][0]["ce_p_value"].as_f64().unwrap() < 0.05);
}

#[test]
fn linear_copula_and_gsca_second_stage_recover_known_coefficients() {
    use statrs::distribution::{ContinuousCDF, Normal};
    let n = 100;
    let normal = Normal::standard();
    let rows: Vec<_> = (0..n)
        .map(|i| {
            let x = ((i + 1) as f64 / n as f64).powi(3);
            let probability = 0.5 / n as f64 + (n - 1) as f64 * (i + 1) as f64 / (n * n) as f64;
            let term = normal.inverse_cdf(probability);
            vec![json!(x), json!(1.0 + 2.0 * x + 0.75 * term)]
        })
        .collect();
    let mut model = two_nodes();
    model["gaussian_copulas"] = json!([{"source_construct":"x","target_construct":"y"}]);
    let result = run(
        "linear-regression",
        &columns(&["x", "y"]),
        &rows,
        &model,
        &Value::Null,
        &Value::Null,
    )
    .unwrap();
    close(
        &estimate(&result, "y", "Gaussian copula · x")["estimate"],
        0.75,
        1e-8,
    );
    close(&estimate(&result, "y", "x")["estimate"], 2.0, 1e-8);
    let mut model = two_nodes();
    model["quadratic_effects"] = json!([{"predictor_construct":"x","target_construct":"y"}]);
    let rows: Vec<_> = (-3..=3)
        .flat_map(|x| [-1, 1].map(|e| vec![json!(x), json!(2 * x + x * x + e)]))
        .collect();
    let res = run(
        "gsca",
        &columns(&["x", "y"]),
        &rows,
        &model,
        &Value::Null,
        &Value::Null,
    )
    .unwrap();
    assert!(res["stage_one"]["fit"]["fit"].is_number());
    let expected = (12.0_f64 / 29.0).sqrt();
    close(&estimate(&res, "y", "x²")["estimate"], expected, 1e-8);
    assert_eq!(
        res["component_scores"]["values"].as_array().unwrap().len(),
        14
    );
    let boot = run(
        "gsca-bootstrap",
        &columns(&["x", "y"]),
        &rows,
        &model,
        &Value::Null,
        &json!({"samples":100,"seed":4}),
    )
    .unwrap();
    assert!(boot["successful_samples"].as_u64().unwrap() >= 90);
    assert!(estimate(&boot, "y", "x²")["ci_lower"].is_number());
}
