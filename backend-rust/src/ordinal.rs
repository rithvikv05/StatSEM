//! Ordinal correlation primitives for a future correlation-matrix PLS estimator.
//! This module does not yet implement OrdPLS or OrdPLSc.
use crate::{inference::{normal_cdf, normal_ppf}, linalg, stats};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct PolychoricEstimate {
    pub correlation: f64,
    pub thresholds_x: Vec<f64>,
    pub thresholds_y: Vec<f64>,
    pub categories_x: Vec<f64>,
    pub categories_y: Vec<f64>,
    pub counts: Vec<Vec<usize>>,
    pub n: usize,
    pub log_likelihood: f64,
    pub at_search_boundary: bool,
    pub empty_cells: usize,
}

#[derive(Debug, Serialize)]
pub struct PolyserialEstimate {
    pub correlation: f64,
    pub thresholds: Vec<f64>,
    pub categories: Vec<f64>,
    pub n: usize,
    pub log_likelihood: f64,
    pub at_search_boundary: bool,
}

#[derive(Debug, Serialize)]
pub struct MixedCorrelationMatrix {
    pub correlations: Vec<Vec<f64>>,
    pub minimum_eigenvalue: f64,
    pub warnings: Vec<String>,
    pub n: usize,
}

/// Estimate a complete-case mixed Pearson/polyserial/polychoric matrix.
/// An indefinite matrix is reported as an error; no correction is applied.
pub fn mixed_correlation_matrix(rows: &[Vec<f64>], ordinal_columns: &[bool]) -> Result<MixedCorrelationMatrix, String> {
    let p = ordinal_columns.len();
    if rows.len() < 10 || p == 0 || rows.iter().any(|r| r.len() != p || r.iter().any(|v| !v.is_finite())) {
        return Err("Mixed correlation matrix requires at least ten complete, finite rows with matching columns".into());
    }
    if p > 100 { return Err("Mixed correlation matrix supports at most 100 indicators".into()); }
    let columns: Vec<Vec<f64>> = (0..p).map(|j| rows.iter().map(|r| r[j]).collect()).collect();
    for (i, values) in columns.iter().enumerate() {
        if ordinal_columns[i] { categories(values).map_err(|e| format!("Indicator {}: {e}", i+1))?; }
        else if stats::std(values, None, 0) <= 1e-12 { return Err(format!("Continuous indicator {} is constant", i+1)); }
    }
    let mut correlations = vec![vec![0.0; p]; p];
    let mut warnings = Vec::new();
    for i in 0..p {
        correlations[i][i] = 1.0;
        for j in 0..i {
            let value = match (ordinal_columns[i], ordinal_columns[j]) {
                (false, false) => stats::correlation(&columns[i], &columns[j], None),
                (true, true) => {
                    let result = polychoric(&columns[i], &columns[j])?;
                    if result.at_search_boundary || result.empty_cells > 0 { warnings.push(format!("Ordinal pair {}-{}: {} empty cells; boundary solution: {}", j+1, i+1, result.empty_cells, result.at_search_boundary)); }
                    result.correlation
                },
                (true, false) => {
                    let result = polyserial(&columns[j], &columns[i])?;
                    if result.at_search_boundary { warnings.push(format!("Mixed pair {}-{} has a boundary correlation estimate", j+1, i+1)); }
                    result.correlation
                },
                (false, true) => {
                    let result = polyserial(&columns[i], &columns[j])?;
                    if result.at_search_boundary { warnings.push(format!("Mixed pair {}-{} has a boundary correlation estimate", j+1, i+1)); }
                    result.correlation
                },
            };
            if !value.is_finite() { return Err(format!("Correlation for indicators {} and {} is unavailable", j+1, i+1)); }
            correlations[i][j] = value; correlations[j][i] = value;
        }
    }
    let (eigenvalues, _) = linalg::symmetric_eigen(&correlations)?;
    let minimum_eigenvalue = eigenvalues.into_iter().fold(f64::INFINITY, f64::min);
    if minimum_eigenvalue <= 1e-8 { return Err(format!("Estimated correlation matrix is not sufficiently positive definite (minimum eigenvalue {minimum_eigenvalue:.6}); no correction was applied")); }
    Ok(MixedCorrelationMatrix { correlations, minimum_eigenvalue, warnings, n:rows.len() })
}

