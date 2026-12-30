#![forbid(unsafe_code)]

use crate::special::{
    bessel_k0, bessel_k1, hantush_well_function, jacob_lohman_g, stehfest_invert, stehfest_weights,
    well_function_theis,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{LN_2, PI};

/// Confined aquifer Theis (1935) drawdown s (m).
pub fn theis_drawdown(q_m3s: f64, t_m2s: f64, s_stor: f64, r_m: f64, t_s: f64) -> f64 {
    if t_s <= 0.0 || r_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 {
        return 0.0;
    }
    let u = (r_m * r_m * s_stor) / (4.0 * t_m2s * t_s);
    (q_m3s / (4.0 * PI * t_m2s)) * well_function_theis(u)
}

/// Theis (1935) with Jacob (1944) dewatering correction for unconfined aquifers of initial saturated thickness b (m).
/// Solves s_corr = s - s^2 / (2b) = s_theis => s = b - sqrt(max(0, b^2 - 2*b*s_theis)).
pub fn theis_jacob_unconfined_drawdown(
    q_m3s: f64,
    t_m2s: f64,
    sy: f64,
    b_m: f64,
    r_m: f64,
    t_s: f64,
) -> f64 {
    let s_eq = theis_drawdown(q_m3s, t_m2s, sy, r_m, t_s);
    if b_m <= 0.0 {
        return s_eq;
    }
    let disc = (b_m * b_m - 2.0 * b_m * s_eq).max(0.0);
    b_m - disc.sqrt()
}

/// Jacob (1944) correction from observed unconfined drawdown s_obs to equivalent confined drawdown.
pub fn jacob_dewatering_correction(s_obs_m: f64, b_m: f64) -> f64 {
    if b_m <= 0.0 {
        s_obs_m
    } else {
        s_obs_m - (s_obs_m * s_obs_m) / (2.0 * b_m)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CooperJacobFit {
    pub transmissivity_m2s: f64,
    pub storativity: f64,
    pub delta_s_per_log_cycle_m: f64,
    pub t0_s: f64,
    pub r_squared: f64,
    pub max_u: f64,
    pub u_assumption_satisfied: bool,
}

fn ols_line(xs: &[f64], ys: &[f64]) -> Option<(f64, f64, f64)> {
    if xs.len() < 2 || xs.len() != ys.len() {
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
    if sxx <= 1e-30 {
        return None;
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let r2 = if syy > 1e-30 { (sxy * sxy) / (sxx * syy) } else { 1.0 };
    Some((slope, intercept, r2.clamp(0.0, 1.0)))
}

/// Cooper-Jacob (1946) Type I: Time-Drawdown straight line s = slope * log10(t) + intercept.
pub fn cooper_jacob_time_fit(
    q_m3s: f64,
    r_m: f64,
    time_drawdown_s_m: &[(f64, f64)],
) -> Option<CooperJacobFit> {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut t_min = f64::INFINITY;
    for &(t, s) in time_drawdown_s_m {
        if t > 0.0 && t.is_finite() && s.is_finite() {
            xs.push(t.log10());
            ys.push(s);
            t_min = t_min.min(t);
        }
    }
    let (slope, intercept, r_squared) = ols_line(&xs, &ys)?;
    if slope <= 1e-18 || q_m3s <= 0.0 {
        return None;
    }
    let transmissivity_m2s = (2.302_585_092_994_046 * q_m3s) / (4.0 * PI * slope);
    let log10_t0 = -intercept / slope;
    let t0_s = 10.0_f64.powf(log10_t0.clamp(-30.0, 30.0));
    let storativity = ((2.25 * transmissivity_m2s * t0_s) / (r_m * r_m)).clamp(1e-12, 1.0);
    let max_u = (r_m * r_m * storativity) / (4.0 * transmissivity_m2s * t_min);
    Some(CooperJacobFit {
        transmissivity_m2s,
        storativity,
        delta_s_per_log_cycle_m: slope,
        t0_s,
        r_squared,
        max_u,
        u_assumption_satisfied: max_u < 0.05,
    })
}

/// Cooper-Jacob (1946) predicted drawdown at (r, t).
pub fn cooper_jacob_drawdown(q_m3s: f64, t_m2s: f64, s_stor: f64, r_m: f64, t_s: f64) -> f64 {
    if t_s <= 0.0 || r_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 {
        return 0.0;
    }
    let arg = (2.25 * t_m2s * t_s) / (r_m * r_m * s_stor);
    if arg <= 1.0 {
        0.0
    } else {
        (q_m3s / (4.0 * PI * t_m2s)) * arg.ln()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistanceDrawdownFit {
    pub transmissivity_m2s: f64,
    pub hydraulic_conductivity_ms: Option<f64>,
    pub storativity: f64,
    pub delta_s_per_log_cycle_m: f64,
    pub r0_m: f64,
    pub r_squared: f64,
}

/// Cooper-Jacob (1946) Type II: Distance-Drawdown at fixed elapsed time t_s.
/// If `unconfined_b_m` is Some(b), uses Dupuit-Forchheimer h^2 vs log10(r).
pub fn cooper_jacob_distance_fit(
    q_m3s: f64,
    t_s: f64,
    dist_drawdown_m: &[(f64, f64)],
    unconfined_b_m: Option<f64>,
) -> Option<DistanceDrawdownFit> {
    if q_m3s <= 0.0 || t_s <= 0.0 {
        return None;
    }
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for &(r, s) in dist_drawdown_m {
        if r > 0.0 && r.is_finite() && s.is_finite() {
            xs.push(r.log10());
            if let Some(b) = unconfined_b_m {
                let h = (b - s).max(0.0);
                ys.push(h * h);
            } else {
                ys.push(s);
            }
        }
    }
    let (slope, intercept, r_squared) = ols_line(&xs, &ys)?;
    if let Some(b) = unconfined_b_m {
        // h^2 increases with log10(r) => slope > 0
        if slope <= 1e-18 {
            return None;
        }
        let k = (2.302_585_092_994_046 * q_m3s) / (PI * slope);
        let t_est = k * b;
        let log10_r0 = ((b * b) - intercept) / slope;
        let r0_m = 10.0_f64.powf(log10_r0.clamp(-10.0, 15.0));
        let storativity = ((2.25 * t_est * t_s) / (r0_m * r0_m)).clamp(1e-12, 1.0);
        Some(DistanceDrawdownFit {
            transmissivity_m2s: t_est,
            hydraulic_conductivity_ms: Some(k),
            storativity,
            delta_s_per_log_cycle_m: slope,
            r0_m,
            r_squared,
        })
    } else {
        let delta_s = -slope;
        if delta_s <= 1e-18 {
            return None;
        }
        let t_est = (2.302_585_092_994_046 * q_m3s) / (2.0 * PI * delta_s);
        let log10_r0 = -intercept / slope;
        let r0_m = 10.0_f64.powf(log10_r0.clamp(-10.0, 15.0));
        let storativity = ((2.25 * t_est * t_s) / (r0_m * r0_m)).clamp(1e-12, 1.0);
        Some(DistanceDrawdownFit {
            transmissivity_m2s: t_est,
            hydraulic_conductivity_ms: None,
            storativity,
            delta_s_per_log_cycle_m: delta_s,
            r0_m,
            r_squared,
        })
    }
}

/// Cooper-Jacob (1946) Type III: Composite Time-Distance fit s vs log10(t / r^2).
pub fn cooper_jacob_composite_fit(
    q_m3s: f64,
    samples_r_t_s: &[(f64, f64, f64)],
) -> Option<CooperJacobFit> {
    if q_m3s <= 0.0 {
        return None;
    }
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    let mut min_tr2 = f64::INFINITY;
    for &(r, t, s) in samples_r_t_s {
        if r > 0.0 && t > 0.0 && s.is_finite() {
            let tr2 = t / (r * r);
            xs.push(tr2.log10());
            ys.push(s);
            min_tr2 = min_tr2.min(tr2);
        }
    }
    let (slope, intercept, r_squared) = ols_line(&xs, &ys)?;
    if slope <= 1e-18 {
        return None;
    }
    let transmissivity_m2s = (2.302_585_092_994_046 * q_m3s) / (4.0 * PI * slope);
    let tr2_0 = 10.0_f64.powf((-intercept / slope).clamp(-30.0, 30.0));
    let storativity = (2.25 * transmissivity_m2s * tr2_0).clamp(1e-12, 1.0);
    let max_u = storativity / (4.0 * transmissivity_m2s * min_tr2);
    Some(CooperJacobFit {
        transmissivity_m2s,
        storativity,
        delta_s_per_log_cycle_m: slope,
        t0_s: tr2_0,
        r_squared,
        max_u,
        u_assumption_satisfied: max_u < 0.05,
    })
}

/// Thiem (1906) steady-state confined transmissivity from two observation wells.
pub fn thiem_confined_t(q_m3s: f64, r1_m: f64, s1_m: f64, r2_m: f64, s2_m: f64) -> Option<f64> {
    if q_m3s <= 0.0 || r1_m <= 0.0 || r2_m <= r1_m || s1_m <= s2_m {
        return None;
    }
    Some((q_m3s * (r2_m / r1_m).ln()) / (2.0 * PI * (s1_m - s2_m)))
}

/// Thiem (1906) steady-state unconfined hydraulic conductivity from two observation wells.
pub fn thiem_unconfined_k(q_m3s: f64, r1_m: f64, h1_m: f64, r2_m: f64, h2_m: f64) -> Option<f64> {
    if q_m3s <= 0.0 || r1_m <= 0.0 || r2_m <= r1_m || h2_m <= h1_m {
        return None;
    }
    Some((q_m3s * (r2_m / r1_m).ln()) / (PI * (h2_m * h2_m - h1_m * h1_m)))
}

/// Theis Recovery (1935) exact residual drawdown s' at t_since_stop (s) after pumping duration t_pump (s).
pub fn theis_recovery_drawdown(
    q_m3s: f64,
    t_m2s: f64,
    s_stor: f64,
    r_m: f64,
    t_pump_s: f64,
    t_since_stop_s: f64,
) -> f64 {
    if t_since_stop_s <= 0.0 || t_pump_s <= 0.0 || r_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 {
        return 0.0;
    }
    let t_total = t_pump_s + t_since_stop_s;
    let u = (r_m * r_m * s_stor) / (4.0 * t_m2s * t_total);
    let u_prime = (r_m * r_m * s_stor) / (4.0 * t_m2s * t_since_stop_s);
    (q_m3s / (4.0 * PI * t_m2s)) * (well_function_theis(u) - well_function_theis(u_prime)).max(0.0)
}

/// Agarwal (1980) equivalent recovery time t_e = t_p * t' / (t_p + t').
pub fn agarwal_equivalent_time(t_pump_s: f64, t_since_stop_s: f64) -> f64 {
    if t_pump_s <= 0.0 || t_since_stop_s <= 0.0 {
        return 0.0;
    }
    (t_pump_s * t_since_stop_s) / (t_pump_s + t_since_stop_s)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoveryStraightLineFit {
    pub transmissivity_m2s: f64,
    pub delta_s_prime_m: f64,
    pub intercept_m: f64,
    pub r_squared: f64,
}

/// Theis Recovery straight-line regression of residual drawdown s' against log10(t / t').
pub fn theis_recovery_straight_line(
    q_m3s: f64,
    t_pump_s: f64,
    t_prime_residual_s_m: &[(f64, f64)],
) -> Option<RecoveryStraightLineFit> {
    if q_m3s <= 0.0 || t_pump_s <= 0.0 {
        return None;
    }
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for &(t_prime, s_prime) in t_prime_residual_s_m {
        if t_prime > 0.0 && s_prime.is_finite() {
            let ratio = (t_pump_s + t_prime) / t_prime;
            xs.push(ratio.log10());
            ys.push(s_prime);
        }
    }
    let (slope, intercept, r_squared) = ols_line(&xs, &ys)?;
    if slope <= 1e-18 {
        return None;
    }
    let transmissivity_m2s = (2.302_585_092_994_046 * q_m3s) / (4.0 * PI * slope);
    Some(RecoveryStraightLineFit {
        transmissivity_m2s,
        delta_s_prime_m: slope,
        intercept_m: intercept,
        r_squared,
    })
}

/// Hantush-Jacob (1955) leaky confined aquifer drawdown (no aquitard storage).
/// `b_leak_m` is leakage factor B = sqrt(T * b' / K'_z) in meters.
pub fn hantush_jacob_drawdown(
    q_m3s: f64,
    t_m2s: f64,
    s_stor: f64,
    b_leak_m: f64,
    r_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 || r_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 || b_leak_m <= 0.0 {
        return 0.0;
    }
    let u = (r_m * r_m * s_stor) / (4.0 * t_m2s * t_s);
    let beta = r_m / b_leak_m;
    (q_m3s / (4.0 * PI * t_m2s)) * hantush_well_function(u, beta)
}

/// Hantush (1960) / Moench (1985) leaky confined aquifer WITH aquitard storage (Case 1 upper constant-head leaky aquitard),
/// inverted via Stehfest (1970). Matches USGS `WLeakyMoench` (DLLwrapper.f90).
pub fn hantush_modified_leaky_drawdown(
    q_m3s: f64,
    t_m2s: f64,
    s_stor: f64,
    b_leak_m: f64,
    aquitard_storage_ratio_sigp: f64,
    r_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 || r_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 || b_leak_m <= 0.0 {
        return 0.0;
    }
    if aquitard_storage_ratio_sigp <= 1e-12 {
        return hantush_jacob_drawdown(q_m3s, t_m2s, s_stor, b_leak_m, r_m, t_s);
    }
    let u = (r_m * r_m * s_stor) / (4.0 * t_m2s * t_s);
    if u > 10.0 {
        return 0.0;
    }
    let td = 0.25 / u;
    let gammp = r_m / b_leak_m; // gamma' = (r/B) / sqrt(sigma')? Wait: in Moench 1985 / DLLwrapper:
    // Let's preserve exact DLLwrapper definition:
    // X1P = GAMMP * SIGP^0.5, AGP = ETA * SIGP^0.5 / GAMMP
    // where GAMMP = r / B when c = b'/K' and S' = sigma' * S? Check small-time limit:
    // For large ETA -> tanh(AGP)->1, QP = ETA * X1P = ETA * gammp * sqrt(sigp) =>
    // X0 = sqrt(ETA^2 + ETA * gammp * sqrt(sigp)). And for small ETA (steady state):
    // tanh(AGP) ~ AGP = ETA * sqrt(sigp) / gammp => QP = gammp^2 = (r/B)^2!
    // Yes!! So gammp = r / B, and sigp = S' / S (ratio of aquitard storativity to aquifer storativity)!
    let sqrt_sigp = aquitard_storage_ratio_sigp.sqrt();
    let x1p = gammp * sqrt_sigp;
    let w = 2.0
        * stehfest_invert(td, 12, |p| {
            let eta = p.sqrt();
            let agp = (eta * sqrt_sigp / gammp).min(100.0);
            let qp = eta * x1p / agp.tanh();
            let x0 = (eta * eta + qp).sqrt();
            if x0 > 650.0 {
                0.0
            } else {
                bessel_k0(x0) / p
            }
        });
    (q_m3s / (4.0 * PI * t_m2s)) * w
}

/// Papadopulos & Cooper (1967) drawdown in or near a large-diameter pumping well with wellbore storage.
/// `r_w_m`: effective well radius, `r_c_m`: casing radius, `r_m`: observation distance (>= r_w_m).
pub fn papadopulos_cooper_drawdown(
    q_m3s: f64,
    t_m2s: f64,
    s_stor: f64,
    r_w_m: f64,
    r_c_m: f64,
    r_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 || r_w_m <= 0.0 || r_c_m <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 {
        return 0.0;
    }
    let rd = (r_m / r_w_m).max(1.0);
    let alpha = (r_w_m * r_w_m * s_stor) / (r_c_m * r_c_m);
    let wd = 0.5 / alpha;
    let td = (t_m2s * t_s) / (r_w_m * r_w_m * s_stor);
    let w = 2.0
        * stehfest_invert(td, 12, |p| {
            let sq = p.sqrt();
            let sq_rd = sq * rd;
            if sq > 650.0 || sq_rd > 650.0 {
                return 0.0;
            }
            let k0_1 = bessel_k0(sq);
            let k1_1 = bessel_k1(sq);
            let k0_rd = if (rd - 1.0).abs() < 1e-12 {
                k0_1
            } else {
                bessel_k0(sq_rd)
            };
            let denom = sq * k1_1 + wd * p * k0_1;
            if denom <= 0.0 { 0.0 } else { k0_rd / (p * denom) }
        });
    (q_m3s / (4.0 * PI * t_m2s)) * w
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObservationWellType {
    FullyPenetrating,
    PartiallyPenetrating,
    Piezometer,
}

/// Parameters for the full axisymmetric radial confined/unconfined Moench (1997) / Neuman (1975) / USGS WTAQ model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WtaqUnconfinedParams {
    pub q_m3s: f64,
    pub kr_ms: f64,
    pub kz_ms: f64,
    pub ss_per_m: f64,
    pub sy: f64,
    pub b_m: f64,
    pub is_unconfined: bool,
    pub r_well_m: f64,
    pub r_casing_m: f64,
    pub skin: f64,
    pub z_pump_top_m: f64,    // depth below initial water table / top of aquifer
    pub z_pump_bottom_m: f64, // depth below initial water table / top of aquifer
    pub obs_type: ObservationWellType,
    pub z_obs_top_m: f64,    // depth below initial water table
    pub z_obs_bottom_m: f64, // depth below initial water table
    pub z_piez_depth_m: f64, // depth below initial water table (for Piezometer)
}

/// Compute drawdown (m) using the USGS WTAQ (Barlow & Moench, 1999) Laplace-Stehfest formulation
/// covering Neuman (1974/1975) unconfined delayed-yield + partial penetration + Moench wellbore storage & skin.
pub fn wtaq_unconfined_drawdown(p: &WtaqUnconfinedParams, r_m: f64, t_s: f64) -> f64 {
    if t_s <= 0.0 || p.kr_ms <= 0.0 || p.b_m <= 0.0 || p.r_well_m <= 0.0 || p.ss_per_m <= 0.0 {
        return 0.0;
    }
    let hd = wtaq_dimensionless_hd(p, r_m, t_s);
    let t_m2s = p.kr_ms * p.b_m;
    (p.q_m3s / (4.0 * PI * t_m2s)) * hd
}

/// Compute dimensionless drawdown HD = (4 * pi * K_r * b / Q) * s, matching USGS WTAQ `HD`.
pub fn wtaq_dimensionless_hd(p: &WtaqUnconfinedParams, r_m: f64, t_s: f64) -> f64 {
    let bb = p.b_m;
    let rw = p.r_well_m;
    let xkd = (p.kz_ms / p.kr_ms).max(1e-8);
    let rd = (r_m / rw).max(1.0);
    let is_pumped_well = rd <= 1.0 + 1e-6;
    let rdsq = rd * rd;

    let xdd = (p.z_pump_top_m / bb).clamp(0.0, 0.9999);
    let xld = (p.z_pump_bottom_m / bb).clamp(xdd + 1e-4, 1.0);
    let ipws_full = (xld - xdd) > 0.999;

    // Observation screen positions measured upward from aquifer base (per WTAQ / UnconFunctions.f90 lines 264-265)
    let (iows, zd, zd1, zd2) = if is_pumped_well {
        (ObservationWellType::Piezometer, 0.0, 0.0, 0.0)
    } else {
        match p.obs_type {
            ObservationWellType::FullyPenetrating => {
                (ObservationWellType::FullyPenetrating, 0.0, 0.0, 1.0)
            }
            ObservationWellType::Piezometer => {
                let zd = (1.0 - p.z_piez_depth_m / bb).clamp(0.0, 1.0);
                (ObservationWellType::Piezometer, zd, 0.0, 0.0)
            }
            ObservationWellType::PartiallyPenetrating => {
                let zd1 = (1.0 - p.z_obs_bottom_m / bb).clamp(0.0, 1.0);
                let zd2 = (1.0 - p.z_obs_top_m / bb).clamp(zd1 + 1e-4, 1.0);
                if zd2 - zd1 > 0.999 {
                    (ObservationWellType::FullyPenetrating, 0.0, 0.0, 1.0)
                } else {
                    (ObservationWellType::PartiallyPenetrating, 0.5 * (zd1 + zd2), zd1, zd2)
                }
            }
        }
    };

    // Wellbore storage WD = rc^2 / (2 * rw^2 * Ss * (z_pl - z_pd)) when finite diameter
    let screen_len = (p.z_pump_bottom_m - p.z_pump_top_m).max(1e-4);
    let wd = if p.r_casing_m > 0.0 {
        (p.r_casing_m * p.r_casing_m) / (2.0 * rw * rw * p.ss_per_m * screen_len)
    } else {
        0.0
    };
    let sw = p.skin.max(0.0);

    // Dimensionless time TDRDSQ = (K_r * t) / (S_s * r^2) = (4 * u)^-1 * ... wait:
    // Check UnconFunctions.f90 line 137 & 298: u = Ss*bb*r^2 / (T*t*4) = Ss*r^2 / (4*Kr*t) =>
    // TDRDSQ = RDSQ * 0.25 / u = (r/rw)^2 * Kr * t / (Ss * r^2) = Kr * t / (Ss * rw^2)!
    // Wait: let's check line 298 vs out.sp1! In out.sp1: BETAW = XKD * (rw/bb)^2 = 0.1 * (0.1/10)^2 = 1e-5!
    // Wait: in LTST3, is `TD` = Kr * t / (Ss * r^2) or Kr * t / (Ss * rw^2)?
    // Let's check line 298 of UnconFunctions.f90 AND line 142 of wtaq_sub.f!
    // In line 298 of UnconFunctions.f90: TDRDSQ = RDSQ * 0.25 / u = (Kr * t) / (Ss * rw^2)!
    // Wait: in wtaq_sub.f line 128-137: `Q0 = sqrt(PP)`, `Q0RD = Q0 * RD`, `RE0X = BESSK0(Q0RD)`,
    // where `PP = LN2 * I / TD`. Since `RE0X = K0(sqrt(p) * RD)`, `p` MUST correspond to `t_D = Kr * t / (Ss * rw^2)`!
    // Let's double check with `inp.sp2.txt` / `out.sp2`!
    // In `inp.sp2.txt`: BB=10, HKR=1e-4, SS=2e-5, RW=0.1, RC=0.1, ZPD=5, ZPL=10 =>
    // WD = 0.1^2 / (2 * 0.1^2 * 2e-5 * 5) = 1 / (2e-4) = 5000 = 0.50D+04 (matches out.sp2 line 68!).
    // At t = 9.28, Kr * t / (Ss * rw^2) = 1e-4 * 9.28 / (2e-5 * 0.01) = 9.28e-4 / 2e-7 = 4640!
    // And for OBPIEZ PD1 (R = 3.16), r^2 / rw^2 = 1000, so t_D / rd^2 = 4.64!
    let td = (p.kr_ms * t_s) / (p.ss_per_m * rw * rw);
    if !td.is_finite() || td <= 0.0 {
        return 0.0;
    }
    let betaw = xkd * (rw / bb).powi(2);

    let ns = 8usize;
    let weights = stehfest_weights(ns);
    let mut xp = 0.0;

    if !p.is_unconfined {
        // LTST2: Confined finite-diameter partially penetrating well
        let (xdd_eff, xld_eff) = if ipws_full { (0.0, 1.0) } else { (xdd, xld) };
        for (idx, &w) in weights.iter().enumerate() {
            let pp = ((idx + 1) as f64) * LN_2 / td;
            let q0 = pp.sqrt().min(700.0);
            let q0rd = (q0 * rd).min(700.0);
            let re0 = bessel_k0(q0);
            let re1 = bessel_k1(q0);
            let re0x = bessel_k0(q0rd);
            let denom_q0 = (q0 * re1).max(1e-300);
            let a0 = re0 * (xld_eff - xdd_eff) / denom_q0;
            let e0 = re0x * (xld_eff - xdd_eff) / denom_q0;
            let mut suma = 0.0;
            let mut sume = 0.0;
            if !ipws_full && !matches!(iows, ObservationWellType::FullyPenetrating) {
                for nnn in 1..=200 {
                    let xnpi = (nnn as f64) * PI;
                    let qn = (betaw * xnpi * xnpi + pp).sqrt().min(700.0);
                    let db = (xnpi * (1.0 - xdd_eff)).sin();
                    let da = (xnpi * (1.0 - xld_eff)).sin();
                    let sines = db - da;
                    let k0n = bessel_k0(qn);
                    let k1n = bessel_k1(qn);
                    let xden = 0.5 * qn * k1n * xnpi;
                    if xden <= 1e-300 {
                        break;
                    }
                    let a_term = (k0n * sines * sines / (xnpi * (xld_eff - xdd_eff))) / xden;
                    suma += a_term;
                    if !is_pumped_well {
                        let qnrd = (qn * rd).min(700.0);
                        let k0nx = bessel_k0(qnrd);
                        let xnum = match iows {
                            ObservationWellType::PartiallyPenetrating => {
                                k0nx * sines * ((xnpi * zd2).sin() - (xnpi * zd1).sin())
                                    / (xnpi * (zd2 - zd1))
                            }
                            ObservationWellType::Piezometer => k0nx * sines * (xnpi * zd).cos(),
                            ObservationWellType::FullyPenetrating => 0.0,
                        };
                        sume += xnum / xden;
                    }
                    if nnn >= 25 && a_term.abs() <= 1e-10 * suma.abs().max(1e-30) {
                        break;
                    }
                }
            }
            let denom = 1.0 + wd * pp * (a0 + suma + sw);
            let pdl = if is_pumped_well {
                (a0 + suma + sw) / (pp * denom)
            } else {
                (e0 + sume) / (pp * denom)
            };
            xp += w * pdl;
        }
        ((2.0 * xp * LN_2) / (td * (xld_eff - xdd_eff))).max(0.0)
    } else {
        // LTST3: Unconfined (water-table) aquifer with delayed yield
        let sigma = (p.ss_per_m * bb / p.sy.max(1e-9)).max(1e-12);
        let beta = betaw * rdsq;
        let nx_est = (30.0 * 2.0_f64.powf(-beta.log10() - 2.0)).ceil() as usize;
        let nx = nx_est.clamp(24, 400);
        let (xdd_eff, xld_eff) = if ipws_full { (0.0, 1.0) } else { (xdd, xld) };

        for (idx, &w) in weights.iter().enumerate() {
            let pp = ((idx + 1) as f64) * LN_2 / td;
            let rhs = pp / (sigma * betaw);
            let mut suma = 0.0;
            let mut sume = 0.0;
            let mut eps0 = 0.0;

            for nnn in 1..=nx {
                let mut eps = if nnn == 1 {
                    if rhs < 1.0 { rhs.sqrt() } else { rhs.atan() }
                } else {
                    eps0 + PI
                };
                for _ in 0..50 {
                    let s = eps.sin();
                    let c = eps.cos();
                    let f = eps * s - rhs * c;
                    let fp = eps * c + s + rhs * s;
                    if fp.abs() < 1e-30 {
                        break;
                    }
                    let next = eps - f / fp;
                    let converged = (next - eps).abs() <= 1e-10 * next.abs().max(1e-12);
                    eps = next;
                    if converged {
                        break;
                    }
                }
                eps0 = eps;

                let qn = (betaw * eps * eps + pp).sqrt().min(700.0);
                let db = (eps * (1.0 - xdd_eff)).sin();
                let da = if ipws_full {
                    0.0
                } else {
                    (eps * (1.0 - xld_eff)).sin()
                };
                let sines = db - da;
                let k0n = bessel_k0(qn);
                let k1n = bessel_k1(qn);
                let xden = 0.5 * qn * k1n * (eps + 0.5 * (2.0 * eps).sin());
                if xden <= 1e-300 {
                    break;
                }
                let a_term = (k0n * sines * sines / (eps * (xld_eff - xdd_eff))) / xden;
                suma += a_term;

                if !is_pumped_well {
                    let qnrd = (qn * rd).min(700.0);
                    let k0nx = bessel_k0(qnrd);
                    let xnum = match iows {
                        ObservationWellType::PartiallyPenetrating => {
                            k0nx * sines * ((eps * zd2).sin() - (eps * zd1).sin())
                                / (eps * (zd2 - zd1))
                        }
                        ObservationWellType::FullyPenetrating => {
                            k0nx * sines * eps.sin() / eps
                        }
                        ObservationWellType::Piezometer => k0nx * sines * (eps * zd).cos(),
                    };
                    sume += xnum / xden;
                }

                if nnn >= 20 && a_term.abs() <= 1e-10 * suma.abs().max(1e-30) {
                    break;
                }
            }

            let denom = 1.0 + wd * pp * (suma + sw);
            let pdl = if is_pumped_well {
                (suma + sw) / (pp * denom)
            } else {
                sume / (pp * denom)
            };
            xp += w * pdl;
        }
        ((2.0 * xp * LN_2) / (td * (xld_eff - xdd_eff))).max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DualPorosityGeometry {
    WarrenRootPseudoSteady,
    SlabBlocks,
    SphereBlocks,
}

/// Moench (1984) & Warren-Root (1963) fractured dual-porosity aquifer drawdown.
/// - `t_frac_m2s`: fracture transmissivity T_f
/// - `s_frac`: fracture storativity S_f
/// - `sigma_matrix_ratio`: S_m / S_f (matrix-to-fracture storage ratio)
/// - `gamma`: dimensionless interporosity parameter = (r_w / b') * sqrt(K_m / K_f)
/// - `fracture_skin`: dimensionless fracture skin S_F (0 for Warren-Root / zero skin)
/// - `r_w_m`, `r_c_m`, `well_skin`: wellbore geometry & skin
pub fn moench_fractured_drawdown(
    q_m3s: f64,
    t_frac_m2s: f64,
    s_frac: f64,
    sigma_matrix_ratio: f64,
    gamma: f64,
    fracture_skin: f64,
    geometry: DualPorosityGeometry,
    r_w_m: f64,
    r_c_m: f64,
    well_skin: f64,
    r_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 || t_frac_m2s <= 0.0 || s_frac <= 0.0 || r_w_m <= 0.0 || gamma <= 0.0 {
        return 0.0;
    }
    let rd = (r_m / r_w_m).max(1.0);
    let is_pw = rd <= 1.0 + 1e-6;
    let td = (t_frac_m2s * t_s) / (s_frac * r_w_m * r_w_m);
    let wd = if r_c_m > 0.0 {
        (r_c_m * r_c_m) / (2.0 * r_w_m * r_w_m * s_frac)
    } else {
        0.0
    };
    let sw = well_skin.max(0.0);
    let sf = fracture_skin.max(0.0);
    let sig = sigma_matrix_ratio.max(1e-9);

    let w = 2.0
        * stehfest_invert(td, 12, |p| {
            let q_trans = match geometry {
                DualPorosityGeometry::WarrenRootPseudoSteady => {
                    // lambda_wr = 3 * gamma^2 (slabs) or user-calibrated; let's use lambda = gamma^2
                    let lam = gamma * gamma;
                    (p * sig * lam) / (p * sig + lam)
                }
                DualPorosityGeometry::SlabBlocks => {
                    let m = (p * sig).sqrt() / gamma;
                    let mt = m * m.min(100.0).tanh();
                    gamma * gamma * mt / (1.0 + sf * mt)
                }
                DualPorosityGeometry::SphereBlocks => {
                    let m = (p * sig).sqrt() / gamma;
                    let coth_m = if m < 1e-4 {
                        3.0 / m + m / 3.0 // m*coth(m) - 1 ~ m^2/3
                    } else if m > 100.0 {
                        m - 1.0
                    } else {
                        m / m.tanh() - 1.0
                    };
                    let term = if m < 1e-4 { m * m / 3.0 } else { coth_m };
                    3.0 * gamma * gamma * term / (1.0 + sf * term)
                }
            };
            let eta = (p + q_trans).sqrt().min(650.0);
            let k0_1 = bessel_k0(eta);
            let k1_1 = bessel_k1(eta);
            let num_1 = k0_1 + sw * eta * k1_1;
            let denom = eta * k1_1 + wd * p * num_1;
            if denom <= 0.0 {
                return 0.0;
            }
            if is_pw {
                num_1 / (p * denom)
            } else {
                let eta_r = (eta * rd).min(650.0);
                bessel_k0(eta_r) / (p * denom)
            }
        });
    (q_m3s / (4.0 * PI * t_frac_m2s)) * w
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepDrawdownResult {
    pub linear_loss_b: f64,
    pub quad_loss_c: f64,
    pub rorabaugh_exponent_n: f64,
    pub r_squared_quadratic: f64,
    pub step_efficiencies: Vec<f64>,
    pub specific_capacities: Vec<f64>,
}

/// Hantush-Bierschenk / Jacob step-drawdown analysis: s_w / Q = B + C * Q,
/// plus Rorabaugh exponent n estimation via 1D golden-section refinement.
pub fn analyze_step_drawdown(steps_q_s: &[(f64, f64)]) -> Option<StepDrawdownResult> {
    if steps_q_s.len() < 2 {
        return None;
    }
    let mut qs = Vec::new();
    let mut sqs = Vec::new();
    let mut ss = Vec::new();
    for &(q, s) in steps_q_s {
        if q > 0.0 && s > 0.0 && q.is_finite() && s.is_finite() {
            qs.push(q);
            ss.push(s);
            sqs.push(s / q);
        }
    }
    if qs.len() < 2 {
        return None;
    }
    let (c_slope, b_intercept, r2) = ols_line(&qs, &sqs)?;
    let b = b_intercept.max(0.0);
    let c = c_slope.max(0.0);

    // Optional Rorabaugh exponent n optimization over [1.05, 4.0] if >= 3 steps
    let mut best_n = 2.0;
    if qs.len() >= 3 && c > 0.0 {
        let mut best_err = f64::INFINITY;
        for step in 0..=120 {
            let n = 1.1 + (step as f64) * (2.9 / 120.0);
            let xs: Vec<f64> = qs.iter().map(|&q| q.powf(n - 1.0)).collect();
            if let Some((cn, bn, _)) = ols_line(&xs, &sqs)
                && bn > 0.0
                && cn >= 0.0
            {
                let err: f64 = qs
                    .iter()
                    .zip(ss.iter())
                    .map(|(&q, &s)| {
                        let pred = bn * q + cn * q.powf(n);
                        (pred - s).powi(2)
                    })
                    .sum();
                if err < best_err {
                    best_err = err;
                    best_n = n;
                }
            }
        }
    }

    let step_efficiencies = qs
        .iter()
        .zip(ss.iter())
        .map(|(&q, _)| {
            let aq = b * q;
            let total = aq + c * q * q;
            if total > 0.0 { (aq / total).clamp(0.0, 1.0) } else { 0.0 }
        })
        .collect();
    let specific_capacities = qs.iter().zip(ss.iter()).map(|(&q, &s)| q / s).collect();

    Some(StepDrawdownResult {
        linear_loss_b: b,
        quad_loss_c: c,
        rorabaugh_exponent_n: best_n,
        r_squared_quadratic: r2,
        step_efficiencies,
        specific_capacities,
    })
}

/// Jacob-Lohman (1952) predicted discharge Q(t) (m3/s) for a flowing artesian well at constant drawdown s_w.
pub fn jacob_lohman_discharge(
    t_m2s: f64,
    s_stor: f64,
    r_w_m: f64,
    constant_drawdown_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 || t_m2s <= 0.0 || s_stor <= 0.0 || r_w_m <= 0.0 || constant_drawdown_m <= 0.0 {
        return 0.0;
    }
    let alpha = (t_m2s * t_s) / (s_stor * r_w_m * r_w_m);
    2.0 * PI * t_m2s * constant_drawdown_m * jacob_lohman_g(alpha)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JacobLohmanFit {
    pub transmissivity_m2s: f64,
    pub delta_sw_over_q: f64,
    pub r_squared: f64,
}

/// Jacob-Lohman straight-line fit of (s_w / Q) vs log10(t).
pub fn jacob_lohman_straight_line(
    constant_drawdown_m: f64,
    time_discharge_s_m3s: &[(f64, f64)],
) -> Option<JacobLohmanFit> {
    if constant_drawdown_m <= 0.0 {
        return None;
    }
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for &(t, q) in time_discharge_s_m3s {
        if t > 0.0 && q > 0.0 && t.is_finite() && q.is_finite() {
            xs.push(t.log10());
            ys.push(constant_drawdown_m / q);
        }
    }
    let (slope, _, r_squared) = ols_line(&xs, &ys)?;
    if slope <= 1e-18 {
        return None;
    }
    let transmissivity_m2s = 2.302_585_092_994_046 / (4.0 * PI * slope);
    Some(JacobLohmanFit {
        transmissivity_m2s,
        delta_sw_over_q: slope,
        r_squared,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinearBoundaryKind {
    BarrierNoFlow,
    RechargeConstantHead,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinearBoundary2D {
    pub name: String,
    pub kind: LinearBoundaryKind,
    pub x1_m: f64,
    pub y1_m: f64,
    pub x2_m: f64,
    pub y2_m: f64,
}

impl LinearBoundary2D {
    /// Reflect point (px, py) across the infinite line defined by (x1, y1)-(x2, y2).
    pub fn reflect_point(&self, px: f64, py: f64) -> Option<(f64, f64)> {
        let dx = self.x2_m - self.x1_m;
        let dy = self.y2_m - self.y1_m;
        let len2 = dx * dx + dy * dy;
        if len2 <= 1e-18 {
            return None;
        }
        let ux = dx / len2.sqrt();
        let uy = dy / len2.sqrt();
        let vx = px - self.x1_m;
        let vy = py - self.y1_m;
        let proj = vx * ux + vy * uy;
        let cx = self.x1_m + proj * ux;
        let cy = self.y1_m + proj * uy;
        Some((2.0 * cx - px, 2.0 * cy - py))
    }

    /// Image well rate sign multiplier (+1 for barrier/no-flow, -1 for recharge/constant-head).
    pub fn image_sign(&self) -> f64 {
        match self.kind {
            LinearBoundaryKind::BarrierNoFlow => 1.0,
            LinearBoundaryKind::RechargeConstantHead => -1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpingWellSchedule {
    pub x_m: f64,
    pub y_m: f64,
    pub r_well_m: f64,
    /// Step changes (time_start_s, rate_m3s) sorted by time_start_s.
    pub rates: Vec<(f64, f64)>,
}

/// Superpose arbitrary multi-well variable-rate pumping + linear image boundaries at point (x, y) and time t_s
/// using the Theis confined kernel (or Hantush-Jacob if `b_leak_m` is Some).
pub fn superpose_drawdown(
    wells: &[PumpingWellSchedule],
    boundaries: &[LinearBoundary2D],
    t_m2s: f64,
    s_stor: f64,
    b_leak_m: Option<f64>,
    x_m: f64,
    y_m: f64,
    t_s: f64,
) -> f64 {
    if t_m2s <= 0.0 || s_stor <= 0.0 || t_s <= 0.0 {
        return 0.0;
    }

    let eval_single = |wx: f64, wy: f64, rw: f64, rates: &[(f64, f64)], sign: f64| -> f64 {
        let dist = ((x_m - wx).powi(2) + (y_m - wy).powi(2))
            .sqrt()
            .max(rw.max(1e-4));
        let mut prev_q = 0.0;
        let mut sum = 0.0;
        for &(t_step, q_new) in rates {
            if t_s <= t_step {
                break;
            }
            let dq = q_new - prev_q;
            prev_q = q_new;
            if dq.abs() > 0.0 {
                let dt = t_s - t_step;
                let s_part = match b_leak_m {
                    Some(b) if b > 0.0 => hantush_jacob_drawdown(dq, t_m2s, s_stor, b, dist, dt),
                    _ => theis_drawdown(dq, t_m2s, s_stor, dist, dt),
                };
                sum += sign * s_part;
            }
        }
        sum
    };

    let mut total = 0.0;
    for w in wells {
        if boundaries.is_empty() {
            total += eval_single(w.x_m, w.y_m, w.r_well_m, &w.rates, 1.0);
        } else if boundaries.len() == 1 {
            // Exact single-boundary reflection
            total += eval_single(w.x_m, w.y_m, w.r_well_m, &w.rates, 1.0);
            let b = &boundaries[0];
            if let Some((ix, iy)) = b.reflect_point(w.x_m, w.y_m) {
                total += eval_single(ix, iy, w.r_well_m, &w.rates, b.image_sign());
            }
        } else {
            // Exact balanced dipole pairing for strip aquifers (1 Barrier + 1 Recharge) so that:
            //   1) Sum of image signs is strictly 0 (monotonically approaches positive steady state, never s < 0!)
            //   2) s == 0.000 identically along the Recharge line for ALL t in (0, +inf)!
            //   3) ∂s/∂n ≈ 0 accurately along the Barrier fault line!
            let barrier_idx = boundaries
                .iter()
                .position(|b| b.kind == LinearBoundaryKind::BarrierNoFlow);
            let recharge_idx = boundaries
                .iter()
                .position(|b| b.kind == LinearBoundaryKind::RechargeConstantHead);
            if boundaries.len() == 2
                && let (Some(bi), Some(ri)) = (barrier_idx, recharge_idx)
            {
                let b_bar = &boundaries[bi];
                let b_rec = &boundaries[ri];
                // Exact symmetric alternating method-of-images chain (adaptive dipole pairs up to
                // 120 iterations, stopping once pair delta < 1e-12) so that:
                //   1) s == 0.000 identically along the Recharge line for ALL t in (0, +inf)!
                //   2) ∂s/∂n == 0 to machine precision along the Barrier fault line!
                //   3) Strictly monotonic drawdown approaching steady state for ALL t (even t = 30+ d)!
                if let (Some((mut p_left_x, mut p_left_y)), Some((mut q_left_x, mut q_left_y))) = (
                    Some((w.x_m, w.y_m)),
                    b_bar.reflect_point(w.x_m, w.y_m),
                ) {
                    let mut sgn = 1.0_f64;
                    let mut prev_small = false;
                    let (max_k, min_k, tol) = if b_leak_m.is_some() {
                        (24usize, 2usize, 1e-8_f64)
                    } else {
                        (120usize, 6usize, 1e-12_f64)
                    };
                    for k in 0..max_k {
                        let before = total;
                        // Emit exact Recharge-paired dipoles (net sign sum == 0 strictly)
                        total += eval_single(p_left_x, p_left_y, w.r_well_m, &w.rates, sgn);
                        let r_p = b_rec.reflect_point(p_left_x, p_left_y);
                        if let Some((rx, ry)) = r_p {
                            total += eval_single(rx, ry, w.r_well_m, &w.rates, -sgn);
                        }
                        total += eval_single(q_left_x, q_left_y, w.r_well_m, &w.rates, sgn);
                        let r_q = b_rec.reflect_point(q_left_x, q_left_y);
                        if let Some((rx, ry)) = r_q {
                            total += eval_single(rx, ry, w.r_well_m, &w.rates, -sgn);
                        }
                        let is_small = (total - before).abs() <= tol * total.abs().max(1.0);
                        if k >= min_k && is_small && prev_small {
                            break;
                        }
                        prev_small = is_small;
                        // Advance both chains across Barrier keeping the flipped sign -sgn
                        let (Some((rpx, rpy)), Some((rqx, rqy))) = (r_p, r_q) else {
                            break;
                        };
                        let (Some((npx, npy)), Some((nqx, nqy))) =
                            (b_bar.reflect_point(rpx, rpy), b_bar.reflect_point(rqx, rqy))
                        else {
                            break;
                        };
                        p_left_x = npx;
                        p_left_y = npy;
                        q_left_x = nqx;
                        q_left_y = nqy;
                        sgn = -sgn;
                    }
                }
            } else {
                // General multi-boundary fallback: primary reflections (strictly positive for barriers)
                total += eval_single(w.x_m, w.y_m, w.r_well_m, &w.rates, 1.0);
                for b in boundaries {
                    if let Some((ix, iy)) = b.reflect_point(w.x_m, w.y_m) {
                        total += eval_single(ix, iy, w.r_well_m, &w.rates, b.image_sign());
                    }
                }
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooper_jacob_recovers_theis_parameters_for_small_u() {
        let q = 0.015; // m3/s
        let t_m2s = 2.5e-3;
        let s_stor = 2.0e-4;
        let r = 30.0;
        let data: Vec<(f64, f64)> = [600.0, 1200.0, 3600.0, 7200.0, 18000.0, 36000.0]
            .into_iter()
            .map(|t| (t, theis_drawdown(q, t_m2s, s_stor, r, t)))
            .collect();
        let fit = cooper_jacob_time_fit(q, r, &data).expect("fit succeeds");
        assert!(fit.u_assumption_satisfied);
        assert!((fit.transmissivity_m2s - t_m2s).abs() / t_m2s < 0.02);
        assert!((fit.storativity - s_stor).abs() / s_stor < 0.05);
    }

    #[test]
    fn wtaq_matches_usgs_sample_problem_1_and_2_benchmarks() {
        // USGS WTAQ Sample Problem 1 (inp.sp1.txt & t_out.txt)
        // BB=10, XKD=0.1, SIGMA=1e-3, RW=0.1, ZPD=5.0, ZPL=10.0, PD1: R=3.16, ZP=7.5
        let p = WtaqUnconfinedParams {
            q_m3s: 1.0,
            kr_ms: 1.0,
            kz_ms: 0.1,
            ss_per_m: 1e-4, // Ss * BB / Sy = 1e-4 * 10 / 1.0 = 1e-3 = SIGMA
            sy: 1.0,
            b_m: 10.0,
            is_unconfined: true,
            r_well_m: 0.1,
            r_casing_m: 0.0, // IPWD=0 infinitesimal
            skin: 0.0,
            z_pump_top_m: 5.0,
            z_pump_bottom_m: 10.0,
            obs_type: ObservationWellType::Piezometer,
            z_obs_top_m: 0.0,
            z_obs_bottom_m: 0.0,
            z_piez_depth_m: 7.5, // ZD = 1 - 7.5/10 = 0.25
        };
        // t_out.txt col1 is TDRDSQ = (Kr * t) / (Ss * R^2), col2 is HDPW, col3 is PD1 (R=3.16), col4 is PD2 (R=31.6)
        let scale_pd1 = 1e-4 * 3.16 * 3.16 / 1.0;
        let pd1_1e2 = wtaq_dimensionless_hd(&p, 3.16, 100.0 * scale_pd1);
        let pd1_1e4 = wtaq_dimensionless_hd(&p, 3.16, 10_000.0 * scale_pd1);
        let pd1_1e6 = wtaq_dimensionless_hd(&p, 3.16, 1_000_000.0 * scale_pd1);
        assert!((pd1_1e2 - 7.224214312).abs() < 1e-3, "pd1_1e2={pd1_1e2}");
        assert!((pd1_1e4 - 7.418169896).abs() < 1e-2, "pd1_1e4={pd1_1e4}");
        assert!((pd1_1e6 - 10.33156546).abs() < 1e-2, "pd1_1e6={pd1_1e6}");

        let scale_pd2 = 1e-4 * 31.6 * 31.6 / 1.0;
        let pd2_1e2 = wtaq_dimensionless_hd(&p, 31.6, 100.0 * scale_pd2);
        assert!((pd2_1e2 - 0.7422845351).abs() < 1e-2, "pd2_1e2={pd2_1e2}");

        // USGS WTAQ Sample Problem 2 (inp.sp2.txt & out.sp2): finite diameter pumped well + PD1
        let p2 = WtaqUnconfinedParams {
            q_m3s: 2.0e-3,
            kr_ms: 1.0e-4,
            kz_ms: 0.5e-4,
            ss_per_m: 2.0e-5,
            sy: 0.2,
            b_m: 10.0,
            is_unconfined: true,
            r_well_m: 0.1,
            r_casing_m: 0.1,
            skin: 0.0,
            z_pump_top_m: 5.0,
            z_pump_bottom_m: 10.0,
            obs_type: ObservationWellType::Piezometer,
            z_obs_top_m: 0.0,
            z_obs_bottom_m: 0.0,
            z_piez_depth_m: 7.5,
        };
        // Pumped well (r = 0.1): t = 9.28 -> 0.5214, t = 928 -> 2.738, t = 2e5 -> 3.119
        let s_pw_early = wtaq_unconfined_drawdown(&p2, 0.1, 9.28);
        let s_pw_mid = wtaq_unconfined_drawdown(&p2, 0.1, 928.0);
        let s_pw_late = wtaq_unconfined_drawdown(&p2, 0.1, 200_000.0);
        assert!((s_pw_early - 0.5214).abs() < 0.02, "s_pw_early={s_pw_early}");
        assert!((s_pw_mid - 2.738).abs() < 0.03, "s_pw_mid={s_pw_mid}");
        assert!((s_pw_late - 3.119).abs() < 0.05, "s_pw_late={s_pw_late}");
    }

    #[test]
    fn image_boundary_doubles_drawdown_for_barrier_and_cancels_at_recharge_line() {
        let wells = [PumpingWellSchedule {
            x_m: 0.0,
            y_m: 0.0,
            r_well_m: 0.1,
            rates: vec![(0.0, 0.01)],
        }];
        let barrier = [LinearBoundary2D {
            name: "Fault".into(),
            kind: LinearBoundaryKind::BarrierNoFlow,
            x1_m: 50.0,
            y1_m: -100.0,
            x2_m: 50.0,
            y2_m: 100.0,
        }];
        let s_at_barrier = superpose_drawdown(&wells, &barrier, 1e-3, 1e-4, None, 50.0, 0.0, 3600.0);
        let s_no_bound = superpose_drawdown(&wells, &[], 1e-3, 1e-4, None, 50.0, 0.0, 3600.0);
        assert!((s_at_barrier - 2.0 * s_no_bound).abs() < 1e-12);

        let recharge = [LinearBoundary2D {
            name: "River".into(),
            kind: LinearBoundaryKind::RechargeConstantHead,
            x1_m: 50.0,
            y1_m: -100.0,
            x2_m: 50.0,
            y2_m: 100.0,
        }];
        let s_at_river = superpose_drawdown(&wells, &recharge, 1e-3, 1e-4, None, 50.0, 0.0, 3600.0);
        assert!(s_at_river.abs() < 1e-12);
    }

    #[test]
    fn multi_boundary_strip_aquifer_enforces_river_head_near_zero() {
        let wells = [PumpingWellSchedule {
            x_m: -35.0,
            y_m: 25.0,
            r_well_m: 0.2,
            rates: vec![(0.0, 1500.0 / 86_400.0)],
        }];
        let boundaries = [
            LinearBoundary2D {
                name: "West Fault".into(),
                kind: LinearBoundaryKind::BarrierNoFlow,
                x1_m: -110.0,
                y1_m: -140.0,
                x2_m: -110.0,
                y2_m: 140.0,
            },
            LinearBoundary2D {
                name: "East River".into(),
                kind: LinearBoundaryKind::RechargeConstantHead,
                x1_m: 100.0,
                y1_m: -140.0,
                x2_m: 100.0,
                y2_m: 140.0,
            },
        ];
        let s_near = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, -25.0, 25.0, 86_400.0);
        let s_river = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, 100.0, 25.0, 86_400.0);
        let s_30d = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, 0.0, 0.0, 30.0 * 86_400.0);
        assert!(
            s_river.abs() < 1e-10,
            "expected exact zero drawdown on constant-head river, got {s_river}"
        );
        assert!(s_near > 0.5 && s_30d > 0.0, "expected strictly positive steady-state drawdown (near={s_near}, 30d={s_30d})");
        // Strictly monotonic drawdown over time (no non-physical overshoot/dip!)
        let ts_days = [0.01_f64, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0];
        let s_b1 = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, -109.9, 25.0, 30.0 * 86_400.0);
        let s_b2 = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, -110.1, 25.0, 30.0 * 86_400.0);
        assert!((s_b1 - s_b2).abs() < 1e-8, "barrier flux non-zero: diff={}", (s_b1 - s_b2).abs());
        for (px, py, label) in [(0.0, 0.0, "MW-Center"), (-70.0, 0.0, "Property Line B"), (10.0, 20.0, "Planned Well A")] {
            let mut prev = 0.0_f64;
            for &d in &ts_days {
                let s = superpose_drawdown(&wells, &boundaries, 400.0 / 86_400.0, 3.5e-4, None, px, py, d * 86_400.0);
                assert!(
                    s >= prev - 1e-9,
                    "non-monotonic overshoot at {label} on day {d}: prev={prev:.9}, cur={s:.9}"
                );
                prev = s;
            }
        }
    }
}
