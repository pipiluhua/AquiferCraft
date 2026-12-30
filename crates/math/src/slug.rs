#![forbid(unsafe_code)]

use crate::special::{bessel_k0, bessel_k1, stehfest_invert};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlugQualityReport {
    pub theoretical_displacement_m: f64,
    pub observed_displacement_m: f64,
    pub relative_discrepancy: f64,
    pub effective_casing_radius_m: f64,
    pub discrepancy_exceeds_20_percent: bool,
}

/// USGS / Butler (1997) slug displacement check: y_E = V_slug / (pi * r_c^2), r_EC = r_c * sqrt(y_E / y_0).
pub fn slug_quality_check(
    slug_volume_m3: f64,
    r_casing_m: f64,
    observed_y0_m: f64,
) -> Option<SlugQualityReport> {
    if slug_volume_m3 <= 0.0 || r_casing_m <= 0.0 || observed_y0_m <= 0.0 {
        return None;
    }
    let theoretical_displacement_m = slug_volume_m3 / (PI * r_casing_m * r_casing_m);
    let relative_discrepancy =
        (observed_y0_m - theoretical_displacement_m).abs() / theoretical_displacement_m;
    let effective_casing_radius_m =
        r_casing_m * (theoretical_displacement_m / observed_y0_m).sqrt();
    Some(SlugQualityReport {
        theoretical_displacement_m,
        observed_displacement_m: observed_y0_m,
        relative_discrepancy,
        effective_casing_radius_m,
        discrepancy_exceeds_20_percent: relative_discrepancy > 0.20,
    })
}

