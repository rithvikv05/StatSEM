use nalgebra::DMatrix;
use serde_json::{json, Value};
use statsem_engine::cbsem;

fn near(actual: &Value, expected: f64, tolerance: f64) {
    let actual = actual.as_f64().expect("numeric result");
    assert!(
        (actual - expected).abs() < tolerance,
        "{actual} != {expected}"
    );
}

fn rows_from_covariance(cov: DMatrix<f64>, n: usize) -> Vec<Vec<Value>> {
    let p = cov.nrows();
    let lower = cov.cholesky().unwrap().l();
    // Centered observations with exactly the supplied ML covariance.
    (0..n)
        .map(|i| {
            (0..p)
                .map(|j| {
                    json!(if i < 2 * p {
                        lower[(j, i / 2)]
                            * (n as f64 / 2.0).sqrt()
                            * if i % 2 == 0 { 1.0 } else { -1.0 }
                    } else {
                        0.0
                    })
                })
                .collect()
        })
        .collect()
}

#[test]
fn holzinger_swineford_matches_lavaan_cfa_reference() {
    let source = include_str!("fixtures/cbsem-holzinger-ml-cov.csv");
    let values: Vec<f64> = source
        .lines()
        .flat_map(|line| line.split(','))
        .map(|v| v.parse().unwrap())
        .collect();
    let rows = rows_from_covariance(DMatrix::from_row_slice(9, 9, &values), 301);
    let columns: Vec<_> = (1..=9).map(|i| format!("x{i}")).collect();
    let model = json!({"constructs":[
        {"id":"visual","indicators":["x1","x2","x3"]},
        {"id":"textual","indicators":["x4","x5","x6"]},
        {"id":"speed","indicators":["x7","x8","x9"]}
    ]});
    let output = cbsem::run(&columns, &rows, &model, &Value::Null).unwrap();
    for (key, value, tolerance) in [
        ("chi_square", 85.306, 0.001),
        ("baseline_chi_square", 918.852, 0.001),
        ("df", 24.0, 1e-12),
        ("cfi", 0.931, 0.001),
        ("tli", 0.896, 0.001),
        ("rmsea", 0.092, 0.001),
        ("srmr", 0.065, 0.001),
        ("aic", 7517.490, 0.002),
        ("bic", 7595.339, 0.002),
    ] {
        near(&output["fit"][key], value, tolerance);
    }
    let estimates = output["parameters"].as_array().unwrap();
    let row = estimates
        .iter()
        .find(|v| v["target"] == "x2" && v["kind"] == "loading")
        .unwrap();
    near(&row["estimate"], 0.554, 0.001);
    near(&row["standard_error"], 0.100, 0.001);
    near(&output["implied_covariance"][8][7], 0.490, 0.001);
}

