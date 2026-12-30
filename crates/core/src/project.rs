#![forbid(unsafe_code)]

use crate::preprocess::{
    BarometricSample, BaselineTrendResult, LevelMeasurementMode, TimeLevelSample,
    apply_barometric_compensation, estimate_barometric_efficiency, fit_baseline_trend,
    remove_linear_trend, to_drawdown_series,
};
use aquifer_math::diagnostic::{BourdetPoint, DiagnosticSummary, bourdet_derivative};
use aquifer_math::fitting::{FitParamSpec, FitSummary, levenberg_marquardt_fit};
use aquifer_math::lithology_catalog;
use aquifer_math::lugeon::{LugeonAnalysisResult, LugeonStageInput, analyze_lugeon_test};
use aquifer_math::pumping::{
    CooperJacobFit, DistanceDrawdownFit, DualPorosityGeometry, LinearBoundary2D,
    ObservationWellType, PumpingWellSchedule, RecoveryStraightLineFit, StepDrawdownResult,
    WtaqUnconfinedParams, agarwal_equivalent_time, analyze_step_drawdown, cooper_jacob_composite_fit,
    cooper_jacob_distance_fit, cooper_jacob_drawdown, cooper_jacob_time_fit,
    hantush_jacob_drawdown, hantush_modified_leaky_drawdown, jacob_dewatering_correction,
    jacob_lohman_discharge, moench_fractured_drawdown, papadopulos_cooper_drawdown,
    superpose_drawdown, theis_drawdown, theis_jacob_unconfined_drawdown, theis_recovery_drawdown,
    theis_recovery_straight_line, wtaq_unconfined_drawdown,
};
use aquifer_math::slug::{
    BouwerRiceFit, HvorslevFit, HvorslevIntakeGeometry, SlugQualityReport, VanDerKampResult,
    bouwer_rice_fit, bouwer_rice_predict, cooper_bredehoeft_papadopulos, hvorslev_fit,
    hvorslev_predict, kgs_slug_response, slug_quality_check, van_der_kamp_predict,
    van_der_kamp_solve,
};
use aquifer_units::UnitConfig;
use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Configurable section visibility for A4 preview and PDF / HTML / Markdown report exports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSections {
    #[serde(default = "default_true")]
    pub include_well_inventory: bool,
    #[serde(default = "default_true")]
    pub include_pumping_results: bool,
    #[serde(default = "default_true")]
    pub include_diagnostic_figure: bool,
    #[serde(default = "default_true")]
    pub include_slug_lugeon: bool,
    #[serde(default = "default_true")]
    pub include_qa_check: bool,
    #[serde(default = "default_true")]
    pub include_signoff: bool,
}

