#![forbid(unsafe_code)]

use aquifer_core::preprocess::LevelMeasurementMode;
use aquifer_core::project::{AquiferKind, PumpingMethod, SlugMethod};
use aquifer_engine::samples::SampleKind;
use aquifer_engine::{EngineCommand, PumpingTestPreset};
use aquifer_io::parse_ascii_dxf;
use aquifer_math::pumping::LinearBoundaryKind;
use aquifer_ui::i18n::Lang;
use aquifer_ui::{AquiferCraftApp, PendingProjectAction, WorkspaceTab};
use aquifer_units::{LengthUnit, UnitConfig, UnitPreset};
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

#[test]
fn tc01_blank_launch_and_unsaved_guard() {
    let mut app = AquiferCraftApp::new();
    assert_eq!(app.active_tab, WorkspaceTab::Setup);
    assert!(app.engine.project.wells.is_empty());
    assert!(app.engine.project.pumping_tests.is_empty());
    assert!(app.engine.project.slug_tests.is_empty());
    assert!(app.engine.project.lugeon_tests.is_empty());
    assert!(app.engine.active_sample.is_none());
    assert!(!app.engine.is_dirty);

    // Dirty edits trigger confirmation guard on New / LoadSample
    app.engine.project.metadata.name = "User Draft Project".to_owned();
    app.engine.mark_dirty_and_recompute();
    app.request_new_project();
    assert_eq!(app.pending_action, Some(PendingProjectAction::NewProject));

    app.pending_action = None;
    app.request_load_sample(SampleKind::ConfinedTheisMultiWell);
    assert_eq!(
        app.pending_action,
        Some(PendingProjectAction::LoadSample(SampleKind::ConfinedTheisMultiWell))
    );

    // Explicit reset clears everything cleanly
    app.reset_to_new_project();
    assert!(app.pending_action.is_none());
    assert!(app.engine.project.wells.is_empty());
    assert!(!app.engine.is_dirty);
}

