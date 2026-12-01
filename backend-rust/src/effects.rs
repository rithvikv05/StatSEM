//! Structural effects and ordered DFS enumeration from engine/pls/effects.py.
use serde_json::{json, Value};

fn walk(
    successors: &[Vec<usize>],
    current: usize,
    target: usize,
    visited: &mut Vec<usize>,
    result: &mut Vec<Vec<usize>>,
) {
    if result.len() >= 1000 || visited.len() > 8 {
        return;
    }
    for &next in &successors[current] {
        if next == target {
            if visited.len() >= 2 {
                let mut path = visited.clone();
                path.push(target);
                result.push(path);
            }
        } else if !visited.contains(&next) {
            visited.push(next);
            walk(successors, next, target, visited, result);
            visited.pop();
        }
    }
}

pub fn calculate(matrix: &[Vec<f64>], ids: &[String], successors: &[Vec<usize>]) -> Value {
    let n = ids.len();
    let system: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| {
                    if i == j {
                        1.0 - matrix[i][j]
                    } else {
                        -matrix[i][j]
                    }
                })
                .collect()
        })
        .collect();
    let total = crate::linalg::inverse(&system)
        .map(|mut inverse| {
            for (i, row) in inverse.iter_mut().enumerate() {
                row[i] -= 1.0;
            }
            inverse
        })
        .unwrap_or_else(|_| matrix.to_vec());
    let indirect: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| total[i][j] - matrix[i][j]).collect())
        .collect();
    // Model topology fixes the estimands across resamples, including estimates near zero.
    let reachable: Vec<Vec<bool>> = successors.iter().map(|direct| {
        let mut seen = vec![false; n];
        let mut pending = direct.clone();
        while let Some(target) = pending.pop() {
            if !seen[target] {
                seen[target] = true;
                pending.extend(&successors[target]);
            }
        }
        seen
    }).collect();
    let mut paths = Vec::new();
    for i in 0..n {
        for j in 0..n {
            if i != j && reachable[i][j] {
                walk(successors, i, j, &mut vec![i], &mut paths);
            }
        }
    }
    let specific: Vec<Value> = paths.iter().map(|path| {
        let coefficient = path.windows(2).fold(1.0, |v, pair| v * matrix[pair[0]][pair[1]]);
        let names: Vec<_> = path.iter().map(|&i| ids[i].clone()).collect();
        json!({"source": names[0], "target": names[names.len()-1], "path": names.join(" -> "), "path_nodes": names, "effect": coefficient})
    }).collect();
    let mut summary = Vec::new();
    for i in 0..n {
        for j in 0..n {
            if reachable[i][j] {
                let pair: Vec<_> = specific
                    .iter()
                    .filter(|v| v["source"] == ids[i] && v["target"] == ids[j])
                    .cloned()
                    .collect();
                summary.push(json!({"from": ids[i], "to": ids[j], "direct": matrix[i][j], "indirect": indirect[i][j], "total": total[i][j], "specific_indirect": pair}));
            }
        }
    }
    json!({"direct_matrix": matrix, "total_indirect_matrix": indirect, "total_effects_matrix": total, "specific_indirect": specific, "effects_summary": summary})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_tiny_effects_remain_in_the_specified_model() {
        let ids = ["A", "B", "C", "D"].map(str::to_owned);
        let successors = [vec![1], vec![2], vec![3], vec![]];
        let mut matrix = vec![vec![0.0; 4]; 4];
        matrix[0][1] = 1e-9;
        matrix[1][2] = 0.01;
        let effects = calculate(&matrix, &ids, &successors);
        assert_eq!(effects["effects_summary"].as_array().unwrap().len(), 6);
        let paths = effects["specific_indirect"].as_array().unwrap();
        assert_eq!(paths.len(), 3);
        assert!((paths[0]["effect"].as_f64().unwrap() - 1e-11).abs() < 1e-25);
        assert_eq!(paths[1]["effect"], 0.0);
    }
}
