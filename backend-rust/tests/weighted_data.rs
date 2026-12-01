use serde_json::{json, Value};
use statsem_engine::pipeline;

fn fixture() -> (Vec<String>, Vec<Vec<Value>>, Value) {
    let columns = vec!["x".into(), "y".into(), "w".into()];
    let rows = (1..=12).map(|i| vec![json!(i), json!((i * i + 5) % 19), json!(1 + i % 4)]).collect();
    let spec = json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"Y"}]});
    (columns, rows, spec)
}

#[test]
fn weighted_missing_values_use_observed_weighted_mean() {
    let (columns, mut rows, spec) = fixture();
    rows[0][0] = Value::Null;
    let (sum, total) = rows.iter().skip(1).fold((0.0, 0.0), |(s, w), row| (s + row[0].as_f64().unwrap() * row[2].as_f64().unwrap(), w + row[2].as_f64().unwrap()));
    let mut manually_imputed = rows.clone();
    manually_imputed[0][0] = json!(sum / total);
    let settings = json!({"weight_column":"w", "missing_treatment":"mean"});
    let actual = pipeline::run_without_fit(columns.clone(), rows, spec.clone(), settings.clone()).unwrap();
    let expected = pipeline::run_without_fit(columns, manually_imputed, spec, settings).unwrap();
    assert_eq!(actual["structural"]["path_coefficients"], expected["structural"]["path_coefficients"]);
    assert_eq!(actual["structural"]["r_squared"], expected["structural"]["r_squared"]);
}

#[test]
fn weighted_r_squared_matches_replicated_observations() {
    let (columns, rows, spec) = fixture();
    let expanded: Vec<_> = rows.iter().flat_map(|row| std::iter::repeat_n(row.clone(), row[2].as_u64().unwrap() as usize)).collect();
    let weighted = pipeline::run_without_fit(columns.clone(), rows, spec.clone(), json!({"weight_column":"w"})).unwrap();
    let replicated = pipeline::run_without_fit(columns, expanded, spec, json!({})).unwrap();
    for key in ["path_coefficients", "r_squared"] {
        let (a,b) = if key == "r_squared" { (weighted["structural"][key]["Y"].as_f64().unwrap(), replicated["structural"][key]["Y"].as_f64().unwrap()) } else { (weighted["structural"][key]["Y"]["X"].as_f64().unwrap(), replicated["structural"][key]["Y"]["X"].as_f64().unwrap()) };
        assert!((a-b).abs() < 1e-10, "{key}: {a} vs {b}");
    }
}

#[test]
fn invalid_observation_weights_are_never_silently_replaced() {
    let (columns, rows, spec) = fixture();
    let run = |rows: Vec<Vec<Value>>, weight: Value| pipeline::run_without_fit(columns.clone(), rows, spec.clone(), json!({"weight_column":weight}));
    assert!(run(rows.clone(), json!("unknown")).unwrap_err().contains("Weight variable"));
    for invalid in [Value::Null, json!(0), json!(-1), json!("inf")] {
        let mut bad = rows.clone(); bad[0][2] = invalid;
        assert!(run(bad, json!("w")).unwrap_err().contains("weights must be finite"));
    }
}

#[test]
fn exact_collinearity_is_not_reported_as_a_finite_vif() {
    let columns = vec!["x1".into(), "x2".into(), "y".into()];
    let rows = (1..=20).map(|i| vec![json!(i), json!(i), json!((i * i + 3) % 23)]).collect();
    let spec = json!({"constructs":[{"id":"X1","indicators":["x1"]},{"id":"X2","indicators":["x2"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X1","to":"Y"},{"from":"X2","to":"Y"}]});
    let result = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap();
    assert!(result["structural"]["inner_vif"]["Y"]["X1"].is_null());
    assert!(result["diagnostics"].as_array().unwrap().iter().any(|v| v.as_str().unwrap().contains("collinearity")));
}

#[test]
fn adjusted_r_squared_can_be_negative_and_weighted_version_is_unavailable() {
    let (columns, mut rows, spec) = fixture();
    for (i, row) in rows.iter_mut().enumerate() { row[1] = json!(i % 2); }
    let ordinary = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), json!({})).unwrap();
    assert!(ordinary["structural"]["r_squared_adj"]["Y"].as_f64().unwrap() < 0.0);
    let weighted = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), json!({"weight_column":"w"})).unwrap();
    assert!(weighted["structural"]["r_squared_adj"]["Y"].is_null());
    let consistent = pipeline::run_without_fit(columns, rows, spec, json!({"weight_column":"w", "consistent":true})).unwrap();
    assert!(consistent["structural"]["r_squared_adj"]["Y"].is_null());
}

#[test]
fn constant_indicator_is_rejected() {
    let (columns, mut rows, spec) = fixture();
    for row in &mut rows { row[0] = json!(5); }
    let err = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap_err();
    assert!(err.contains("column 'x'") && err.contains("constant"), "{err}");
}

#[test]
fn weighted_multiblock_estimation_matches_replicated_rows() {
    let columns: Vec<String> = ["a1","a2","b1","b2","c1","c2","w"].iter().map(|s| s.to_string()).collect();
    let rows: Vec<Vec<Value>> = (1..=36).map(|i| {
        let a = (i as f64 * 0.2).sin(); let b = (i as f64 * 0.31).cos(); let e = (i as f64 * 0.57).sin();
        vec![json!(a + 0.1*e), json!(a - 0.2*e), json!(b + 0.08*e), json!(b - 0.15*e), json!(0.5*a + 0.3*b + 0.1*e), json!(0.4*a + 0.4*b - 0.2*e), json!(1 + i % 4)]
    }).collect();
    let expanded: Vec<_> = rows.iter().flat_map(|row| std::iter::repeat_n(row.clone(), row[6].as_u64().unwrap() as usize)).collect();
    let spec = json!({"constructs":[{"id":"A","indicators":["a1","a2"]},{"id":"B","indicators":["b1","b2"]},{"id":"C","indicators":["c1","c2"]}],"paths":[{"from":"A","to":"C"},{"from":"B","to":"C"}]});
    let weighted = pipeline::run_without_fit(columns.clone(), rows, spec.clone(), json!({"weight_column":"w"})).unwrap();
    let expanded = pipeline::run_without_fit(columns, expanded, spec, json!({})).unwrap();
    for pointer in ["/structural/path_coefficients/C/A", "/structural/path_coefficients/C/B", "/measurement/outer_weights/A/a1", "/measurement/cross_loadings/a1/B", "/reliability_and_validity/cronbachs_alpha/A", "/reliability_and_validity/htmt/A/B"] {
        let a = weighted.pointer(pointer).unwrap().as_f64().unwrap();
        let b = expanded.pointer(pointer).unwrap().as_f64().unwrap();
        assert!((a-b).abs() < 1e-8, "{pointer}: {a} vs {b}");
    }
}