fn maximize_correlation(likelihood: impl Fn(f64) -> f64) -> Result<(f64, f64), String> {
    let (mut left, mut right) = (-0.995, 0.995);
    let phi = (5.0_f64.sqrt() - 1.0) / 2.0;
    let mut a = right - phi*(right-left); let mut b = left + phi*(right-left);
    let mut fa = likelihood(a); let mut fb = likelihood(b);
    for _ in 0..100 {
        if right-left < 1e-8 { break; }
        if fa > fb { right = b; b = a; fb = fa; a = right - phi*(right-left); fa = likelihood(a); }
        else { left = a; a = b; fa = fb; b = left + phi*(right-left); fb = likelihood(b); }
    }
    let correlation = (left+right)/2.0;
    let value = likelihood(correlation);
    if !value.is_finite() { return Err("Ordinal correlation likelihood could not be evaluated".into()); }
    Ok((correlation, value))
}

fn categories(values: &[f64]) -> Result<(Vec<f64>, Vec<f64>, Vec<usize>), String> {
    if values.iter().any(|v| !v.is_finite()) { return Err("Ordinal values must be finite and complete".into()); }
    let mut categories: Vec<_> = values.iter().map(|v| if *v == 0.0 { 0.0 } else { *v }).collect();
    categories.sort_by(f64::total_cmp);
    categories.dedup_by(|a, b| *a == *b);
    if !(2..=20).contains(&categories.len()) { return Err("Each ordinal indicator must have between 2 and 20 observed categories".into()); }
    let indices: Vec<_> = values.iter().map(|v| { let v = if *v == 0.0 { 0.0 } else { *v }; categories.binary_search_by(|x| x.total_cmp(&v)).unwrap() }).collect();
    let mut frequencies = vec![0usize; categories.len()];
    for &i in &indices { frequencies[i] += 1; }
    let mut cumulative = 0usize;
    let thresholds = frequencies[..frequencies.len()-1].iter().map(|n| {
        cumulative += n;
        normal_ppf(cumulative as f64 / values.len() as f64)
    }).collect();
    Ok((categories, thresholds, indices))
}

// Plackett's identity integrates the bivariate-normal density over correlation.
fn bivariate_cdf(a: f64, b: f64, rho: f64) -> f64 {
    if a == f64::NEG_INFINITY || b == f64::NEG_INFINITY { return 0.0; }
    if a == f64::INFINITY { return normal_cdf(b); }
    if b == f64::INFINITY { return normal_cdf(a); }
    let steps = 128;
    let width = rho / steps as f64;
    let integrand = |r: f64| {
        let one_minus = 1.0 - r*r;
        (-(a*a - 2.0*r*a*b + b*b)/(2.0*one_minus)).exp() / (2.0*std::f64::consts::PI*one_minus.sqrt())
    };
    let mut sum = integrand(0.0) + integrand(rho);
    for i in 1..steps { sum += (if i % 2 == 0 { 2.0 } else { 4.0 }) * integrand(width * i as f64); }
    (normal_cdf(a) * normal_cdf(b) + width * sum / 3.0).clamp(0.0, 1.0)
}

/// Two-step polychoric maximum likelihood: marginal thresholds followed by
/// bounded one-dimensional likelihood optimization of the latent correlation.
pub fn polychoric(x: &[f64], y: &[f64]) -> Result<PolychoricEstimate, String> {
    if x.len() != y.len() || x.len() < 10 { return Err("Polychoric correlation requires at least ten paired observations".into()); }
    let (categories_x, thresholds_x, ix) = categories(x)?;
    let (categories_y, thresholds_y, iy) = categories(y)?;
    let mut counts = vec![vec![0usize; categories_y.len()]; categories_x.len()];
    for (&i, &j) in ix.iter().zip(&iy) { counts[i][j] += 1; }
    let boundaries = |thresholds: &[f64]| {
        let mut b = vec![f64::NEG_INFINITY]; b.extend_from_slice(thresholds); b.push(f64::INFINITY); b
    };
    let bx = boundaries(&thresholds_x); let by = boundaries(&thresholds_y);
    let likelihood = |rho: f64| -> f64 {
        let mut total = 0.0;
        for (i, row) in counts.iter().enumerate() { for (j, &n) in row.iter().enumerate() {
            if n == 0 { continue; }
            let probability = bivariate_cdf(bx[i+1], by[j+1], rho) - bivariate_cdf(bx[i], by[j+1], rho)
                - bivariate_cdf(bx[i+1], by[j], rho) + bivariate_cdf(bx[i], by[j], rho);
            if probability <= 0.0 || !probability.is_finite() { return f64::NEG_INFINITY; }
            total += n as f64 * probability.ln();
        }}
        total
    };
    let (correlation, log_likelihood) = maximize_correlation(likelihood)?;
    let empty_cells = counts.iter().flatten().filter(|&&n| n == 0).count();
    Ok(PolychoricEstimate { correlation, thresholds_x, thresholds_y, categories_x, categories_y, counts, n:x.len(), log_likelihood, at_search_boundary: correlation.abs() > 0.994, empty_cells })
}

