#![forbid(unsafe_code)]

use aquifer_core::preprocess::TimeLevelSample;
use aquifer_core::project::{AquiferKind, SlugMethod, Well, WellRole};
use aquifer_engine::EngineCommand;
use aquifer_engine::samples::SampleKind;
use aquifer_math::lugeon::LugeonStageInput;
use aquifer_ui::i18n::Lang;
use aquifer_ui::panels::PumpingPlotMode;
use aquifer_ui::theme::ThemeMode;
use aquifer_ui::{AquiferCraftApp, PendingProjectAction, WorkspaceTab};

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
fn torture_1024x680_min_viewport_all_tabs_dark_and_light_zh_en() {
    let tabs = [
        WorkspaceTab::Setup,
        WorkspaceTab::Discharge,
        WorkspaceTab::WaterLevels,
        WorkspaceTab::Analysis,
        WorkspaceTab::SlugLugeon,
        WorkspaceTab::SitePlan,
        WorkspaceTab::Reports,
    ];
    let mut app = AquiferCraftApp::new();
    for (sample, mode, lang) in [
        (None, ThemeMode::Light, Lang::Zh),
        (Some(SampleKind::ConfinedTheisMultiWell), ThemeMode::Dark, Lang::Zh),
        (Some(SampleKind::SlugBouwerRiceHvorslev), ThemeMode::Dark, Lang::En),
        (Some(SampleKind::LugeonPacker5Stage), ThemeMode::Light, Lang::Zh),
        (Some(SampleKind::MultiWellBoundaryInterference), ThemeMode::Dark, Lang::En),
    ] {
        app.theme_mode = mode;
        app.lang = lang;
        match sample {
            None => app.reset_to_new_project(),
            Some(sk) => app.execute_load_sample(sk),
        }
        for &tab in &tabs {
            app.active_tab = tab;
            let widths = run_frames(&mut app, [1024.0, 680.0], 4);
            assert!(!widths.is_empty());
            assert!(
                *widths.last().unwrap() <= 232.0,
                "sidebar overflow at 1024x680 on {sample:?}/{tab:?}/{mode:?}/{lang:?}: {widths:?}"
            );
        }
    }

    // Exercise sidebar collapse/expand, modals, and all PumpingPlotMode tabs
    app.execute_load_sample(SampleKind::StepDrawdown);
    app.show_sidebar = false;
    let _ = run_frames(&mut app, [1024.0, 680.0], 2);
    app.show_sidebar = true;
    for pm in [
        PumpingPlotMode::LogLog,
        PumpingPlotMode::SemiLogTime,
        PumpingPlotMode::Linear,
        PumpingPlotMode::DistanceDrawdown,
        PumpingPlotMode::RecoveryHorner,
        PumpingPlotMode::StepSpecificDrawdown,
        PumpingPlotMode::Residuals,
    ] {
        app.state.plot_mode = pm;
        let _ = run_frames(&mut app, [1280.0, 720.0], 2);
    }
    app.cross_section_modal.open = true;
    let _ = run_frames(&mut app, [1024.0, 680.0], 2);
    app.cross_section_modal.open = false;
    app.pending_action = Some(PendingProjectAction::CloseWindow);
    let _ = run_frames(&mut app, [1024.0, 680.0], 2);
}

