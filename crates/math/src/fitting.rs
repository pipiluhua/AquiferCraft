#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitParamSpec {
    pub name: String,
    pub initial: f64,
    pub min: f64,
    pub max: f64,
    pub log_space: bool,
    pub fixed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FitSummary {
    pub params: Vec<f64>,
    pub rmse: f64,
    pub mae: f64,
    pub rss: f64,
    pub r_squared: f64,
    pub iterations: usize,
    pub converged: bool,
    pub std_errors: Vec<f64>,
    pub ci95_low: Vec<f64>,
    pub ci95_high: Vec<f64>,
    pub correlation_matrix: Vec<Vec<f64>>,
    pub residuals: Vec<f64>,
}

fn to_opt_space(val: f64, spec: &FitParamSpec) -> f64 {
    let clamped = val.clamp(spec.min, spec.max);
    if spec.log_space { clamped.max(1e-30).ln() } else { clamped }
}

fn from_opt_space(u: f64, spec: &FitParamSpec) -> f64 {
    let raw = if spec.log_space { u.clamp(-65.0, 65.0).exp() } else { u };
    raw.clamp(spec.min, spec.max)
}

fn solve_linear_system(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    if n == 0 {
        return Some(Vec::new());
    }
    let mut m: Vec<Vec<f64>> = a.to_vec();
    let mut rhs = b.to_vec();

    for col in 0..n {
        let mut pivot = col;
        let mut max_val = m[col][col].abs();
        for row in (col + 1)..n {
            let v = m[row][col].abs();
            if v > max_val {
                max_val = v;
                pivot = row;
            }
        }
        if max_val <= 1e-24 || !max_val.is_finite() {
            return None;
        }
        if pivot != col {
            m.swap(col, pivot);
            rhs.swap(col, pivot);
        }
        let diag = m[col][col];
        for row in (col + 1)..n {
            let factor = m[row][col] / diag;
            if factor.abs() > 0.0 {
                for j in col..n {
                    m[row][j] -= factor * m[col][j];
                }
                rhs[row] -= factor * rhs[col];
            }
        }
    }

    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let mut sum = rhs[row];
        for j in (row + 1)..n {
            sum -= m[row][j] * x[j];
        }
        x[row] = sum / m[row][row];
        if !x[row].is_finite() {
            return None;
        }
    }
    Some(x)
}

fn invert_symmetric_matrix(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut inv = vec![vec![0.0; n]; n];
    for col in 0..n {
        let mut e = vec![0.0; n];
        e[col] = 1.0;
        let x = solve_linear_system(a, &e)?;
        for row in 0..n {
            inv[row][col] = x[row];
        }
    }
    Some(inv)
}

