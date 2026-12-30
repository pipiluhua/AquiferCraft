#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowRegimeHint {
    WellboreStorage,
    InfiniteActingRadialFlow,
    DualPorosityOrDelayedYield,
    BarrierBoundary,
    RechargeBoundary,
    InsufficientData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BourdetPoint {
    pub time_s: f64,
    pub drawdown_m: f64,
    pub derivative_m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticSummary {
    pub points: Vec<BourdetPoint>,
    pub detected_regimes: Vec<FlowRegimeHint>,
    pub radial_plateau_derivative_m: Option<f64>,
    pub estimated_t_from_plateau_m2s: Option<f64>,
    #[serde(default)]
    pub radial_plateau_window_s: Option<(f64, f64)>,
}

/// Bourdet et al. (1989) logarithmic time derivative ds / d(ln t) with smoothing parameter `l_spacing` in [0.0, 1.0].
pub fn bourdet_derivative(
    time_drawdown_s_m: &[(f64, f64)],
    l_spacing: f64,
    q_m3s_opt: Option<f64>,
) -> DiagnosticSummary {
    let mut clean: Vec<(f64, f64)> = time_drawdown_s_m
        .iter()
        .copied()
        .filter(|&(t, s)| t > 0.0 && t.is_finite() && s.is_finite())
        .collect();
    clean.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Merge duplicate timestamps by averaging
    let mut dedup: Vec<(f64, f64)> = Vec::with_capacity(clean.len());
    for (t, s) in clean {
        if let Some(last) = dedup.last_mut()
            && (t - last.0).abs() <= last.0 * 1e-9
        {
            last.1 = 0.5 * (last.1 + s);
        } else {
            dedup.push((t, s));
        }
    }

    if dedup.len() < 3 {
        return DiagnosticSummary {
            points: Vec::new(),
            detected_regimes: vec![FlowRegimeHint::InsufficientData],
            radial_plateau_derivative_m: None,
            estimated_t_from_plateau_m2s: None,
            radial_plateau_window_s: None,
        };
    }

    let l = l_spacing.clamp(0.0, 1.0);
    let ln_t: Vec<f64> = dedup.iter().map(|(t, _)| t.ln()).collect();
    let mut out = Vec::with_capacity(dedup.len());

    for i in 0..dedup.len() {
        let li = ln_t[i];
        // Find nearest left index j1 with li - ln_t[j1] >= l (or 0 if none)
        let mut j1 = None;
        for j in (0..i).rev() {
            if li - ln_t[j] >= l || (l == 0.0 && j + 1 == i) {
                j1 = Some(j);
                break;
            }
        }
        // Find nearest right index j2 with ln_t[j2] - li >= l (or last if none)
        let mut j2 = None;
        for j in (i + 1)..dedup.len() {
            if ln_t[j] - li >= l || (l == 0.0 && j == i + 1) {
                j2 = Some(j);
                break;
            }
        }

        let deriv = match (j1, j2) {
            (Some(a), Some(b)) => {
                let dt1 = li - ln_t[a];
                let dt2 = ln_t[b] - li;
                let s1 = (dedup[i].1 - dedup[a].1) / dt1;
                let s2 = (dedup[b].1 - dedup[i].1) / dt2;
                (s1 * dt2 + s2 * dt1) / (dt1 + dt2)
            }
            (None, Some(b)) => (dedup[b].1 - dedup[i].1) / (ln_t[b] - li),
            (Some(a), None) => (dedup[i].1 - dedup[a].1) / (li - ln_t[a]),
            (None, None) => 0.0,
        };

        out.push(BourdetPoint {
            time_s: dedup[i].0,
            drawdown_m: dedup[i].1,
            derivative_m: deriv,
        });
    }

    // Analyze diagnostic signatures
    let mut regimes = Vec::new();
    let n = out.len();

    // Check early-time slope on log(deriv) vs log(t) for unit-slope wellbore storage
    if n >= 5 && out[0].derivative_m > 0.0 && out[2].derivative_m > 0.0 {
        let early_slope = (out[2].derivative_m / out[0].derivative_m).ln()
            / (out[2].time_s / out[0].time_s).ln().max(1e-6);
        if early_slope > 0.75 && early_slope < 1.35 {
            regimes.push(FlowRegimeHint::WellboreStorage);
        }
    }

    // Find mid/late-time flat radial plateau (min relative variation over consecutive 3+ points)
    let mut best_plateau: Option<(f64, usize, usize)> = None;
    let mut best_cv = f64::INFINITY;
    if n >= 4 {
        for start in 1..(n - 2) {
            let window = &out[start..=(start + 2).min(n - 1)];
            let vals: Vec<f64> = window.iter().map(|p| p.derivative_m).collect();
            let mean = vals.iter().sum::<f64>() / (vals.len() as f64);
            if mean <= 1e-9 {
                continue;
            }
            let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (vals.len() as f64);
            let cv = var.sqrt() / mean;
            if cv < 0.12 && cv < best_cv {
                best_cv = cv;
                best_plateau = Some((mean, start, start + vals.len() - 1));
            }
        }
    }

    let radial_plateau = best_plateau.map(|(m, _, _)| m);
    let mut plateau_window_s = None;
    if let Some((plateau_val, p_start, p_end)) = best_plateau {
        regimes.push(FlowRegimeHint::InfiniteActingRadialFlow);
        let mut i0 = p_start;
        while i0 > 0
            && (out[i0 - 1].derivative_m - plateau_val).abs() <= 0.22 * plateau_val
        {
            i0 -= 1;
        }
        let mut i1 = p_end;
        while i1 + 1 < n
            && (out[i1 + 1].derivative_m - plateau_val).abs() <= 0.22 * plateau_val
        {
            i1 += 1;
        }
        if out[i1].time_s > out[i0].time_s {
            plateau_window_s = Some((out[i0].time_s, out[i1].time_s));
        }
        if let Some(last) = out.last() {
            if last.derivative_m > 1.65 * plateau_val && p_end < n - 1 {
                regimes.push(FlowRegimeHint::BarrierBoundary);
            } else if last.derivative_m < 0.45 * plateau_val && last.derivative_m >= 0.0 {
                regimes.push(FlowRegimeHint::RechargeBoundary);
            }
        }
        // Check intermediate dip before plateau
        let mid_min = out[1..p_end]
            .iter()
            .map(|p| p.derivative_m)
            .fold(f64::INFINITY, f64::min);
        if mid_min < 0.55 * plateau_val && mid_min > 0.0 {
            regimes.push(FlowRegimeHint::DualPorosityOrDelayedYield);
        }
    }

    let estimated_t = match (radial_plateau, q_m3s_opt) {
        (Some(dp), Some(q)) if dp > 1e-12 && q > 0.0 => Some(q / (4.0 * PI * dp)),
        _ => None,
    };

    DiagnosticSummary {
        points: out,
        detected_regimes: regimes,
        radial_plateau_derivative_m: radial_plateau,
        estimated_t_from_plateau_m2s: estimated_t,
        radial_plateau_window_s: plateau_window_s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pumping::theis_drawdown;

    #[test]
    fn bourdet_recovers_theis_transmissivity_from_radial_plateau() {
        let q = 0.01;
        let t_true = 2e-3;
        let s_true = 1e-4;
        let r = 20.0;
        let pts: Vec<(f64, f64)> = (0..30)
            .map(|i| {
                let t = 10.0_f64.powf(1.0 + (i as f64) * 0.15);
                (t, theis_drawdown(q, t_true, s_true, r, t))
            })
            .collect();
        let diag = bourdet_derivative(&pts, 0.25, Some(q));
        assert!(diag.detected_regimes.contains(&FlowRegimeHint::InfiniteActingRadialFlow));
        let t_est = diag.estimated_t_from_plateau_m2s.expect("plateau T");
        assert!((t_est - t_true).abs() / t_true < 0.05, "t_est={t_est}");
    }
}