#[test]
fn recursive_structural_path_recovers_population_and_checks_missing_data() {
    let cols: Vec<_> = ["a", "b", "c", "d", "e", "f"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let lambda =
        DMatrix::from_row_slice(6, 2, &[1., 0., 0.7, 0., 0.9, 0., 0., 1., 0., 1.2, 0., 0.8]);
    let latent = DMatrix::from_row_slice(2, 2, &[1.2, 0.72, 0.72, 1.1]);
    let cov = &lambda * latent * lambda.transpose() + DMatrix::identity(6, 6) * 0.5;
    let mut rows = rows_from_covariance(cov, 100);
    rows.push(vec![Value::Null; 6]);
    let spec = json!({"constructs":[{"id":"X","indicators":["a","b","c"]},{"id":"Y","indicators":["d","e","f"]}],"paths":[{"from":"X","to":"Y"}]});
    let result = cbsem::run(&cols, &rows, &spec, &Value::Null).unwrap();
    near(&result["multivariate_normality"]["skewness"], 0.0, 1e-10);
    near(&result["multivariate_normality"]["kurtosis"], 300.0, 1e-9);
    assert_eq!(result["dropped_rows"], 1);
    let path = result["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["kind"] == "path")
        .unwrap();
    near(&path["estimate"], 0.6, 1e-6);
    near(&result["fit"]["chi_square"], 0.0, 1e-6);
    assert!(cbsem::run(&cols, &rows, &spec, &json!({"missing_treatment":"none"})).is_err());
    rows.last_mut().unwrap()[0] = json!("invalid");
    assert!(cbsem::run(&cols, &rows, &spec, &Value::Null).is_err());
}

#[test]
fn corporate_reputation_matches_supplied_smartpls_export() {
    let cols: Vec<_> = "comp_1 comp_2 comp_3 cusa cusl_1 cusl_2 cusl_3 like_1 like_2 like_3"
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let vals: Vec<f64> = include_str!("fixtures/cbsem-corporate-ml-cov.csv")
        .lines()
        .flat_map(|line| line.split(','))
        .map(|v| v.parse().unwrap())
        .collect();
    let rows = rows_from_covariance(DMatrix::from_row_slice(10, 10, &vals), 344);
    let spec = json!({"constructs":[
        {"id":"COMP","indicators":["comp_1","comp_2","comp_3"]},
        {"id":"CUSA","indicators":["cusa"]},{"id":"CUSL","indicators":["cusl_1","cusl_2","cusl_3"]},
        {"id":"LIKE","indicators":["like_1","like_2","like_3"]}
    ],"paths":[{"from":"COMP","to":"CUSA"},{"from":"COMP","to":"CUSL"},
        {"from":"CUSA","to":"CUSL"},{"from":"LIKE","to":"CUSA"},{"from":"LIKE","to":"CUSL"}]});
    let result = cbsem::run(&cols, &rows, &spec, &json!({"correlate_exogenous":false})).unwrap();
    for (key, expected, tol) in [
        ("chi_square", 256.0134294, 0.002),
        ("baseline_chi_square", 1767.6103043, 0.002),
        ("df", 31.0, 1e-10),
        ("cfi", 0.8693765, 1e-5),
        ("tli", 0.8103852, 1e-5),
        ("rmsea", 0.1452594, 1e-5),
        ("rmsea_ci_lower", 0.1290819, 1e-5),
        ("rmsea_ci_upper", 0.1619878, 1e-5),
        // The observed-standardized SRMR matches lavaan on this covariance.
        ("srmr", 0.232729530507, 1e-6),
        ("gfi", 0.8904651, 1e-5),
        ("agfi", 0.8056639, 1e-5),
        ("pgfi", 0.5018985, 1e-5),
        ("discrepancy_aic", 304.0134294, 0.002),
        ("discrepancy_bic", 396.1888291, 0.002),
    ] {
        near(&result["fit"][key], expected, tol);
    }
    let comp = &result["measurement_diagnostics"]["reliability"][0];
    near(&comp["standardized_alpha"], 0.7760283, 1e-5);
    near(&comp["raw_alpha"], 0.7756710, 1e-5);
    near(&comp["omega"], 0.7839623, 1e-4);
    near(&comp["ave"], 0.5514577, 1e-4);
    let mediated = result["specific_indirect_effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["path"] == json!(["COMP", "CUSA", "CUSL"]))
        .unwrap();
    near(&mediated["estimate"], 0.0556065, 0.0002);
    let cusa = result["r_squared"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["factor"] == "CUSA")
        .unwrap();
    near(&cusa["r_squared"], 0.3003171, 0.0002);
    assert!(result["measurement_diagnostics"]["reliability"][1]["omega"].is_null());
    assert!(result["measurement_diagnostics"]["htmt"][0][1].is_null());
    for (from, to, expected) in [
        ("COMP", "CUSA", 0.1188897),
        ("COMP", "CUSL", -0.0258897),
        ("CUSA", "CUSL", 0.4677156),
        ("LIKE", "CUSA", 0.4943600),
        ("LIKE", "CUSL", 0.3898119),
    ] {
        let path = result["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["kind"] == "path" && p["source"] == from && p["target"] == to)
            .unwrap();
        near(&path["estimate"], expected, 0.0002);
    }
}

#[test]
fn multigroup_and_invariance_agree_with_lavaan() {
    let records: Vec<Vec<f64>> = include_str!("fixtures/cbsem-holzinger-groups.csv")
        .lines()
        .map(|line| line.split(',').map(|v| v.parse().unwrap()).collect())
        .collect();
    let mut rows = Vec::new();
    for (i, group) in records.chunks_exact(11).enumerate() {
        let values: Vec<_> = group[2..].iter().flatten().copied().collect();
        for mut row in
            rows_from_covariance(DMatrix::from_row_slice(9, 9, &values), group[0][0] as usize)
        {
            for j in 0..9 {
                row[j] = json!(row[j].as_f64().unwrap() + group[1][j]);
            }
            row.push(json!(i));
            rows.push(row);
        }
    }
    let mut columns: Vec<_> = (1..=9).map(|i| format!("x{i}")).collect();
    columns.push("school".into());
    let mut model = json!({"constructs":[{"id":"visual","indicators":["x1","x2","x3"]},
        {"id":"textual","indicators":["x4","x5","x6"]},{"id":"speed","indicators":["x7","x8","x9"]}]});
    let options = json!({"group_column":"school"});
    let result = cbsem::run_groups(&columns, &rows, &model, &Value::Null, &options, true).unwrap();
    let stages = result["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 4);
    for (stage, (stat, df)) in
        stages
            .iter()
            .zip([(115.851, 48), (124.044, 54), (164.103, 60), (181.511, 69)])
    {
        near(&stage["chi_square"], stat, 0.001);
        assert_eq!(stage["df"], df);
    }
    model["paths"] = json!([{"from":"visual","to":"speed"},{"from":"textual","to":"speed"}]);
    let result = cbsem::run_groups(&columns, &rows, &model, &Value::Null, &options, false).unwrap();
    let stages = result["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 3);
    near(&stages[1]["chi_square"], 124.044, 0.001);
    near(&stages[2]["chi_square"], 127.460, 0.001);
    near(&stages[2]["comparison"]["chi_square"], 3.416, 0.001);
    assert_eq!(stages[2]["comparison"]["df"], 2);
    let mut reduced = model.clone();
    reduced["paths"].as_array_mut().unwrap().pop();
    let comparison = cbsem::compare(
        &columns,
        &rows,
        &model,
        &reduced,
        &Value::Null,
        Some("school"),
    )
    .unwrap();
    assert_eq!(comparison["likelihood_ratio"]["df"], 2);
    assert_eq!(comparison["groups"].as_array().unwrap().len(), 2);
    let comparison = cbsem::compare(&columns, &rows, &model, &reduced, &Value::Null, None).unwrap();
    assert_eq!(comparison["likelihood_ratio"]["df"], 1);
}

#[test]
fn bootstrap_repeats_seeded_results_and_pca_reports_overall_and_factor_results() {
    let columns: Vec<_> = ["a", "b", "c", "d"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let mut rng = statsem_engine::rng::Pcg64::from_optional_seed(Some(240)).unwrap();
    let rows: Vec<Vec<Value>> = (0..300)
        .map(|_| {
            let factor = rng.normal();
            (0..4).map(|_| json!(factor + 0.6 * rng.normal())).collect()
        })
        .collect();
    let model = json!({"constructs":[{"id":"X","indicators":["a","b","c","d"]}]});
    let options = json!({"samples":100,"seed":5});
    let a = cbsem::bootstrap(&columns, &rows, &model, &Value::Null, &options).unwrap();
    let b = cbsem::bootstrap(&columns, &rows, &model, &Value::Null, &options).unwrap();
    assert_eq!(a, b);
    assert!(a["successful_samples"].as_u64().unwrap() >= 90);
    assert!(
        a["parameters"][0]["ci_lower"].as_f64().unwrap()
            < a["parameters"][0]["ci_upper"].as_f64().unwrap()
    );
    let pca = statsem_engine::pca::run_cbsem(&columns, &rows, &model, &Value::Null).unwrap();
    assert_eq!(pca["constructs"].as_array().unwrap().len(), 2);
    assert_eq!(pca["constructs"][0]["name"], "All model indicators");
    assert_eq!(pca["constructs"][0]["adequacy"]["bartlett"]["df"], 6);
    assert!(pca["constructs"][0]["adequacy"]["kmo"].as_f64().unwrap() > 0.75);
    let weight = pca["constructs"][0]["components"][0]["loadings"][0]["weight"]
        .as_f64()
        .unwrap();
    let loading = pca["constructs"][0]["components"][0]["loadings"][0]["loading"]
        .as_f64()
        .unwrap();
    near(
        &json!(loading / weight),
        pca["constructs"][0]["components"][0]["eigenvalue"]
            .as_f64()
            .unwrap()
            .sqrt(),
        1e-12,
    );
}
