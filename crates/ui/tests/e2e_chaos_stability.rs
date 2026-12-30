#![forbid(unsafe_code)]

use aquifer_core::project::{PumpingMethod, SlugMethod, Well, WellRole};
use aquifer_engine::EngineCommand;
use aquifer_engine::samples::SampleKind;
use aquifer_math::pumping::{LinearBoundary2D, LinearBoundaryKind};
use aquifer_ui::i18n::Lang;
use aquifer_ui::panels::PumpingPlotMode;
use aquifer_ui::theme::ThemeMode;
use aquifer_ui::{AquiferCraftApp, WorkspaceTab};
use std::time::Instant;

fn run_frames(
    ctx: &egui::Context,
    app: &mut AquiferCraftApp,
    size: [f32; 2],
    frames: usize,
    clock: &mut f64,
) {
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::Vec2::new(size[0], size[1]),
        )),
        ..Default::default()
    };
    for _ in 0..frames {
        *clock += 0.016;
        input.time = Some(*clock);
        let mut out = ctx.run_ui(input.clone(), |ui| {
            app.update_ui(ui);
        });
        out.textures_delta.clear();
    }
}

fn click_button_at(
    ctx: &egui::Context,
    app: &mut AquiferCraftApp,
    pos: egui::Pos2,
    clock: &mut f64,
) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1440.0, 900.0));
    *clock += 0.016;
    let press = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(*clock),
        events: vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        ..Default::default()
    };
    let mut out = ctx.run_ui(press, |ui| app.update_ui(ui));
    out.textures_delta.clear();

    *clock += 0.016;
    let release = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(*clock),
        events: vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
        ..Default::default()
    };
    let mut out2 = ctx.run_ui(release, |ui| app.update_ui(ui));
    out2.textures_delta.clear();
}

#[test]
fn chaos_delete_slug_lugeon_pumping_wells_and_rapid_undo_redo_never_panics() {
    let ctx = egui::Context::default();
    let mut app = AquiferCraftApp::new();
    let mut clock = 0.0_f64;
    app.lang = Lang::Zh;

    // 1. Load Slug sample, add a second test & analysis, select the last one, delete down to 0 while rendering.
    app.engine
        .dispatch(EngineCommand::LoadSample(SampleKind::SlugBouwerRiceHvorslev));
    app.active_tab = WorkspaceTab::SlugLugeon;
    run_frames(&ctx, &mut app, [1440.0, 900.0], 2, &mut clock);

    // Click the actual Slug card "删除" button in top-right (safe no-crash even if position shifts, then verify via engine too).
    click_button_at(&ctx, &mut app, egui::Pos2::new(1395.0, 146.0), &mut clock);
    app.engine
        .dispatch(EngineCommand::AddSlugTest {
            name: "Extra Slug".to_owned(),
            well_id: "sw1".to_owned(),
            method: SlugMethod::Hvorslev,
        });
    app.engine.active_slug_test = app.engine.project.slug_tests.len().saturating_sub(1);
    app.engine.dispatch(EngineCommand::AddSlugAnalysis {
        test_idx: app.engine.active_slug_test,
        name: "Extra KGS".to_owned(),
        method: SlugMethod::KgsPartialPenetration,
    });
    app.engine.active_slug_analysis = 1;
    run_frames(&ctx, &mut app, [1440.0, 900.0], 2, &mut clock);

    // Rapid undo after deleting active slug test/analysis (used to leave stale indices!).
    while !app.engine.project.slug_tests.is_empty() {
        let last = app.engine.project.slug_tests.len() - 1;
        app.engine.active_slug_test = last;
        app.engine.dispatch(EngineCommand::RemoveSlugTest(last));
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    }
    for _ in 0..8 {
        app.engine.dispatch(EngineCommand::Undo);
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    }
    for _ in 0..8 {
        app.engine.dispatch(EngineCommand::Redo);
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    }

    // 2. Load Lugeon sample & delete active test.
    app.engine
        .dispatch(EngineCommand::LoadSample(SampleKind::LugeonPacker5Stage));
    app.active_tab = WorkspaceTab::SlugLugeon;
    run_frames(&ctx, &mut app, [1440.0, 900.0], 2, &mut clock);
    app.engine.dispatch(EngineCommand::RemoveLugeonTest(0));
    run_frames(&ctx, &mut app, [1440.0, 900.0], 2, &mut clock);
    app.engine.dispatch(EngineCommand::Undo);
    run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);

    // 3. Load Pumping + Boundaries sample; delete analyses, schemes, wells, pumping tests + undo/redo across all tabs.
    app.engine
        .dispatch(EngineCommand::LoadSample(SampleKind::MultiWellBoundaryInterference));
    app.engine.dispatch(EngineCommand::AddPredictionScenario {
        name: "Temp Scheme".to_owned(),
    });
    app.engine.dispatch(EngineCommand::SetActivePredictionScenario { index: 1 });
    app.engine.dispatch(EngineCommand::RemovePredictionScenario { index: 1 });
    while !app.engine.project.wells.is_empty() {
        app.engine.dispatch(EngineCommand::RemoveWell(0));
        app.active_tab = WorkspaceTab::Setup;
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
        app.active_tab = WorkspaceTab::WaterLevels;
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
        app.active_tab = WorkspaceTab::Analysis;
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
        app.active_tab = WorkspaceTab::SitePlan;
        run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    }
    while !app.engine.project.pumping_tests.is_empty() {
        let last = app.engine.project.pumping_tests.len() - 1;
        app.engine.dispatch(EngineCommand::RemovePumpingTest(last));
    }
    for _ in 0..10 {
        app.engine.dispatch(EngineCommand::Undo);
        for tab in [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
            WorkspaceTab::Analysis,
            WorkspaceTab::SlugLugeon,
            WorkspaceTab::SitePlan,
            WorkspaceTab::Reports,
        ] {
            app.active_tab = tab;
            run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
        }
    }
}

