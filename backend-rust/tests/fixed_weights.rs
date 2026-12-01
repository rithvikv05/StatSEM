use serde_json::json;
use statsem_engine::pipeline;

#[test]
fn predefined_weights_remain_fixed_during_estimation() {
    let columns = vec!["x1".into(), "x2".into(), "y".into()];
    let rows = (1..25).map(|i| vec![json!(i), json!((i * i) % 19), json!((i * 7) % 23)]).collect();
    let spec = json!({"constructs":[
        {"id":"X", "indicators":["x1","x2"], "weighting":"predefined", "predefined_weights":{"x1":1.0,"x2":3.0}},
        {"id":"Y", "indicators":["y"]}
    ],"paths":[{"from":"X","to":"Y"}]});
    let result = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap();
    let weights = &result["measurement"]["outer_weights"]["X"];
    let ratio = weights["x2"].as_f64().unwrap() / weights["x1"].as_f64().unwrap();
    assert!((ratio - 3.0).abs() < 1e-10, "weights: {weights}");
}

#[test]
fn incomplete_or_zero_predefined_weights_are_rejected() {
    let columns = vec!["x1".into(), "x2".into()];
    let rows = (1..10).map(|i| vec![json!(i), json!(i * i)]).collect::<Vec<_>>();
    for weights in [json!({"x1":1.0}), json!({"x1":0.0,"x2":0.0})] {
        let spec = json!({"constructs":[{"id":"X", "indicators":["x1","x2"], "weighting":"predefined", "predefined_weights":weights}],"paths":[]});
        let error = pipeline::run_without_fit(columns.clone(), rows.clone(), spec, json!({})).unwrap_err();
        assert!(error.contains("predefined weight"), "{error}");
    }
}
