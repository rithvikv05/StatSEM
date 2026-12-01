use serde_json::json;
use statsem_engine::pipeline;

#[test]
fn negative_alpha_is_not_hidden_and_single_item_htmt_is_unavailable() {
    let columns = vec!["x".into(), "y".into(), "z".into()];
    let rows = (1..=8).map(|i| vec![json!(i), json!(-i + if i % 2 == 1 { 1 } else { -1 }), json!((i * i) % 11)]).collect();
    let spec = json!({"constructs":[
        {"id":"A", "indicators":["x","y"], "weighting":"predefined", "predefined_weights":{"x":1.0,"y":0.1}},
        {"id":"B", "indicators":["z"]}], "paths":[{"from":"A","to":"B"}]});
    let result = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap();
    let rv = &result["reliability_and_validity"];
    let alpha = rv["cronbachs_alpha"]["A"].as_f64().unwrap();
    assert!((alpha - (-27.414807081140985)).abs() < 1e-10, "{alpha}");
    assert!(rv["cronbachs_alpha"]["B"].is_null());
    assert!(rv["htmt"]["A"]["B"].is_null());
    assert!(result["diagnostics"].as_array().unwrap().iter().any(|v| v.as_str().unwrap().contains("negative or undefined")));
}

#[test]
fn formative_construct_reliability_is_not_presented_as_reflective() {
    let columns = vec!["x".into(), "y".into()];
    let rows = (1..=10).map(|i| vec![json!(i), json!((i * i) % 13)]).collect();
    let spec = json!({"constructs":[{"id":"F", "type":"formative", "indicators":["x"]},{"id":"R", "indicators":["y"]}],"paths":[{"from":"F","to":"R"}]});
    let result = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap();
    let rv = &result["reliability_and_validity"];
    for key in ["cronbachs_alpha", "composite_reliability", "rho_a", "ave"] { assert!(rv[key]["F"].is_null(), "{key}"); }
    assert!(rv["htmt"]["F"]["R"].is_null());
}