#[test]
fn chaos_all_samples_all_methods_all_tabs_all_plot_modes_with_autofit() {
    let ctx = egui::Context::default();
    let mut app = AquiferCraftApp::new();
    let mut clock = 0.0_f64;
    app.lang = Lang::Zh;
    app.theme_mode = ThemeMode::Light;

    for &sk in SampleKind::ALL {
        app.engine.dispatch(EngineCommand::LoadSample(sk));
        for tab in [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
            WorkspaceTab::Analysis,
            WorkspaceTab::SlugLugeon,
            WorkspaceTab::SitePlan,
            WorkspaceTab::Reports,
        ] {
            app.active_tab = tab;
            run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
        }

        if !app.engine.project.pumping_tests.is_empty() {
            app.active_tab = WorkspaceTab::Analysis;
            let ti = app.engine.active_pumping_test;
            let ai = app.engine.active_pumping_analysis;

            // Single-command toggle all off -> on must work cleanly in O(1) undo step.
            assert!(
                app.engine
                    .dispatch(EngineCommand::SetAllPumpingPointsActive {
                        test_idx: ti,
                        analysis_idx: ai,
                        active: false,
                    })
                    .ok
            );
            run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
            assert!(
                app.engine
                    .dispatch(EngineCommand::SetAllPumpingPointsActive {
                        test_idx: ti,
                        analysis_idx: ai,
                        active: true,
                    })
                    .ok
            );
            run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);

            for &mode in &[
                PumpingPlotMode::LogLog,
                PumpingPlotMode::SemiLogTime,
                PumpingPlotMode::Linear,
                PumpingPlotMode::DistanceDrawdown,
                PumpingPlotMode::RecoveryHorner,
                PumpingPlotMode::StepSpecificDrawdown,
                PumpingPlotMode::Residuals,
            ] {
                app.state.plot_mode = mode;
                run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
            }

            if sk == SampleKind::ConfinedTheisMultiWell {
                let base_params = app.engine.project.pumping_tests[ti].analyses[ai].params.clone();
                for &pm in PumpingMethod::ALL {
                    app.engine.dispatch(EngineCommand::SetPumpingParameters {
                        test_idx: ti,
                        analysis_idx: ai,
                        params: base_params.clone(),
                        method: pm,
                    });
                    run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
                }
            }
        }

        if sk == SampleKind::SlugBouwerRiceHvorslev {
            app.active_tab = WorkspaceTab::SlugLugeon;
            for &sm in SlugMethod::ALL {
                if let Some(st) = app.engine.project.slug_tests.get_mut(0)
                    && let Some(an) = st.analyses.get_mut(0)
                {
                    an.method = sm;
                }
                app.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                    test_idx: 0,
                    analysis_idx: 0,
                    auto_fit: true,
                });
                run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
            }
        }
    }
}