fn linear_fit_ln_ratio(time_head_ratio_s: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for &(t, ratio) in time_head_ratio_s {
        if t >= 0.0 && ratio > 0.0 && t.is_finite() && ratio.is_finite() {
            xs.push(t);
            ys.push(ratio.ln());
        }
    }
    if xs.len() < 2 {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HvorslevIntakeGeometry {
    WellScreenLong,       // L_e / R > 8: F = 2*pi*L_e / ln(L_e / R)
    WellScreenGeneral,    // General L_e / R: F = 2*pi*L_e / ln(L_e/(2R) + sqrt(1 + (L_e/(2R))^2))
    OpenEndFlushCasing,   // F = 2.75 * D (i.e. 5.5 * R)
    OpenEndExtendedHole,  // F = 2 * pi * L_e / ln(L_e/R + sqrt(1+(L_e/R)^2))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HvorslevFit {
    pub hydraulic_conductivity_ms: f64,
    pub shape_factor_f_m: f64,
    pub t37_s: f64,
    pub intercept_ratio: f64,
    pub r_squared: f64,
}

/// Hvorslev (1951) slug test hydraulic conductivity K (m/s).
/// Fits ln(H/H0) = intercept + slope * t (slope < 0), K = pi * r_c^2 * (-slope) / F.
pub fn hvorslev_fit(
    r_casing_m: f64,
    r_well_m: f64,
    screen_len_m: f64,
    anisotropy_kh_over_kv: f64,
    geometry: HvorslevIntakeGeometry,
    time_ratio_s: &[(f64, f64)],
) -> Option<HvorslevFit> {
    if r_casing_m <= 0.0 || r_well_m <= 0.0 || screen_len_m <= 0.0 {
        return None;
    }
    let (slope, intercept, r_squared) = linear_fit_ln_ratio(time_ratio_s)?;
    if slope >= -1e-18 {
        return None;
    }
    let m_aniso = anisotropy_kh_over_kv.max(1e-4).sqrt();
    let r_eff = r_well_m * m_aniso;
    let ratio = screen_len_m / r_eff;
    let f_m = match geometry {
        HvorslevIntakeGeometry::WellScreenLong => {
            let denom = ratio.max(1.01).ln();
            (2.0 * PI * screen_len_m) / denom
        }
        HvorslevIntakeGeometry::WellScreenGeneral => {
            let half = 0.5 * ratio;
            let denom = (half + (1.0 + half * half).sqrt()).ln();
            (2.0 * PI * screen_len_m) / denom
        }
        HvorslevIntakeGeometry::OpenEndFlushCasing => 5.5 * r_well_m,
        HvorslevIntakeGeometry::OpenEndExtendedHole => {
            let denom = (ratio + (1.0 + ratio * ratio).sqrt()).ln();
            (2.0 * PI * screen_len_m) / denom
        }
    };
    let k = (PI * r_casing_m * r_casing_m * (-slope)) / f_m;
    let t37_s = -1.0 / slope;
    Some(HvorslevFit {
        hydraulic_conductivity_ms: k,
        shape_factor_f_m: f_m,
        t37_s,
        intercept_ratio: intercept.exp(),
        r_squared,
    })
}

/// Hvorslev normalized head H(t)/H0.
pub fn hvorslev_predict(
    k_ms: f64,
    r_casing_m: f64,
    r_well_m: f64,
    screen_len_m: f64,
    anisotropy_kh_over_kv: f64,
    geometry: HvorslevIntakeGeometry,
    t_s: f64,
) -> f64 {
    if t_s < 0.0 || k_ms <= 0.0 || r_casing_m <= 0.0 || r_well_m <= 0.0 || screen_len_m <= 0.0 {
        return 0.0;
    }
    let m_aniso = anisotropy_kh_over_kv.max(1e-4).sqrt();
    let r_eff = r_well_m * m_aniso;
    let ratio = screen_len_m / r_eff;
    let f_m = match geometry {
        HvorslevIntakeGeometry::WellScreenLong => (2.0 * PI * screen_len_m) / ratio.max(1.01).ln(),
        HvorslevIntakeGeometry::WellScreenGeneral => {
            let half = 0.5 * ratio;
            (2.0 * PI * screen_len_m) / (half + (1.0 + half * half).sqrt()).ln()
        }
        HvorslevIntakeGeometry::OpenEndFlushCasing => 5.5 * r_well_m,
        HvorslevIntakeGeometry::OpenEndExtendedHole => {
            (2.0 * PI * screen_len_m) / (ratio + (1.0 + ratio * ratio).sqrt()).ln()
        }
    };
    let exponent = -(k_ms * f_m * t_s) / (PI * r_casing_m * r_casing_m);
    exponent.exp()
}

/// Van Rooy (1988) polynomial fits for Bouwer & Rice (1976) empirical coefficients (A, B, C)
/// as a function of L_e / r_w.
pub fn bouwer_rice_abc(le_over_rw: f64) -> (f64, f64, f64) {
    let x = le_over_rw.clamp(1.0, 2000.0);
    let x2 = x * x;
    let x3 = x2 * x;
    let x4 = x2 * x2;
    let x5 = x4 * x;
    let a = 1.4720
        + 3.537e-2 * x
        - 8.148e-5 * x2
        + 1.028e-7 * x3
        - 6.484e-11 * x4
        + 1.573e-14 * x5;
    let b = 0.2372 + 5.151e-3 * x - 2.682e-6 * x2 - 3.491e-10 * x3 + 4.738e-13 * x4;
    let c = 0.7920 + 3.993e-2 * x - 5.743e-5 * x2 + 3.858e-8 * x3 - 9.659e-12 * x4;
    (a.max(0.5), b.max(0.1), c.max(0.5))
}

/// Bouwer & Rice (1976) effective radius parameter ln(R_e / r_w).
/// `lw_m`: distance from water table to bottom of screen, `le_m`: screen length, `h_sat_m`: aquifer saturated thickness.
pub fn bouwer_rice_ln_re_rw(r_well_m: f64, lw_m: f64, le_m: f64, h_sat_m: f64) -> Option<f64> {
    if r_well_m <= 0.0 || lw_m <= r_well_m || le_m <= 0.0 || h_sat_m < lw_m {
        return None;
    }
    let le_rw = le_m / r_well_m;
    let lw_rw = lw_m / r_well_m;
    let (a, b, c) = bouwer_rice_abc(le_rw);
    let inv_ln = if (h_sat_m - lw_m) <= 1e-4 * h_sat_m {
        // Fully penetrating
        1.1 / lw_rw.ln() + c / le_rw
    } else {
        // Partially penetrating; Bouwer & Rice (1976) cap ln((H - Lw)/rw) at 6.0
        let term = ((h_sat_m - lw_m) / r_well_m).ln().clamp(0.0, 6.0);
        1.1 / lw_rw.ln() + (a + b * term) / le_rw
    };
    if inv_ln <= 1e-12 {
        None
    } else {
        Some(1.0 / inv_ln)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BouwerRiceFit {
    pub hydraulic_conductivity_ms: f64,
    pub ln_re_over_rw: f64,
    pub intercept_ratio: f64,
    pub r_squared: f64,
}

/// Bouwer & Rice (1976) hydraulic conductivity K (m/s) via semi-log regression of ln(y_t / y_0) vs t.
pub fn bouwer_rice_fit(
    r_casing_m: f64,
    r_well_m: f64,
    lw_m: f64,
    le_m: f64,
    h_sat_m: f64,
    time_ratio_s: &[(f64, f64)],
) -> Option<BouwerRiceFit> {
    if r_casing_m <= 0.0 {
        return None;
    }
    let ln_re_rw = bouwer_rice_ln_re_rw(r_well_m, lw_m, le_m, h_sat_m)?;
    let (slope, intercept, r_squared) = linear_fit_ln_ratio(time_ratio_s)?;
    if slope >= -1e-18 {
        return None;
    }
    let k = (r_casing_m * r_casing_m * ln_re_rw / (2.0 * le_m)) * (-slope);
    Some(BouwerRiceFit {
        hydraulic_conductivity_ms: k,
        ln_re_over_rw: ln_re_rw,
        intercept_ratio: intercept.exp(),
        r_squared,
    })
}

pub fn bouwer_rice_predict(
    k_ms: f64,
    r_casing_m: f64,
    r_well_m: f64,
    lw_m: f64,
    le_m: f64,
    h_sat_m: f64,
    t_s: f64,
) -> f64 {
    if t_s < 0.0 || k_ms <= 0.0 || r_casing_m <= 0.0 || le_m <= 0.0 {
        return 0.0;
    }
    let Some(ln_re_rw) = bouwer_rice_ln_re_rw(r_well_m, lw_m, le_m, h_sat_m) else {
        return 0.0;
    };
    let exponent = -(2.0 * le_m * k_ms * t_s) / (r_casing_m * r_casing_m * ln_re_rw);
    exponent.exp()
}

/// Cooper, Bredehoeft & Papadopulos (1967) normalized slug response H(t)/H0.
/// Uses exact Stehfest Laplace inversion in theta = (T*t)/(r_w^2 * S):
/// H_bar(p) = K0(sqrt(p)) / (p * K0(sqrt(p)) + 2*alpha * sqrt(p) * K1(sqrt(p))).
pub fn cooper_bredehoeft_papadopulos(
    t_m2s: f64,
    s_stor: f64,
    r_casing_m: f64,
    r_well_m: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 {
        return 1.0;
    }
    if t_m2s <= 0.0 || s_stor <= 0.0 || r_casing_m <= 0.0 || r_well_m <= 0.0 {
        return 0.0;
    }
    let alpha = (r_well_m * r_well_m * s_stor) / (r_casing_m * r_casing_m);
    let theta = (t_m2s * t_s) / (r_well_m * r_well_m * s_stor);
    let val = stehfest_invert(theta, 12, |p| {
        let sq = p.sqrt();
        if sq > 650.0 {
            return 0.0;
        }
        let k0 = bessel_k0(sq);
        let k1 = bessel_k1(sq);
        let denom = p * k0 + 2.0 * alpha * sq * k1;
        if denom <= 0.0 { 0.0 } else { k0 / denom }
    });
    val.clamp(0.0, 1.0)
}

/// KGS (Hyder et al., 1994) slug test normalized head H(t)/H0 accounting for partial penetration
/// and optional skin factor.
pub fn kgs_slug_response(
    kr_ms: f64,
    kz_ms: f64,
    ss_per_m: f64,
    b_aquifer_m: f64,
    le_screen_m: f64,
    z_top_m: f64,
    r_casing_m: f64,
    r_well_m: f64,
    skin: f64,
    t_s: f64,
) -> f64 {
    if t_s <= 0.0 {
        return 1.0;
    }
    if kr_ms <= 0.0 || ss_per_m <= 0.0 || b_aquifer_m <= 0.0 || le_screen_m <= 0.0 || r_casing_m <= 0.0 || r_well_m <= 0.0 {
        return 0.0;
    }
    let full_pen = le_screen_m >= 0.99 * b_aquifer_m;
    if full_pen && skin <= 1e-9 {
        return cooper_bredehoeft_papadopulos(
            kr_ms * b_aquifer_m,
            ss_per_m * b_aquifer_m,
            r_casing_m,
            r_well_m,
            t_s,
        );
    }
    let xkd = (kz_ms / kr_ms).max(1e-6);
    let betaw = xkd * (r_well_m / b_aquifer_m).powi(2);
    let xdd = (z_top_m / b_aquifer_m).clamp(0.0, 0.999);
    let xld = ((z_top_m + le_screen_m) / b_aquifer_m).clamp(xdd + 1e-4, 1.0);
    let screen_frac = xld - xdd;
    let wd = (r_casing_m * r_casing_m) / (2.0 * r_well_m * r_well_m * ss_per_m * (le_screen_m));
    let td = (kr_ms * t_s) / (ss_per_m * r_well_m * r_well_m);
    let sw = skin.max(0.0);

    // Slug response in Laplace domain from unit-step wellbore response: H_bar(p) = WD * (A0 + A + SW) / (1 + WD * p * (A0 + A + SW))
    let val = stehfest_invert(td, 10, |p| {
        let q0 = p.sqrt().min(650.0);
        let a0 = bessel_k0(q0) * screen_frac / (q0 * bessel_k1(q0)).max(1e-300);
        let mut suma = 0.0;
        if !full_pen {
            for n in 1..=120 {
                let xnpi = (n as f64) * PI;
                let qn = (betaw * xnpi * xnpi + p).sqrt().min(650.0);
                let sines = (xnpi * (1.0 - xdd)).sin() - (xnpi * (1.0 - xld)).sin();
                let xden = 0.5 * qn * bessel_k1(qn) * xnpi;
                if xden <= 1e-300 {
                    break;
                }
                let term = (bessel_k0(qn) * sines * sines / (xnpi * screen_frac)) / xden;
                suma += term;
                if n >= 20 && term.abs() <= 1e-9 * suma.abs().max(1e-30) {
                    break;
                }
            }
        }
        let f_well = (a0 + suma) / screen_frac + sw;
        (wd * f_well) / (1.0 + wd * p * f_well)
    });
    val.clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VanDerKampResult {
    pub transmissivity_m2s: f64,
    pub damping_gamma_per_s: f64,
    pub frequency_omega_rad_s: f64,
    pub period_s: f64,
}

/// van der Kamp (1976) oscillatory underdamped slug test solver:
/// T = b + 2.302585 * a * log10(T), fixed-point solved iteratively.
pub fn van_der_kamp_solve(
    r_casing_m: f64,
    r_well_m: f64,
    assumed_s: f64,
    gamma_per_s: f64,
    omega_rad_s: f64,
) -> Option<VanDerKampResult> {
    if r_casing_m <= 0.0 || r_well_m <= 0.0 || assumed_s <= 0.0 || gamma_per_s <= 0.0 || omega_rad_s <= 0.0 {
        return None;
    }
    let w2 = gamma_per_s * gamma_per_s + omega_rad_s * omega_rad_s;
    let a = (w2 * r_casing_m * r_casing_m) / (8.0 * gamma_per_s);
    let b = -a * (0.79 * r_well_m * r_well_m * assumed_s * w2.sqrt()).ln();

    // Solve T = b + a * ln(T) via safeguarded Newton-Raphson
    let mut t = (a * 10.0).max(1e-6);
    for _ in 0..80 {
        let f = t - b - a * t.ln();
        let fp = 1.0 - a / t;
        let next = if fp.abs() > 1e-12 {
            (t - f / fp).max(1e-12)
        } else {
            (b + a * t.ln()).max(1e-12)
        };
        if (next - t).abs() <= 1e-12 * next {
            t = next;
            break;
        }
        t = next;
    }

    Some(VanDerKampResult {
        transmissivity_m2s: t,
        damping_gamma_per_s: gamma_per_s,
        frequency_omega_rad_s: omega_rad_s,
        period_s: (2.0 * PI) / omega_rad_s,
    })
}

/// Damped cosine curve y(t)/y0 for oscillatory underdamped slug test.
pub fn van_der_kamp_predict(gamma_per_s: f64, omega_rad_s: f64, t_s: f64) -> f64 {
    if t_s < 0.0 {
        return 1.0;
    }
    (-gamma_per_s * t_s).exp()
        * ((omega_rad_s * t_s).cos() + (gamma_per_s / omega_rad_s) * (omega_rad_s * t_s).sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hvorslev_and_bouwer_rice_recover_synthetic_k() {
        let k_true = 2.5e-5; // m/s
        let rc = 0.05;
        let rw = 0.10;
        let le = 3.0;
        let lw = 8.0;
        let h_sat = 12.0;

        let hv_pts: Vec<(f64, f64)> = [0.0, 5.0, 10.0, 20.0, 40.0, 60.0]
            .into_iter()
            .map(|t| (t, hvorslev_predict(k_true, rc, rw, le, 1.0, HvorslevIntakeGeometry::WellScreenLong, t)))
            .collect();
        let hv = hvorslev_fit(rc, rw, le, 1.0, HvorslevIntakeGeometry::WellScreenLong, &hv_pts).unwrap();
        assert!((hv.hydraulic_conductivity_ms - k_true).abs() / k_true < 1e-9);

        let br_pts: Vec<(f64, f64)> = [0.0, 5.0, 10.0, 20.0, 40.0, 60.0]
            .into_iter()
            .map(|t| (t, bouwer_rice_predict(k_true, rc, rw, lw, le, h_sat, t)))
            .collect();
        let br = bouwer_rice_fit(rc, rw, lw, le, h_sat, &br_pts).unwrap();
        assert!((br.hydraulic_conductivity_ms - k_true).abs() / k_true < 1e-9);
    }

    #[test]
    fn cooper_bredehoeft_papadopulos_monotonic_decay() {
        let h1 = cooper_bredehoeft_papadopulos(1e-4, 1e-4, 0.05, 0.05, 1.0);
        let h2 = cooper_bredehoeft_papadopulos(1e-4, 1e-4, 0.05, 0.05, 10.0);
        let h3 = cooper_bredehoeft_papadopulos(1e-4, 1e-4, 0.05, 0.05, 100.0);
        assert!(h1 <= 1.0 && h1 > h2 && h2 > h3 && h3 > 0.0);
    }

    #[test]
    fn van_der_kamp_matches_usgs_cocoa_zone3_example() {
        // From USGS OFR 02-197 cover page: rc=1.25 in/2, rw=1.25 in/2, S=1e-5, gamma=0.0279777/s, omega=0.1939255/s -> T ~ 600 ft^2/d
        let rc_m = (1.25 * 0.5) * 0.0254;
        let res = van_der_kamp_solve(rc_m, rc_m, 1e-5, 0.0279777, 0.1939255).unwrap();
        let t_ft2d = res.transmissivity_m2s * 86400.0 / (0.3048 * 0.3048);
        assert!((t_ft2d - 600.0).abs() < 30.0, "t_ft2d={t_ft2d}");
    }
}