/// Conditional-normal polyserial likelihood with empirical marginal thresholds.
pub fn polyserial(continuous: &[f64], ordinal: &[f64]) -> Result<PolyserialEstimate, String> {
    if continuous.len() != ordinal.len() || continuous.len() < 10 { return Err("Polyserial correlation requires at least ten paired observations".into()); }
    if continuous.iter().any(|v| !v.is_finite()) { return Err("Continuous values must be finite and complete".into()); }
    let (categories, thresholds, indices) = categories(ordinal)?;
    let mean = continuous.iter().sum::<f64>() / continuous.len() as f64;
    let sd = (continuous.iter().map(|v| (v-mean).powi(2)).sum::<f64>() / continuous.len() as f64).sqrt();
    if !sd.is_finite() || sd <= 0.0 { return Err("Continuous indicator must have nonzero finite variance".into()); }
    let standardized: Vec<_> = continuous.iter().map(|v| (v-mean)/sd).collect();
    let mut bounds = vec![f64::NEG_INFINITY]; bounds.extend_from_slice(&thresholds); bounds.push(f64::INFINITY);
    let likelihood = |rho: f64| -> f64 {
        let scale = (1.0-rho*rho).sqrt();
        standardized.iter().zip(&indices).map(|(&x,&i)| {
            let lower = if bounds[i] == f64::NEG_INFINITY { 0.0 } else { normal_cdf((bounds[i]-rho*x)/scale) };
            let upper = if bounds[i+1] == f64::INFINITY { 1.0 } else { normal_cdf((bounds[i+1]-rho*x)/scale) };
            let p = upper-lower;
            if p <= 0.0 || !p.is_finite() { f64::NEG_INFINITY } else { p.ln() }
        }).sum()
    };
    let (correlation, log_likelihood) = maximize_correlation(likelihood)?;
    Ok(PolyserialEstimate { correlation, thresholds, categories, n:continuous.len(), log_likelihood, at_search_boundary:correlation.abs()>0.994 })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn balanced_binary_table_matches_closed_form_tetrachoric_correlation() {
        let mut x = Vec::new(); let mut y = Vec::new();
        for (a,b,n) in [(0.0,0.0,30),(0.0,1.0,20),(1.0,0.0,20),(1.0,1.0,30)] {
            for _ in 0..n { x.push(a); y.push(b); }
        }
        let result = polychoric(&x, &y).unwrap();
        let expected = (std::f64::consts::PI * 0.1).sin();
        assert!((result.correlation-expected).abs() < 2e-6, "{} vs {expected}", result.correlation);
        assert_eq!(result.empty_cells, 0);
        assert!(!result.at_search_boundary);
    }
    #[test]
    fn rejects_invalid_and_flags_sparse_tables() {
        assert!(polychoric(&[0.0; 12], &[1.0; 12]).is_err());
        let x = vec![0.0,0.0,0.0,0.0,0.0,1.0,1.0,1.0,1.0,1.0];
        let result = polychoric(&x, &x).unwrap();
        assert_eq!(result.empty_cells, 2);
        assert!(result.at_search_boundary);
        let mut bad = x.clone(); bad[0] = f64::NAN;
        assert!(polychoric(&x, &bad).is_err());
    }
    #[test]
    fn balanced_binary_polyserial_matches_conditional_normal_reference() {
        let mut x = Vec::new(); let mut y = Vec::new();
        for (a,b,n) in [(-1.0,0.0,40),(-1.0,1.0,10),(1.0,0.0,10),(1.0,1.0,40)] {
            for _ in 0..n { x.push(a); y.push(b); }
        }
        let result = polyserial(&x,&y).unwrap();
        let z = normal_ppf(0.8); let expected = z/(1.0+z*z).sqrt();
        assert!((result.correlation-expected).abs() < 2e-6, "{} vs {expected}", result.correlation);
    }
    #[test]
    fn mixed_matrix_uses_polyserial_and_rejects_singular_inputs() {
        let mut rows = Vec::new();
        for (a,b,n) in [(-1.0,0.0,40),(-1.0,1.0,10),(1.0,0.0,10),(1.0,1.0,40)] {
            for _ in 0..n { rows.push(vec![a,b]); }
        }
        let matrix = mixed_correlation_matrix(&rows, &[false,true]).unwrap();
        let z = normal_ppf(0.8); let expected = z/(1.0+z*z).sqrt();
        assert!((matrix.correlations[0][1]-expected).abs()<2e-6);
        assert_eq!(matrix.correlations[0][1],matrix.correlations[1][0]);
        let singular: Vec<_> = (0..20).map(|i| vec![i as f64,i as f64]).collect();
        assert!(mixed_correlation_matrix(&singular, &[false,false]).unwrap_err().contains("positive definite"));
    }
}