#[test]
fn tc02_full_field_workflow_from_fixtures() {
    let mut app = AquiferCraftApp::new();

    // 1. Import wells CSV + DXF boundaries/points
    let r = app.engine.dispatch(EngineCommand::ImportWellsCsv {
        csv_text: fixture_str("wells_field.csv"),
    });
    assert!(r.ok, "wells import failed: {}", r.message);
    assert_eq!(app.engine.project.wells.len(), 4);

    let dxf = parse_ascii_dxf(&fixture_str("site_survey.dxf"), LengthUnit::Meter);
    for (wx, wy) in &dxf.points {
        let dup = app
            .engine
            .project
            .wells
            .iter()
            .any(|w| (w.x_m - wx).hypot(w.y_m - wy) < 0.1);
        if !dup {
            let n = app.engine.project.wells.len() + 1;
            let _ = app.engine.dispatch(EngineCommand::AddWell(aquifer_core::project::Well {
                id: format!("dxf_{n}"),
                name: format!("DXF-{n}"),
                role: aquifer_core::project::WellRole::Observation,
                x_m: *wx,
                y_m: *wy,
                ground_elevation_m: 100.0,
                casing_radius_m: 0.05,
                borehole_radius_m: 0.08,
                screen_top_depth_m: 10.0,
                screen_bottom_depth_m: 30.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 10.0,
                aquifer_thickness_m: 20.0,
            }));
        }
    }
    assert_eq!(app.engine.project.wells.len(), 6);
    for b in aquifer_io::dxf_lines_to_boundaries(&dxf.polylines, LinearBoundaryKind::BarrierNoFlow) {
        let _ = app.engine.dispatch(EngineCommand::AddBoundary(b));
    }
    assert_eq!(app.engine.project.boundaries.len(), 1);

    // 2. Add blank pumping test (zero fake readings!)
    let pw_id = app.engine.project.wells[0].id.clone();
    let mw_id = app.engine.project.wells[1].id.clone();
    let r = app.engine.dispatch(EngineCommand::AddBlankPumpingTest {
        name: "Field Constant-Rate Test".to_owned(),
        pumping_well_id: Some(pw_id),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: 22.0,
    });
    assert!(r.ok);
    assert!(app.engine.project.pumping_tests[0]
        .series
        .iter()
        .all(|s| s.raw_samples.is_empty() && s.drawdown_series.is_empty() && s.recovery_series.is_empty()));
    let s_count_before = app.engine.project.pumping_tests[0].series.len();

    // 3. Import discharge steps CSV
    let r = app.engine.dispatch(EngineCommand::ImportDischargeCsv {
        test_idx: 0,
        csv_text: fixture_str("discharge_steps.csv"),
    });
    assert!(r.ok, "discharge import failed: {}", r.message);
    assert_eq!(app.engine.project.pumping_tests[0].discharge_schedule.len(), 4);

    // 4. Locate MW-N series shell (created empty by AddBlankPumpingTest) & import Depth-to-Water CSV
    let mw_series_idx = app.engine.project.pumping_tests[0]
        .series
        .iter()
        .position(|s| s.well_id == mw_id)
        .unwrap();
    // Adding an already-present well series must stay clean (no crash)
    let _ = app.engine.dispatch(EngineCommand::AddWellSeries {
        test_idx: 0,
        well_id: mw_id.clone(),
    });
    assert_eq!(app.engine.project.pumping_tests[0].series.len(), s_count_before);
    let _ = app.engine.dispatch(EngineCommand::SetSeriesMode {
        test_idx: 0,
        series_idx: mw_series_idx,
        mode: LevelMeasurementMode::DepthToWater,
        static_level_m: 6.0,
    });
    let r = app.engine.dispatch(EngineCommand::ImportDelimitedSeries {
        test_idx: 0,
        series_idx: mw_series_idx,
        csv_text: fixture_str("water_levels_depth.csv"),
    });
    assert!(r.ok, "depth import failed: {}", r.message);
    let _ = app.engine.dispatch(EngineCommand::EstimateTrend {
        test_idx: 0,
        series_idx: mw_series_idx,
        pre_test_end_s: 0.0,
    });
    let _ = app.engine.dispatch(EngineCommand::ToggleTrend {
        test_idx: 0,
        series_idx: mw_series_idx,
        enabled: true,
        slope_m_per_s: 0.0,
    });

    // 5. Auto-fit Theis & add Cooper-Jacob comparison scheme
    let r = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
    assert!(r.ok, "Theis fit failed: {}", r.message);
    let fit = app.engine.project.pumping_tests[0].analyses[0].last_fit.clone().unwrap();
    assert!(fit.r_squared.is_finite());

    let r = app.engine.dispatch(EngineCommand::AddPumpingAnalysis {
        test_idx: 0,
        name: "CJ Check".to_owned(),
        method: PumpingMethod::CooperJacobTime,
    });
    assert!(r.ok);
    assert_eq!(app.engine.project.pumping_tests[0].analyses.len(), 2);
    let _ = app.engine.dispatch(EngineCommand::TogglePumpingPointActive {
        test_idx: 0,
        analysis_idx: 0,
        well_id: mw_id,
        point_idx: 0,
    });
    let res_csv = app.engine.export_residuals_csv();
    assert!(res_csv.lines().count() >= 2);
    let _ = app.engine.dispatch(EngineCommand::RemovePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 1,
    });
    assert_eq!(app.engine.project.pumping_tests[0].analyses.len(), 1);

    // 6. Unit conversion roundtrip & Undo/Redo
    let x_before = app.engine.project.wells[1].x_m;
    let _ = app.engine.dispatch(EngineCommand::SetUnits {
        units: UnitConfig::from_preset(UnitPreset::UsCustomary),
        convert_existing: true,
    });
    let _ = app.engine.dispatch(EngineCommand::SetUnits {
        units: UnitConfig::from_preset(UnitPreset::MetricHydroDay),
        convert_existing: true,
    });
    assert!((app.engine.project.wells[1].x_m - x_before).abs() < 1e-6);

    let wells_before_undo = app.engine.project.wells.len();
    let _ = app.engine.dispatch(EngineCommand::RemoveWell(wells_before_undo - 1));
    assert_eq!(app.engine.project.wells.len(), wells_before_undo - 1);
    let _ = app.engine.dispatch(EngineCommand::Undo);
    assert_eq!(app.engine.project.wells.len(), wells_before_undo);
    let _ = app.engine.dispatch(EngineCommand::Redo);
    assert_eq!(app.engine.project.wells.len(), wells_before_undo - 1);
}