impl Default for ReportSections {
    fn default() -> Self {
        Self {
            include_well_inventory: true,
            include_pumping_results: true,
            include_diagnostic_figure: true,
            include_slug_lugeon: true,
            include_qa_check: true,
            include_signoff: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub name: String,
    pub site_name: String,
    pub client: String,
    pub project_number: String,
    pub author: String,
    pub date_str: String,
    pub coordinate_system: String,
    pub lithology: String,
    pub notes: String,
    #[serde(default)]
    pub organization: String,
    #[serde(default)]
    pub checked_by: String,
    #[serde(default)]
    pub approved_by: String,
    #[serde(default)]
    pub report_footer: String,
    #[serde(default)]
    pub logo_png_base64: Option<String>,
    #[serde(default)]
    pub report_sections: ReportSections,
}

impl Default for ProjectMetadata {
    fn default() -> Self {
        Self {
            name: "New Aquifer Project".to_owned(),
            site_name: "Site A".to_owned(),
            client: String::new(),
            project_number: "AQ-001".to_owned(),
            author: String::new(),
            date_str: "2026-12-22".to_owned(),
            coordinate_system: "Local XY (m)".to_owned(),
            lithology: "Medium Sand".to_owned(),
            notes: String::new(),
            organization: String::new(),
            checked_by: String::new(),
            approved_by: String::new(),
            report_footer: String::new(),
            logo_png_base64: None,
            report_sections: ReportSections::default(),
        }
    }
}

/// Pure-Rust standard Base64 encoder (zero extra dependencies) for embedded `.aqc` PNG logos.
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Pure-Rust standard Base64 decoder (ignores ASCII whitespace).
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks_exact(4) {
        let a = val(chunk[0])? as u32;
        let b = val(chunk[1])? as u32;
        let pad_c = chunk[2] == b'=';
        let pad_d = chunk[3] == b'=';
        let c = if pad_c { 0 } else { val(chunk[2])? as u32 };
        let d = if pad_d { 0 } else { val(chunk[3])? as u32 };
        let triple = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((triple >> 16) & 0xFF) as u8);
        if !pad_c {
            out.push(((triple >> 8) & 0xFF) as u8);
        }
        if !pad_d {
            out.push((triple & 0xFF) as u8);
        }
    }
    Some(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WellRole {
    Pumping,
    Observation,
    Piezometer,
    SlugWell,
    PackerBorehole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Well {
    pub id: String,
    pub name: String,
    pub role: WellRole,
    pub x_m: f64,
    pub y_m: f64,
    pub ground_elevation_m: f64,
    pub casing_radius_m: f64,
    pub borehole_radius_m: f64,
    pub screen_top_depth_m: f64,
    pub screen_bottom_depth_m: f64,
    pub static_water_depth_m: f64,
    pub aquifer_top_depth_m: f64,
    pub aquifer_thickness_m: f64,
}

impl Well {
    pub fn screen_length_m(&self) -> f64 {
        (self.screen_bottom_depth_m - self.screen_top_depth_m).max(0.01)
    }

    pub fn radial_distance_to(&self, other: &Well) -> f64 {
        ((self.x_m - other.x_m).powi(2) + (self.y_m - other.y_m).powi(2)).sqrt()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AquiferKind {
    Confined,
    Unconfined,
    LeakyConfined,
    FracturedDualPorosity,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DischargeStep {
    pub start_time_s: f64,
    pub rate_m3s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WellTimeSeries {
    pub well_id: String,
    pub mode: LevelMeasurementMode,
    pub static_level_m: f64,
    pub raw_samples: Vec<TimeLevelSample>,
    pub barometric_samples: Vec<BarometricSample>,
    pub apply_barometric: bool,
    pub barometric_efficiency: f64,
    pub apply_trend: bool,
    pub trend_slope_m_per_s: f64,
    /// Processed active drawdown series (t_s, drawdown_m).
    pub drawdown_series: Vec<(f64, f64)>,
    /// Recovery residual drawdown series (t_since_stop_s, residual_drawdown_m).
    pub recovery_series: Vec<(f64, f64)>,
}

impl WellTimeSeries {
    pub fn recompute_processed(&mut self, test_start_s: f64) {
        let mut proc = self.raw_samples.clone();
        if self.apply_barometric && !self.barometric_samples.is_empty() {
            let p0 = self.barometric_samples[0].pressure_pa;
            proc = apply_barometric_compensation(
                &proc,
                self.mode,
                &self.barometric_samples,
                self.barometric_efficiency,
                p0,
            );
        }
        if self.apply_trend && self.trend_slope_m_per_s.abs() > 0.0 {
            proc = remove_linear_trend(&proc, test_start_s, self.trend_slope_m_per_s);
        }
        self.drawdown_series = to_drawdown_series(&proc, self.mode, self.static_level_m)
            .into_iter()
            .filter(|(t, _)| *t > 0.0)
            .collect();
    }

    pub fn estimate_baro(&mut self, pre_test_end_s: f64) -> Option<f64> {
        let window: Vec<TimeLevelSample> = self
            .raw_samples
            .iter()
            .filter(|s| s.time_s <= pre_test_end_s)
            .cloned()
            .collect();
        let src = if window.len() >= 3 { &window } else { &self.raw_samples };
        let fit = estimate_barometric_efficiency(src, self.mode, &self.barometric_samples)?;
        self.barometric_efficiency = fit.barometric_efficiency;
        Some(fit.barometric_efficiency)
    }

    pub fn estimate_trend(&mut self, pre_test_end_s: f64) -> Option<BaselineTrendResult> {
        let window: Vec<TimeLevelSample> = self
            .raw_samples
            .iter()
            .filter(|s| s.time_s <= pre_test_end_s)
            .cloned()
            .collect();
        let src = if window.len() >= 3 { &window } else { &self.raw_samples };
        let fit = fit_baseline_trend(src)?;
        self.trend_slope_m_per_s = fit.slope_m_per_s;
        Some(fit)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PumpingMethod {
    Theis,
    TheisJacobUnconfined,
    CooperJacobTime,
    CooperJacobDistance,
    CooperJacobComposite,
    TheisRecovery,
    AgarwalRecovery,
    ThiemSteady,
    HantushJacobLeaky,
    HantushModifiedLeaky,
    NeumanWtaqUnconfined,
    PapadopulosCooperWellbore,
    MoenchFractured,
    StepDrawdown,
    JacobLohmanFlowing,
    MultiWellBoundarySuperposition,
}

impl PumpingMethod {
    pub const ALL: &'static [Self] = &[
        Self::Theis,
        Self::TheisJacobUnconfined,
        Self::CooperJacobTime,
        Self::CooperJacobDistance,
        Self::CooperJacobComposite,
        Self::TheisRecovery,
        Self::AgarwalRecovery,
        Self::ThiemSteady,
        Self::HantushJacobLeaky,
        Self::HantushModifiedLeaky,
        Self::NeumanWtaqUnconfined,
        Self::PapadopulosCooperWellbore,
        Self::MoenchFractured,
        Self::StepDrawdown,
        Self::JacobLohmanFlowing,
        Self::MultiWellBoundarySuperposition,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Theis => "Theis (1935) Confined",
            Self::TheisJacobUnconfined => "Theis + Jacob Correction (Unconfined)",
            Self::CooperJacobTime => "Cooper-Jacob Time-Drawdown",
            Self::CooperJacobDistance => "Cooper-Jacob Distance-Drawdown",
            Self::CooperJacobComposite => "Cooper-Jacob Composite (t/r²)",
            Self::TheisRecovery => "Theis Recovery (t/t')",
            Self::AgarwalRecovery => "Agarwal Equivalent-Time Recovery",
            Self::ThiemSteady => "Thiem Steady-State",
            Self::HantushJacobLeaky => "Hantush-Jacob Leaky (No Aquitard Storage)",
            Self::HantushModifiedLeaky => "Hantush Modified Leaky (With Aquitard Storage)",
            Self::NeumanWtaqUnconfined => "Neuman / Moench WTAQ Unconfined Delayed Yield",
            Self::PapadopulosCooperWellbore => "Papadopulos-Cooper Wellbore Storage",
            Self::MoenchFractured => "Moench / Warren-Root Fractured Dual-Porosity",
            Self::StepDrawdown => "Hantush-Bierschenk / Rorabaugh Step-Drawdown",
            Self::JacobLohmanFlowing => "Jacob-Lohman Flowing Artesian Well",
            Self::MultiWellBoundarySuperposition => "Multi-Well & Image-Boundary Superposition",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpingParameters {
    pub transmissivity_m2s: f64,
    pub storativity: f64,
    pub specific_yield: f64,
    pub anisotropy_kz_kr: f64,
    pub leakage_b_m: f64,
    pub aquitard_storage_ratio: f64,
    pub wellbore_skin: f64,
    pub fracture_sigma: f64,
    pub fracture_gamma: f64,
    pub fracture_skin: f64,
    pub fracture_geom: DualPorosityGeometry,
    pub constant_drawdown_m: f64,
    pub snapshot_time_s: f64,
    pub window_t_min_s: Option<f64>,
    pub window_t_max_s: Option<f64>,
    pub bourdet_l_spacing: f64,
    pub lock_t: bool,
    pub lock_s: bool,
    pub lock_sy: bool,
    pub lock_leakage: bool,
    #[serde(default)]
    pub lock_anisotropy: bool,
    #[serde(default)]
    pub lock_skin: bool,
    #[serde(default)]
    pub excluded_points: Vec<(String, usize)>,
}

impl PumpingParameters {
    pub fn is_point_excluded(&self, well_id: &str, idx: usize) -> bool {
        self.excluded_points
            .iter()
            .any(|(w, i)| w == well_id && *i == idx)
    }

    pub fn toggle_point_excluded(&mut self, well_id: &str, idx: usize) {
        if let Some(pos) = self
            .excluded_points
            .iter()
            .position(|(w, i)| w == well_id && *i == idx)
        {
            self.excluded_points.remove(pos);
        } else {
            self.excluded_points.push((well_id.to_owned(), idx));
        }
    }
}

impl Default for PumpingParameters {
    fn default() -> Self {
        Self {
            transmissivity_m2s: 1e-3,
            storativity: 2e-4,
            specific_yield: 0.15,
            anisotropy_kz_kr: 0.25,
            leakage_b_m: 150.0,
            aquitard_storage_ratio: 0.5,
            wellbore_skin: 0.0,
            fracture_sigma: 10.0,
            fracture_gamma: 0.02,
            fracture_skin: 0.0,
            fracture_geom: DualPorosityGeometry::SlabBlocks,
            constant_drawdown_m: 5.0,
            snapshot_time_s: 3600.0,
            window_t_min_s: None,
            window_t_max_s: None,
            bourdet_l_spacing: 0.2,
            lock_t: false,
            lock_s: false,
            lock_sy: false,
            lock_leakage: false,
            lock_anisotropy: true,
            lock_skin: true,
            excluded_points: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResidualPointRow {
    pub well_id: String,
    pub well_name: String,
    pub point_idx: usize,
    pub time_s: f64,
    pub obs_s_m: f64,
    pub calc_s_m: f64,
    pub residual_m: f64,
    pub in_window: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpingAnalysis {
    pub id: String,
    pub name: String,
    pub method: PumpingMethod,
    pub target_well_ids: Vec<String>,
    pub params: PumpingParameters,
    pub last_fit: Option<FitSummary>,
    pub last_cooper_jacob: Option<CooperJacobFit>,
    pub last_distance_fit: Option<DistanceDrawdownFit>,
    pub last_recovery_fit: Option<RecoveryStraightLineFit>,
    pub last_step_result: Option<StepDrawdownResult>,
    pub last_diagnostics: Vec<(String, DiagnosticSummary)>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PumpingTestData {
    pub id: String,
    pub name: String,
    pub pumping_well_id: String,
    pub extra_pumping_wells: Vec<(String, Vec<DischargeStep>)>,
    pub aquifer_kind: AquiferKind,
    pub aquifer_thickness_m: f64,
    pub pumping_duration_s: f64,
    pub discharge_schedule: Vec<DischargeStep>,
    pub series: Vec<WellTimeSeries>,
    pub analyses: Vec<PumpingAnalysis>,
}

impl PumpingTestData {
    pub fn nominal_rate_m3s(&self) -> f64 {
        self.discharge_schedule
            .first()
            .map(|d| d.rate_m3s)
            .unwrap_or(0.01)
    }

    pub fn pumping_schedules(&self, wells: &[Well]) -> Vec<PumpingWellSchedule> {
        let mut out = Vec::new();
        if let Some(pw) = wells.iter().find(|w| w.id == self.pumping_well_id) {
            out.push(PumpingWellSchedule {
                x_m: pw.x_m,
                y_m: pw.y_m,
                r_well_m: pw.borehole_radius_m.max(0.05),
                rates: self
                    .discharge_schedule
                    .iter()
                    .map(|d| (d.start_time_s, d.rate_m3s))
                    .collect(),
            });
        }
        for (wid, sched) in &self.extra_pumping_wells {
            if let Some(pw) = wells.iter().find(|w| w.id == *wid) {
                out.push(PumpingWellSchedule {
                    x_m: pw.x_m,
                    y_m: pw.y_m,
                    r_well_m: pw.borehole_radius_m.max(0.05),
                    rates: sched.iter().map(|d| (d.start_time_s, d.rate_m3s)).collect(),
                });
            }
        }
        out
    }

    /// Evaluate model drawdown for a given well and elapsed time using the specified analysis.
    pub fn predict_well_drawdown(
        &self,
        analysis: &PumpingAnalysis,
        wells: &[Well],
        boundaries: &[LinearBoundary2D],
        well_id: &str,
        t_s: f64,
    ) -> f64 {
        let Some(obs_well) = wells.iter().find(|w| w.id == well_id) else {
            return 0.0;
        };
        let Some(pw) = wells.iter().find(|w| w.id == self.pumping_well_id) else {
            return 0.0;
        };
        let r = obs_well.radial_distance_to(pw).max(pw.borehole_radius_m.max(0.05));
        let q = self.nominal_rate_m3s();
        let p = &analysis.params;
        let b = self.aquifer_thickness_m.max(0.1);

        match analysis.method {
            PumpingMethod::Theis => theis_drawdown(q, p.transmissivity_m2s, p.storativity, r, t_s),
            PumpingMethod::TheisJacobUnconfined => {
                theis_jacob_unconfined_drawdown(q, p.transmissivity_m2s, p.specific_yield, b, r, t_s)
            }
            PumpingMethod::CooperJacobTime
            | PumpingMethod::CooperJacobDistance
            | PumpingMethod::CooperJacobComposite => {
                cooper_jacob_drawdown(q, p.transmissivity_m2s, p.storativity, r, t_s)
            }
            PumpingMethod::TheisRecovery => {
                theis_recovery_drawdown(q, p.transmissivity_m2s, p.storativity, r, self.pumping_duration_s, t_s)
            }
            PumpingMethod::AgarwalRecovery => {
                let te = agarwal_equivalent_time(self.pumping_duration_s, t_s);
                theis_drawdown(q, p.transmissivity_m2s, p.storativity, r, te)
            }
            PumpingMethod::ThiemSteady => {
                // Reference drawdown relative to outer radius R0 ~ 500m
                let r0 = 500.0_f64.max(r * 2.0);
                (q / (2.0 * std::f64::consts::PI * p.transmissivity_m2s)) * (r0 / r).ln().max(0.0)
            }
            PumpingMethod::HantushJacobLeaky => hantush_jacob_drawdown(
                q,
                p.transmissivity_m2s,
                p.storativity,
                p.leakage_b_m,
                r,
                t_s,
            ),
            PumpingMethod::HantushModifiedLeaky => hantush_modified_leaky_drawdown(
                q,
                p.transmissivity_m2s,
                p.storativity,
                p.leakage_b_m,
                p.aquitard_storage_ratio,
                r,
                t_s,
            ),
            PumpingMethod::NeumanWtaqUnconfined => {
                let kr = p.transmissivity_m2s / b;
                let kz = kr * p.anisotropy_kz_kr.max(1e-5);
                let ss = (p.storativity / b).max(1e-8);
                let obs_type = if obs_well.id == pw.id || obs_well.role == WellRole::Piezometer {
                    ObservationWellType::Piezometer
                } else if obs_well.screen_length_m() >= 0.95 * b {
                    ObservationWellType::FullyPenetrating
                } else {
                    ObservationWellType::PartiallyPenetrating
                };
                let z_pw_top = (pw.screen_top_depth_m - pw.aquifer_top_depth_m).clamp(0.0, b * 0.99);
                let z_pw_bot = (pw.screen_bottom_depth_m - pw.aquifer_top_depth_m)
                    .clamp(z_pw_top + 0.01, b);
                let z_ob_top = (obs_well.screen_top_depth_m - obs_well.aquifer_top_depth_m)
                    .clamp(0.0, b * 0.99);
                let z_ob_bot = (obs_well.screen_bottom_depth_m - obs_well.aquifer_top_depth_m)
                    .clamp(z_ob_top + 0.01, b);
                let wtaq_p = WtaqUnconfinedParams {
                    q_m3s: q,
                    kr_ms: kr,
                    kz_ms: kz,
                    ss_per_m: ss,
                    sy: p.specific_yield.max(1e-4),
                    b_m: b,
                    is_unconfined: true,
                    r_well_m: pw.borehole_radius_m.max(0.02),
                    r_casing_m: pw.casing_radius_m,
                    skin: p.wellbore_skin,
                    z_pump_top_m: z_pw_top,
                    z_pump_bottom_m: z_pw_bot,
                    obs_type,
                    z_obs_top_m: z_ob_top,
                    z_obs_bottom_m: z_ob_bot,
                    z_piez_depth_m: 0.5 * (z_ob_top + z_ob_bot),
                };
                wtaq_unconfined_drawdown(&wtaq_p, r, t_s)
            }
            PumpingMethod::PapadopulosCooperWellbore => papadopulos_cooper_drawdown(
                q,
                p.transmissivity_m2s,
                p.storativity,
                pw.borehole_radius_m.max(0.02),
                pw.casing_radius_m.max(0.02),
                r,
                t_s,
            ),
            PumpingMethod::MoenchFractured => moench_fractured_drawdown(
                q,
                p.transmissivity_m2s,
                p.storativity,
                p.fracture_sigma,
                p.fracture_gamma,
                p.fracture_skin,
                p.fracture_geom,
                pw.borehole_radius_m.max(0.02),
                pw.casing_radius_m,
                p.wellbore_skin,
                r,
                t_s,
            ),
            PumpingMethod::StepDrawdown => {
                let schedules = self.pumping_schedules(wells);
                superpose_drawdown(
                    &schedules,
                    boundaries,
                    p.transmissivity_m2s,
                    p.storativity,
                    None,
                    obs_well.x_m,
                    obs_well.y_m,
                    t_s,
                )
            }
            PumpingMethod::JacobLohmanFlowing => jacob_lohman_discharge(
                p.transmissivity_m2s,
                p.storativity,
                pw.borehole_radius_m.max(0.02),
                p.constant_drawdown_m,
                t_s,
            ),
            PumpingMethod::MultiWellBoundarySuperposition => {
                let schedules = self.pumping_schedules(wells);
                let b_leak = if self.aquifer_kind == AquiferKind::LeakyConfined {
                    Some(p.leakage_b_m)
                } else {
                    None
                };
                superpose_drawdown(
                    &schedules,
                    boundaries,
                    p.transmissivity_m2s,
                    p.storativity,
                    b_leak,
                    obs_well.x_m,
                    obs_well.y_m,
                    t_s,
                )
            }
        }
    }

    /// Run diagnostics, analytical fits, and plausibility checks for an analysis index.
    pub fn evaluate_analysis(
        &mut self,
        analysis_idx: usize,
        wells: &[Well],
        boundaries: &[LinearBoundary2D],
        lithology_name: &str,
        auto_fit: bool,
    ) {
        if analysis_idx >= self.analyses.len() {
            return;
        }
        let analysis_snap = self.analyses[analysis_idx].clone();
        let mut target_ids = analysis_snap.target_well_ids.clone();
        if target_ids.is_empty() {
            target_ids = self.series.iter().map(|s| s.well_id.clone()).collect();
        }

        // Gather active observations within window
        let t_min = analysis_snap.params.window_t_min_s.unwrap_or(0.0);
        let t_max = analysis_snap.params.window_t_max_s.unwrap_or(f64::INFINITY);

        let is_recovery = matches!(
            analysis_snap.method,
            PumpingMethod::TheisRecovery | PumpingMethod::AgarwalRecovery
        );

        let mut obs_points: Vec<(String, f64, f64)> = Vec::new(); // (well_id, t, s)
        let mut diag_list: Vec<(String, DiagnosticSummary)> = Vec::new();

        for wid in &target_ids {
            if let Some(ts) = self.series.iter().find(|s| s.well_id == *wid) {
                let raw_pts = if is_recovery && !ts.recovery_series.is_empty() {
                    &ts.recovery_series
                } else {
                    &ts.drawdown_series
                };
                let full_active_pts: Vec<(f64, f64)> = raw_pts
                    .iter()
                    .enumerate()
                    .filter(|(idx, (t, s))| {
                        *t > 0.0
                            && s.is_finite()
                            && !analysis_snap.params.is_point_excluded(wid, *idx)
                    })
                    .map(|(_, &pt)| pt)
                    .collect();
                let diag = bourdet_derivative(
                    &full_active_pts,
                    analysis_snap.params.bourdet_l_spacing,
                    Some(self.nominal_rate_m3s()),
                );
                diag_list.push((wid.clone(), diag));
                for (t, s) in full_active_pts {
                    if t >= t_min && t <= t_max {
                        let s_eff = if analysis_snap.method == PumpingMethod::TheisJacobUnconfined {
                            jacob_dewatering_correction(s, self.aquifer_thickness_m)
                        } else {
                            s
                        };
                        obs_points.push((wid.clone(), t, s_eff));
                    }
                }
            }
        }

        let mut analysis = analysis_snap;
        analysis.last_diagnostics = diag_list;
        analysis.last_cooper_jacob = None;
        analysis.last_distance_fit = None;
        analysis.last_recovery_fit = None;
        analysis.last_step_result = None;

        let q = self.nominal_rate_m3s();
        let pw = wells.iter().find(|w| w.id == self.pumping_well_id);

        // Method-specific direct linear / analytical fits
        match analysis.method {
            PumpingMethod::CooperJacobTime => {
                if let Some(first_wid) = target_ids.first()
                    && let Some(obs_w) = wells.iter().find(|w| w.id == *first_wid)
                    && let Some(pw_w) = pw
                {
                    let r = obs_w.radial_distance_to(pw_w).max(pw_w.borehole_radius_m.max(0.05));
                    let pts: Vec<(f64, f64)> = obs_points
                        .iter()
                        .filter(|(id, _, _)| id == first_wid)
                        .map(|&(_, t, s)| (t, s))
                        .collect();
                    if let Some(cj) = cooper_jacob_time_fit(q, r, &pts) {
                        if auto_fit {
                            analysis.params.transmissivity_m2s = cj.transmissivity_m2s;
                            analysis.params.storativity = cj.storativity;
                        }
                        analysis.last_cooper_jacob = Some(cj);
                    }
                }
            }
            PumpingMethod::CooperJacobDistance => {
                if let Some(pw_w) = pw {
                    let t_snap = analysis.params.snapshot_time_s;
                    let mut dist_samples = Vec::new();
                    for wid in &target_ids {
                        if let Some(w) = wells.iter().find(|w| w.id == *wid)
                            && let Some(ts) = self.series.iter().find(|s| s.well_id == *wid)
                            && let Some((_, s_val)) = ts.drawdown_series.iter().min_by(|a, b| {
                                (a.0 - t_snap).abs().total_cmp(&(b.0 - t_snap).abs())
                            })
                        {
                            let r = w.radial_distance_to(pw_w).max(pw_w.borehole_radius_m.max(0.05));
                            dist_samples.push((r, *s_val));
                        }
                    }
                    let unc = if self.aquifer_kind == AquiferKind::Unconfined {
                        Some(self.aquifer_thickness_m)
                    } else {
                        None
                    };
                    if let Some(df) = cooper_jacob_distance_fit(q, t_snap, &dist_samples, unc) {
                        if auto_fit {
                            analysis.params.transmissivity_m2s = df.transmissivity_m2s;
                            analysis.params.storativity = df.storativity;
                        }
                        analysis.last_distance_fit = Some(df);
                    }
                }
            }
            PumpingMethod::CooperJacobComposite => {
                if let Some(pw_w) = pw {
                    let mut samples = Vec::new();
                    for (wid, t, s) in &obs_points {
                        if let Some(w) = wells.iter().find(|w| w.id == *wid) {
                            let r = w.radial_distance_to(pw_w).max(pw_w.borehole_radius_m.max(0.05));
                            samples.push((r, *t, *s));
                        }
                    }
                    if let Some(cj) = cooper_jacob_composite_fit(q, &samples) {
                        if auto_fit {
                            analysis.params.transmissivity_m2s = cj.transmissivity_m2s;
                            analysis.params.storativity = cj.storativity;
                        }
                        analysis.last_cooper_jacob = Some(cj);
                    }
                }
            }
            PumpingMethod::TheisRecovery => {
                if let Some(first_wid) = target_ids.first() {
                    let pts: Vec<(f64, f64)> = obs_points
                        .iter()
                        .filter(|(id, _, _)| id == first_wid)
                        .map(|&(_, t, s)| (t, s))
                        .collect();
                    if let Some(rf) = theis_recovery_straight_line(q, self.pumping_duration_s, &pts) {
                        if auto_fit {
                            analysis.params.transmissivity_m2s = rf.transmissivity_m2s;
                        }
                        analysis.last_recovery_fit = Some(rf);
                    }
                }
            }
            PumpingMethod::StepDrawdown => {
                if let Some(first_wid) = target_ids.first()
                    && let Some(ts) = self.series.iter().find(|s| s.well_id == *first_wid)
                {
                    let mut steps_qs = Vec::new();
                    for (idx, step) in self.discharge_schedule.iter().enumerate() {
                        let next_t = self
                            .discharge_schedule
                            .get(idx + 1)
                            .map(|s| s.start_time_s)
                            .unwrap_or(f64::INFINITY);
                        if let Some((_, s_end)) = ts
                            .drawdown_series
                            .iter()
                            .filter(|(t, _)| *t > step.start_time_s && *t <= next_t)
                            .max_by(|a, b| a.0.total_cmp(&b.0))
                        {
                            steps_qs.push((step.rate_m3s, *s_end));
                        }
                    }
                    analysis.last_step_result = analyze_step_drawdown(&steps_qs);
                }
            }
            PumpingMethod::ThiemSteady => {
                if auto_fit && let Some(pw_w) = pw {
                    let t_snap = analysis.params.snapshot_time_s;
                    let mut ln_r_s = Vec::new();
                    for wid in &target_ids {
                        if let Some(w) = wells.iter().find(|w| w.id == *wid)
                            && let Some(ts) = self.series.iter().find(|s| s.well_id == *wid)
                            && let Some((_, s_val)) = ts
                                .drawdown_series
                                .iter()
                                .filter(|(_, sv)| *sv > 0.0 && sv.is_finite())
                                .min_by(|a, b| (a.0 - t_snap).abs().total_cmp(&(b.0 - t_snap).abs()))
                        {
                            let r = w.radial_distance_to(pw_w).max(pw_w.borehole_radius_m.max(0.05));
                            ln_r_s.push((r.ln(), *s_val, r));
                        }
                    }
                    if ln_r_s.len() >= 2 {
                        let n = ln_r_s.len() as f64;
                        let mx = ln_r_s.iter().map(|v| v.0).sum::<f64>() / n;
                        let my = ln_r_s.iter().map(|v| v.1).sum::<f64>() / n;
                        let num: f64 = ln_r_s.iter().map(|v| (v.0 - mx) * (v.1 - my)).sum();
                        let den: f64 = ln_r_s.iter().map(|v| (v.0 - mx).powi(2)).sum();
                        if den > 1e-12 && num < -1e-12 {
                            let slope = -num / den; // ds / (-d ln r) = Q / (2 pi T)
                            analysis.params.transmissivity_m2s =
                                (q / (2.0 * std::f64::consts::PI * slope)).clamp(1e-8, 10.0);
                        }
                    } else if let Some(&(_, s1, r1)) = ln_r_s.first()
                        && s1 > 1e-6
                    {
                        let r0 = 500.0_f64.max(r1 * 2.0);
                        analysis.params.transmissivity_m2s =
                            ((q / (2.0 * std::f64::consts::PI * s1)) * (r0 / r1).ln())
                                .clamp(1e-8, 10.0);
                    }
                }
            }
            _ => {}
        }

        // Nonlinear Levenberg-Marquardt auto-fit for curve-matching models
        if auto_fit
            && !obs_points.is_empty()
            && !matches!(
                analysis.method,
                PumpingMethod::CooperJacobTime
                    | PumpingMethod::CooperJacobDistance
                    | PumpingMethod::CooperJacobComposite
                    | PumpingMethod::TheisRecovery
                    | PumpingMethod::StepDrawdown
                    | PumpingMethod::ThiemSteady
            )
        {
            let mut specs = vec![
                FitParamSpec {
                    name: "T".into(),
                    initial: analysis.params.transmissivity_m2s,
                    min: 1e-8,
                    max: 10.0,
                    log_space: true,
                    fixed: analysis.params.lock_t,
                },
                FitParamSpec {
                    name: "S".into(),
                    initial: analysis.params.storativity,
                    min: 1e-9,
                    max: 0.6,
                    log_space: true,
                    fixed: analysis.params.lock_s,
                },
            ];
            let has_sy = matches!(
                analysis.method,
                PumpingMethod::TheisJacobUnconfined | PumpingMethod::NeumanWtaqUnconfined
            );
            let has_leak = matches!(
                analysis.method,
                PumpingMethod::HantushJacobLeaky | PumpingMethod::HantushModifiedLeaky
            );
            let has_aniso = matches!(analysis.method, PumpingMethod::NeumanWtaqUnconfined)
                && !analysis.params.lock_anisotropy;
            let has_skin = matches!(
                analysis.method,
                PumpingMethod::NeumanWtaqUnconfined | PumpingMethod::MoenchFractured
            ) && !analysis.params.lock_skin;
            let has_moench = matches!(analysis.method, PumpingMethod::MoenchFractured);

            if has_sy {
                specs.push(FitParamSpec {
                    name: "Sy".into(),
                    initial: analysis.params.specific_yield,
                    min: 1e-3,
                    max: 0.5,
                    log_space: true,
                    fixed: analysis.params.lock_sy,
                });
            }
            if has_leak {
                specs.push(FitParamSpec {
                    name: "B".into(),
                    initial: analysis.params.leakage_b_m,
                    min: 1.0,
                    max: 1e5,
                    log_space: true,
                    fixed: analysis.params.lock_leakage,
                });
            }
            if has_aniso {
                specs.push(FitParamSpec {
                    name: "Kz/Kr".into(),
                    initial: analysis.params.anisotropy_kz_kr.clamp(1e-3, 2.0),
                    min: 1e-3,
                    max: 2.0,
                    log_space: true,
                    fixed: false,
                });
            }
            if has_skin {
                specs.push(FitParamSpec {
                    name: "Sw".into(),
                    initial: analysis.params.wellbore_skin.clamp(-2.0, 20.0),
                    min: -2.0,
                    max: 20.0,
                    log_space: false,
                    fixed: false,
                });
            }
            if has_moench {
                specs.push(FitParamSpec {
                    name: "sigma".into(),
                    initial: analysis.params.fracture_sigma.clamp(0.05, 500.0),
                    min: 0.05,
                    max: 500.0,
                    log_space: true,
                    fixed: false,
                });
                specs.push(FitParamSpec {
                    name: "gamma".into(),
                    initial: analysis.params.fracture_gamma.clamp(1e-4, 1.0),
                    min: 1e-4,
                    max: 1.0,
                    log_space: true,
                    fixed: false,
                });
            }

            let obs_y: Vec<f64> = obs_points.iter().map(|p| p.2).collect();
            let base_analysis = analysis.clone();
            let fit_res = levenberg_marquardt_fit(
                &specs,
                &obs_y,
                |p_vec| {
                    let mut tmp = base_analysis.clone();
                    tmp.params.transmissivity_m2s = p_vec[0];
                    tmp.params.storativity = p_vec[1];
                    let mut next_i = 2;
                    if has_sy {
                        tmp.params.specific_yield = p_vec[next_i];
                        next_i += 1;
                    }
                    if has_leak {
                        tmp.params.leakage_b_m = p_vec[next_i];
                        next_i += 1;
                    }
                    if has_aniso {
                        tmp.params.anisotropy_kz_kr = p_vec[next_i];
                        next_i += 1;
                    }
                    if has_skin {
                        tmp.params.wellbore_skin = p_vec[next_i];
                        next_i += 1;
                    }
                    if has_moench {
                        tmp.params.fracture_sigma = p_vec[next_i];
                        tmp.params.fracture_gamma = p_vec[next_i + 1];
                    }
                    obs_points
                        .iter()
                        .map(|(wid, t, _)| self.predict_well_drawdown(&tmp, wells, boundaries, wid, *t))
                        .collect()
                },
                35,
            );
            if let Some(fs) = fit_res {
                analysis.params.transmissivity_m2s = fs.params[0];
                analysis.params.storativity = fs.params[1];
                let mut next_i = 2;
                if has_sy {
                    analysis.params.specific_yield = fs.params[next_i];
                    next_i += 1;
                }
                if has_leak {
                    analysis.params.leakage_b_m = fs.params[next_i];
                    next_i += 1;
                }
                if has_aniso {
                    analysis.params.anisotropy_kz_kr = fs.params[next_i];
                    next_i += 1;
                }
                if has_skin {
                    analysis.params.wellbore_skin = fs.params[next_i];
                    next_i += 1;
                }
                if has_moench {
                    analysis.params.fracture_sigma = fs.params[next_i];
                    analysis.params.fracture_gamma = fs.params[next_i + 1];
                }
                analysis.last_fit = Some(fs);
            }
        } else if !obs_points.is_empty() {
            // Compute goodness-of-fit summary at current manual parameters
            let obs_y: Vec<f64> = obs_points.iter().map(|p| p.2).collect();
            let pred_y: Vec<f64> = obs_points
                .iter()
                .map(|(wid, t, _)| self.predict_well_drawdown(&analysis, wells, boundaries, wid, *t))
                .collect();
            let m = obs_y.len() as f64;
            let res: Vec<f64> = pred_y.iter().zip(obs_y.iter()).map(|(a, b)| a - b).collect();
            let rss: f64 = res.iter().map(|r| r * r).sum();
            let rmse = (rss / m).sqrt();
            let mae = res.iter().map(|r| r.abs()).sum::<f64>() / m;
            let mean_y = obs_y.iter().sum::<f64>() / m;
            let tss: f64 = obs_y.iter().map(|y| (y - mean_y).powi(2)).sum();
            let r2 = if analysis.method == PumpingMethod::StepDrawdown
                && let Some(ref sr) = analysis.last_step_result
            {
                sr.r_squared_quadratic
            } else if tss > 1e-30 {
                (1.0 - rss / tss).clamp(0.0, 1.0)
            } else {
                1.0
            };
            analysis.last_fit = Some(FitSummary {
                params: vec![analysis.params.transmissivity_m2s, analysis.params.storativity],
                rmse,
                mae,
                rss,
                r_squared: r2,
                iterations: 0,
                converged: true,
                std_errors: vec![0.0, 0.0],
                ci95_low: vec![analysis.params.transmissivity_m2s, analysis.params.storativity],
                ci95_high: vec![analysis.params.transmissivity_m2s, analysis.params.storativity],
                correlation_matrix: vec![vec![1.0, 0.0], vec![0.0, 1.0]],
                residuals: res,
            });
        }

        // Comprehensive Hydrogeological QA & Model-Adequacy checks (USGS OFR 02-197 / ASTM D4106 / GB 50027)
        let mut s_max_obs = 0.0_f64;
        for &(_, _, s) in &obs_points {
            s_max_obs = s_max_obs.max(s);
        }
        let pw_screen_ratio = wells
            .iter()
            .find(|w| w.id == self.pumping_well_id)
            .map(|pw| (pw.screen_length_m() / self.aquifer_thickness_m.max(0.1)).clamp(0.0, 1.0))
            .unwrap_or(1.0);
        let detected_regimes: Vec<aquifer_math::diagnostic::FlowRegimeHint> = analysis
            .last_diagnostics
            .first()
            .map(|(_, d)| d.detected_regimes.clone())
            .unwrap_or_default();
        let residual_bias =
            detect_multi_well_residual_bias(&self.residual_table(&analysis, wells, boundaries));
        analysis.warnings = plausibility_warnings_full(
            analysis.params.transmissivity_m2s / self.aquifer_thickness_m.max(0.1),
            analysis.params.storativity,
            analysis.params.specific_yield,
            self.aquifer_kind,
            analysis.method,
            self.aquifer_thickness_m,
            s_max_obs,
            pw_screen_ratio,
            lithology_name,
            &analysis.last_cooper_jacob,
            &detected_regimes,
            residual_bias,
        );

        self.analyses[analysis_idx] = analysis;
    }

    pub fn diagnostic_points_for_well(
        &self,
        analysis: &PumpingAnalysis,
        well_id: &str,
    ) -> Vec<BourdetPoint> {
        analysis
            .last_diagnostics
            .iter()
            .find(|(id, _)| id == well_id)
            .map(|(_, d)| d.points.clone())
            .unwrap_or_default()
    }

    /// Build complete per-observation residual table for data dock, stem plot, and CSV export.
    pub fn residual_table(
        &self,
        analysis: &PumpingAnalysis,
        wells: &[Well],
        boundaries: &[LinearBoundary2D],
    ) -> Vec<ResidualPointRow> {
        let mut target_ids = analysis.target_well_ids.clone();
        if target_ids.is_empty() {
            target_ids = self.series.iter().map(|s| s.well_id.clone()).collect();
        }
        let t_min = analysis.params.window_t_min_s.unwrap_or(0.0);
        let t_max = analysis.params.window_t_max_s.unwrap_or(f64::INFINITY);
        let is_recovery = matches!(
            analysis.method,
            PumpingMethod::TheisRecovery | PumpingMethod::AgarwalRecovery
        );
        let mut rows = Vec::new();
        for wid in &target_ids {
            let wname = wells
                .iter()
                .find(|w| w.id == *wid)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| wid.clone());
            if let Some(ts) = self.series.iter().find(|s| s.well_id == *wid) {
                let raw_pts = if is_recovery && !ts.recovery_series.is_empty() {
                    &ts.recovery_series
                } else {
                    &ts.drawdown_series
                };
                for (pt_idx, &(t, s_obs)) in raw_pts.iter().enumerate() {
                    if t <= 0.0 || !s_obs.is_finite() {
                        continue;
                    }
                    let obs_eff = if analysis.method == PumpingMethod::TheisJacobUnconfined {
                        jacob_dewatering_correction(s_obs, self.aquifer_thickness_m)
                    } else {
                        s_obs
                    };
                    let calc_s = self.predict_well_drawdown(analysis, wells, boundaries, wid, t);
                    let in_window = t >= t_min && t <= t_max;
                    let is_active = !analysis.params.is_point_excluded(wid, pt_idx);
                    rows.push(ResidualPointRow {
                        well_id: wid.clone(),
                        well_name: wname.clone(),
                        point_idx: pt_idx,
                        time_s: t,
                        obs_s_m: obs_eff,
                        calc_s_m: calc_s,
                        residual_m: obs_eff - calc_s,
                        in_window,
                        is_active,
                    });
                }
            }
        }
        rows
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlugMethod {
    Hvorslev,
    BouwerRice,
    CooperBredehoeftPapadopulos,
    KgsPartialPenetration,
    VanDerKampOscillatory,
}

impl SlugMethod {
    pub const ALL: &'static [Self] = &[
        Self::Hvorslev,
        Self::BouwerRice,
        Self::CooperBredehoeftPapadopulos,
        Self::KgsPartialPenetration,
        Self::VanDerKampOscillatory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Hvorslev => "Hvorslev (1951)",
            Self::BouwerRice => "Bouwer & Rice (1976)",
            Self::CooperBredehoeftPapadopulos => "Cooper-Bredehoeft-Papadopulos (1967)",
            Self::KgsPartialPenetration => "KGS Model (Hyder et al., 1994)",
            Self::VanDerKampOscillatory => "van der Kamp (1976) Underdamped",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlugAnalysis {
    pub id: String,
    pub name: String,
    pub method: SlugMethod,
    pub hvorslev_geom: HvorslevIntakeGeometry,
    pub k_ms: f64,
    pub storativity: f64,
    pub kz_over_kr: f64,
    pub skin: f64,
    pub gamma_per_s: f64,
    pub omega_rad_s: f64,
    pub hvorslev_fit: Option<HvorslevFit>,
    pub bouwer_rice_fit: Option<BouwerRiceFit>,
    pub vdk_result: Option<VanDerKampResult>,
    pub quality_report: Option<SlugQualityReport>,
    pub fit_summary: Option<FitSummary>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub window_t_min_s: Option<f64>,
    #[serde(default)]
    pub window_t_max_s: Option<f64>,
    #[serde(default)]
    pub excluded_indices: Vec<usize>,
}

impl SlugAnalysis {
    pub fn is_point_excluded(&self, idx: usize) -> bool {
        self.excluded_indices.contains(&idx)
    }

    pub fn toggle_point_exclusion(&mut self, idx: usize) {
        if let Some(pos) = self.excluded_indices.iter().position(|&i| i == idx) {
            self.excluded_indices.remove(pos);
        } else {
            self.excluded_indices.push(idx);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlugTestData {
    pub id: String,
    pub name: String,
    pub well_id: String,
    pub slug_volume_m3: f64,
    pub static_water_depth_m: f64,
    pub initial_displacement_y0_m: f64,
    pub aquifer_thickness_m: f64,
    /// Measurements (time_s, head_change_m).
    pub measurements: Vec<TimeLevelSample>,
    pub analyses: Vec<SlugAnalysis>,
}

impl SlugTestData {
    pub fn normalized_ratios(&self) -> Vec<(f64, f64)> {
        let y0 = self.initial_displacement_y0_m.abs().max(1e-9);
        self.measurements
            .iter()
            .filter(|s| s.time_s >= 0.0 && s.value_m.is_finite())
            .map(|s| (s.time_s, s.value_m / y0))
            .collect()
    }

    pub fn predict_ratio(&self, analysis: &SlugAnalysis, well: &Well, t_s: f64) -> f64 {
        let rc = well.casing_radius_m.max(0.01);
        let rw = well.borehole_radius_m.max(rc);
        let le = well.screen_length_m();
        let lw = (well.screen_bottom_depth_m - self.static_water_depth_m).max(le);
        let h_sat = self.aquifer_thickness_m.max(lw);
        let b = self.aquifer_thickness_m.max(le);

        match analysis.method {
            SlugMethod::Hvorslev => hvorslev_predict(
                analysis.k_ms,
                rc,
                rw,
                le,
                1.0 / analysis.kz_over_kr.max(1e-4),
                analysis.hvorslev_geom,
                t_s,
            ),
            SlugMethod::BouwerRice => {
                bouwer_rice_predict(analysis.k_ms, rc, rw, lw, le, h_sat, t_s)
            }
            SlugMethod::CooperBredehoeftPapadopulos => cooper_bredehoeft_papadopulos(
                analysis.k_ms * b,
                analysis.storativity,
                rc,
                rw,
                t_s,
            ),
            SlugMethod::KgsPartialPenetration => kgs_slug_response(
                analysis.k_ms,
                analysis.k_ms * analysis.kz_over_kr,
                (analysis.storativity / b).max(1e-8),
                b,
                le,
                (well.screen_top_depth_m - well.aquifer_top_depth_m).max(0.0),
                rc,
                rw,
                analysis.skin,
                t_s,
            ),
            SlugMethod::VanDerKampOscillatory => {
                van_der_kamp_predict(analysis.gamma_per_s, analysis.omega_rad_s, t_s)
            }
        }
    }

    pub fn evaluate_analysis(
        &mut self,
        idx: usize,
        wells: &[Well],
        lithology_name: &str,
        auto_fit: bool,
    ) {
        if idx >= self.analyses.len() {
            return;
        }
        let Some(well) = wells.iter().find(|w| w.id == self.well_id).cloned() else {
            return;
        };
        let mut a = self.analyses[idx].clone();
        a.quality_report = slug_quality_check(
            self.slug_volume_m3,
            well.casing_radius_m.max(0.01),
            self.initial_displacement_y0_m.abs(),
        );
        let all_ratios = self.normalized_ratios();
        let active_only: Vec<(f64, f64)> = all_ratios
            .iter()
            .enumerate()
            .filter(|(ri, _)| !a.is_point_excluded(*ri))
            .map(|(_, &pt)| pt)
            .collect();
        let windowed: Vec<(f64, f64)> = all_ratios
            .iter()
            .enumerate()
            .filter(|(ri, (t, _))| {
                !a.is_point_excluded(*ri)
                    && a.window_t_min_s.is_none_or(|lo| *t >= lo)
                    && a.window_t_max_s.is_none_or(|hi| *t <= hi)
            })
            .map(|(_, &pt)| pt)
            .collect();
        let ratios = if windowed.len() >= 3 {
            windowed
        } else if active_only.len() >= 3 {
            active_only
        } else {
            all_ratios
        };
        let rc = well.casing_radius_m.max(0.01);
        let rw = well.borehole_radius_m.max(rc);
        let le = well.screen_length_m();
        let lw = (well.screen_bottom_depth_m - self.static_water_depth_m).max(le);
        let h_sat = self.aquifer_thickness_m.max(lw);
        let b = self.aquifer_thickness_m.max(le);

        match a.method {
            SlugMethod::Hvorslev => {
                let positive: Vec<(f64, f64)> =
                    ratios.iter().copied().filter(|&(_, r)| r > 0.01).collect();
                if let Some(fit) = hvorslev_fit(
                    rc,
                    rw,
                    le,
                    1.0 / a.kz_over_kr.max(1e-4),
                    a.hvorslev_geom,
                    &positive,
                ) {
                    if auto_fit {
                        a.k_ms = fit.hydraulic_conductivity_ms;
                    }
                    a.hvorslev_fit = Some(fit);
                }
            }
            SlugMethod::BouwerRice => {
                let positive: Vec<(f64, f64)> =
                    ratios.iter().copied().filter(|&(_, r)| r > 0.01).collect();
                if let Some(fit) = bouwer_rice_fit(rc, rw, lw, le, h_sat, &positive) {
                    if auto_fit {
                        a.k_ms = fit.hydraulic_conductivity_ms;
                    }
                    a.bouwer_rice_fit = Some(fit);
                }
            }
            SlugMethod::CooperBredehoeftPapadopulos | SlugMethod::KgsPartialPenetration => {
                if auto_fit && !ratios.is_empty() {
                    let obs_y: Vec<f64> = ratios.iter().map(|p| p.1).collect();
                    let specs = vec![
                        FitParamSpec {
                            name: "K".into(),
                            initial: a.k_ms,
                            min: 1e-10,
                            max: 1.0,
                            log_space: true,
                            fixed: false,
                        },
                        FitParamSpec {
                            name: "S".into(),
                            initial: a.storativity,
                            min: 1e-8,
                            max: 0.2,
                            log_space: true,
                            fixed: false,
                        },
                    ];
                    let base = a.clone();
                    if let Some(fs) = levenberg_marquardt_fit(
                        &specs,
                        &obs_y,
                        |p| {
                            let mut tmp = base.clone();
                            tmp.k_ms = p[0];
                            tmp.storativity = p[1];
                            ratios
                                .iter()
                                .map(|&(t, _)| self.predict_ratio(&tmp, &well, t))
                                .collect()
                        },
                        30,
                    ) {
                        a.k_ms = fs.params[0];
                        a.storativity = fs.params[1];
                        a.fit_summary = Some(fs);
                    }
                }
            }
            SlugMethod::VanDerKampOscillatory => {
                if auto_fit && ratios.len() >= 4 {
                    let obs_y: Vec<f64> = ratios.iter().map(|p| p.1).collect();
                    let specs = vec![
                        FitParamSpec {
                            name: "gamma".into(),
                            initial: a.gamma_per_s,
                            min: 1e-4,
                            max: 5.0,
                            log_space: true,
                            fixed: false,
                        },
                        FitParamSpec {
                            name: "omega".into(),
                            initial: a.omega_rad_s,
                            min: 1e-3,
                            max: 20.0,
                            log_space: true,
                            fixed: false,
                        },
                    ];
                    if let Some(fs) = levenberg_marquardt_fit(
                        &specs,
                        &obs_y,
                        |p| {
                            ratios
                                .iter()
                                .map(|&(t, _)| van_der_kamp_predict(p[0], p[1], t))
                                .collect()
                        },
                        40,
                    ) {
                        a.gamma_per_s = fs.params[0];
                        a.omega_rad_s = fs.params[1];
                        a.fit_summary = Some(fs);
                    }
                }
                if let Some(vdk) =
                    van_der_kamp_solve(rc, rw, a.storativity, a.gamma_per_s, a.omega_rad_s)
                {
                    a.k_ms = vdk.transmissivity_m2s / b;
                    a.vdk_result = Some(vdk);
                }
            }
        }

        let mut warns = plausibility_warnings(a.k_ms, a.storativity, lithology_name, &None);
        if let Some(qr) = &a.quality_report
            && qr.discrepancy_exceeds_20_percent
        {
            warns.push(format!(
                "Slug displacement differs by {:.1}% (>20%) from theoretical slug volume displacement.",
                qr.relative_discrepancy * 100.0
            ));
        }
        if well.screen_length_m() < 0.03 {
            warns.push("Screen length is below 0.03 m (0.1 ft) minimum threshold.".to_owned());
        }
        a.warnings = warns;
        self.analyses[idx] = a;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LugeonTestData {
    pub id: String,
    pub name: String,
    pub borehole_id: String,
    pub interval_top_m: f64,
    pub interval_bottom_m: f64,
    pub stages: Vec<LugeonStageInput>,
    pub result: Option<LugeonAnalysisResult>,
}

impl LugeonTestData {
    pub fn evaluate(&mut self) {
        let len = (self.interval_bottom_m - self.interval_top_m).max(0.1);
        self.result = analyze_lugeon_test(len, &self.stages);
    }
}

pub fn default_prediction_riser_diameter_m() -> f64 {
    0.10
}

pub fn default_prediction_hazen_williams_c() -> f64 {
    130.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PredictionScenario {
    pub id: String,
    pub name: String,
    pub transmissivity_m2s: f64,
    pub storativity: f64,
    pub leakage_b_m: Option<f64>,
    pub horizon_s: f64,
    pub contour_eval_time_s: f64,
    pub target_points: Vec<(String, f64, f64)>,
    pub schedules: Vec<PumpingWellSchedule>,
    /// Assumed riser (pump column) inner diameter in meters for pipe friction estimates.
    #[serde(default = "default_prediction_riser_diameter_m")]
    pub riser_diameter_m: f64,
    /// Hazen-Williams roughness coefficient C for the riser pipe (e.g. 130 new steel).
    #[serde(default = "default_prediction_hazen_williams_c")]
    pub hazen_williams_c: f64,
}

/// Average flow velocity inside a circular pipe / riser (m/s); `0.0` for invalid inputs.
pub fn riser_flow_velocity_ms(flow_m3s: f64, diameter_m: f64) -> f64 {
    if flow_m3s <= 0.0 || diameter_m <= 0.0 {
        return 0.0;
    }
    let area = std::f64::consts::PI * diameter_m * diameter_m / 4.0;
    flow_m3s / area
}

/// Hazen-Williams friction head loss (SI): `h_f = 10.67 * L * Q^1.852 / (C^1.852 * D^4.87)`.
/// Returns meters of head; `0.0` for non-positive discharge.
pub fn hazen_williams_friction_loss_m(
    length_m: f64,
    flow_m3s: f64,
    diameter_m: f64,
    c_coeff: f64,
) -> f64 {
    if flow_m3s <= 0.0 || length_m <= 0.0 || diameter_m <= 0.0 || c_coeff <= 0.0 {
        return 0.0;
    }
    10.67 * length_m * flow_m3s.powf(1.852) / (c_coeff.powf(1.852) * diameter_m.powf(4.87))
}

impl PredictionScenario {
    /// Evaluate predicted drawdown (SI meters) at a site coordinate and elapsed time
    /// via full multi-well / variable-rate superposition plus image-well boundaries.
    pub fn drawdown_at(
        &self,
        boundaries: &[LinearBoundary2D],
        x_m: f64,
        y_m: f64,
        t_s: f64,
    ) -> f64 {
        superpose_drawdown(
            &self.schedules,
            boundaries,
            self.transmissivity_m2s,
            self.storativity,
            self.leakage_b_m,
            x_m,
            y_m,
            t_s,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DewateringStatus {
    /// Predicted water level stays above the top of the well screen.
    FullySubmerged,
    /// Predicted water level falls inside the screen interval (partially dewatered screen).
    PartialDewater,
    /// Predicted water level falls below the bottom of the screen (screen fully dewatered).
    DryScreen,
}

impl DewateringStatus {
    /// Classify the predicted water-table depth (below ground) against the screen interval.
    /// Depths equal to a screen boundary count as still submerged (conservative).
    pub fn classify(
        predicted_water_depth_m: f64,
        screen_top_depth_m: f64,
        screen_bottom_depth_m: f64,
    ) -> Self {
        if predicted_water_depth_m <= screen_top_depth_m {
            Self::FullySubmerged
        } else if predicted_water_depth_m <= screen_bottom_depth_m {
            Self::PartialDewater
        } else {
            Self::DryScreen
        }
    }
    pub fn label_en(self) -> &'static str {
        match self {
            Self::FullySubmerged => "OK (submerged)",
            Self::PartialDewater => "Partial dewatering",
            Self::DryScreen => "Dry screen",
        }
    }
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::FullySubmerged => "正常（淹没）",
            Self::PartialDewater => "部分疏干",
            Self::DryScreen => "滤水管疏干",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WellDesignCheck {
    pub well_id: String,
    pub well_name: String,
    pub role: WellRole,
    pub static_water_depth_m: f64,
    pub predicted_drawdown_m: f64,
    pub predicted_water_depth_m: f64,
    pub screen_top_depth_m: f64,
    pub screen_bottom_depth_m: f64,
    /// Water-column headroom above the screen top after predicted drawdown
    /// (negative once the water level falls into or below the screen interval).
    pub headroom_above_screen_m: f64,
    pub status: DewateringStatus,
    /// Suggested transducer placement depth = predicted water depth + 0.5 m safety margin.
    pub recommended_transducer_depth_m: f64,
    /// Pumping wells only: suggested submersible pump intake setting depth
    /// (predicted water depth + 1.0 m clearance to stay submerged).
    pub suggested_pump_setting_depth_m: Option<f64>,
    /// Pumping wells only: estimated riser pipe friction head loss at the scheme discharge
    /// (Hazen-Williams, metres of head).
    pub pipe_friction_loss_m: Option<f64>,
    /// Pumping wells only: mean flow velocity in the riser pipe at the scheme discharge (m/s).
    pub riser_velocity_ms: Option<f64>,
    /// Pumping wells only: estimated total dynamic lift head to ground datum
    /// (pump setting depth + riser friction loss, excluding surface discharge pressure).
    pub estimated_lift_head_m: Option<f64>,
}

impl WellDesignCheck {
    /// Advisory when the riser velocity leaves the usual Hazen-Williams / pump-column
    /// design band (`0.3 ..= 3.0 m/s`).
    pub fn riser_velocity_warning(&self) -> Option<&'static str> {
        match self.riser_velocity_ms {
            Some(v) if v > 3.0 => {
                Some("High riser velocity (> 3.0 m/s): upsize pump column or expect higher losses")
            }
            Some(v) if v > 0.0 && v < 0.3 => {
                Some("Low riser velocity (< 0.3 m/s): sand / sediment settling risk in riser")
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AquiferProject {
    pub metadata: ProjectMetadata,
    pub units: UnitConfig,
    pub wells: Vec<Well>,
    pub boundaries: Vec<LinearBoundary2D>,
    pub pumping_tests: Vec<PumpingTestData>,
    pub slug_tests: Vec<SlugTestData>,
    pub lugeon_tests: Vec<LugeonTestData>,
    pub predictions: Vec<PredictionScenario>,
}

impl Default for AquiferProject {
    fn default() -> Self {
        Self {
            metadata: ProjectMetadata::default(),
            units: UnitConfig::default(),
            wells: Vec::new(),
            boundaries: Vec::new(),
            pumping_tests: Vec::new(),
            slug_tests: Vec::new(),
            lugeon_tests: Vec::new(),
            predictions: Vec::new(),
        }
    }
}

impl AquiferProject {
    /// Creates a truly empty blank project with zero sample wells, tests, or placeholder names.
    pub fn blank() -> Self {
        let mut proj = Self::default();
        proj.metadata.name.clear();
        proj.metadata.site_name.clear();
        proj.metadata.project_number.clear();
        proj.metadata.client.clear();
        proj.metadata.author.clear();
        proj.metadata.notes.clear();
        proj
    }

    /// Update unit display configuration. Since canonical values are stored in SI,
    /// `convert_existing_values == true` simply updates display units (preserving physics),
    /// while `convert_existing_values == false` rescales stored SI values so display numbers stay unchanged.
    pub fn set_units(&mut self, next: UnitConfig, convert_existing_values: bool) {
        if !convert_existing_values {
            let l_ratio = next.dimensions.meters_per_unit() / self.units.dimensions.meters_per_unit();
            let d_ratio = next.drawdown.meters_per_unit() / self.units.drawdown.meters_per_unit();
            let t_ratio = next.time.seconds_per_unit() / self.units.time.seconds_per_unit();
            let q_ratio =
                next.discharge.m3_per_s_per_unit() / self.units.discharge.m3_per_s_per_unit();
            let p_ratio = next.pressure.pa_per_unit() / self.units.pressure.pa_per_unit();
            let tr_ratio = next.transmissivity.m2_per_s_per_unit()
                / self.units.transmissivity.m2_per_s_per_unit();
            let k_ratio = next.conductivity.m_per_s_per_unit()
                / self.units.conductivity.m_per_s_per_unit();

            for w in &mut self.wells {
                w.x_m *= l_ratio;
                w.y_m *= l_ratio;
                w.ground_elevation_m *= l_ratio;
                w.casing_radius_m *= l_ratio;
                w.borehole_radius_m *= l_ratio;
                w.screen_top_depth_m *= l_ratio;
                w.screen_bottom_depth_m *= l_ratio;
                w.static_water_depth_m *= l_ratio;
                w.aquifer_top_depth_m *= l_ratio;
                w.aquifer_thickness_m *= l_ratio;
            }
            for b in &mut self.boundaries {
                b.x1_m *= l_ratio;
                b.y1_m *= l_ratio;
                b.x2_m *= l_ratio;
                b.y2_m *= l_ratio;
            }
            for pt in &mut self.pumping_tests {
                pt.aquifer_thickness_m *= l_ratio;
                pt.pumping_duration_s *= t_ratio;
                for ds in &mut pt.discharge_schedule {
                    ds.start_time_s *= t_ratio;
                    ds.rate_m3s *= q_ratio;
                }
                for (_, sched) in &mut pt.extra_pumping_wells {
                    for ds in sched {
                        ds.start_time_s *= t_ratio;
                        ds.rate_m3s *= q_ratio;
                    }
                }
                for ts in &mut pt.series {
                    ts.static_level_m *= d_ratio;
                    for s in &mut ts.raw_samples {
                        s.time_s *= t_ratio;
                        s.value_m *= d_ratio;
                    }
                    for b in &mut ts.barometric_samples {
                        b.time_s *= t_ratio;
                        b.pressure_pa *= p_ratio;
                    }
                    for (t, v) in &mut ts.recovery_series {
                        *t *= t_ratio;
                        *v *= d_ratio;
                    }
                    ts.recompute_processed(0.0);
                }
                for an in &mut pt.analyses {
                    an.params.transmissivity_m2s *= tr_ratio;
                    an.params.leakage_b_m *= l_ratio;
                    an.params.constant_drawdown_m *= d_ratio;
                    an.params.snapshot_time_s *= t_ratio;
                    if let Some(v) = an.params.window_t_min_s.as_mut() {
                        *v *= t_ratio;
                    }
                    if let Some(v) = an.params.window_t_max_s.as_mut() {
                        *v *= t_ratio;
                    }
                }
            }
            for st in &mut self.slug_tests {
                st.static_water_depth_m *= l_ratio;
                st.initial_displacement_y0_m *= d_ratio;
                st.aquifer_thickness_m *= l_ratio;
                for m in &mut st.measurements {
                    m.time_s *= t_ratio;
                    m.value_m *= d_ratio;
                }
                for an in &mut st.analyses {
                    an.k_ms *= k_ratio;
                }
            }
            for lt in &mut self.lugeon_tests {
                lt.interval_top_m *= l_ratio;
                lt.interval_bottom_m *= l_ratio;
                for stage in &mut lt.stages {
                    stage.gauge_pressure_pa *= p_ratio;
                    stage.water_column_head_m *= l_ratio;
                    stage.friction_loss_pa *= p_ratio;
                    stage.flow_rate_m3s *= q_ratio;
                }
                lt.evaluate();
            }
            for pred in &mut self.predictions {
                pred.transmissivity_m2s *= tr_ratio;
                if let Some(b) = pred.leakage_b_m.as_mut() {
                    *b *= l_ratio;
                }
                pred.horizon_s *= t_ratio;
                pred.contour_eval_time_s *= t_ratio;
                pred.riser_diameter_m *= l_ratio;
                for (_, x, y) in &mut pred.target_points {
                    *x *= l_ratio;
                    *y *= l_ratio;
                }
                for sched in &mut pred.schedules {
                    sched.x_m *= l_ratio;
                    sched.y_m *= l_ratio;
                    sched.r_well_m *= l_ratio;
                    for (t, q) in &mut sched.rates {
                        *t *= t_ratio;
                        *q *= q_ratio;
                    }
                }
            }
        }
        self.units = next;
    }

    /// Build a forecast scenario snapshot from a pumping analysis (or a neutral default
    /// when the project has no pumping test yet).
    pub fn default_prediction_scenario(
        &self,
        test_idx: usize,
        analysis_idx: usize,
    ) -> PredictionScenario {
        if let Some(pt) = self.pumping_tests.get(test_idx)
            && let Some(an) = pt.analyses.get(analysis_idx)
        {
            return PredictionScenario {
                id: "pred1".into(),
                name: format!("{} Forecast", pt.name),
                transmissivity_m2s: an.params.transmissivity_m2s,
                storativity: an.params.storativity,
                leakage_b_m: if pt.aquifer_kind == AquiferKind::LeakyConfined {
                    Some(an.params.leakage_b_m)
                } else {
                    None
                },
                horizon_s: 30.0 * 86_400.0,
                contour_eval_time_s: 86_400.0,
                target_points: Vec::new(),
                schedules: pt.pumping_schedules(&self.wells),
                riser_diameter_m: default_prediction_riser_diameter_m(),
                hazen_williams_c: default_prediction_hazen_williams_c(),
            };
        }
        PredictionScenario {
            id: "pred1".into(),
            name: "Forward Forecast".into(),
            transmissivity_m2s: 1e-3,
            storativity: 2e-4,
            leakage_b_m: None,
            horizon_s: 30.0 * 86_400.0,
            contour_eval_time_s: 86_400.0,
            target_points: Vec::new(),
            schedules: Vec::new(),
            riser_diameter_m: default_prediction_riser_diameter_m(),
            hazen_williams_c: default_prediction_hazen_williams_c(),
        }
    }

    /// Lazily materialize the persisted forecast scenarios and return the selected one
    /// (`predictions[scenario_idx]`, clamped to the last existing scenario).
    pub fn ensure_prediction_scenario(
        &mut self,
        scenario_idx: usize,
        test_idx: usize,
        analysis_idx: usize,
    ) -> &mut PredictionScenario {
        if self.predictions.is_empty() {
            let sc = self.default_prediction_scenario(test_idx, analysis_idx);
            self.predictions.push(sc);
        }
        let idx = scenario_idx.min(self.predictions.len() - 1);
        &mut self.predictions[idx]
    }

    /// Forecast well-design / dewatering checks (STUDY Tab 6): for each hydraulic well
    /// (pumping, observation, piezometer), compare the predicted end-of-horizon water level
    /// against the screen interval and suggest a transducer placement depth.
    pub fn evaluate_well_design(&self, pred: &PredictionScenario) -> Vec<WellDesignCheck> {
        let mut checks = Vec::new();
        for w in &self.wells {
            if matches!(w.role, WellRole::SlugWell | WellRole::PackerBorehole) {
                continue;
            }
            let s_draw = pred
                .drawdown_at(&self.boundaries, w.x_m, w.y_m, pred.horizon_s)
                .max(0.0);
            let pred_depth = w.static_water_depth_m + s_draw;
            let screen_top = w.screen_top_depth_m.min(w.screen_bottom_depth_m);
            let screen_bottom = w.screen_top_depth_m.max(w.screen_bottom_depth_m);
            let status = DewateringStatus::classify(pred_depth, screen_top, screen_bottom);
            let is_pumping = w.role == WellRole::Pumping;
            let (pump_depth, friction_loss, velocity, lift_head) = if is_pumping {
                let setting = pred_depth + 1.0;
                let q_m3s = pred
                    .schedules
                    .iter()
                    .find(|s| (s.x_m - w.x_m).hypot(s.y_m - w.y_m) < 0.25)
                    .and_then(|s| s.rates.last().map(|r| r.1))
                    .unwrap_or(0.0)
                    .max(0.0);
                let hf = hazen_williams_friction_loss_m(
                    setting,
                    q_m3s,
                    pred.riser_diameter_m,
                    pred.hazen_williams_c,
                );
                let vel = riser_flow_velocity_ms(q_m3s, pred.riser_diameter_m);
                (Some(setting), Some(hf), Some(vel), Some(setting + hf))
            } else {
                (None, None, None, None)
            };
            checks.push(WellDesignCheck {
                well_id: w.id.clone(),
                well_name: w.name.clone(),
                role: w.role,
                static_water_depth_m: w.static_water_depth_m,
                predicted_drawdown_m: s_draw,
                predicted_water_depth_m: pred_depth,
                screen_top_depth_m: screen_top,
                screen_bottom_depth_m: screen_bottom,
                headroom_above_screen_m: screen_top - pred_depth,
                status,
                recommended_transducer_depth_m: pred_depth + 0.5,
                suggested_pump_setting_depth_m: pump_depth,
                pipe_friction_loss_m: friction_loss,
                riser_velocity_ms: velocity,
                estimated_lift_head_m: lift_head,
            });
        }
        checks
    }

    /// Keep the selected forecast scenario (`predictions[scenario_idx]`) synced with the
    /// active fitted analysis (T, S, leakability, schedules) while preserving user-defined
    /// targets and horizon. Other scenarios keep their own snapshot for scheme comparison.
    pub fn sync_prediction_from_analysis(
        &mut self,
        scenario_idx: usize,
        test_idx: usize,
        analysis_idx: usize,
    ) {
        if scenario_idx >= self.predictions.len() {
            return;
        }
        let Some(pt) = self.pumping_tests.get(test_idx) else {
            return;
        };
        let Some(an) = pt.analyses.get(analysis_idx) else {
            return;
        };
        let t = an.params.transmissivity_m2s;
        let s = an.params.storativity;
        let b_leak = if pt.aquifer_kind == AquiferKind::LeakyConfined {
            Some(an.params.leakage_b_m)
        } else {
            None
        };
        let schedules = pt.pumping_schedules(&self.wells);
        let sc = &mut self.predictions[scenario_idx];
        sc.transmissivity_m2s = t;
        sc.storativity = s;
        sc.leakage_b_m = b_leak;
        sc.schedules = schedules;
    }

    pub fn site_bounds_m(&self) -> (f64, f64, f64, f64) {
        if self.wells.is_empty() {
            return (-100.0, 100.0, -100.0, 100.0);
        }
        let mut xmin = f64::INFINITY;
        let mut xmax = f64::NEG_INFINITY;
        let mut ymin = f64::INFINITY;
        let mut ymax = f64::NEG_INFINITY;
        for w in &self.wells {
            xmin = xmin.min(w.x_m);
            xmax = xmax.max(w.x_m);
            ymin = ymin.min(w.y_m);
            ymax = ymax.max(w.y_m);
        }
        for b in &self.boundaries {
            xmin = xmin.min(b.x1_m).min(b.x2_m);
            xmax = xmax.max(b.x1_m).max(b.x2_m);
            ymin = ymin.min(b.y1_m).min(b.y2_m);
            ymax = ymax.max(b.y1_m).max(b.y2_m);
        }
        let span = (xmax - xmin).max(ymax - ymin).max(40.0);
        let pad = 0.25 * span;
        let cx = 0.5 * (xmin + xmax);
        let cy = 0.5 * (ymin + ymax);
        let half = 0.5 * span + pad;
        (cx - half, cx + half, cy - half, cy + half)
    }
}

/// Radius of influence R0 (m) via Cooper-Jacob zero-drawdown intercept: R0 = sqrt(2.25 * T * t / S).
pub fn radius_of_influence_m(t_m2s: f64, s_stor: f64, t_s: f64) -> f64 {
    if t_m2s <= 0.0 || s_stor <= 0.0 || t_s <= 0.0 {
        return 0.0;
    }
    (2.25 * t_m2s * t_s / s_stor).sqrt()
}

/// Hydraulic diffusivity a = T / S (m^2/s).
pub fn hydraulic_diffusivity_m2s(t_m2s: f64, s_stor: f64) -> f64 {
    if t_m2s <= 0.0 || s_stor <= 0.0 {
        0.0
    } else {
        t_m2s / s_stor
    }
}

/// Elastic specific storage Ss = S / b (1/m).
pub fn specific_storage_per_m(s_stor: f64, b_m: f64) -> f64 {
    if s_stor <= 0.0 || b_m <= 0.0 {
        0.0
    } else {
        s_stor / b_m
    }
}

/// Earliest elapsed time t (s) at radial distance r (m) satisfying Cooper-Jacob u <= 0.05.
pub fn cooper_jacob_onset_time_s(t_m2s: f64, s_stor: f64, r_m: f64) -> f64 {
    if t_m2s <= 0.0 || s_stor <= 0.0 || r_m <= 0.0 {
        return 0.0;
    }
    (5.0 * r_m * r_m * s_stor) / t_m2s
}

/// Detect systematic opposite-sign residual bias across >= 2 active observation wells.
pub fn detect_multi_well_residual_bias(
    rows: &[ResidualPointRow],
) -> Option<(String, f64, String, f64)> {
    let mut by_well: Vec<(String, f64, usize)> = Vec::new();
    let mut s_max_obs = 0.0_f64;
    for r in rows {
        if !r.is_active || !r.in_window {
            continue;
        }
        s_max_obs = s_max_obs.max(r.obs_s_m.abs());
        if let Some(entry) = by_well.iter_mut().find(|e| e.0 == r.well_name) {
            entry.1 += r.residual_m;
            entry.2 += 1;
        } else {
            by_well.push((r.well_name.clone(), r.residual_m, 1));
        }
    }
    let means: Vec<(String, f64)> = by_well
        .into_iter()
        .filter(|(_, _, n)| *n >= 6)
        .map(|(w, sum, n)| (w, sum / (n as f64)))
        .collect();
    if means.len() < 2 {
        return None;
    }
    let min_w = means.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let max_w = means.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let thresh = 0.02_f64.max(0.015 * s_max_obs);
    if min_w.1 < -thresh && max_w.1 > thresh {
        Some((min_w.0.clone(), min_w.1, max_w.0.clone(), max_w.1))
    } else {
        None
    }
}

pub fn plausibility_warnings(
    k_ms: f64,
    storativity: f64,
    lithology_name: &str,
    cj_fit: &Option<CooperJacobFit>,
) -> Vec<String> {
    plausibility_warnings_full(
        k_ms,
        storativity,
        0.15,
        AquiferKind::Confined,
        PumpingMethod::Theis,
        20.0,
        0.0,
        1.0,
        lithology_name,
        cj_fit,
        &[],
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn plausibility_warnings_full(
    k_ms: f64,
    storativity: f64,
    specific_yield: f64,
    aquifer_kind: AquiferKind,
    method: PumpingMethod,
    aquifer_b_m: f64,
    s_max_obs_m: f64,
    pw_screen_ratio: f64,
    lithology_name: &str,
    cj_fit: &Option<CooperJacobFit>,
    detected_regimes: &[aquifer_math::diagnostic::FlowRegimeHint],
    residual_bias: Option<(String, f64, String, f64)>,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(lith) = lithology_catalog()
        .into_iter()
        .find(|l| l.name_en.eq_ignore_ascii_case(lithology_name) || l.name_zh == lithology_name)
    {
        if k_ms < lith.extreme_min_ms {
            warnings.push(format!(
                "Estimated K ({k_ms:.2e} m/s) is below extreme minimum ({:.2e} m/s) for {}.",
                lith.extreme_min_ms, lith.name_en
            ));
        } else if k_ms > lith.extreme_max_ms {
            warnings.push(format!(
                "Estimated K ({k_ms:.2e} m/s) exceeds extreme maximum ({:.2e} m/s) for {}.",
                lith.extreme_max_ms, lith.name_en
            ));
        } else if k_ms < lith.likely_min_ms || k_ms > lith.likely_max_ms {
            warnings.push(format!(
                "Advisory: K ({k_ms:.2e} m/s) lies outside typical likely range ({:.2e}–{:.2e} m/s) for {}.",
                lith.likely_min_ms, lith.likely_max_ms, lith.name_en
            ));
        }
    }
    if storativity > 0.5 {
        warnings.push(format!(
            "Storativity S ({storativity:.3e}) exceeds physically plausible maximum (~0.5)."
        ));
    } else if matches!(aquifer_kind, AquiferKind::Confined | AquiferKind::LeakyConfined)
        && storativity > 5e-3
    {
        warnings.push(format!(
            "Confined storativity S ({storativity:.2e}) is unusually high (>5e-3); verify leakage or unconfined drainage."
        ));
    } else if matches!(aquifer_kind, AquiferKind::Confined | AquiferKind::LeakyConfined)
        && storativity < 1e-6
    {
        warnings.push(format!(
            "Confined storativity S ({storativity:.2e}) is unusually low (<1e-6); verify well radial distance r and Q."
        ));
    }
    if aquifer_kind == AquiferKind::Unconfined && !(0.01..=0.40).contains(&specific_yield) {
        warnings.push(format!(
            "Unconfined specific yield Sy ({specific_yield:.3}) falls outside typical 0.01–0.40 range."
        ));
    }
    if method == PumpingMethod::TheisJacobUnconfined
        && aquifer_b_m > 0.1
        && s_max_obs_m / aquifer_b_m > 0.25
    {
        warnings.push(format!(
            "Max drawdown / thickness ({:.0}%) > 25%; consider Neuman/WTAQ unconfined model.",
            100.0 * s_max_obs_m / aquifer_b_m
        ));
    }
    if pw_screen_ratio < 0.70
        && matches!(
            method,
            PumpingMethod::Theis
                | PumpingMethod::CooperJacobTime
                | PumpingMethod::CooperJacobDistance
        )
    {
        warnings.push(format!(
            "Partial penetration detected (screen/b = {:.0}% < 70%); vertical flow may bias Theis/C-J fit.",
            100.0 * pw_screen_ratio
        ));
    }
    if method == PumpingMethod::Theis {
        for r in detected_regimes {
            match r {
                aquifer_math::diagnostic::FlowRegimeHint::BarrierBoundary => {
                    warnings.push(
                        "Bourdet derivative indicates a late-time Barrier Boundary; evaluate Image-Well Superposition."
                            .to_owned(),
                    );
                }
                aquifer_math::diagnostic::FlowRegimeHint::RechargeBoundary => {
                    warnings.push(
                        "Bourdet derivative indicates a Recharge / Leaky response; evaluate Hantush-Jacob or Recharge Boundary."
                            .to_owned(),
                    );
                }
                aquifer_math::diagnostic::FlowRegimeHint::DualPorosityOrDelayedYield => {
                    warnings.push(
                        "Bourdet derivative shows mid-time dip; consider Neuman (delayed yield) or Moench (dual-porosity)."
                            .to_owned(),
                    );
                }
                _ => {}
            }
        }
    }
    if let Some((w_neg, m_neg, w_pos, m_pos)) = residual_bias {
        warnings.push(format!(
            "Cross-well residual bias ({w_neg}: {m_neg:+.4} m vs {w_pos}: {m_pos:+.4} m); check heterogeneity, anisotropy, or partial penetration."
        ));
    }
    if let Some(cj) = cj_fit
        && !cj.u_assumption_satisfied
    {
        warnings.push(format!(
            "Cooper-Jacob condition u < 0.05 violated (max u = {:.3}); adjust active late-time window.",
            cj.max_u
        ));
    }
    warnings
}

fn localize_lithology_en_to_zh(name_en: &str) -> &str {
    lithology_catalog()
        .into_iter()
        .find(|l| l.name_en.eq_ignore_ascii_case(name_en))
        .map(|l| l.name_zh)
        .unwrap_or_else(|| match name_en {
            "Gravel" => "砾石",
            _ => name_en,
        })
}

/// Localize an English hydrogeological plausibility warning into Chinese while preserving numeric values and well names.
pub fn localize_plausibility_warning_zh(msg: &str) -> String {
    if let Some(rest) = msg.strip_prefix("Estimated K (")
        && let Some((k_val, tail)) = rest.split_once(" m/s) is below extreme minimum (")
        && let Some((min_val, lith_tail)) = tail.split_once(" m/s) for ")
        && let Some(lith_en) = lith_tail.strip_suffix('.')
    {
        return format!(
            "反演渗透系数 K（{k_val} m/s）低于「{}」极端下限（{min_val} m/s）。",
            localize_lithology_en_to_zh(lith_en)
        );
    }
    if let Some(rest) = msg.strip_prefix("Estimated K (")
        && let Some((k_val, tail)) = rest.split_once(" m/s) exceeds extreme maximum (")
        && let Some((max_val, lith_tail)) = tail.split_once(" m/s) for ")
        && let Some(lith_en) = lith_tail.strip_suffix('.')
    {
        return format!(
            "反演渗透系数 K（{k_val} m/s）超出「{}」极端上限（{max_val} m/s）。",
            localize_lithology_en_to_zh(lith_en)
        );
    }
    if let Some(rest) = msg.strip_prefix("Advisory: K (")
        && let Some((k_val, tail)) = rest.split_once(" m/s) lies outside typical likely range (")
        && let Some((range_val, lith_tail)) = tail.split_once(" m/s) for ")
        && let Some(lith_en) = lith_tail.strip_suffix('.')
    {
        return format!(
            "提示：渗透系数 K（{k_val} m/s）位于「{}」常见区间（{range_val} m/s）之外。",
            localize_lithology_en_to_zh(lith_en)
        );
    }
    if let Some(rest) = msg.strip_prefix("Storativity S (")
        && let Some(s_val) = rest.strip_suffix(") exceeds physically plausible maximum (~0.5).")
    {
        return format!("贮水系数 S（{s_val}）超出物理合理上限（约 0.5）。");
    }
    if let Some(rest) = msg.strip_prefix("Confined storativity S (")
        && let Some(s_val) =
            rest.strip_suffix(") is unusually high (>5e-3); verify leakage or unconfined drainage.")
    {
        return format!("承压含水层贮水系数 S（{s_val}）偏高（>5e-3），请核查越流补给或潜水疏干效应。");
    }
    if let Some(rest) = msg.strip_prefix("Confined storativity S (")
        && let Some(s_val) =
            rest.strip_suffix(") is unusually low (<1e-6); verify well radial distance r and Q.")
    {
        return format!("承压含水层贮水系数 S（{s_val}）偏低（<1e-6），请核查井距 r 与抽水流量 Q。");
    }
    if let Some(rest) = msg.strip_prefix("Unconfined specific yield Sy (")
        && let Some(sy_val) = rest.strip_suffix(") falls outside typical 0.01–0.40 range.")
    {
        return format!("潜水给水度 Sy（{sy_val}）位于常见范围（0.01–0.40）之外。");
    }
    if let Some(rest) = msg.strip_prefix("Max drawdown / thickness (")
        && let Some(pct) = rest.strip_suffix("%) > 25%; consider Neuman/WTAQ unconfined model.")
    {
        return format!("最大降深与含水层厚度之比（{pct}%）> 25%，建议采用 Neuman/WTAQ 潜水模型。");
    }
    if let Some(rest) = msg.strip_prefix("Partial penetration detected (screen/b = ")
        && let Some(pct) =
            rest.strip_suffix("% < 70%); vertical flow may bias Theis/C-J fit.")
    {
        return format!(
            "检测到非完整井（滤网/含水层厚度 = {pct}% < 70%），垂向流可能影响 Theis/C-J 拟合精度。"
        );
    }
    if msg == "Bourdet derivative indicates a late-time Barrier Boundary; evaluate Image-Well Superposition." {
        return "Bourdet 导数显示晚期存在隔水边界，建议评估镜像井叠加模型。".to_owned();
    }
    if msg == "Bourdet derivative indicates a Recharge / Leaky response; evaluate Hantush-Jacob or Recharge Boundary." {
        return "Bourdet 导数显示存在补给/越流响应，建议评估 Hantush-Jacob 越流模型或定水头补给边界。"
            .to_owned();
    }
    if msg == "Bourdet derivative shows mid-time dip; consider Neuman (delayed yield) or Moench (dual-porosity)." {
        return "Bourdet 导数显示中期下凹，建议考虑 Neuman 延迟给水或 Moench 双重介质模型。"
            .to_owned();
    }
    if let Some(rest) = msg.strip_prefix("Cross-well residual bias (")
        && let Some(body) =
            rest.strip_suffix("); check heterogeneity, anisotropy, or partial penetration.")
        && let Some((left, right)) = body.split_once(" m vs ")
        && let Some(right_clean) = right.strip_suffix(" m")
    {
        return format!(
            "跨井残差存在系统偏差（{left} m 与 {right_clean} m），请检查非均质性、各向异性或非完整井效应。"
        );
    }
    if let Some(rest) = msg.strip_prefix("Cooper-Jacob condition u < 0.05 violated (max u = ")
        && let Some(u_val) = rest.strip_suffix("); adjust active late-time window.")
    {
        return format!("不满足 Cooper-Jacob 近似条件 u < 0.05（最大 u = {u_val}），请调整晚期拟合时间窗口。");
    }
    if let Some(rest) = msg.strip_prefix("Slug displacement differs by ")
        && let Some(pct) = rest.strip_suffix("% (>20%) from theoretical slug volume displacement.")
    {
        return format!("实测瞬时水位变化与理论微水柱排开体积差异达 {pct}%（>20%）。");
    }
    if msg == "Screen length is below 0.03 m (0.1 ft) minimum threshold." {
        return "滤水管长度低于最小阈值 0.03 m（0.1 ft）。".to_owned();
    }
    msg.to_owned()
}

#[cfg(test)]
mod plausibility_tests {
    use super::*;

    fn mk_row(well: &str, obs: f64, res: f64, i: usize) -> ResidualPointRow {
        ResidualPointRow {
            well_id: well.to_owned(),
            well_name: well.to_owned(),
            point_idx: i,
            time_s: (i as f64 + 1.0) * 60.0,
            obs_s_m: obs,
            calc_s_m: obs - res,
            residual_m: res,
            in_window: true,
            is_active: true,
        }
    }

    #[test]
    fn residual_bias_dual_threshold_ignores_tiny_mm_drift_and_flags_real_bias() {
        let mut small = Vec::new();
        for i in 0..8 {
            small.push(mk_row("MW-1 (25m)", 4.0, -0.0043, i));
            small.push(mk_row("MW-2 (65m)", 2.5, 0.0042, i));
        }
        assert!(detect_multi_well_residual_bias(&small).is_none());

        let mut large = Vec::new();
        for i in 0..8 {
            large.push(mk_row("MW-1 (25m)", 4.0, -0.12, i));
            large.push(mk_row("MW-2 (65m)", 2.5, 0.12, i));
        }
        let bias = detect_multi_well_residual_bias(&large).expect("expected significant bias");
        assert_eq!(bias.0, "MW-1 (25m)");
        assert_eq!(bias.2, "MW-2 (65m)");
    }

    #[test]
    fn localize_plausibility_warnings_translates_all_templates_cleanly() {
        assert_eq!(
            localize_plausibility_warning_zh(
                "Cross-well residual bias (MW-1 (25m): -0.1200 m vs MW-2 (65m): +0.1200 m); check heterogeneity, anisotropy, or partial penetration."
            ),
            "跨井残差存在系统偏差（MW-1 (25m): -0.1200 m 与 MW-2 (65m): +0.1200 m），请检查非均质性、各向异性或非完整井效应。"
        );
        assert!(localize_plausibility_warning_zh(
            "Partial penetration detected (screen/b = 45% < 70%); vertical flow may bias Theis/C-J fit."
        ).contains("非完整井"));
        assert!(localize_plausibility_warning_zh(
            "Cooper-Jacob condition u < 0.05 violated (max u = 0.082); adjust active late-time window."
        ).contains("Cooper-Jacob"));
        assert!(localize_plausibility_warning_zh(
            "Bourdet derivative indicates a late-time Barrier Boundary; evaluate Image-Well Superposition."
        ).contains("隔水边界"));
        assert!(localize_plausibility_warning_zh(
            "Estimated K (1.20e-7 m/s) is below extreme minimum (3.53e-6 m/s) for Medium Sand."
        ).contains("中砂"));
        assert!(localize_plausibility_warning_zh(
            "Slug displacement differs by 26.4% (>20%) from theoretical slug volume displacement."
        ).contains("26.4%"));
        assert!(localize_plausibility_warning_zh(
            "Screen length is below 0.03 m (0.1 ft) minimum threshold."
        ).contains("0.03 m"));
    }

    #[test]
    fn report_sections_defaults_all_enabled() {
        let meta = ProjectMetadata::default();
        assert!(meta.report_sections.include_well_inventory);
        assert!(meta.report_sections.include_pumping_results);
        assert!(meta.report_sections.include_diagnostic_figure);
        assert!(meta.report_sections.include_slug_lugeon);
        assert!(meta.report_sections.include_qa_check);
        assert!(meta.report_sections.include_signoff);
    }

    #[test]
    fn slug_point_exclusion_changes_fitted_k() {
        let well = Well {
            id: "w1".into(),
            name: "MW-1".into(),
            role: WellRole::SlugWell,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 50.0,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 8.0,
            screen_bottom_depth_m: 14.0,
            static_water_depth_m: 4.0,
            aquifer_top_depth_m: 4.0,
            aquifer_thickness_m: 15.0,
        };
        let mut st = SlugTestData {
            id: "st1".into(),
            name: "Slug".into(),
            well_id: "w1".into(),
            slug_volume_m3: 0.005,
            static_water_depth_m: 4.0,
            initial_displacement_y0_m: 0.6,
            aquifer_thickness_m: 15.0,
            measurements: vec![
                TimeLevelSample { time_s: 0.0, value_m: 0.60 },
                TimeLevelSample { time_s: 5.0, value_m: 0.45 },
                TimeLevelSample { time_s: 10.0, value_m: 0.34 },
                TimeLevelSample { time_s: 15.0, value_m: 0.25 },
                TimeLevelSample { time_s: 20.0, value_m: 0.58 }, // outlier spike
                TimeLevelSample { time_s: 30.0, value_m: 0.11 },
            ],
            analyses: vec![SlugAnalysis {
                id: "sa1".into(),
                name: "BR".into(),
                method: SlugMethod::BouwerRice,
                hvorslev_geom: HvorslevIntakeGeometry::WellScreenLong,
                k_ms: 1e-5,
                storativity: 1e-4,
                kz_over_kr: 1.0,
                skin: 0.0,
                gamma_per_s: 0.0,
                omega_rad_s: 0.0,
                hvorslev_fit: None,
                bouwer_rice_fit: None,
                vdk_result: None,
                quality_report: None,
                fit_summary: None,
                warnings: Vec::new(),
                window_t_min_s: None,
                window_t_max_s: None,
                excluded_indices: Vec::new(),
            }],
        };
        st.evaluate_analysis(0, &[well.clone()], "Fine Sand", true);
        let k_with_outlier = st.analyses[0].k_ms;
        let r2_with_outlier = st.analyses[0].bouwer_rice_fit.as_ref().unwrap().r_squared;

        st.analyses[0].toggle_point_exclusion(4);
        assert!(st.analyses[0].is_point_excluded(4));
        st.evaluate_analysis(0, &[well], "Fine Sand", true);
        let k_clean = st.analyses[0].k_ms;
        let r2_clean = st.analyses[0].bouwer_rice_fit.as_ref().unwrap().r_squared;

        assert!((k_clean - k_with_outlier).abs() > 1e-9);
        assert!(r2_clean > r2_with_outlier);
    }
}
