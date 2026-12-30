#![forbid(unsafe_code)]

use aquifer_core::preprocess::{BarometricSample, LevelMeasurementMode, TimeLevelSample};
use aquifer_core::project::{
    AquiferKind, AquiferProject, DischargeStep, LugeonTestData, PredictionScenario,
    ProjectMetadata, PumpingAnalysis, PumpingMethod, PumpingParameters, PumpingTestData,
    SlugAnalysis, SlugMethod, SlugTestData, Well, WellRole, WellTimeSeries,
};
use aquifer_math::lugeon::LugeonStageInput;
use aquifer_math::pumping::{
    LinearBoundary2D, LinearBoundaryKind, ObservationWellType, PumpingWellSchedule,
    WtaqUnconfinedParams, hantush_jacob_drawdown, superpose_drawdown, theis_drawdown,
    theis_recovery_drawdown, wtaq_unconfined_drawdown,
};
use aquifer_math::slug::{HvorslevIntakeGeometry, bouwer_rice_predict, van_der_kamp_predict};
use aquifer_units::{PASCALS_PER_M_H2O, UnitConfig, UnitPreset};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SampleKind {
    ConfinedTheisMultiWell,
    LeakyHantushJacob,
    UnconfinedNeumanWtaq,
    StepDrawdown,
    SlugBouwerRiceHvorslev,
    SlugOscillatoryVanDerKamp,
    LugeonPacker5Stage,
    MultiWellBoundaryInterference,
}

impl SampleKind {
    pub const ALL: &'static [Self] = &[
        Self::ConfinedTheisMultiWell,
        Self::LeakyHantushJacob,
        Self::UnconfinedNeumanWtaq,
        Self::StepDrawdown,
        Self::SlugBouwerRiceHvorslev,
        Self::SlugOscillatoryVanDerKamp,
        Self::LugeonPacker5Stage,
        Self::MultiWellBoundaryInterference,
    ];

    pub fn title_en(self) -> &'static str {
        match self {
            Self::ConfinedTheisMultiWell => "Confined Multi-Well Pumping + Recovery (Theis / Cooper-Jacob)",
            Self::LeakyHantushJacob => "Leaky Confined Aquifer (Hantush-Jacob)",
            Self::UnconfinedNeumanWtaq => "Unconfined Delayed Yield (Neuman / USGS WTAQ)",
            Self::StepDrawdown => "4-Step Well Performance (Hantush-Bierschenk)",
            Self::SlugBouwerRiceHvorslev => "Unconfined Slug Test (Bouwer-Rice / Hvorslev)",
            Self::SlugOscillatoryVanDerKamp => "High-K Oscillatory Slug Test (van der Kamp)",
            Self::LugeonPacker5Stage => "5-Stage Lugeon Rock Packer Test",
            Self::MultiWellBoundaryInterference => "Multi-Well Interference & Image Boundaries",
        }
    }

    pub fn title_zh(self) -> &'static str {
        match self {
            Self::ConfinedTheisMultiWell => "承压含水层多孔抽水与恢复试验 (Theis / Cooper-Jacob)",
            Self::LeakyHantushJacob => "越流承压含水层抽水试验 (Hantush-Jacob)",
            Self::UnconfinedNeumanWtaq => "潜水含水层延迟给水试验 (Neuman / USGS WTAQ)",
            Self::StepDrawdown => "阶梯降深抽水井损试验 (Hantush-Bierschenk)",
            Self::SlugBouwerRiceHvorslev => "潜水含水层微水试验 (Bouwer-Rice / Hvorslev)",
            Self::SlugOscillatoryVanDerKamp => "高渗透振荡微水试验 (van der Kamp)",
            Self::LugeonPacker5Stage => "五阶段岩石压水吕荣试验 (Lugeon)",
            Self::MultiWellBoundaryInterference => "多井干扰与断层/补给边界预测",
        }
    }
}

pub fn build_sample_project(kind: SampleKind) -> AquiferProject {
    match kind {
        SampleKind::ConfinedTheisMultiWell => sample_confined_theis(),
        SampleKind::LeakyHantushJacob => sample_leaky_hantush(),
        SampleKind::UnconfinedNeumanWtaq => sample_unconfined_wtaq(),
        SampleKind::StepDrawdown => sample_step_drawdown(),
        SampleKind::SlugBouwerRiceHvorslev => sample_slug_bouwer_rice(),
        SampleKind::SlugOscillatoryVanDerKamp => sample_slug_oscillatory(),
        SampleKind::LugeonPacker5Stage => sample_lugeon(),
        SampleKind::MultiWellBoundaryInterference => sample_multi_well_boundaries(),
    }
}

