#![forbid(unsafe_code)]

use aquifer_core::preprocess::LevelMeasurementMode;
use aquifer_core::project::{AquiferKind, DischargeStep, PumpingMethod, SlugMethod};
use aquifer_engine::{AquiferEngine, EngineCommand};
use aquifer_io::parse_ascii_dxf;
use aquifer_math::pumping::LinearBoundaryKind;
use aquifer_ui::i18n::Lang;
use aquifer_ui::theme::ThemeMode;
use aquifer_ui::{AquiferCraftApp, WorkspaceTab};
use aquifer_units::{LengthUnit, TimeUnit};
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
fn hydrogeologist_full_workday_from_blank_to_pdf_and_aqc() {
    // 1. Launch app blank (0 wells, 0 tests, Setup tab, clean state)
    let mut app = AquiferCraftApp::new();
    app.lang = Lang::Zh;
    assert_eq!(app.active_tab, WorkspaceTab::Setup);
    assert!(app.engine.project.wells.is_empty());
    assert!(app.engine.project.pumping_tests.is_empty());
    assert!(app.engine.project.slug_tests.is_empty());
    assert!(app.engine.project.lugeon_tests.is_empty());
    assert!(app.engine.active_sample.is_none());
    assert!(!app.engine.is_dirty);
    assert_eq!(app.engine.project.units.time, TimeUnit::Minute);

    // 2. Fill project metadata in Chinese
    app.engine.project.metadata.name = "某市水源地勘察抽水试验".to_owned();
    app.engine.project.metadata.site_name = "西郊井群".to_owned();
    app.engine.project.metadata.project_number = "HY-2026-08".to_owned();
    app.engine.project.metadata.lithology = "Medium Sand".to_owned();
    app.engine.mark_dirty_and_recompute();

    // 3. Import wells CSV (4 wells) + site survey DXF (2 points + 1 fault boundary)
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
    for b in aquifer_io::dxf_lines_to_boundaries(&dxf.polylines, LinearBoundaryKind::BarrierNoFlow) {
        let _ = app.engine.dispatch(EngineCommand::AddBoundary(b));
    }
    assert_eq!(app.engine.project.wells.len(), 6);
    assert_eq!(app.engine.project.boundaries.len(), 1);

    // 4. Create blank confined pumping test (b = 22 m) — MW-N series shell inherits SWL = 6.2 m and has 0 samples
    let pw_id = app.engine.project.wells[0].id.clone();
    let mw_n_id = app.engine.project.wells[1].id.clone();
    let mw_e_id = app.engine.project.wells[2].id.clone();
    let bh_pack_id = app.engine.project.wells[3].id.clone();
    let r = app.engine.dispatch(EngineCommand::AddBlankPumpingTest {
        name: "西郊水源地定流量抽水试验".to_owned(),
        pumping_well_id: Some(pw_id),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: 22.0,
    });
    assert!(r.ok);
    let mw_n_si = app.engine.project.pumping_tests[0]
        .series
        .iter()
        .position(|s| s.well_id == mw_n_id)
        .expect("MW-N series shell created");
    assert!(app.engine.project.pumping_tests[0].series[mw_n_si].raw_samples.is_empty());
    assert!(
        (app.engine.project.pumping_tests[0].series[mw_n_si].static_level_m - 6.2).abs() < 1e-9,
        "expected inherited static_level_m = 6.2, got {}",
        app.engine.project.pumping_tests[0].series[mw_n_si].static_level_m
    );

    // 5. Import discharge steps CSV (4 steps) & attach a secondary pumping well schedule
    let r = app.engine.dispatch(EngineCommand::ImportDischargeCsv {
        test_idx: 0,
        csv_text: fixture_str("discharge_steps.csv"),
    });
    assert!(r.ok, "discharge import failed: {}", r.message);
    assert_eq!(app.engine.project.pumping_tests[0].discharge_schedule.len(), 4);
    assert!(app.engine.project.pumping_tests[0].pumping_duration_s >= 180.0 * 60.0);
    app.engine.project.pumping_tests[0]
        .extra_pumping_wells
        .push((
            mw_e_id.clone(),
            vec![DischargeStep {
                start_time_s: 0.0,
                rate_m3s: 0.002,
            }],
        ));
    // Also set a clean constant-rate schedule matching the Theis fixture (1000 m³/d) for accurate fit check
    app.engine.project.pumping_tests[0].extra_pumping_wells.clear();
    app.engine.project.pumping_tests[0].discharge_schedule = vec![DischargeStep {
        start_time_s: 0.0,
        rate_m3s: 1000.0 / 86_400.0,
    }];
    app.engine.project.pumping_tests[0].pumping_duration_s = 86_400.0;

    // 6. Switch MW-N to DepthToWater (SWL=6.2), import depth CSV, estimate trend, then import recovery CSV
    let _ = app.engine.dispatch(EngineCommand::SetSeriesMode {
        test_idx: 0,
        series_idx: mw_n_si,
        mode: LevelMeasurementMode::DepthToWater,
        static_level_m: 6.2,
    });
    let r = app.engine.dispatch(EngineCommand::ImportDelimitedSeries {
        test_idx: 0,
        series_idx: mw_n_si,
        csv_text: fixture_str("water_levels_depth.csv"),
    });
    assert!(r.ok, "depth import failed: {}", r.message);
    let dd_count_before_rec = app.engine.project.pumping_tests[0].series[mw_n_si]
        .drawdown_series
        .len();
    assert!(dd_count_before_rec >= 8);
    let _ = app.engine.dispatch(EngineCommand::EstimateTrend {
        test_idx: 0,
        series_idx: mw_n_si,
        pre_test_end_s: 0.0,
    });
    let r = app.engine.dispatch(EngineCommand::ImportRecoveryCsv {
        test_idx: 0,
        series_idx: mw_n_si,
        csv_text: "# t'(min), s'(m)\n1, 1.85\n5, 1.32\n15, 0.88\n30, 0.62\n60, 0.42\n".to_owned(),
    });
    assert!(r.ok, "recovery import failed: {}", r.message);
    assert_eq!(
        app.engine.project.pumping_tests[0].series[mw_n_si]
            .drawdown_series
            .len(),
        dd_count_before_rec,
        "ImportRecoveryCsv must preserve pumping drawdown_series"
    );
    assert_eq!(
        app.engine.project.pumping_tests[0].series[mw_n_si]
            .recovery_series
            .len(),
        5
    );

    // 7. Auto-fit Theis & evaluate TheisRecovery scheme
    let r = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
    assert!(r.ok, "Theis fit failed: {}", r.message);
    let fit = app.engine.project.pumping_tests[0].analyses[0]
        .last_fit
        .as_ref()
        .expect("fit summary produced");
    assert!(fit.converged && fit.r_squared > 0.95, "unexpected fit: r2={}", fit.r_squared);
    assert!(app.engine.project.pumping_tests[0].analyses[0].params.transmissivity_m2s > 0.0);
    assert!(app.engine.project.pumping_tests[0].analyses[0].params.storativity > 0.0);

    let r = app.engine.dispatch(EngineCommand::AddPumpingAnalysis {
        test_idx: 0,
        name: "恢复法校核".to_owned(),
        method: PumpingMethod::TheisRecovery,
    });
    assert!(r.ok);
    let _ = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 1,
        auto_fit: true,
    });
    assert!(
        app.engine.project.pumping_tests[0].analyses[1]
            .last_recovery_fit
            .is_some(),
        "recovery scheme should produce last_recovery_fit"
    );

    // 8. Remove one unused DXF well and one referenced well (MW-E) — assert zero dangling IDs
    let dxf_idx = app
        .engine
        .project
        .wells
        .iter()
        .position(|w| w.name == "DXF-6")
        .unwrap();
    assert!(app.engine.dispatch(EngineCommand::RemoveWell(dxf_idx)).ok);
    let mw_e_idx = app
        .engine
        .project
        .wells
        .iter()
        .position(|w| w.id == mw_e_id)
        .unwrap();
    app.engine.project.pumping_tests[0]
        .extra_pumping_wells
        .push((
            mw_e_id.clone(),
            vec![DischargeStep {
                start_time_s: 0.0,
                rate_m3s: 0.001,
            }],
        ));
    assert!(app.engine.dispatch(EngineCommand::RemoveWell(mw_e_idx)).ok);
    let pt0 = &app.engine.project.pumping_tests[0];
    assert!(pt0.series.iter().all(|s| s.well_id != mw_e_id));
    assert!(pt0.extra_pumping_wells.iter().all(|(wid, _)| wid != &mw_e_id));
    assert!(pt0
        .analyses
        .iter()
        .all(|a| a.target_well_ids.iter().all(|id| id != &mw_e_id)));

    // 9. Slug test on MW-N (inherits SWL = 6.2 & b = 22.0); import seconds CSV while display unit is `min`
    let r = app.engine.dispatch(EngineCommand::AddSlugTest {
        name: "MW-N 降头微水".to_owned(),
        well_id: mw_n_id.clone(),
        method: SlugMethod::BouwerRice,
    });
    assert!(r.ok);
    assert!((app.engine.project.slug_tests[0].static_water_depth_m - 6.2).abs() < 1e-9);
    assert!((app.engine.project.slug_tests[0].aquifer_thickness_m - 22.0).abs() < 1e-9);
    assert_eq!(app.engine.project.units.time, TimeUnit::Minute);
    let r = app.engine.dispatch(EngineCommand::ImportSlugCsv {
        test_idx: 0,
        csv_text: fixture_str("slug_falling_head.csv"),
    });
    assert!(r.ok, "slug import failed: {}", r.message);
    let last_t_s = app.engine.project.slug_tests[0]
        .measurements
        .last()
        .unwrap()
        .time_s;
    assert!(
        (last_t_s - 70.0).abs() < 1e-6,
        "slug CSV must parse time in seconds even when project unit is min, got {last_t_s}"
    );
    let k_slug = app.engine.project.slug_tests[0].analyses[0].k_ms;
    assert!(
        (1e-6..1e-2).contains(&k_slug),
        "slug fitted K should be physically realistic, got {k_slug}"
    );

    // 10. Lugeon test on BH-Pack (inherits 30–35 m); edit water column head & stage loss
    let r = app.engine.dispatch(EngineCommand::AddLugeonTest {
        name: "BH-Pack 压水段".to_owned(),
        borehole_id: bh_pack_id,
    });
    assert!(r.ok);
    assert!((app.engine.project.lugeon_tests[0].interval_top_m - 30.0).abs() < 1e-9);
    assert!((app.engine.project.lugeon_tests[0].interval_bottom_m - 35.0).abs() < 1e-9);
    let r = app.engine.dispatch(EngineCommand::ImportLugeonCsv {
        test_idx: 0,
        csv_text: fixture_str("lugeon_5stage.csv"),
    });
    assert!(r.ok, "lugeon import failed: {}", r.message);
    let lu_before = app.engine.project.lugeon_tests[0]
        .result
        .as_ref()
        .unwrap()
        .stages[0]
        .effective_pressure_mpa;
    for st in &mut app.engine.project.lugeon_tests[0].stages {
        st.water_column_head_m = 8.0;
        st.friction_loss_pa = 20_000.0;
    }
    let _ = app.engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: 0 });
    let lu_after = app.engine.project.lugeon_tests[0]
        .result
        .as_ref()
        .unwrap()
        .stages[0]
        .effective_pressure_mpa;
    assert!(
        (lu_after - lu_before).abs() > 0.01,
        "changing H_w and P_loss must update P_eff: before={lu_before}, after={lu_after}"
    );

    // 11. Site plan prediction, custom probe, well-design check, SVG & forecast CSV
    app.engine.sync_prediction_from_active();
    let _ = app.engine.dispatch(EngineCommand::AddPredictionTarget {
        name: "水源地边界观测点".to_owned(),
        x_m: 60.0,
        y_m: 20.0,
    });
    if let Some(pred) = app.engine.active_prediction() {
        let checks = app.engine.project.evaluate_well_design(pred);
        assert!(!checks.is_empty());
    }
    assert!(app.engine.export_forecast_csv().contains("水源地边界观测点"));
    assert!(app.engine.export_svg().contains("<svg"));

    // 12. Pure-Rust ZH PDF, HTML, Markdown, and .aqc save/reload roundtrip
    let pdf = app.engine.export_pdf_lang(true);
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.len() > 40_000);
    assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
    let pdf_lossy = String::from_utf8_lossy(&pdf);
    assert!(!pdf_lossy.contains(" NaN ") && !pdf_lossy.contains(" inf "));
    assert!(app.engine.export_html().contains("某市水源地勘察抽水试验"));
    assert!(!app.engine.export_markdown().is_empty());

    let aqc_json = app.engine.export_json().unwrap();
    let mut reopened = AquiferCraftApp::new();
    let r = reopened.engine.dispatch(EngineCommand::LoadProjectJson(aqc_json));
    assert!(r.ok);
    assert_eq!(reopened.engine.project.metadata.name, "某市水源地勘察抽水试验");
    assert_eq!(reopened.engine.project.wells.len(), app.engine.project.wells.len());
    assert_eq!(reopened.engine.project.slug_tests.len(), 1);
    assert_eq!(reopened.engine.project.lugeon_tests.len(), 1);
    assert!(!reopened.engine.is_dirty);

    // 13. Render ALL 7 tabs in real egui (Light 1440×900 + Dark 1024×680) — sidebar locked <= 232 pt
    let tabs = [
        WorkspaceTab::Setup,
        WorkspaceTab::Discharge,
        WorkspaceTab::WaterLevels,
        WorkspaceTab::Analysis,
        WorkspaceTab::SlugLugeon,
        WorkspaceTab::SitePlan,
        WorkspaceTab::Reports,
    ];
    for (mode, size) in [(ThemeMode::Light, [1440.0, 900.0]), (ThemeMode::Dark, [1024.0, 680.0])] {
        reopened.theme_mode = mode;
        for tab in tabs {
            reopened.active_tab = tab;
            let widths = run_frames(&mut reopened, size, 3);
            assert!(
                !widths.is_empty() && *widths.last().unwrap() <= 232.0,
                "sidebar overflow on {mode:?}/{size:?}/{tab:?}: {widths:?}"
            );
        }
    }
}

