use super::{validate_matrix, LeastSquares};
use nalgebra::{
    linalg::{Schur, SymmetricEigen, SVD},
    DMatrix, DVector, RowDVector,
};

fn matrix(rows: &[Vec<f64>], square: bool) -> Result<DMatrix<f64>, String> {
    let (m, n) = validate_matrix(rows, square)?;
    Ok(DMatrix::from_fn(m as usize, n as usize, |i, j| rows[i][j]))
}

fn into_rows(matrix: DMatrix<f64>) -> Vec<Vec<f64>> {
    matrix
        .row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

pub fn matvec(columns: &[Vec<f64>], coefficients: &[f64]) -> Result<Vec<f64>, String> {
    let (n, _) = validate_matrix(columns, false)?;
    if coefficients.len() != n as usize || coefficients.iter().any(|v| !v.is_finite()) {
        return Err("Invalid matrix-vector dimensions or coefficients".into());
    }
    let data = DMatrix::from_fn(columns[0].len(), columns.len(), |i, j| columns[j][i]);
    Ok((data * DVector::from_column_slice(coefficients))
        .as_slice()
        .to_vec())
}

pub fn symmetric_product(
    rows: &[Vec<f64>],
    _transpose_storage: bool,
) -> Result<Vec<Vec<f64>>, String> {
    let data = matrix(rows, false)?;
    Ok(into_rows(&data * data.transpose()))
}

pub fn pivoted_qr(rows: &[Vec<f64>]) -> Result<Vec<usize>, String> {
    let data = matrix(rows, false)?;
    let mut permutation = RowDVector::from_iterator(data.ncols(), 0..data.ncols());
    data.col_piv_qr().p().permute_columns(&mut permutation);
    Ok(permutation.as_slice().to_vec())
}

fn decompose(data: DMatrix<f64>) -> Result<SVD<f64, nalgebra::Dyn, nalgebra::Dyn>, String> {
    SVD::try_new(data, true, true, f64::EPSILON, 1000)
        .ok_or_else(|| "Singular value decomposition did not converge".into())
}

pub fn pseudoinverse(rows: &[Vec<f64>], rcond: f64) -> Result<Vec<Vec<f64>>, String> {
    if !rcond.is_finite() || rcond < 0.0 {
        return Err("Invalid pseudoinverse tolerance".into());
    }
    let svd = decompose(matrix(rows, false)?)?;
    let threshold = rcond * svd.singular_values[0];
    svd.pseudo_inverse(threshold)
        .map(into_rows)
        .map_err(str::to_owned)
}

pub fn symmetric_eigen(rows: &[Vec<f64>]) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let eigen = SymmetricEigen::try_new(matrix(rows, true)?, f64::EPSILON, 10000)
        .ok_or("Symmetric eigenvalue calculation did not converge")?;
    let mut order: Vec<_> = (0..eigen.eigenvalues.len()).collect();
    order.sort_by(|&a, &b| eigen.eigenvalues[a].total_cmp(&eigen.eigenvalues[b]));
    Ok((
        order.iter().map(|&i| eigen.eigenvalues[i]).collect(),
        eigen
            .eigenvectors
            .row_iter()
            .map(|row| order.iter().map(|&j| row[j]).collect())
            .collect(),
    ))
}

pub fn eigenvalues_real(rows: &[Vec<f64>]) -> Result<Vec<f64>, String> {
    let eigen = Schur::try_new(matrix(rows, true)?, f64::EPSILON, 10000)
        .ok_or("Eigenvalue calculation did not converge")?;
    Ok(eigen
        .complex_eigenvalues()
        .iter()
        .map(|value| value.re)
        .collect())
}

pub fn least_squares(
    columns: &[Vec<f64>],
    target: &[f64],
    weights: Option<&[f64]>,
) -> Result<LeastSquares, String> {
    let (cols, rows) = validate_matrix(columns, false)?;
    let (rows, cols) = (rows as usize, cols as usize);
    if target.len() != rows || target.iter().any(|v| !v.is_finite()) {
        return Err("Invalid least-squares right-hand side".into());
    }
    crate::stats::check_weights(rows, weights)?;
    let scale: Vec<_> = (0..rows)
        .map(|i| weights.map_or(1.0, |w| w[i].sqrt()))
        .collect();
    let data = DMatrix::from_fn(rows, cols, |i, j| columns[j][i] * scale[i]);
    let rhs = DVector::from_iterator(rows, target.iter().zip(&scale).map(|(y, w)| y * w));
    if data.iter().chain(rhs.iter()).any(|v| !v.is_finite()) {
        return Err("Non-finite weighted least-squares matrix".into());
    }
    let svd = decompose(data)?;
    let threshold = f64::EPSILON * rows.max(cols) as f64 * svd.singular_values[0];
    let rank = svd.rank(threshold);
    let coefficients = svd.solve(&rhs, threshold).map_err(str::to_owned)?;
    Ok(LeastSquares {
        coefficients: coefficients.as_slice().to_vec(),
        rank,
        singular_values: svd.singular_values.as_slice().to_vec(),
    })
}

pub fn solve(rows: &[Vec<f64>], rhs: &[f64]) -> Result<Vec<f64>, String> {
    let data = matrix(rows, true)?;
    if rhs.len() != rows.len() || rhs.iter().any(|v| !v.is_finite()) {
        return Err("Invalid linear system right-hand side".into());
    }
    data.lu()
        .solve(&DVector::from_column_slice(rhs))
        .map(|result| result.as_slice().to_vec())
        .ok_or_else(|| "Singular linear system".into())
}

pub fn inverse(rows: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, String> {
    matrix(rows, true)?
        .try_inverse()
        .map(into_rows)
        .ok_or_else(|| "Singular matrix".into())
}
