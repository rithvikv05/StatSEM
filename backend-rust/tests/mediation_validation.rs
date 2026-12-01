use serde_json::{json, Value};
use statsem_engine::{analysis, bootstrap, pipeline};

fn fixture() -> (Vec<String>, Vec<Vec<Value>>, Value) {
    let rows = (1..=36).map(|i| {
        let x = i as f64; let e = (i as f64 * 0.8).sin(); let m = 0.5*x + e;
        vec![json!(x), json!(m), json!(0.3*x + 0.4*m + (i as f64 * 0.27).cos())]
    }).collect();
    (vec!["x".into(),"m".into(),"y".into()], rows, json!({"constructs":[{"id":"X","indicators":["x"]},{"id":"M","indicators":["m"]},{"id":"Y","indicators":["y"]}],"paths":[{"from":"X","to":"M"},{"from":"M","to":"Y"},{"from":"X","to":"Y"}]}))
}

#[test]
fn mediation_bootstrap_uses_the_same_listwise_model_as_original() {
    let (columns, mut rows, spec) = fixture();
    rows[0][0] = Value::Null;
    let settings = json!({"missing_treatment":"listwise", "inner_weighting":"factor"});
    let direct = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), settings.clone()).unwrap();
    let reference = bootstrap::run(columns.clone(), rows.clone(), spec.clone(), bootstrap::Options { n_boot: 25, scheme: "factor".into(), model_settings: settings.clone(), ..Default::default() }).unwrap();
    let mediation = analysis::mediation(columns, rows, spec, "X".into(), "Y".into(), settings, analysis::MediationOptions { n_boot: 25, ..Default::default() }).unwrap();
    let expected = direct["structural"]["path_coefficients"]["Y"]["X"].as_f64().unwrap();
    let actual = mediation["direct_effect"]["coefficient"].as_f64().unwrap();
    assert!((actual - expected).abs() < 1e-10);
    assert!(mediation["direct_effect"]["standard_error"].is_number());
    assert_eq!(mediation["direct_effect"]["standard_error"], reference["parameters"]["path:X->Y"]["standard_error"]);
}

#[test]
fn mediation_does_not_classify_undefined_bootstrap_tests() {
    let (columns, mut rows, mut spec) = fixture();
    for row in &mut rows { row[1] = row[0].clone(); row[2] = row[0].clone(); }
    spec["paths"] = json!([{"from":"X","to":"M"},{"from":"M","to":"Y"}]);
    let result = analysis::mediation(columns, rows, spec, "X".into(), "Y".into(), json!({}), analysis::MediationOptions { n_boot: 25, include_sobel: true, ..Default::default() }).unwrap();
    assert!(result["total_indirect_effect"]["p_value"].is_null());
    assert!(result["overall_classification"].is_null());
    assert!(result["specific_indirect_effects"][0]["p_value"].is_null());
    assert!(result["specific_indirect_effects"][0]["classification"].is_null());
}