#[test]
fn torture_extreme_pumping_slug_lugeon_edge_cases() {
    // 1. Single pumping well, Q = 0, duplicate/zero/negative timestamps, all points deactivated
    let mut app = AquiferCraftApp::new();
    let _ = app.engine.dispatch(EngineCommand::AddWell(Well {
        id: "pw_only".to_owned(),
        name: "PW-Only".to_owned(),
        role: WellRole::Pumping,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 100.0,
        casing_radius_m: 0.15,
        borehole_radius_m: 0.20,
        screen_top_depth_m: 5.0,
        screen_bottom_depth_m: 25.0,
        static_water_depth_m: 3.0,
        aquifer_top_depth_m: 5.0,
        aquifer_thickness_m: 20.0,
    }));
    let _ = app.engine.dispatch(EngineCommand::AddBlankPumpingTest {
        name: "Zero Q Edge".to_owned(),
        pumping_well_id: Some("pw_only".to_owned()),
        aquifer_kind: AquiferKind::Confined,
        aquifer_thickness_m: 20.0,
    });
    let _ = app.engine.dispatch(EngineCommand::ImportSeriesSamples {
        test_idx: 0,
        series_idx: 0,
        samples: vec![
            TimeLevelSample { time_s: -10.0, value_m: 0.0 },
            TimeLevelSample { time_s: 0.0, value_m: 0.0 },
            TimeLevelSample { time_s: 60.0, value_m: 0.5 },
            TimeLevelSample { time_s: 60.0, value_m: 0.5 },
        ],
    });
    let _ = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
    for tab in [
        WorkspaceTab::Setup,
        WorkspaceTab::Discharge,
        WorkspaceTab::WaterLevels,
        WorkspaceTab::Analysis,
        WorkspaceTab::SitePlan,
        WorkspaceTab::Reports,
    ] {
        app.active_tab = tab;
        let _ = run_frames(&mut app, [1280.0, 720.0], 2);
    }

    // 2. Slug with 0 pts, 1 pt, and negative H(t) switched across all 5 analytical methods
    let _ = app.engine.dispatch(EngineCommand::AddSlugTest {
        name: "Edge Slug".to_owned(),
        well_id: "pw_only".to_owned(),
        method: SlugMethod::BouwerRice,
    });
    app.engine.project.slug_tests[0].measurements.clear();
    for &sm in SlugMethod::ALL {
        app.engine.project.slug_tests[0].analyses[0].method = sm;
        let _ = app.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
            test_idx: 0,
            analysis_idx: 0,
            auto_fit: true,
        });
    }
    app.engine.project.slug_tests[0].measurements = vec![
        TimeLevelSample { time_s: 0.0, value_m: 0.5 },
        TimeLevelSample { time_s: 5.0, value_m: -0.1 },
        TimeLevelSample { time_s: 10.0, value_m: 0.0 },
    ];
    for &sm in SlugMethod::ALL {
        app.engine.project.slug_tests[0].analyses[0].method = sm;
        let _ = app.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
            test_idx: 0,
            analysis_idx: 0,
            auto_fit: true,
        });
    }
    app.active_tab = WorkspaceTab::SlugLugeon;
    let _ = run_frames(&mut app, [1280.0, 720.0], 3);

    // 3. Lugeon with 1 stage, Q = 0, and inverted interval (bottom <= top)
    let _ = app.engine.dispatch(EngineCommand::AddLugeonTest {
        name: "Edge Lugeon".to_owned(),
        borehole_id: "pw_only".to_owned(),
    });
    app.engine.project.lugeon_tests[0].interval_top_m = 40.0;
    app.engine.project.lugeon_tests[0].interval_bottom_m = 35.0;
    app.engine.project.lugeon_tests[0].stages = vec![LugeonStageInput {
        stage_index: 1,
        gauge_pressure_pa: 5.0e6,
        water_column_head_m: 0.0,
        friction_loss_pa: 0.0,
        flow_rate_m3s: 0.0,
    }];
    let _ = app.engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: 0 });
    let _ = run_frames(&mut app, [1280.0, 720.0], 3);

    // 4. All-points-deactivated pumping fit
    app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
    let well_id = app.engine.project.pumping_tests[0].series[0].well_id.clone();
    let n_pts = app.engine.project.pumping_tests[0].series[0].drawdown_series.len();
    for pi in 0..n_pts {
        let _ = app.engine.dispatch(EngineCommand::TogglePumpingPointActive {
            test_idx: 0,
            analysis_idx: 0,
            well_id: well_id.clone(),
            point_idx: pi,
        });
    }
    let _ = app.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
        test_idx: 0,
        analysis_idx: 0,
        auto_fit: true,
    });
}

#[test]
fn torture_all_eight_samples_plus_blank_export_valid_pdf_zh_and_en() {
    let mut app = AquiferCraftApp::new();
    let samples = [
        None,
        Some(SampleKind::ConfinedTheisMultiWell),
        Some(SampleKind::LeakyHantushJacob),
        Some(SampleKind::UnconfinedNeumanWtaq),
        Some(SampleKind::StepDrawdown),
        Some(SampleKind::SlugBouwerRiceHvorslev),
        Some(SampleKind::SlugOscillatoryVanDerKamp),
        Some(SampleKind::LugeonPacker5Stage),
        Some(SampleKind::MultiWellBoundaryInterference),
    ];
    for sk in samples {
        match sk {
            None => app.reset_to_new_project(),
            Some(s) => app.execute_load_sample(s),
        }
        for zh in [true, false] {
            let pdf = app.engine.export_pdf_lang(zh);
            assert!(
                pdf.starts_with(b"%PDF-1.4"),
                "bad PDF header for {sk:?} zh={zh}"
            );
            assert!(
                pdf.windows(5).any(|w| w == b"%%EOF"),
                "missing EOF for {sk:?} zh={zh}"
            );
            let lossy = String::from_utf8_lossy(&pdf);
            assert!(
                !lossy.contains(" NaN ") && !lossy.contains(" inf "),
                "NaN/Inf leaked into PDF for {sk:?} zh={zh}"
            );
            assert!(pdf.len() > 2_000, "unexpectedly tiny PDF for {sk:?} zh={zh}: {} B", pdf.len());
        }
    }
}