#[test]
fn chaos_leaky_two_boundaries_site_plan_is_fast_and_cached() {
    let ctx = egui::Context::default();
    let mut app = AquiferCraftApp::new();
    let mut clock = 0.0_f64;
    app.lang = Lang::Zh;
    app.engine
        .dispatch(EngineCommand::LoadSample(SampleKind::LeakyHantushJacob));
    app.engine.dispatch(EngineCommand::AddBoundary(LinearBoundary2D {
        name: "West Fault".to_owned(),
        kind: LinearBoundaryKind::BarrierNoFlow,
        x1_m: -100.0,
        y1_m: -120.0,
        x2_m: -100.0,
        y2_m: 120.0,
    }));
    app.engine.dispatch(EngineCommand::AddBoundary(LinearBoundary2D {
        name: "East River".to_owned(),
        kind: LinearBoundaryKind::RechargeConstantHead,
        x1_m: 100.0,
        y1_m: -120.0,
        x2_m: 100.0,
        y2_m: 120.0,
    }));
    app.state.contour_eval_time_s = 30.0 * 86_400.0;
    app.active_tab = WorkspaceTab::SitePlan;

    let t0 = Instant::now();
    run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    let first_ms = t0.elapsed().as_millis();
    assert!(app.state.cached_site_grid.is_some(), "grid cache must be populated");

    let t1 = Instant::now();
    run_frames(&ctx, &mut app, [1440.0, 900.0], 1, &mut clock);
    let second_ms = t1.elapsed().as_millis();
    assert!(
        second_ms < 250,
        "cached SitePlan frame too slow: second={second_ms}ms (first={first_ms}ms)"
    );
}

#[test]
fn chaos_extreme_coordinates_zero_values_and_giant_times_never_hang() {
    let ctx = egui::Context::default();
    let mut app = AquiferCraftApp::new();
    let mut clock = 0.0_f64;
    app.lang = Lang::Zh;
    app.engine
        .dispatch(EngineCommand::LoadSample(SampleKind::ConfinedTheisMultiWell));
    app.engine.dispatch(EngineCommand::AddWell(Well {
        id: "far_1".to_owned(),
        name: "FAR-1".to_owned(),
        role: WellRole::Observation,
        x_m: 1_000_000.0,
        y_m: -1_000_000.0,
        ground_elevation_m: 100.0,
        casing_radius_m: 0.05,
        borehole_radius_m: 0.08,
        screen_top_depth_m: 10.0,
        screen_bottom_depth_m: 10.5,
        static_water_depth_m: 5.0,
        aquifer_top_depth_m: 10.0,
        aquifer_thickness_m: 0.1,
    }));
    // Duplicate coordinate well.
    app.engine.dispatch(EngineCommand::AddWell(Well {
        id: "dup_1".to_owned(),
        name: "DUP-1".to_owned(),
        role: WellRole::Observation,
        x_m: 0.0,
        y_m: 0.0,
        ground_elevation_m: 100.0,
        casing_radius_m: 0.05,
        borehole_radius_m: 0.08,
        screen_top_depth_m: 10.0,
        screen_bottom_depth_m: 30.0,
        static_water_depth_m: 5.0,
        aquifer_top_depth_m: 10.0,
        aquifer_thickness_m: 0.1,
    }));
    if let Some(pt) = app.engine.project.pumping_tests.get_mut(0) {
        pt.aquifer_thickness_m = 0.1;
    }
    app.engine.dispatch(EngineCommand::AddSlugTest {
        name: "Tiny Slug".to_owned(),
        well_id: "far_1".to_owned(),
        method: SlugMethod::BouwerRice,
    });
    if let Some(st) = app.engine.project.slug_tests.get_mut(0) {
        st.initial_displacement_y0_m = 0.01;
    }
    app.state.contour_eval_time_s = 1e8;
    app.cross_section_modal.open = true;

    let t0 = Instant::now();
    for tab in [
        WorkspaceTab::Setup,
        WorkspaceTab::Discharge,
        WorkspaceTab::WaterLevels,
        WorkspaceTab::Analysis,
        WorkspaceTab::SlugLugeon,
        WorkspaceTab::SitePlan,
        WorkspaceTab::Reports,
    ] {
        app.active_tab = tab;
        run_frames(&ctx, &mut app, [1440.0, 900.0], 2, &mut clock);
    }
    assert!(
        t0.elapsed().as_secs() < 15,
        "extreme inputs took too long: {:?}",
        t0.elapsed()
    );
}