#[test]
fn tc03_multi_type_pumping_presets_rename_and_delete_all() {
    let mut app = AquiferCraftApp::new();
    for &preset in PumpingTestPreset::ALL {
        let r = app.engine.dispatch(EngineCommand::AddPumpingTestPreset {
            preset,
            pumping_well_id: None,
        });
        assert!(r.ok, "preset {:?} failed: {}", preset, r.message);
    }
    assert_eq!(app.engine.project.pumping_tests.len(), PumpingTestPreset::ALL.len());
    let _ = app.engine.dispatch(EngineCommand::RenamePumpingTest {
        index: 0,
        name: "Renamed Test".to_owned(),
    });
    assert_eq!(app.engine.project.pumping_tests[0].name, "Renamed Test");

    // Delete all including last one cleanly
    while !app.engine.project.pumping_tests.is_empty() {
        let r = app.engine.dispatch(EngineCommand::RemovePumpingTest(0));
        assert!(r.ok);
    }
    assert!(app.engine.project.pumping_tests.is_empty());
}

#[test]
fn tc04_slug_all_5_methods_and_lugeon_5stage() {
    let mut app = AquiferCraftApp::new();
    let r = app.engine.dispatch(EngineCommand::ImportWellsCsv {
        csv_text: fixture_str("wells_field.csv"),
    });
    assert!(r.ok);
    let wid = app.engine.project.wells[1].id.clone();
    let bhid = app.engine.project.wells[3].id.clone();

    for (i, &sm) in SlugMethod::ALL.iter().enumerate() {
        let r = app.engine.dispatch(EngineCommand::AddSlugTest {
            name: format!("Slug-{i}"),
            well_id: wid.clone(),
            method: sm,
        });
        assert!(r.ok, "slug {:?} failed: {}", sm, r.message);
    }
    assert_eq!(app.engine.project.slug_tests.len(), SlugMethod::ALL.len());

    let r = app.engine.dispatch(EngineCommand::ImportSlugCsv {
        test_idx: 0,
        csv_text: fixture_str("slug_falling_head.csv"),
    });
    assert!(r.ok, "slug CSV failed: {}", r.message);
    assert_eq!(app.engine.project.slug_tests[0].measurements.len(), 10);
    let r = app.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
    assert!(r.ok);
    assert!(app.engine.project.slug_tests[0].analyses[0].k_ms.is_finite());

    let _ = app.engine.dispatch(EngineCommand::AddSlugAnalysis {
        test_idx: 0,
        name: "Compare Hvorslev".to_owned(),
        method: SlugMethod::Hvorslev,
    });
    assert_eq!(app.engine.project.slug_tests[0].analyses.len(), 2);
    let _ = app.engine.dispatch(EngineCommand::RemoveSlugAnalysis {
        test_idx: 0,
        analysis_idx: 1,
    });
    assert_eq!(app.engine.project.slug_tests[0].analyses.len(), 1);
    let _ = app.engine.dispatch(EngineCommand::RemoveSlugTest(0));
    assert_eq!(app.engine.project.slug_tests.len(), SlugMethod::ALL.len() - 1);

    let r = app.engine.dispatch(EngineCommand::AddLugeonTest {
        name: "Lugeon Field BH-1".to_owned(),
        borehole_id: bhid,
    });
    assert!(r.ok);
    let r = app.engine.dispatch(EngineCommand::ImportLugeonCsv {
        test_idx: 0,
        csv_text: fixture_str("lugeon_5stage.csv"),
    });
    assert!(r.ok, "lugeon CSV failed: {}", r.message);
    let _ = app.engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: 0 });
    let lu = app.engine.project.lugeon_tests[0].result.as_ref().unwrap();
    assert!(lu.representative_lu > 0.0 && lu.representative_lu.is_finite());
    assert_eq!(lu.stages.len(), 5);
    let _ = app.engine.dispatch(EngineCommand::RemoveLugeonTest(0));
    assert!(app.engine.project.lugeon_tests.is_empty());
}

#[test]
fn tc05_site_plan_probes_schemes_and_exports() {
    let mut app = AquiferCraftApp::new();
    app.execute_load_sample(SampleKind::MultiWellBoundaryInterference);

    let _ = app.engine.dispatch(EngineCommand::AddPredictionScenario {
        name: "Dewatering Plan B".to_owned(),
    });
    let _ = app.engine.dispatch(EngineCommand::AddPredictionTarget {
        name: "Probe-QA".to_owned(),
        x_m: 15.0,
        y_m: -20.0,
    });
    let idx = app.engine.active_prediction().unwrap().target_points.len() - 1;
    let _ = app.engine.dispatch(EngineCommand::MovePredictionTarget {
        index: idx,
        x_m: 22.0,
        y_m: -18.0,
    });
    let _ = app.engine.dispatch(EngineCommand::RenamePredictionTarget {
        index: idx,
        name: "Probe-QA-Moved".to_owned(),
    });
    let csv = app.engine.export_forecast_csv();
    assert!(csv.contains("Probe-QA-Moved"));
    let svg = app.engine.export_svg();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
}

