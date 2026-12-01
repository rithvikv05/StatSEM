use serde_json::json;
use statsem_engine::{matrix, ordinal_pls::{estimate, MatrixBlock}, pipeline};

#[test]
fn matrix_pls_matches_observation_pls_for_continuous_data() {
    let names = ["a1","a2","b1","b2","c1","c2"];
    let columns: Vec<_> = names.iter().map(|s| s.to_string()).collect();
    let rows: Vec<Vec<f64>> = (0..90).map(|i| {
        let t=i as f64; let a=(t*0.13).sin(); let b=(t*0.23).cos(); let c=0.5*a+0.35*b+0.25*(t*0.37).sin();
        vec![a+0.1*(t*0.7).sin(),a+0.13*(t*0.49).cos(),b+0.11*(t*0.53).sin(),b+0.13*(t*0.61).cos(),c+0.1*(t*0.43).sin(),c+0.12*(t*0.77).cos()]
    }).collect();
    let spec = json!({"constructs":[{"id":"A","indicators":["a1","a2"]},{"id":"B","indicators":["b1","b2"]},{"id":"C","indicators":["c1","c2"]}],"paths":[{"from":"A","to":"C"},{"from":"B","to":"C"}]});
    let blocks = vec![MatrixBlock{id:"A".into(),indicators:vec![0,1],mode_b:false},MatrixBlock{id:"B".into(),indicators:vec![2,3],mode_b:false},MatrixBlock{id:"C".into(),indicators:vec![4,5],mode_b:false}];
    let correlation = matrix::correlation_rows(&rows);
    let data = rows.iter().map(|row| row.iter().map(|x| json!(x)).collect()).collect::<Vec<_>>();
    for mode_b in [false,true] { for inner in ["path","factor","centroid"] {
        let mut block_spec = spec.clone();
        let mut block_definitions = blocks.clone();
        if mode_b { block_spec["constructs"][0]["type"] = json!("formative"); block_definitions[0].mode_b = true; }
        let regular = pipeline::run_without_fit(columns.clone(), data.clone(), block_spec, json!({"inner_weighting":inner, "tolerance":1e-9})).unwrap();
        let mat = estimate(&correlation, &block_definitions, &[(0,2),(1,2)], inner, 3000, 1e-9).unwrap();
        assert!(mat.converged, "{inner}");
        for (i,id) in ["A","B"].iter().enumerate() {
            let expected = regular["structural"]["path_coefficients"]["C"][id].as_f64().unwrap();
            assert!((mat.path_coefficients[2][i]-expected).abs()<1e-7, "{inner}: {} vs {expected}",mat.path_coefficients[2][i]);
        }
        for (j,id) in ["A","B","C"].iter().enumerate() { for (q,indicator) in names[j*2..j*2+2].iter().enumerate() {
            let expected = regular["measurement"]["outer_loadings"][id][indicator].as_f64().unwrap();
            assert!((mat.loadings[j][q]-expected).abs()<1e-7, "{inner} {id} {indicator}: {} vs {expected}", mat.loadings[j][q]);
        }}
    }}
}

#[test]
fn ordinal_backend_uses_polychoric_correlations_and_reports_its_limits() {
    let mut rows = Vec::new();
    for (a,b,n) in [(0,0,30),(0,1,20),(1,0,20),(1,1,30)] { for _ in 0..n { rows.push(vec![json!(a),json!(b)]); } }
    let spec = json!({"constructs":[{"id":"A","indicators":["x"]},{"id":"B","indicators":["y"]}],"paths":[{"from":"A","to":"B"}]});
    let request: statsem_engine::Request = serde_json::from_value(json!({"op":"ordinal_pls","columns":["x","y"],"rows":rows,"spec":spec,"settings":{"missing_treatment":"listwise"},"ordinal_columns":["x","y"]})).unwrap();
    let out = statsem_engine::evaluate(request).unwrap();
    let expected = (std::f64::consts::PI*0.1).sin();
    assert!((out["structural"]["path_coefficients"]["B"]["A"].as_f64().unwrap()-expected).abs()<2e-6);
    assert!((out["structural"]["r_squared"]["B"].as_f64().unwrap()-expected*expected).abs()<3e-6);
    assert!(out["reliability"]["A"]["alpha"].is_null());
    assert_eq!(out["n_samples"],100);
    assert_eq!(out["converged"],true);
    assert!(out["limitations"].as_array().unwrap().iter().any(|v| v.as_str().unwrap().contains("bootstrap")));
}

