use serde_json::{json, Value};
use statsem_engine::{blindfolding, cta, mga::adapter::PlsSettings, pca, pipeline, predict};
use std::sync::atomic::AtomicBool;

fn example() -> (Vec<String>, Vec<Vec<Value>>, Value) {
    let columns = vec!["x".into(), "y".into()];
    let rows = (0..8)
        .map(|i| vec![if i == 0 { Value::Null } else { json!(i) }, json!(i * i + 1)])
        .collect();
    let spec = json!({"constructs":[
        {"id":"X", "indicators":["x"]},
        {"id":"Y", "indicators":["y"]}
    ],"paths":[{"from":"X", "to":"Y"}]});
    (columns, rows, spec)
}

#[test]
fn missing_treatment_is_applied_or_rejected_explicitly() {
    let (columns, rows, spec) = example();
    let run = |method: &str| pipeline::run_without_fit(
        columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":method}),
    );
    assert_eq!(run("mean").unwrap()["n_samples"], 8);
    assert_eq!(run("listwise").unwrap()["n_samples"], 7);
    assert!(run("none").unwrap_err().contains("Missing values"));
    for method in ["pairwise", "em", "knn"] {
        let err = run(method).unwrap_err();
        assert!(err.contains(method) && err.contains("not supported"), "{err}");
    }
}

#[test]
fn all_missing_and_infinite_indicators_are_reported() {
    let (columns, mut rows, spec) = example();
    for row in &mut rows { row[0] = Value::Null; }
    let err = pipeline::run_without_fit(columns.clone(), rows.clone(), spec.clone(), json!({})).unwrap_err();
    assert!(err.contains("column 'x'") && err.contains("no observed values"), "{err}");
    rows[0][0] = json!("inf");
    let err = pipeline::run_without_fit(columns, rows, spec, json!({})).unwrap_err();
    assert!(err.contains("column 'x'") && err.contains("infinite"), "{err}");
}

#[test]
fn mga_preserves_complete_case_requirement_and_rejects_pairwise() {
    let mut settings = PlsSettings::default();
    settings.missing_values = "none".into();
    assert!(settings.validate().is_ok());
    assert_eq!(settings.missing_treatment_key(), "none");
    settings.missing_values = "pairwise".into();
    assert!(settings.validate().unwrap_err().contains("not supported"));
}

#[test]
fn prediction_and_blindfolding_do_not_silently_drop_missing_data() {
    let (columns, mut rows, spec) = example();
    rows.extend((8..40).map(|i| vec![json!(i), json!(i * i + 1)]));
    let options = predict::Options { k_folds: 4, repetitions: 1, cvpat_resamples: 10, ..Default::default() };
    let err = predict::run(columns.clone(), rows.clone(), spec.clone(), json!({"result_type":"unstandardized"}), options.clone()).unwrap_err();
    assert!(err.contains("standardized indicator preprocessing"), "{err}");
    let err = predict::run(columns.clone(), rows.clone(), spec.clone(), json!({"weight_column":"x"}), options.clone()).unwrap_err();
    assert!(err.contains("does not currently support observation weights"), "{err}");
    let none = predict::run(columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":"none"}), options.clone()).unwrap_err();
    assert!(none.contains("Missing values"), "{none}");
    let mean = predict::run(columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":"mean"}), options.clone()).unwrap_err();
    assert!(mean.contains("does not yet support mean replacement"), "{mean}");
    let result = predict::run(columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":"listwise"}), options).unwrap();
    assert_eq!(result["n_samples"], 39);
    let compare_options = predict::Options { k_folds: 4, repetitions: 1, cvpat_resamples: 10, ..Default::default() };
    let err = predict::compare(columns.clone(), rows.clone(), [spec.clone(), spec.clone()], json!({"missing_treatment":"none"}), compare_options.clone()).unwrap_err();
    assert!(err.contains("Missing values"), "{err}");
    let err = predict::compare(columns.clone(), rows.clone(), [spec.clone(), spec.clone()], json!({"missing_treatment":"mean"}), compare_options.clone()).unwrap_err();
    assert!(err.contains("does not yet support mean replacement"), "{err}");
    let comparison = predict::compare(columns.clone(), rows.clone(), [spec.clone(), spec.clone()], json!({"missing_treatment":"listwise"}), compare_options).unwrap();
    assert_eq!(comparison["n_samples"], 39);
    assert_eq!(comparison["missing_treatment"], "listwise");
    let err = blindfolding::run(columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":"none"}), blindfolding::Options::default()).unwrap_err();
    assert!(err.contains("Missing values"), "{err}");
    let err = blindfolding::run(columns.clone(), rows.clone(), spec.clone(), json!({"missing_treatment":"mean"}), blindfolding::Options::default()).unwrap_err();
    assert!(err.contains("does not yet support mean replacement"), "{err}");
    let mut malformed = rows.clone();
    malformed[0].pop();
    let err = blindfolding::run(columns.clone(), malformed, spec.clone(), json!({}), blindfolding::Options::default()).unwrap_err();
    assert!(err.contains("row width"), "{err}");
    let err = blindfolding::run(vec![columns[0].clone()], rows.iter().map(|row| vec![row[0].clone()]).collect(), spec, json!({}), blindfolding::Options::default()).unwrap_err();
    assert!(err.contains("Missing blindfolding indicator column"), "{err}");
}

#[test]
fn pca_and_cta_honor_custom_missing_codes_per_construct() {
    let columns = vec!["a".into(), "b".into(), "c".into(), "d".into()];
    let mut rows = (0..40).map(|i| vec![json!(i), json!((i*i+3)%47), json!((i*7+2)%41), json!((i*i*3+5)%53)]).collect::<Vec<_>>();
    rows[0][0] = json!(999);
    rows[1][1] = json!(-99);
    let spec = json!({"constructs":[{"id":"X", "indicators":["a","b","c","d"]}], "paths":[]});
    let settings = json!({"missing_treatment":"listwise", "missing_codes":[999]});
    let pca = pca::run_with_settings(&columns, &rows, &spec, &settings).unwrap();
    assert_eq!(pca["constructs"][0]["n_samples"], 39);
    assert_eq!(pca["missing_codes"], json!([999.0]));
    let options = cta::Options { n_boot: 20, ..Default::default() };
    let cta = cta::run_with_settings(columns.clone(), rows.clone(), spec.clone(), options, &settings, &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!(cta["constructs"][0]["n_samples"], 39);
    assert_eq!(cta["missing_codes"], json!([999.0]));
    let error = cta::run_with_settings(columns[..3].to_vec(), rows.iter().map(|r| r[..3].to_vec()).collect(), spec, cta::Options { n_boot: 20, ..Default::default() }, &settings, &AtomicBool::new(false), &|_| {}).unwrap_err();
    assert!(error.contains("Missing indicator column: d"), "{error}");
}