#[test]
fn tc06_persistence_and_pure_rust_exports_zh_en() {
    // Blank project PDF must not panic
    let blank = AquiferCraftApp::new();
    let blank_pdf = blank.engine.export_pdf_lang(true);
    assert!(blank_pdf.starts_with(b"%PDF-1.4"));
    assert!(blank_pdf.windows(5).any(|w| w == b"%%EOF"));

    let mut app = AquiferCraftApp::new();
    app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
    let json = app.engine.export_json().unwrap();
    let mut restored = AquiferCraftApp::new();
    let r = restored.engine.dispatch(EngineCommand::LoadProjectJson(json));
    assert!(r.ok);
    assert!(restored.engine.active_sample.is_none());
    assert!(!restored.engine.is_dirty);
    assert_eq!(restored.engine.project.wells.len(), 3);

    // Corrupted JSON must fail honestly without mutating existing wells
    let bad = restored.engine.dispatch(EngineCommand::LoadProjectJson("{not json".to_owned()));
    assert!(!bad.ok);
    assert_eq!(restored.engine.project.wells.len(), 3);

    let pdf_zh = restored.engine.export_pdf_lang(true);
    let pdf_en = restored.engine.export_pdf_lang(false);
    assert!(pdf_zh.starts_with(b"%PDF-1.4") && pdf_zh.len() > 40_000);
    assert!(pdf_en.starts_with(b"%PDF-1.4") && pdf_en.len() > 20_000);
    assert!(restored.engine.export_html().contains("<html"));
    assert!(!restored.engine.export_markdown().is_empty());
}

#[test]
fn tc07_slug_lugeon_sidebar_never_grows_or_leaves_black_gap() {
    // Regression test for the thick black vertical bar on Slug & Lugeon tabs:
    // Panel::left("project_navigator") used to ratchet wider every frame because
    // the row button + `×` button exceeded `ui.available_width()`.
    for sample in [
        SampleKind::SlugBouwerRiceHvorslev,
        SampleKind::LugeonPacker5Stage,
        SampleKind::SlugOscillatoryVanDerKamp,
    ] {
        let mut app = AquiferCraftApp::new();
        app.lang = Lang::Zh;
        app.execute_load_sample(sample);
        assert_eq!(app.active_tab, WorkspaceTab::SlugLugeon);

        let ctx = egui::Context::default();
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(1440.0, 900.0),
            )),
            ..Default::default()
        };
        let mut widths = Vec::new();
        for _ in 0..20 {
            input.time = Some(input.time.unwrap_or(0.0) + 0.016);
            let mut out = ctx.run_ui(input.clone(), |ui| {
                app.update_ui(ui);
            });
            out.textures_delta.clear();
            if app.last_sidebar_width > 0.0 {
                widths.push(app.last_sidebar_width);
            }
        }
        assert!(!widths.is_empty(), "project_navigator area rect missing for {:?}", sample);
        let first = widths[2];
        let last = *widths.last().unwrap();
        assert!(
            (last - first).abs() <= 1.0 && last <= 232.0,
            "sidebar grew/drifted on {:?}: first={first}, last={last}, widths={widths:?}",
            sample
        );
    }
}

#[test]
fn tc08_corrupted_imports_fail_honestly_without_panic() {
    let mut app = AquiferCraftApp::new();
    app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
    let wells_before = app.engine.project.wells.len();
    let bad = fixture_str("corrupted_input.csv");

    assert!(!app.engine.dispatch(EngineCommand::ImportWellsCsv { csv_text: bad.clone() }).ok);
    assert!(
        !app.engine
            .dispatch(EngineCommand::ImportDischargeCsv {
                test_idx: 0,
                csv_text: bad.clone()
            })
            .ok
    );
    assert!(
        !app.engine
            .dispatch(EngineCommand::ImportDelimitedSeries {
                test_idx: 0,
                series_idx: 0,
                csv_text: bad.clone()
            })
            .ok
    );
    assert!(!app.engine.dispatch(EngineCommand::ImportSlugCsv { test_idx: 0, csv_text: bad.clone() }).ok);
    assert!(!app.engine.dispatch(EngineCommand::ImportLugeonCsv { test_idx: 0, csv_text: bad }).ok);
    assert_eq!(app.engine.project.wells.len(), wells_before);
}