#[test]
fn blank_project_direct_csv_imports_never_inject_fake_data() {
    // A. User imports wells first, then imports discharge & drawdown directly into blank engine
    let mut engine = AquiferEngine::new_blank();
    assert!(
        engine
            .dispatch(EngineCommand::ImportWellsCsv {
                csv_text: fixture_str("wells_field.csv"),
            })
            .ok
    );
    assert_eq!(engine.project.wells.len(), 4);

    assert!(
        engine
            .dispatch(EngineCommand::ImportDischargeCsv {
                test_idx: 0,
                csv_text: fixture_str("discharge_steps.csv"),
            })
            .ok
    );
    assert_eq!(engine.project.pumping_tests.len(), 1);
    assert_eq!(engine.project.wells.len(), 4, "must not invent extra fake wells");
    assert_eq!(engine.project.pumping_tests[0].discharge_schedule.len(), 4);
    assert!(
        engine.project.pumping_tests[0]
            .series
            .iter()
            .all(|s| s.raw_samples.is_empty() && s.drawdown_series.is_empty()),
        "ImportDischargeCsv on blank project must not inject synthetic water-level readings"
    );

    assert!(
        engine
            .dispatch(EngineCommand::ImportDelimitedSeries {
                test_idx: 0,
                series_idx: 0,
                csv_text: fixture_str("water_levels_drawdown.csv"),
            })
            .ok
    );
    assert_eq!(
        engine.project.pumping_tests[0].series[0].raw_samples.len(),
        13
    );

    // Verify AddWellSeries on a new well starts with 0 samples, inherits SWL, and targets analyses
    let _ = engine.dispatch(EngineCommand::AddWell(aquifer_core::project::Well {
        id: "mw_extra".to_owned(),
        name: "MW-Extra".to_owned(),
        role: aquifer_core::project::WellRole::Observation,
        x_m: 60.0,
        y_m: 15.0,
        ground_elevation_m: 101.0,
        casing_radius_m: 0.05,
        borehole_radius_m: 0.08,
        screen_top_depth_m: 10.0,
        screen_bottom_depth_m: 30.0,
        static_water_depth_m: 7.4,
        aquifer_top_depth_m: 10.0,
        aquifer_thickness_m: 20.0,
    }));
    assert!(
        engine
            .dispatch(EngineCommand::AddWellSeries {
                test_idx: 0,
                well_id: "mw_extra".to_owned(),
            })
            .ok
    );
    let added = engine.project.pumping_tests[0]
        .series
        .iter()
        .find(|s| s.well_id == "mw_extra")
        .unwrap();
    assert!(added.raw_samples.is_empty(), "AddWellSeries must not inject 3 fake rows");
    assert!((added.static_level_m - 7.4).abs() < 1e-9);
    assert!(engine.project.pumping_tests[0].analyses[0]
        .target_well_ids
        .contains(&"mw_extra".to_owned()));

    // B. Completely blank engine (0 wells) receiving ImportSeriesSamples directly
    let mut blank2 = AquiferEngine::new_blank();
    assert!(
        blank2
            .dispatch(EngineCommand::ImportSeriesSamples {
                test_idx: 0,
                series_idx: 0,
                samples: vec![
                    aquifer_core::preprocess::TimeLevelSample {
                        time_s: 60.0,
                        value_m: 0.25,
                    },
                    aquifer_core::preprocess::TimeLevelSample {
                        time_s: 300.0,
                        value_m: 0.60,
                    },
                ],
            })
            .ok
    );
    assert_eq!(blank2.project.pumping_tests.len(), 1);
    assert_eq!(blank2.project.pumping_tests[0].series[0].raw_samples.len(), 2);
}
