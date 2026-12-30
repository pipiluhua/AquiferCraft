#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LugeonFlowRegime {
    Laminar,
    Turbulent,
    Dilation,
    WashOut,
    VoidFilling,
    InsufficientData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LugeonStageInput {
    pub stage_index: usize,
    pub gauge_pressure_pa: f64,
    pub water_column_head_m: f64,
    pub friction_loss_pa: f64,
    pub flow_rate_m3s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LugeonStageResult {
    pub stage_index: usize,
    pub effective_pressure_mpa: f64,
    pub flow_rate_l_per_min: f64,
    pub lugeon_lu: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LugeonAnalysisResult {
    pub stages: Vec<LugeonStageResult>,
    pub flow_regime: LugeonFlowRegime,
    pub representative_lu: f64,
    pub equivalent_k_ms: f64,
}

/// Analyze a 5-stage (or multi-stage) Lugeon packer test and classify flow regime per Houlsby (1976).
/// 1 LU = 1 L/min/m at 1 MPa effective pressure => LU = 10 * q_Lmin / (L_m * P_MPa) wait:
/// Check exact definition!
/// Standard definition: 1 Lugeon = 1 L/min per meter of borehole at 1 MPa (10 bar) pressure!
/// Wait: check units! At P = 1 MPa (= 10 bar) and q/L = 1 L/(min·m), LU MUST equal 1!
/// So LU = (q_L/min / L_m) * (1.0 / P_MPa) = q_Lmin / (L_m * P_MPa)!
/// (Note: when P is in bar, 1 MPa = 10 bar => LU = 10 * q_Lmin / (L_m * P_bar)!)
/// And equivalent K: 1 LU ≈ 1.3 × 10^-7 m/s (commonly 1.0..1.3e-7 m/s).
pub fn analyze_lugeon_test(interval_length_m: f64, stages: &[LugeonStageInput]) -> Option<LugeonAnalysisResult> {
    if interval_length_m <= 0.0 || stages.is_empty() {
        return None;
    }

    let mut results = Vec::with_capacity(stages.len());
    for s in stages {
        let p_eff_pa = (s.gauge_pressure_pa + 9806.65 * s.water_column_head_m - s.friction_loss_pa).max(1.0);
        let p_eff_mpa = p_eff_pa / 1_000_000.0;
        let q_lmin = s.flow_rate_m3s * 60_000.0;
        let lu = (q_lmin / interval_length_m) / p_eff_mpa;
        results.push(LugeonStageResult {
            stage_index: s.stage_index,
            effective_pressure_mpa: p_eff_mpa,
            flow_rate_l_per_min: q_lmin,
            lugeon_lu: lu.max(0.0),
        });
    }

    let (regime, rep_lu) = classify_houlsby(&results);
    Some(LugeonAnalysisResult {
        stages: results,
        flow_regime: regime,
        representative_lu: rep_lu,
        equivalent_k_ms: rep_lu * 1.3e-7,
    })
}

fn classify_houlsby(stages: &[LugeonStageResult]) -> (LugeonFlowRegime, f64) {
    if stages.len() < 3 {
        let avg = stages.iter().map(|s| s.lugeon_lu).sum::<f64>() / (stages.len().max(1) as f64);
        return (LugeonFlowRegime::InsufficientData, avg);
    }

    let lus: Vec<f64> = stages.iter().map(|s| s.lugeon_lu).collect();
    let avg = lus.iter().sum::<f64>() / (lus.len() as f64);
    let max_lu = lus.iter().copied().fold(0.0_f64, f64::max);
    let min_lu = lus.iter().copied().fold(f64::INFINITY, f64::min);

    // Relative variation within ±15% => Laminar
    if avg > 0.0 && (max_lu - min_lu) / avg <= 0.20 {
        return (LugeonFlowRegime::Laminar, avg);
    }

    // Standard 5-stage sequence: A (low), B (med), C (peak), D (med), E (low)
    let first = lus[0];
    let last = lus[lus.len() - 1];
    let peak_idx = lus
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let min_idx = lus
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);
    let mid_p_idx = stages
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.effective_pressure_mpa.total_cmp(&b.1.effective_pressure_mpa))
        .map(|(i, _)| i)
        .unwrap_or(0);

    // Progressive increase from start to finish => Wash-out
    if last > first * 1.25 && last >= lus[lus.len() / 2] * 0.9 {
        return (LugeonFlowRegime::WashOut, last);
    }
    // Progressive decrease from start to finish => Void-filling
    if last < first * 0.75 && first >= lus[lus.len() / 2] * 0.9 {
        return (LugeonFlowRegime::VoidFilling, last);
    }
    // Peak LU coincides with peak pressure => Dilation (reversible fracture opening)
    if peak_idx == mid_p_idx && max_lu > 1.25 * first.min(last) {
        let low_med_avg = (first + last) * 0.5;
        return (LugeonFlowRegime::Dilation, low_med_avg);
    }
    // Minimum LU coincides with peak pressure => Turbulent flow
    if min_idx == mid_p_idx && min_lu < 0.85 * first.max(last) {
        return (LugeonFlowRegime::Turbulent, min_lu);
    }

    (LugeonFlowRegime::Laminar, avg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lugeon_classifies_laminar_and_dilation_regimes() {
        // Constant LU=10 across 0.2, 0.5, 1.0, 0.5, 0.2 MPa
        let p_mpa = [0.2, 0.5, 1.0, 0.5, 0.2];
        let laminar: Vec<LugeonStageInput> = p_mpa
            .iter()
            .enumerate()
            .map(|(i, &p)| LugeonStageInput {
                stage_index: i + 1,
                gauge_pressure_pa: p * 1e6,
                water_column_head_m: 0.0,
                friction_loss_pa: 0.0,
                flow_rate_m3s: (10.0 * 5.0 * p) / 60_000.0,
            })
            .collect();
        let res = analyze_lugeon_test(5.0, &laminar).unwrap();
        assert_eq!(res.flow_regime, LugeonFlowRegime::Laminar);
        assert!((res.representative_lu - 10.0).abs() < 1e-9);

        // Peak pressure stage spikes to 25 LU while low/med stay ~8 LU => Dilation
        let mut dilation = laminar.clone();
        dilation[2].flow_rate_m3s = (25.0 * 5.0 * 1.0) / 60_000.0;
        let res_d = analyze_lugeon_test(5.0, &dilation).unwrap();
        assert_eq!(res_d.flow_regime, LugeonFlowRegime::Dilation);
    }
}