/// Levenberg-Marquardt nonlinear least-squares solver in log/linear parameter space with box bounds,
/// parameter locking, and full post-fit statistical uncertainty (std error, 95% CI, correlation matrix).
pub fn levenberg_marquardt_fit(
    specs: &[FitParamSpec],
    observed: &[f64],
    mut predict: impl FnMut(&[f64]) -> Vec<f64>,
    max_iters: usize,
) -> Option<FitSummary> {
    if specs.is_empty() || observed.is_empty() {
        return None;
    }
    let m = observed.len();
    let free_indices: Vec<usize> = specs
        .iter()
        .enumerate()
        .filter_map(|(i, s)| if s.fixed { None } else { Some(i) })
        .collect();
    let k = free_indices.len();

    let mut p: Vec<f64> = specs.iter().map(|s| s.initial.clamp(s.min, s.max)).collect();
    let mut u: Vec<f64> = free_indices.iter().map(|&idx| to_opt_space(p[idx], &specs[idx])).collect();

    let eval_res = |u_free: &[f64], pred_fn: &mut dyn FnMut(&[f64]) -> Vec<f64>| -> (Vec<f64>, Vec<f64>, f64) {
        let mut full_p: Vec<f64> = specs.iter().map(|s| s.initial.clamp(s.min, s.max)).collect();
        for (j, &idx) in free_indices.iter().enumerate() {
            full_p[idx] = from_opt_space(u_free[j], &specs[idx]);
        }
        let pred = pred_fn(&full_p);
        let mut res = Vec::with_capacity(m);
        let mut rss = 0.0;
        for i in 0..m {
            let y_hat = pred.get(i).copied().unwrap_or(0.0);
            let r = if y_hat.is_finite() { y_hat - observed[i] } else { 1e6 };
            rss += r * r;
            res.push(r);
        }
        (full_p, res, rss)
    };

    let (p_init, mut res, mut rss) = eval_res(&u, &mut predict);
    p = p_init;

    let mut lambda = 1e-3_f64;
    let mut iterations = 0usize;
    let mut converged = false;

    if k > 0 {
        for iter in 0..max_iters {
            iterations = iter + 1;
            // Central/forward finite-difference Jacobian J (m x k)
            let mut jac = vec![vec![0.0_f64; k]; m];
            for j in 0..k {
                let idx = free_indices[j];
                let h = if specs[idx].log_space { 1e-4 } else { (u[j].abs() * 1e-5).max(1e-7) };
                let mut u_plus = u.clone();
                u_plus[j] += h;
                let (_, res_p, _) = eval_res(&u_plus, &mut predict);
                for i in 0..m {
                    jac[i][j] = (res_p[i] - res[i]) / h;
                }
            }

            // Build normal matrix A = J^T J and gradient g = J^T r
            let mut jtj = vec![vec![0.0_f64; k]; k];
            let mut g = vec![0.0_f64; k];
            for i in 0..m {
                for a in 0..k {
                    g[a] += jac[i][a] * res[i];
                    for b in a..k {
                        jtj[a][b] += jac[i][a] * jac[i][b];
                    }
                }
            }
            for a in 0..k {
                for b in 0..a {
                    jtj[a][b] = jtj[b][a];
                }
            }

            let grad_norm = g.iter().map(|v| v * v).sum::<f64>().sqrt();
            if grad_norm < 1e-10 {
                converged = true;
                break;
            }

            let mut accepted = false;
            for _ in 0..12 {
                let mut damped = jtj.clone();
                let mut rhs = vec![0.0_f64; k];
                for a in 0..k {
                    let diag = damped[a][a].max(1e-12);
                    damped[a][a] = diag + lambda * diag;
                    rhs[a] = -g[a];
                }
                if let Some(step) = solve_linear_system(&damped, &rhs) {
                    let u_try: Vec<f64> = u
                        .iter()
                        .zip(step.iter())
                        .enumerate()
                        .map(|(j, (&uj, &sj))| {
                            let idx = free_indices[j];
                            let u_min = to_opt_space(specs[idx].min, &specs[idx]);
                            let u_max = to_opt_space(specs[idx].max, &specs[idx]);
                            (uj + sj).clamp(u_min, u_max)
                        })
                        .collect();
                    let (p_try, res_try, rss_try) = eval_res(&u_try, &mut predict);
                    if rss_try < rss {
                        let rel_impr = (rss - rss_try) / rss.max(1e-30);
                        let step_norm = step.iter().map(|v| v * v).sum::<f64>().sqrt();
                        u = u_try;
                        p = p_try;
                        res = res_try;
                        rss = rss_try;
                        lambda = (lambda * 0.3).max(1e-12);
                        accepted = true;
                        if rel_impr < 1e-9 && step_norm < 1e-7 {
                            converged = true;
                        }
                        break;
                    }
                }
                lambda = (lambda * 5.0).min(1e12);
            }

            if converged || (!accepted && lambda >= 1e11) {
                converged = true;
                break;
            }
        }
    }

    // Final statistics & parameter uncertainty
    let rmse = (rss / (m as f64)).sqrt();
    let mae = res.iter().map(|r| r.abs()).sum::<f64>() / (m as f64);
    let mean_y = observed.iter().sum::<f64>() / (m as f64);
    let tss: f64 = observed.iter().map(|&y| (y - mean_y).powi(2)).sum();
    let r_squared = if tss > 1e-30 { (1.0 - rss / tss).clamp(0.0, 1.0) } else { 1.0 };

    let mut std_errors = vec![0.0_f64; specs.len()];
    let mut ci95_low = p.clone();
    let mut ci95_high = p.clone();
    let mut corr = vec![vec![0.0_f64; specs.len()]; specs.len()];
    for (i, row) in corr.iter_mut().enumerate() {
        row[i] = 1.0;
    }

    if k > 0 && m > k {
        let mut jac_p = vec![vec![0.0_f64; k]; m];
        let base_pred = predict(&p);
        for (j, &idx) in free_indices.iter().enumerate() {
            let h = (p[idx].abs() * 1e-5).max(1e-12);
            let mut p_plus = p.clone();
            p_plus[idx] += h;
            let pred_p = predict(&p_plus);
            for i in 0..m {
                let d = (pred_p.get(i).copied().unwrap_or(0.0) - base_pred.get(i).copied().unwrap_or(0.0)) / h;
                jac_p[i][j] = if d.is_finite() { d } else { 0.0 };
            }
        }
        let mut jtj = vec![vec![0.0_f64; k]; k];
        for i in 0..m {
            for a in 0..k {
                for b in 0..k {
                    jtj[a][b] += jac_p[i][a] * jac_p[i][b];
                }
            }
        }
        let s2 = rss / ((m - k) as f64);
        if let Some(inv) = invert_symmetric_matrix(&jtj) {
            let t_crit = 1.96; // normal approximation for 95% CI
            for (a, &idx_a) in free_indices.iter().enumerate() {
                let var = (s2 * inv[a][a]).max(0.0);
                let se = var.sqrt();
                std_errors[idx_a] = se;
                ci95_low[idx_a] = (p[idx_a] - t_crit * se).max(specs[idx_a].min);
                ci95_high[idx_a] = (p[idx_a] + t_crit * se).min(specs[idx_a].max);
                for (b, &idx_b) in free_indices.iter().enumerate() {
                    let denom = (inv[a][a].max(0.0) * inv[b][b].max(0.0)).sqrt();
                    if denom > 1e-30 {
                        corr[idx_a][idx_b] = (inv[a][b] / denom).clamp(-1.0, 1.0);
                    }
                }
            }
        }
    }

    Some(FitSummary {
        params: p,
        rmse,
        mae,
        rss,
        r_squared,
        iterations,
        converged,
        std_errors,
        ci95_low,
        ci95_high,
        correlation_matrix: corr,
        residuals: res,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pumping::theis_drawdown;

    #[test]
    fn lm_fit_recovers_theis_transmissivity_and_storativity() {
        let q = 0.012;
        let r = 25.0;
        let t_true = 3.2e-3;
        let s_true = 1.5e-4;
        let times: Vec<f64> = (0..18).map(|i| 10.0 * 1.6_f64.powi(i)).collect();
        let obs: Vec<f64> = times.iter().map(|&t| theis_drawdown(q, t_true, s_true, r, t)).collect();

        let specs = vec![
            FitParamSpec {
                name: "T".into(),
                initial: 5e-4,
                min: 1e-7,
                max: 1.0,
                log_space: true,
                fixed: false,
            },
            FitParamSpec {
                name: "S".into(),
                initial: 1e-3,
                min: 1e-8,
                max: 0.5,
                log_space: true,
                fixed: false,
            },
        ];

        let summary = levenberg_marquardt_fit(
            &specs,
            &obs,
            |p| times.iter().map(|&t| theis_drawdown(q, p[0], p[1], r, t)).collect(),
            60,
        )
        .unwrap();

        assert!((summary.params[0] - t_true).abs() / t_true < 1e-4);
        assert!((summary.params[1] - s_true).abs() / s_true < 1e-4);
        assert!(summary.r_squared > 0.99999);
    }
}