fn log_times(start_s: f64, end_s: f64, n: usize) -> Vec<f64> {
    let l0 = start_s.ln();
    let l1 = end_s.ln();
    (0..n)
        .map(|i| (l0 + (i as f64 / ((n - 1).max(1) as f64)) * (l1 - l0)).exp())
        .collect()
}

fn sample_confined_theis() -> AquiferProject {
    let q_true = 1200.0 / 86_400.0; // 1200 m3/d
    let t_true = 350.0 / 86_400.0;  // 350 m2/d
    let s_true = 2.5e-4;
    let b = 22.0;

    let wells = vec![
        Well {
            id: "pw1".into(),
            name: "PW-1".into(),
            role: WellRole::Pumping,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 120.0,
            casing_radius_m: 0.15,
            borehole_radius_m: 0.20,
            screen_top_depth_m: 18.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 8.5,
            aquifer_top_depth_m: 18.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "mw1".into(),
            name: "MW-1 (25m)".into(),
            role: WellRole::Observation,
            x_m: 25.0,
            y_m: 0.0,
            ground_elevation_m: 120.2,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 18.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 8.7,
            aquifer_top_depth_m: 18.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "mw2".into(),
            name: "MW-2 (65m)".into(),
            role: WellRole::Observation,
            x_m: 45.0,
            y_m: 46.9,
            ground_elevation_m: 119.8,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 18.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 8.3,
            aquifer_top_depth_m: 18.0,
            aquifer_thickness_m: b,
        },
    ];

    let times = log_times(15.0, 86_400.0, 26);
    let rec_times = log_times(15.0, 28_800.0, 20);

    // Include slight barometric fluctuation and regional trend in MW-1 raw data to showcase preprocessing!
    let mut baro_samples = Vec::new();
    let mut pre_times = vec![-7200.0, -5400.0, -3600.0, -1800.0, 0.0];
    pre_times.extend(times.iter().copied());
    for &t in &pre_times {
        let p_pa = 101_325.0 + 450.0 * (t / 14_400.0).sin();
        baro_samples.push(BarometricSample {
            time_s: t,
            pressure_pa: p_pa,
        });
    }

    let make_series = |well: &Well, with_noise: bool| -> WellTimeSeries {
        let r = well.radial_distance_to(&wells[0]).max(0.2);
        let be = 0.45;
        let trend_slope = 2.0e-6; // m/s subtle drift
        let raw_samples: Vec<TimeLevelSample> = pre_times
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let s_hyd = if t > 0.0 {
                    theis_drawdown(q_true, t_true, s_true, r, t)
                } else {
                    0.0
                };
                let baro_eff = if with_noise {
                    be * ((baro_samples[i].pressure_pa - 101_325.0) / PASCALS_PER_M_H2O)
                        + trend_slope * t
                } else {
                    0.0
                };
                TimeLevelSample {
                    time_s: t,
                    value_m: well.static_water_depth_m + s_hyd + baro_eff,
                }
            })
            .collect();
        let recovery_series: Vec<(f64, f64)> = rec_times
            .iter()
            .map(|&tp| (tp, theis_recovery_drawdown(q_true, t_true, s_true, r, 86_400.0, tp)))
            .collect();

        let mut ts = WellTimeSeries {
            well_id: well.id.clone(),
            mode: LevelMeasurementMode::DepthToWater,
            static_level_m: well.static_water_depth_m,
            raw_samples,
            barometric_samples: if with_noise { baro_samples.clone() } else { Vec::new() },
            apply_barometric: with_noise,
            barometric_efficiency: if with_noise { be } else { 0.0 },
            apply_trend: with_noise,
            trend_slope_m_per_s: if with_noise { trend_slope } else { 0.0 },
            drawdown_series: Vec::new(),
            recovery_series,
        };
        ts.recompute_processed(0.0);
        ts
    };

    let mut pt = PumpingTestData {
        id: "pt1".into(),
        name: "Constant-Rate Pumping Test #1".into(),
        pumping_well_id: "pw1".into(),
        extra_pumping_wells: Vec::new(),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: b,
        pumping_duration_s: 86_400.0,
        discharge_schedule: vec![DischargeStep {
            start_time_s: 0.0,
            rate_m3s: q_true,
        }],
        series: vec![make_series(&wells[1], true), make_series(&wells[2], false)],
        analyses: vec![
            PumpingAnalysis {
                id: "an_theis".into(),
                name: "Theis Curve Match".into(),
                method: PumpingMethod::Theis,
                target_well_ids: vec!["mw1".into(), "mw2".into()],
                params: PumpingParameters {
                    transmissivity_m2s: 200.0 / 86_400.0,
                    storativity: 5e-4,
                    ..PumpingParameters::default()
                },
                last_fit: None,
                last_cooper_jacob: None,
                last_distance_fit: None,
                last_recovery_fit: None,
                last_step_result: None,
                last_diagnostics: Vec::new(),
                warnings: Vec::new(),
            },
            PumpingAnalysis {
                id: "an_cj".into(),
                name: "Cooper-Jacob Straight Line".into(),
                method: PumpingMethod::CooperJacobTime,
                target_well_ids: vec!["mw1".into()],
                params: PumpingParameters {
                    window_t_min_s: Some(600.0),
                    ..PumpingParameters::default()
                },
                last_fit: None,
                last_cooper_jacob: None,
                last_distance_fit: None,
                last_recovery_fit: None,
                last_step_result: None,
                last_diagnostics: Vec::new(),
                warnings: Vec::new(),
            },
            PumpingAnalysis {
                id: "an_rec".into(),
                name: "Theis Recovery".into(),
                method: PumpingMethod::TheisRecovery,
                target_well_ids: vec!["mw1".into()],
                params: PumpingParameters::default(),
                last_fit: None,
                last_cooper_jacob: None,
                last_distance_fit: None,
                last_recovery_fit: None,
                last_step_result: None,
                last_diagnostics: Vec::new(),
                warnings: Vec::new(),
            },
        ],
    };

    pt.evaluate_analysis(0, &wells, &[], "Medium Sand", true);
    pt.evaluate_analysis(1, &wells, &[], "Medium Sand", true);
    pt.evaluate_analysis(2, &wells, &[], "Medium Sand", true);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Confined Alluvial Pumping Test".into(),
            site_name: "North Valley Wellfield".into(),
            lithology: "Medium Sand".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: vec![pt],
        slug_tests: Vec::new(),
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_leaky_hantush() -> AquiferProject {
    let q = 1800.0 / 86_400.0;
    let t_true = 420.0 / 86_400.0;
    let s_true = 3.0e-4;
    let b_leak_true = 140.0;
    let b = 25.0;

    let wells = vec![
        Well {
            id: "pw1".into(),
            name: "PW-Leaky".into(),
            role: WellRole::Pumping,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 50.0,
            casing_radius_m: 0.15,
            borehole_radius_m: 0.20,
            screen_top_depth_m: 20.0,
            screen_bottom_depth_m: 45.0,
            static_water_depth_m: 5.0,
            aquifer_top_depth_m: 20.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "ob1".into(),
            name: "OB-1 (30m)".into(),
            role: WellRole::Observation,
            x_m: 30.0,
            y_m: 0.0,
            ground_elevation_m: 50.0,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 20.0,
            screen_bottom_depth_m: 45.0,
            static_water_depth_m: 5.0,
            aquifer_top_depth_m: 20.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "ob2".into(),
            name: "OB-2 (90m)".into(),
            role: WellRole::Observation,
            x_m: 90.0,
            y_m: 0.0,
            ground_elevation_m: 50.0,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 20.0,
            screen_bottom_depth_m: 45.0,
            static_water_depth_m: 5.0,
            aquifer_top_depth_m: 20.0,
            aquifer_thickness_m: b,
        },
    ];

    let times = log_times(10.0, 43_200.0, 24);
    let series = wells[1..]
        .iter()
        .map(|w| {
            let r = w.radial_distance_to(&wells[0]);
            let raw_samples = times
                .iter()
                .map(|&t| TimeLevelSample {
                    time_s: t,
                    value_m: hantush_jacob_drawdown(q, t_true, s_true, b_leak_true, r, t),
                })
                .collect();
            let mut ts = WellTimeSeries {
                well_id: w.id.clone(),
                mode: LevelMeasurementMode::Drawdown,
                static_level_m: 0.0,
                raw_samples,
                barometric_samples: Vec::new(),
                apply_barometric: false,
                barometric_efficiency: 0.0,
                apply_trend: false,
                trend_slope_m_per_s: 0.0,
                drawdown_series: Vec::new(),
                recovery_series: Vec::new(),
            };
            ts.recompute_processed(0.0);
            ts
        })
        .collect();

    let mut pt = PumpingTestData {
        id: "pt_leaky".into(),
        name: "Leaky Aquifer Test (Hantush-Jacob)".into(),
        pumping_well_id: "pw1".into(),
        extra_pumping_wells: Vec::new(),
        aquifer_kind: AquiferKind::LeakyConfined,
        aquifer_thickness_m: b,
        pumping_duration_s: 43_200.0,
        discharge_schedule: vec![DischargeStep {
            start_time_s: 0.0,
            rate_m3s: q,
        }],
        series,
        analyses: vec![PumpingAnalysis {
            id: "an_hj".into(),
            name: "Hantush-Jacob Leaky Fit".into(),
            method: PumpingMethod::HantushJacobLeaky,
            target_well_ids: vec!["ob1".into(), "ob2".into()],
            params: PumpingParameters {
                transmissivity_m2s: 200.0 / 86_400.0,
                storativity: 1e-4,
                leakage_b_m: 80.0,
                ..PumpingParameters::default()
            },
            last_fit: None,
            last_cooper_jacob: None,
            last_distance_fit: None,
            last_recovery_fit: None,
            last_step_result: None,
            last_diagnostics: Vec::new(),
            warnings: Vec::new(),
        }],
    };
    pt.evaluate_analysis(0, &wells, &[], "Medium Sand", true);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Leaky Aquitard Pumping Test".into(),
            site_name: "Vekol Valley Reference".into(),
            lithology: "Medium Sand".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: vec![pt],
        slug_tests: Vec::new(),
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_unconfined_wtaq() -> AquiferProject {
    // Directly based on USGS WTAQ Sample Problem 2 (inp.sp2.txt & out.sp2)
    let wtaq_p = WtaqUnconfinedParams {
        q_m3s: 2.0e-3,
        kr_ms: 1.0e-4,
        kz_ms: 0.5e-4,
        ss_per_m: 2.0e-5,
        sy: 0.20,
        b_m: 10.0,
        is_unconfined: true,
        r_well_m: 0.1,
        r_casing_m: 0.1,
        skin: 0.0,
        z_pump_top_m: 5.0,
        z_pump_bottom_m: 10.0,
        obs_type: ObservationWellType::Piezometer,
        z_obs_top_m: 7.5,
        z_obs_bottom_m: 7.5,
        z_piez_depth_m: 7.5,
    };
    let wells = vec![
        Well {
            id: "pw1".into(),
            name: "PW-WTAQ".into(),
            role: WellRole::Pumping,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 30.0,
            casing_radius_m: 0.1,
            borehole_radius_m: 0.1,
            screen_top_depth_m: 7.0,
            screen_bottom_depth_m: 12.0,
            static_water_depth_m: 2.0,
            aquifer_top_depth_m: 2.0,
            aquifer_thickness_m: 10.0,
        },
        Well {
            id: "pd1".into(),
            name: "PD-1 (3.16m)".into(),
            role: WellRole::Piezometer,
            x_m: 3.16,
            y_m: 0.0,
            ground_elevation_m: 30.0,
            casing_radius_m: 0.03,
            borehole_radius_m: 0.05,
            screen_top_depth_m: 9.5,
            screen_bottom_depth_m: 9.5,
            static_water_depth_m: 2.0,
            aquifer_top_depth_m: 2.0,
            aquifer_thickness_m: 10.0,
        },
    ];
    let times = [
        9.28, 20.0, 43.1, 92.8, 200.0, 431.0, 928.0, 2000.0, 4310.0, 9280.0, 20_000.0, 43_100.0,
        92_800.0, 200_000.0,
    ];
    let raw_samples = times
        .iter()
        .map(|&t| TimeLevelSample {
            time_s: t,
            value_m: wtaq_unconfined_drawdown(&wtaq_p, 3.16, t),
        })
        .collect();
    let mut ts = WellTimeSeries {
        well_id: "pd1".into(),
        mode: LevelMeasurementMode::Drawdown,
        static_level_m: 0.0,
        raw_samples,
        barometric_samples: Vec::new(),
        apply_barometric: false,
        barometric_efficiency: 0.0,
        apply_trend: false,
        trend_slope_m_per_s: 0.0,
        drawdown_series: Vec::new(),
        recovery_series: Vec::new(),
    };
    ts.recompute_processed(0.0);

    let mut pt = PumpingTestData {
        id: "pt_unc".into(),
        name: "Water-Table Delayed Yield Test".into(),
        pumping_well_id: "pw1".into(),
        extra_pumping_wells: Vec::new(),
        aquifer_kind: AquiferKind::Unconfined,
        aquifer_thickness_m: 10.0,
        pumping_duration_s: 200_000.0,
        discharge_schedule: vec![DischargeStep {
            start_time_s: 0.0,
            rate_m3s: 2.0e-3,
        }],
        series: vec![ts],
        analyses: vec![PumpingAnalysis {
            id: "an_wtaq".into(),
            name: "Neuman / Moench WTAQ Delayed Yield".into(),
            method: PumpingMethod::NeumanWtaqUnconfined,
            target_well_ids: vec!["pd1".into()],
            params: PumpingParameters {
                transmissivity_m2s: 1.0e-3,
                storativity: 2.0e-4,
                specific_yield: 0.20,
                anisotropy_kz_kr: 0.5,
                ..PumpingParameters::default()
            },
            last_fit: None,
            last_cooper_jacob: None,
            last_distance_fit: None,
            last_recovery_fit: None,
            last_step_result: None,
            last_diagnostics: Vec::new(),
            warnings: Vec::new(),
        }],
    };
    pt.evaluate_analysis(0, &wells, &[], "Medium Sand", false);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Unconfined Water-Table Test (USGS WTAQ)".into(),
            site_name: "USGS Sample Problem 2".into(),
            lithology: "Medium Sand".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: vec![pt],
        slug_tests: Vec::new(),
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_step_drawdown() -> AquiferProject {
    let wells = vec![Well {
        id: "pw1".into(),
        name: "PW-Step".into(),
        role: WellRole::Pumping,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 100.0,
        casing_radius_m: 0.15,
        borehole_radius_m: 0.20,
        screen_top_depth_m: 15.0,
        screen_bottom_depth_m: 45.0,
        static_water_depth_m: 10.0,
        aquifer_top_depth_m: 15.0,
        aquifer_thickness_m: 30.0,
    }];
    // 4 steps: 400, 800, 1200, 1600 m3/d, each 120 min
    let steps = vec![
        DischargeStep { start_time_s: 0.0, rate_m3s: 400.0 / 86_400.0 },
        DischargeStep { start_time_s: 7200.0, rate_m3s: 800.0 / 86_400.0 },
        DischargeStep { start_time_s: 14_400.0, rate_m3s: 1200.0 / 86_400.0 },
        DischargeStep { start_time_s: 21_600.0, rate_m3s: 1600.0 / 86_400.0 },
    ];
    let b_loss = 260.0; // s/m^2
    let c_loss = 18_000.0; // s^2/m^5
    let mut raw_samples = Vec::new();
    for (idx, st) in steps.iter().enumerate() {
        let t_end = (idx as f64 + 1.0) * 7200.0;
        for frac in [0.1, 0.25, 0.5, 0.75, 1.0] {
            let t = st.start_time_s + frac * 7200.0;
            let q = st.rate_m3s;
            let s_steady = b_loss * q + c_loss * q * q;
            let transient = s_steady * (1.0 - 0.12 * (-frac * 4.0).exp());
            raw_samples.push(TimeLevelSample {
                time_s: t.min(t_end),
                value_m: transient,
            });
        }
    }
    let mut ts = WellTimeSeries {
        well_id: "pw1".into(),
        mode: LevelMeasurementMode::Drawdown,
        static_level_m: 0.0,
        raw_samples,
        barometric_samples: Vec::new(),
        apply_barometric: false,
        barometric_efficiency: 0.0,
        apply_trend: false,
        trend_slope_m_per_s: 0.0,
        drawdown_series: Vec::new(),
        recovery_series: Vec::new(),
    };
    ts.recompute_processed(0.0);

    let mut pt = PumpingTestData {
        id: "pt_step".into(),
        name: "4-Step Drawdown Test".into(),
        pumping_well_id: "pw1".into(),
        extra_pumping_wells: Vec::new(),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: 30.0,
        pumping_duration_s: 28_800.0,
        discharge_schedule: steps,
        series: vec![ts],
        analyses: vec![PumpingAnalysis {
            id: "an_step".into(),
            name: "Hantush-Bierschenk Step Loss".into(),
            method: PumpingMethod::StepDrawdown,
            target_well_ids: vec!["pw1".into()],
            params: PumpingParameters {
                transmissivity_m2s: 320.0 / 86_400.0,
                storativity: 3e-4,
                ..PumpingParameters::default()
            },
            last_fit: None,
            last_cooper_jacob: None,
            last_distance_fit: None,
            last_recovery_fit: None,
            last_step_result: None,
            last_diagnostics: Vec::new(),
            warnings: Vec::new(),
        }],
    };
    pt.evaluate_analysis(0, &wells, &[], "Medium Sand", false);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Step-Drawdown Well Efficiency Test".into(),
            site_name: "Production Well PW-Step".into(),
            lithology: "Medium Sand".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: vec![pt],
        slug_tests: Vec::new(),
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_slug_bouwer_rice() -> AquiferProject {
    let rc = 0.025;
    let rw = 0.075;
    let le = 3.0;
    let lw = 7.0;
    let h_sat = 12.0;
    let k_true = 3.5e-5;
    let y0 = 0.85;
    let wells = vec![Well {
        id: "sw1".into(),
        name: "MW-Slug1".into(),
        role: WellRole::SlugWell,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 45.0,
        casing_radius_m: rc,
        borehole_radius_m: rw,
        screen_top_depth_m: 9.0,
        screen_bottom_depth_m: 12.0,
        static_water_depth_m: 5.0,
        aquifer_top_depth_m: 5.0,
        aquifer_thickness_m: h_sat,
    }];
    let measurements: Vec<TimeLevelSample> = (0..18)
        .map(|i| {
            let t = (i as f64) * 4.0;
            TimeLevelSample {
                time_s: t,
                value_m: y0 * bouwer_rice_predict(k_true, rc, rw, lw, le, h_sat, t),
            }
        })
        .collect();
    let mut slug = SlugTestData {
        id: "st1".into(),
        name: "Slug Test #1 (Falling Head)".into(),
        well_id: "sw1".into(),
        slug_volume_m3: std::f64::consts::PI * rc * rc * y0,
        static_water_depth_m: 5.0,
        initial_displacement_y0_m: y0,
        aquifer_thickness_m: h_sat,
        measurements,
        analyses: vec![
            SlugAnalysis {
                id: "sa_br".into(),
                name: "Bouwer & Rice (1976)".into(),
                method: SlugMethod::BouwerRice,
                hvorslev_geom: HvorslevIntakeGeometry::WellScreenLong,
                k_ms: 1e-5,
                storativity: 1e-4,
                kz_over_kr: 1.0,
                skin: 0.0,
                gamma_per_s: 0.05,
                omega_rad_s: 0.2,
                hvorslev_fit: None,
                bouwer_rice_fit: None,
                vdk_result: None,
                quality_report: None,
                fit_summary: None,
                warnings: Vec::new(),
                window_t_min_s: None,
                window_t_max_s: None,
                excluded_indices: Vec::new(),
            },
            SlugAnalysis {
                id: "sa_hv".into(),
                name: "Hvorslev (1951)".into(),
                method: SlugMethod::Hvorslev,
                hvorslev_geom: HvorslevIntakeGeometry::WellScreenLong,
                k_ms: 1e-5,
                storativity: 1e-4,
                kz_over_kr: 1.0,
                skin: 0.0,
                gamma_per_s: 0.05,
                omega_rad_s: 0.2,
                hvorslev_fit: None,
                bouwer_rice_fit: None,
                vdk_result: None,
                quality_report: None,
                fit_summary: None,
                warnings: Vec::new(),
                window_t_min_s: None,
                window_t_max_s: None,
                excluded_indices: Vec::new(),
            },
        ],
    };
    slug.evaluate_analysis(0, &wells, "Fine Sand", true);
    slug.evaluate_analysis(1, &wells, "Fine Sand", true);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Unconfined Monitoring Well Slug Test".into(),
            site_name: "Monitoring Well MW-Slug1".into(),
            lithology: "Fine Sand".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: Vec::new(),
        slug_tests: vec![slug],
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_slug_oscillatory() -> AquiferProject {
    let rc_m = (1.25 * 0.5) * 0.0254;
    let gamma = 0.0279777;
    let omega = 0.1939255;
    let y0 = 1.67 * 0.3048;
    let wells = vec![Well {
        id: "cocoa".into(),
        name: "Cocoa C Zone 3".into(),
        role: WellRole::SlugWell,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 15.0,
        casing_radius_m: rc_m,
        borehole_radius_m: rc_m,
        screen_top_depth_m: 1218.0 * 0.3048,
        screen_bottom_depth_m: 1224.0 * 0.3048,
        static_water_depth_m: 10.02 * 0.3048,
        aquifer_top_depth_m: 1218.0 * 0.3048,
        aquifer_thickness_m: 6.0 * 0.3048,
    }];
    let measurements: Vec<TimeLevelSample> = (0..100)
        .map(|i| {
            let t = i as f64;
            TimeLevelSample {
                time_s: t,
                value_m: y0 * van_der_kamp_predict(gamma, omega, t),
            }
        })
        .collect();
    let mut slug = SlugTestData {
        id: "st_osc".into(),
        name: "Underdamped Oscillatory Slug (van der Kamp)".into(),
        well_id: "cocoa".into(),
        slug_volume_m3: std::f64::consts::PI * rc_m * rc_m * y0,
        static_water_depth_m: 10.02 * 0.3048,
        initial_displacement_y0_m: y0,
        aquifer_thickness_m: 6.0 * 0.3048,
        measurements,
        analyses: vec![SlugAnalysis {
            id: "sa_vdk".into(),
            name: "van der Kamp Oscillatory Fit".into(),
            method: SlugMethod::VanDerKampOscillatory,
            hvorslev_geom: HvorslevIntakeGeometry::WellScreenLong,
            k_ms: 1e-4,
            storativity: 1e-5,
            kz_over_kr: 1.0,
            skin: 0.0,
            gamma_per_s: 0.02,
            omega_rad_s: 0.18,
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
    slug.evaluate_analysis(0, &wells, "Karst Limestone", true);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Cocoa C Zone 3 Oscillatory Slug (USGS)".into(),
            site_name: "Karst Test Interval".into(),
            lithology: "Karst Limestone".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::UsCustomary),
        wells,
        boundaries: Vec::new(),
        pumping_tests: Vec::new(),
        slug_tests: vec![slug],
        lugeon_tests: Vec::new(),
        predictions: Vec::new(),
    }
}

fn sample_lugeon() -> AquiferProject {
    let wells = vec![Well {
        id: "bh1".into(),
        name: "BH-Rock-01".into(),
        role: WellRole::PackerBorehole,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 250.0,
        casing_radius_m: 0.038,
        borehole_radius_m: 0.038,
        screen_top_depth_m: 30.0,
        screen_bottom_depth_m: 35.0,
        static_water_depth_m: 6.0,
        aquifer_top_depth_m: 30.0,
        aquifer_thickness_m: 5.0,
    }];
    // 5-stage ascending/descending pressure with reversible fracture dilation at peak 1.0 MPa
    let stages = vec![
        LugeonStageInput {
            stage_index: 1,
            gauge_pressure_pa: 0.25e6,
            water_column_head_m: 6.0,
            friction_loss_pa: 5_000.0,
            flow_rate_m3s: 12.5 / 60_000.0,
        },
        LugeonStageInput {
            stage_index: 2,
            gauge_pressure_pa: 0.50e6,
            water_column_head_m: 6.0,
            friction_loss_pa: 12_000.0,
            flow_rate_m3s: 28.0 / 60_000.0,
        },
        LugeonStageInput {
            stage_index: 3,
            gauge_pressure_pa: 1.00e6,
            water_column_head_m: 6.0,
            friction_loss_pa: 28_000.0,
            flow_rate_m3s: 115.0 / 60_000.0,
        },
        LugeonStageInput {
            stage_index: 4,
            gauge_pressure_pa: 0.50e6,
            water_column_head_m: 6.0,
            friction_loss_pa: 12_000.0,
            flow_rate_m3s: 29.0 / 60_000.0,
        },
        LugeonStageInput {
            stage_index: 5,
            gauge_pressure_pa: 0.25e6,
            water_column_head_m: 6.0,
            friction_loss_pa: 5_000.0,
            flow_rate_m3s: 13.0 / 60_000.0,
        },
    ];
    let mut lt = LugeonTestData {
        id: "lug1".into(),
        name: "Packer Test Interval 30–35 m".into(),
        borehole_id: "bh1".into(),
        interval_top_m: 30.0,
        interval_bottom_m: 35.0,
        stages,
        result: None,
    };
    lt.evaluate();

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Fractured Rock Lugeon Packer Test".into(),
            site_name: "Dam Foundation Borehole BH-Rock-01".into(),
            lithology: "Fractured Igneous / Metamorphic".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries: Vec::new(),
        pumping_tests: Vec::new(),
        slug_tests: Vec::new(),
        lugeon_tests: vec![lt],
        predictions: Vec::new(),
    }
}

fn sample_multi_well_boundaries() -> AquiferProject {
    let t_true = 400.0 / 86_400.0;
    let s_true = 3.5e-4;
    let q1 = 1500.0 / 86_400.0;
    let q2 = 900.0 / 86_400.0;
    let b = 28.0;

    let wells = vec![
        Well {
            id: "pw1".into(),
            name: "PW-North".into(),
            role: WellRole::Pumping,
            x_m: -35.0,
            y_m: 25.0,
            ground_elevation_m: 95.0,
            casing_radius_m: 0.15,
            borehole_radius_m: 0.2,
            screen_top_depth_m: 12.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 6.0,
            aquifer_top_depth_m: 12.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "pw2".into(),
            name: "PW-South".into(),
            role: WellRole::Pumping,
            x_m: 30.0,
            y_m: -30.0,
            ground_elevation_m: 94.5,
            casing_radius_m: 0.15,
            borehole_radius_m: 0.2,
            screen_top_depth_m: 12.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 6.0,
            aquifer_top_depth_m: 12.0,
            aquifer_thickness_m: b,
        },
        Well {
            id: "mw1".into(),
            name: "MW-Center".into(),
            role: WellRole::Observation,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 94.8,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.08,
            screen_top_depth_m: 12.0,
            screen_bottom_depth_m: 40.0,
            static_water_depth_m: 6.0,
            aquifer_top_depth_m: 12.0,
            aquifer_thickness_m: b,
        },
    ];

    let boundaries = vec![
        LinearBoundary2D {
            name: "West Fault (No-Flow Barrier)".into(),
            kind: LinearBoundaryKind::BarrierNoFlow,
            x1_m: -110.0,
            y1_m: -140.0,
            x2_m: -110.0,
            y2_m: 140.0,
        },
        LinearBoundary2D {
            name: "East River (Constant-Head Recharge)".into(),
            kind: LinearBoundaryKind::RechargeConstantHead,
            x1_m: 100.0,
            y1_m: -140.0,
            x2_m: 100.0,
            y2_m: 140.0,
        },
    ];

    let schedules = vec![
        PumpingWellSchedule {
            x_m: -35.0,
            y_m: 25.0,
            r_well_m: 0.2,
            rates: vec![(0.0, q1)],
        },
        PumpingWellSchedule {
            x_m: 30.0,
            y_m: -30.0,
            r_well_m: 0.2,
            rates: vec![(0.0, q2)],
        },
    ];

    let times = log_times(30.0, 86_400.0, 22);
    let raw_samples = times
        .iter()
        .map(|&t| TimeLevelSample {
            time_s: t,
            value_m: superpose_drawdown(&schedules, &boundaries, t_true, s_true, None, 0.0, 0.0, t),
        })
        .collect();
    let mut ts = WellTimeSeries {
        well_id: "mw1".into(),
        mode: LevelMeasurementMode::Drawdown,
        static_level_m: 0.0,
        raw_samples,
        barometric_samples: Vec::new(),
        apply_barometric: false,
        barometric_efficiency: 0.0,
        apply_trend: false,
        trend_slope_m_per_s: 0.0,
        drawdown_series: Vec::new(),
        recovery_series: Vec::new(),
    };
    ts.recompute_processed(0.0);

    let mut pt = PumpingTestData {
        id: "pt_multi".into(),
        name: "Multi-Well Boundary Interference Test".into(),
        pumping_well_id: "pw1".into(),
        extra_pumping_wells: vec![(
            "pw2".into(),
            vec![DischargeStep {
                start_time_s: 0.0,
                rate_m3s: q2,
            }],
        )],
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: b,
        pumping_duration_s: 86_400.0,
        discharge_schedule: vec![DischargeStep {
            start_time_s: 0.0,
            rate_m3s: q1,
        }],
        series: vec![ts],
        analyses: vec![PumpingAnalysis {
            id: "an_super".into(),
            name: "Superposition + Image Boundaries".into(),
            method: PumpingMethod::MultiWellBoundarySuperposition,
            target_well_ids: vec!["mw1".into()],
            params: PumpingParameters {
                transmissivity_m2s: 250.0 / 86_400.0,
                storativity: 5e-4,
                ..PumpingParameters::default()
            },
            last_fit: None,
            last_cooper_jacob: None,
            last_distance_fit: None,
            last_recovery_fit: None,
            last_step_result: None,
            last_diagnostics: Vec::new(),
            warnings: Vec::new(),
        }],
    };
    pt.evaluate_analysis(0, &wells, &boundaries, "Sand & Gravel Mix", true);

    AquiferProject {
        metadata: ProjectMetadata {
            name: "Wellfield Interference & Boundary Site".into(),
            site_name: "River-Fault Corridor".into(),
            lithology: "Sand & Gravel Mix".into(),
            ..ProjectMetadata::default()
        },
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        wells,
        boundaries,
        pumping_tests: vec![pt],
        slug_tests: Vec::new(),
        lugeon_tests: Vec::new(),
        predictions: vec![PredictionScenario {
            id: "pred1".into(),
            name: "30-Day Interference Forecast".into(),
            transmissivity_m2s: t_true,
            storativity: s_true,
            leakage_b_m: None,
            horizon_s: 30.0 * 86_400.0,
            contour_eval_time_s: 86_400.0,
            target_points: vec![
                ("Planned Well A".into(), 10.0, 20.0),
                ("Property Line B".into(), -70.0, 0.0),
            ],
            schedules,
            riser_diameter_m: aquifer_core::project::default_prediction_riser_diameter_m(),
            hazen_williams_c: aquifer_core::project::default_prediction_hazen_williams_c(),
        }],
    }
}
