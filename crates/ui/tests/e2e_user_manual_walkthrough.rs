#![forbid(unsafe_code)]

use aquifer_core::preprocess::LevelMeasurementMode;
use aquifer_core::project::{AquiferKind, PumpingMethod, SlugMethod, WellRole};
use aquifer_engine::EngineCommand;
use aquifer_io::parse_ascii_dxf;
use aquifer_math::pumping::LinearBoundaryKind;
use aquifer_ui::i18n::Lang;
use aquifer_ui::panels::PumpingPlotMode;
use aquifer_ui::theme::ThemeMode;
use aquifer_ui::{AquiferCraftApp, WorkspaceTab};
use aquifer_units::{LengthUnit, TimeUnit, UnitConfig, UnitPreset};
use std::path::PathBuf;

fn fixture_str(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(name);
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("missing fixture {name}: {e}"))
}

fn run_frames(app: &mut AquiferCraftApp, size: [f32; 2], frames: usize) -> Vec<f32> {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(size[0], size[1]),
        )),
        ..Default::default()
    };
    let mut widths = Vec::new();
    for _ in 0..frames {
        input.time = Some(input.time.unwrap_or(0.0) + 0.016);
        let mut out = ctx.run_ui(input.clone(), |ui| {
            app.update_ui(ui);
        });
        out.textures_delta.clear();
        if app.last_sidebar_width > 0.0 {
            widths.push(app.last_sidebar_width);
        }
    }
    widths
}

