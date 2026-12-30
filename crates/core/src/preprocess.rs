#![forbid(unsafe_code)]

use aquifer_units::PASCALS_PER_M_H2O;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LevelMeasurementMode {
    Drawdown,
    DepthToWater,
    HeadElevation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeLevelSample {
    pub time_s: f64,
    pub value_m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarometricSample {
    pub time_s: f64,
    pub pressure_pa: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BarometricFitResult {
    pub barometric_efficiency: f64,
    pub reference_pressure_pa: f64,
    pub r_squared: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineTrendResult {
    pub slope_m_per_s: f64,
    pub intercept_m: f64,
    pub r_squared: f64,
    pub t_statistic: f64,
}

/// Interpolate barometric pressure (Pa) linearly at time `t_s`.
pub fn interpolate_pressure(baro: &[BarometricSample], t_s: f64) -> Option<f64> {
    if baro.is_empty() {
        return None;
    }
    if t_s <= baro[0].time_s {
        return Some(baro[0].pressure_pa);
    }
    if t_s >= baro[baro.len() - 1].time_s {
        return Some(baro[baro.len() - 1].pressure_pa);
    }
    let idx = baro.partition_point(|b| b.time_s <= t_s);
    if idx == 0 {
        return Some(baro[0].pressure_pa);
    }
    let a = &baro[idx - 1];
    let b = &baro[idx];
    let dt = b.time_s - a.time_s;
    if dt <= 1e-12 {
        Some(a.pressure_pa)
    } else {
        let w = (t_s - a.time_s) / dt;
        Some(a.pressure_pa + w * (b.pressure_pa - a.pressure_pa))
    }
}

/// Estimate barometric efficiency BE in [0, 1] from a static (non-pumping) water-level window
/// and synchronous barometric pressure records.
/// Note: in DepthToWater mode, rising barometric pressure pushes water DOWN (DTW increases => +d_DTW / +dP_mH2O = BE);
/// in HeadElevation mode, rising pressure pushes head DOWN (-dh / +dP_mH2O = BE).
pub fn estimate_barometric_efficiency(
    samples: &[TimeLevelSample],
    mode: LevelMeasurementMode,
    baro: &[BarometricSample],
) -> Option<BarometricFitResult> {
    if samples.len() < 3 || baro.len() < 2 {
        return None;
    }
    let mut baro_sorted = baro.to_vec();
    baro_sorted.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));

    let p0 = baro_sorted[0].pressure_pa;
    let mut xs = Vec::with_capacity(samples.len());
    let mut ys = Vec::with_capacity(samples.len());
    for s in samples {
        if let Some(p) = interpolate_pressure(&baro_sorted, s.time_s) {
            let dp_m_h2o = (p - p0) / PASCALS_PER_M_H2O;
            xs.push(dp_m_h2o);
            let y = match mode {
                LevelMeasurementMode::DepthToWater | LevelMeasurementMode::Drawdown => s.value_m,
                LevelMeasurementMode::HeadElevation => -s.value_m,
            };
            ys.push(y);
        }
    }
    if xs.len() < 3 {
        return None;
    }
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut syy = 0.0;
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let dx = x - mx;
        let dy = y - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    if sxx <= 1e-18 {
        return None;
    }
    let slope = (sxy / sxx).clamp(0.0, 1.0);
    let r2 = if syy > 1e-18 { (sxy * sxy) / (sxx * syy) } else { 0.0 };
    Some(BarometricFitResult {
        barometric_efficiency: slope,
        reference_pressure_pa: p0,
        r_squared: r2.clamp(0.0, 1.0),
    })
}

/// Apply barometric compensation with known `be` (0..1) and `ref_pressure_pa`.
pub fn apply_barometric_compensation(
    samples: &[TimeLevelSample],
    mode: LevelMeasurementMode,
    baro: &[BarometricSample],
    be: f64,
    ref_pressure_pa: f64,
) -> Vec<TimeLevelSample> {
    if baro.is_empty() || be.abs() < 1e-12 {
        return samples.to_vec();
    }
    let mut baro_sorted = baro.to_vec();
    baro_sorted.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    samples
        .iter()
        .map(|s| {
            let dp_m = interpolate_pressure(&baro_sorted, s.time_s)
                .map(|p| (p - ref_pressure_pa) / PASCALS_PER_M_H2O)
                .unwrap_or(0.0);
            let corr = match mode {
                // Rising atmospheric pressure depresses water in well (DTW increases / Drawdown increases)
                LevelMeasurementMode::DepthToWater | LevelMeasurementMode::Drawdown => {
                    s.value_m - be * dp_m
                }
                LevelMeasurementMode::HeadElevation => s.value_m + be * dp_m,
            };
            TimeLevelSample {
                time_s: s.time_s,
                value_m: corr,
            }
        })
        .collect()
}

/// Fit OLS linear background trend y = intercept + slope * t on a pre-test / baseline window.
pub fn fit_baseline_trend(samples: &[TimeLevelSample]) -> Option<BaselineTrendResult> {
    if samples.len() < 3 {
        return None;
    }
    let n = samples.len() as f64;
    let mx = samples.iter().map(|s| s.time_s).sum::<f64>() / n;
    let my = samples.iter().map(|s| s.value_m).sum::<f64>() / n;
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    let mut syy = 0.0;
    for s in samples {
        let dx = s.time_s - mx;
        let dy = s.value_m - my;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }
    if sxx <= 1e-18 {
        return None;
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r2 = if syy > 1e-18 { (sxy * sxy) / (sxx * syy) } else { 0.0 };
    let rss: f64 = samples
        .iter()
        .map(|s| {
            let err = s.value_m - (intercept + slope * s.time_s);
            err * err
        })
        .sum();
    let se_slope = (rss / ((samples.len() - 2) as f64 * sxx)).sqrt();
    let t_stat = if se_slope > 1e-18 { slope / se_slope } else { 0.0 };
    Some(BaselineTrendResult {
        slope_m_per_s: slope,
        intercept_m: intercept,
        r_squared: r2.clamp(0.0, 1.0),
        t_statistic: t_stat,
    })
}

/// Subtract linear trend `slope * (t - t0)` relative to test start t0.
pub fn remove_linear_trend(
    samples: &[TimeLevelSample],
    t0_s: f64,
    slope_m_per_s: f64,
) -> Vec<TimeLevelSample> {
    samples
        .iter()
        .map(|s| TimeLevelSample {
            time_s: s.time_s,
            value_m: s.value_m - slope_m_per_s * (s.time_s - t0_s),
        })
        .collect()
}

/// Convert raw level measurements into positive drawdown (m) relative to `static_level_m`.
pub fn to_drawdown_series(
    samples: &[TimeLevelSample],
    mode: LevelMeasurementMode,
    static_level_m: f64,
) -> Vec<(f64, f64)> {
    samples
        .iter()
        .filter(|s| s.time_s.is_finite() && s.value_m.is_finite())
        .map(|s| {
            let dd = match mode {
                LevelMeasurementMode::Drawdown => s.value_m,
                LevelMeasurementMode::DepthToWater => s.value_m - static_level_m,
                LevelMeasurementMode::HeadElevation => static_level_m - s.value_m,
            };
            (s.time_s, dd)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barometric_compensation_recovers_be_and_flattens_signal() {
        let baro: Vec<BarometricSample> = (0..10)
            .map(|i| BarometricSample {
                time_s: i as f64 * 600.0,
                pressure_pa: 101_325.0 + (i as f64) * 500.0,
            })
            .collect();
        let be_true = 0.65;
        let samples: Vec<TimeLevelSample> = baro
            .iter()
            .map(|b| TimeLevelSample {
                time_s: b.time_s,
                value_m: 12.0 + be_true * ((b.pressure_pa - 101_325.0) / PASCALS_PER_M_H2O),
            })
            .collect();
        let fit = estimate_barometric_efficiency(&samples, LevelMeasurementMode::DepthToWater, &baro).unwrap();
        assert!((fit.barometric_efficiency - be_true).abs() < 1e-9);
        assert!(fit.r_squared > 0.999999);

        let cleaned = apply_barometric_compensation(
            &samples,
            LevelMeasurementMode::DepthToWater,
            &baro,
            fit.barometric_efficiency,
            fit.reference_pressure_pa,
        );
        for s in cleaned {
            assert!((s.value_m - 12.0).abs() < 1e-9);
        }
    }
}