#[test]
fn ordinal_backend_applies_listwise_policy_and_rejects_unsupported_options() {
    let columns = vec!["x".into(),"y".into()];
    let mut rows = Vec::new();
    for (a,b,n) in [(0,0,30),(0,1,20),(1,0,20),(1,1,30)] { for _ in 0..n { rows.push(vec![json!(a),json!(b)]); } }
    rows.push(vec![serde_json::Value::Null,json!(1)]);
    let spec = json!({"constructs":[{"id":"A","indicators":["x"]},{"id":"B","indicators":["y"]}],"paths":[{"from":"A","to":"B"}]});
    let run = |settings| statsem_engine::ordinal_pls::run(columns.clone(),rows.clone(),spec.clone(),settings,vec!["x".into(),"y".into()]);
    assert_eq!(run(json!({"missing_treatment":"listwise"})).unwrap()["n_samples"],100);
    assert!(run(json!({"missing_treatment":"none"})).unwrap_err().contains("Missing values"));
    assert!(run(json!({"missing_treatment":"listwise","consistent":true})).unwrap_err().contains("consistent PLS"));
    assert!(run(json!({"missing_treatment":"mean"})).unwrap_err().contains("complete cases"));
}

#[test]
fn ordinal_bootstrap_is_reproducible_and_reports_percentile_intervals() {
    let columns=vec!["x".into(),"y".into()];
    let mut rows=Vec::new();
    for (a,b,n) in [(0,0,30),(0,1,20),(1,0,20),(1,1,30)] { for _ in 0..n { rows.push(vec![json!(a),json!(b)]); } }
    rows.push(vec![serde_json::Value::Null,json!(1)]);
    let spec=json!({"constructs":[{"id":"A","indicators":["x"]},{"id":"B","indicators":["y"]}],"paths":[{"from":"A","to":"B"}]});
    let settings=json!({"missing_treatment":"listwise"});
    let options=statsem_engine::ordinal_pls::BootstrapOptions { samples:30,seed:42,alpha:0.05 };
    let run=|| statsem_engine::ordinal_pls::bootstrap(columns.clone(),rows.clone(),spec.clone(),settings.clone(),vec!["x".into(),"y".into()],options.clone()).unwrap();
    let first=run(); let second=run();
    assert_eq!(first,second);
    assert_eq!(first["original"]["n_samples"],100);
    assert_eq!(first["actual_samples"].as_u64().unwrap()+first["failed_samples"].as_u64().unwrap(),30);
    let estimate=&first["parameters"]["path:A->B"];
    assert!(estimate["standard_error"].as_f64().unwrap()>0.0);
    assert!(estimate["ci_lower"].as_f64().unwrap()<estimate["ci_upper"].as_f64().unwrap());
}

#[test]
fn ordinal_alpha_uses_latent_response_correlation() {
    let mut rows=Vec::new();
    for (a,b,n) in [(0,0,30),(0,1,20),(1,0,20),(1,1,30)] { for _ in 0..n { rows.push(vec![json!(a),json!(b)]); } }
    let spec=json!({"constructs":[{"id":"A","indicators":["x","y"]}],"paths":[]});
    let result=statsem_engine::ordinal_pls::run(vec!["x".into(),"y".into()],rows,spec,json!({"missing_treatment":"none"}),vec!["x".into(),"y".into()]).unwrap();
    let rho=(std::f64::consts::PI*0.1).sin();
    let expected=2.0*rho/(1.0+rho);
    let observed=result["reliability"]["A"]["alpha"].as_f64().unwrap();
    assert!((observed-expected).abs()<2e-6,"{observed} vs {expected}");
}