#[test]
fn user_manual_chapters_1_to_8_full_walkthrough() {
    // Chapter 1: Launch blank (0 wells, 0 tests, clean state).
    let mut app = AquiferCraftApp::new();
    app.lang = Lang::Zh;
    assert_eq!(app.active_tab, WorkspaceTab::Setup);
    assert!(app.engine.project.wells.is_empty());
    assert!(app.engine.project.pumping_tests.is_empty());
    assert!(app.engine.project.slug_tests.is_empty());
    assert!(app.engine.project.lugeon_tests.is_empty());
    assert!(app.engine.active_sample.is_none());
    assert!(!app.engine.is_dirty);

    // Chapter 3 Step 1: Metadata + Unit round-trip Metric -> SI -> US -> Metric.
    app.engine.project.metadata.name = "用户手册全流程验收工程".to_owned();
    app.engine.project.metadata.site_name = "东区试验场".to_owned();
    app.engine.project.metadata.project_number = "UM-2026-01".to_owned();
    app.engine.project.metadata.lithology = "Medium Sand".to_owned();

    for preset in [
        UnitPreset::MetricSi,
        UnitPreset::UsCustomary,
        UnitPreset::MetricHydroDay,
    ] {
        let res = app.engine.dispatch(EngineCommand::SetUnits {
            units: UnitConfig::from_preset(preset),
            convert_existing: true,
        });
        assert!(res.ok);
    }
    assert_eq!(app.engine.project.units.time, TimeUnit::Minute);
    assert_eq!(app.engine.project.units.dimensions, LengthUnit::Meter);

    // Chapter 3 Step 2: Import wells_field.csv and site_survey.dxf.
    let w_res = app.engine.dispatch(EngineCommand::ImportWellsCsv {
        csv_text: fixture_str("wells_field.csv"),
    });
    assert!(w_res.ok, "wells import failed: {}", w_res.message);
    assert_eq!(app.engine.project.wells.len(), 4);

    let pw_id = app
        .engine
        .project
        .wells
        .iter()
        .find(|w| w.role == WellRole::Pumping)
        .expect("PW-Field exists")
        .id
        .clone();
    let obs_id = app
        .engine
        .project
        .wells
        .iter()
        .find(|w| w.role == WellRole::Observation)
        .expect("MW-N exists")
        .id
        .clone();
    let bh_id = app
        .engine
        .project
        .wells
        .iter()
        .find(|w| w.role == WellRole::PackerBorehole)
        .expect("BH-Pack exists")
        .id
        .clone();

    let dxf = parse_ascii_dxf(&fixture_str("site_survey.dxf"), LengthUnit::Meter);
    assert!(!dxf.points.is_empty());
    assert!(!dxf.polylines.is_empty());
    for (i, line) in dxf.polylines.iter().enumerate() {
        if line.len() >= 2 {
            let b_res = app.engine.dispatch(EngineCommand::AddBoundary(
                aquifer_math::pumping::LinearBoundary2D {
                    name: format!("DXF-Fault-{}", i + 1),
                    kind: LinearBoundaryKind::BarrierNoFlow,
                    x1_m: line[0].0,
                    y1_m: line[0].1,
                    x2_m: line[1].0,
                    y2_m: line[1].1,
                },
            ));
            assert!(b_res.ok);
        }
    }

    // Chapter 3 Step 3: Blank pumping test + import discharge_steps.csv.
    let pt_res = app.engine.dispatch(EngineCommand::AddBlankPumpingTest {
        name: "Manual Pumping Test".to_owned(),
        pumping_well_id: Some(pw_id),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: 22.0,
    });
    assert!(pt_res.ok);
    assert_eq!(app.engine.project.pumping_tests.len(), 1);
    let d_res = app.engine.dispatch(EngineCommand::ImportDischargeCsv {
        test_idx: 0,
        csv_text: fixture_str("discharge_steps.csv"),
    });
    assert!(d_res.ok, "discharge import failed: {}", d_res.message);

    // Chapter 3 Step 4: DepthToWater + water_levels_depth.csv + non-destructive recovery import.
    let mw_series_idx = app.engine.project.pumping_tests[0]
        .series
        .iter()
        .position(|s| s.well_id == obs_id)
        .expect("MW-N series created");
    let mode_res = app.engine.dispatch(EngineCommand::SetSeriesMode {
        test_idx: 0,
        series_idx: mw_series_idx,
        mode: LevelMeasurementMode::DepthToWater,
        static_level_m: 6.0,
    });
    assert!(mode_res.ok);
    let wl_res = app.engine.dispatch(EngineCommand::ImportDelimitedSeries {
        test_idx: 0,
        series_idx: mw_series_idx,
        csv_text: fixture_str("water_levels_depth.csv"),
    });
    assert!(wl_res.ok, "water levels import failed: {}", wl_res.message);
    let pumping_count_before =
        app.engine.project.pumping_tests[0].series[mw_series_idx].drawdown_series.len();
    assert!(pumping_count_before >= 8);

    let rec_res = app.engine.dispatch(EngineCommand::ImportRecoveryCsv {
        test_idx: 0,
        series_idx: mw_series_idx,
        csv_text: "# t'(min), s'(m)\n1, 1.85\n5, 1.32\n15, 0.88\n30, 0.62\n60, 0.42\n".to_owned(),
    });
    assert!(rec_res.ok, "recovery import failed: {}", rec_res.message);
    assert_eq!(
        app.engine.project.pumping_tests[0].series[mw_series_idx].drawdown_series.len(),
        pumping_count_before,
        "ImportRecoveryCsv must preserve pumping drawdown_series"
    );
    assert_eq!(
        app.engine.project.pumping_tests[0].series[mw_series_idx].recovery_series.len(),
        5
    );

    // Chapter 3 Step 5: Auto-fit Theis LM + comparison models (Cooper-Jacob & Theis Recovery).
    let fit_res = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
    assert!(fit_res.ok);
    let r2 = app.engine.project.pumping_tests[0].analyses[0]
        .last_fit
        .as_ref()
        .expect("fit summary")
        .r_squared;
    assert!(r2 > 0.95, "expected good Theis fit, got R²={r2}");

    assert!(
        app.engine
            .dispatch(EngineCommand::AddPumpingAnalysis {
                test_idx: 0,
                name: "Cooper-Jacob Comparison".to_owned(),
                method: PumpingMethod::CooperJacobTime,
            })
            .ok
    );
    assert!(
        app.engine
            .dispatch(EngineCommand::AddPumpingAnalysis {
                test_idx: 0,
                name: "Theis Recovery Comparison".to_owned(),
                method: PumpingMethod::TheisRecovery,
            })
            .ok
    );

    // Chapter 3 Step 6: Slug (Bouwer-Rice, seconds unit preserved!) + Lugeon (linked to BH-Pack).
    assert!(
        app.engine
            .dispatch(EngineCommand::AddSlugTest {
                name: "Manual Slug Test".to_owned(),
                well_id: obs_id,
                method: SlugMethod::BouwerRice,
            })
            .ok
    );
    let slug_imp = app.engine.dispatch(EngineCommand::ImportSlugCsv {
        test_idx: 0,
        csv_text: fixture_str("slug_falling_head.csv"),
    });
    assert!(slug_imp.ok, "slug import failed: {}", slug_imp.message);
    let last_t = app.engine.project.slug_tests[0]
        .measurements
        .last()
        .expect("slug measurements")
        .time_s;
    assert!(
        (last_t - 70.0).abs() < 1e-6,
        "slug CSV must parse strictly as seconds while display unit is min; got {last_t}"
    );

    assert!(
        app.engine
            .dispatch(EngineCommand::AddLugeonTest {
                name: "Manual Lugeon Test".to_owned(),
                borehole_id: bh_id,
            })
            .ok
    );
    let lt = &app.engine.project.lugeon_tests[0];
    assert!((lt.interval_top_m - 30.0).abs() < 1e-6);
    assert!((lt.interval_bottom_m - 35.0).abs() < 1e-6);
    let lug_imp = app.engine.dispatch(EngineCommand::ImportLugeonCsv {
        test_idx: 0,
        csv_text: fixture_str("lugeon_5stage.csv"),
    });
    assert!(lug_imp.ok, "lugeon import failed: {}", lug_imp.message);
    assert_eq!(app.engine.project.lugeon_tests[0].stages.len(), 5);

    // Chapter 3 Step 7: Site Plan horizon sync + add/move/rename probe + CSV/SVG export.
    assert!(
        app.engine
            .dispatch(EngineCommand::AddPredictionTarget {
                name: "Probe-Init".to_owned(),
                x_m: 60.0,
                y_m: 20.0,
            })
            .ok
    );
    assert!(
        app.engine
            .dispatch(EngineCommand::MovePredictionTarget {
                index: 0,
                x_m: 65.0,
                y_m: 25.0,
            })
            .ok
    );
    assert!(
        app.engine
            .dispatch(EngineCommand::RenamePredictionTarget {
                index: 0,
                name: "Boundary-Watch".to_owned(),
            })
            .ok
    );
    let horizon_s = app
        .engine
        .active_prediction()
        .map(|p| p.horizon_s)
        .unwrap_or(30.0 * 86_400.0);
    app.state.contour_eval_time_s = horizon_s;
    let fcsv = app.engine.export_forecast_csv();
    assert!(fcsv.contains("Boundary-Watch"), "missing renamed probe in CSV");
    let svg = app.engine.export_svg();
    assert!(svg.starts_with("<svg") && svg.contains("</svg>"));

    // Chapter 3 Step 8: Pure-Rust ZH PDF, HTML, MD + .aqc save & reload round-trip.
    let pdf = app.engine.export_pdf_lang(true);
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.len() > 40_000, "pdflen={}", pdf.len());
    let pdf_ascii = String::from_utf8_lossy(&pdf);
    assert!(!pdf_ascii.contains("NaN") && !pdf_ascii.contains("inf"));
    let html = app.engine.export_html();
    assert!(html.contains("<html") && html.contains("<svg"));
    let md = app.engine.export_markdown();
    assert!(md.contains("用户手册全流程验收工程") || md.contains("UM-2026-01"));

    let tmp_aqc = std::env::temp_dir().join("aquifercraft_manual_walkthrough.aqc");
    let json = app.engine.export_json().expect("export json");
    std::fs::write(&tmp_aqc, json).expect("write .aqc");
    app.engine.mark_saved();

    let mut reloaded = AquiferCraftApp::new();
    reloaded.lang = Lang::Zh;
    reloaded.open_project_from_path(&tmp_aqc);
    assert!(reloaded.engine.active_sample.is_none());
    assert!(!reloaded.engine.is_dirty);
    assert_eq!(reloaded.engine.project.wells.len(), 4);
    assert_eq!(reloaded.engine.project.pumping_tests.len(), 1);
    assert_eq!(reloaded.engine.project.slug_tests.len(), 1);
    assert_eq!(reloaded.engine.project.lugeon_tests.len(), 1);
    assert_eq!(
        reloaded.engine.active_prediction().unwrap().target_points[0].0,
        "Boundary-Watch"
    );
    let _ = std::fs::remove_file(&tmp_aqc);

    // Real headless egui render across all 7 tabs (Light 1440x900 & Dark 1024x680).
    reloaded.state.water_level_edit_recovery = true;
    reloaded.state.plot_mode = PumpingPlotMode::RecoveryHorner;
    for (mode, sz) in [
        (ThemeMode::Light, [1440.0, 900.0]),
        (ThemeMode::Dark, [1024.0, 680.0]),
    ] {
        reloaded.theme_mode = mode;
        for tab in [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
            WorkspaceTab::Analysis,
            WorkspaceTab::SlugLugeon,
            WorkspaceTab::SitePlan,
            WorkspaceTab::Reports,
        ] {
            reloaded.active_tab = tab;
            let widths = run_frames(&mut reloaded, sz, 2);
            for w in widths {
                assert!(w <= 232.0, "sidebar grew unexpectedly on {tab:?} ({mode:?}): {w}");
            }
        }
    }
}
