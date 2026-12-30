#![forbid(unsafe_code)]

use crate::i18n::{Lang, pumping_method_label, slug_method_label, tr};
use crate::plot::{
    AxisScale, PlotConfig, PlotSeries, render_hydro_plot, render_hydro_plot_static,
    render_hydro_plot_with_origin,
};
use crate::schematic::{
    render_lugeon_lu_bar_chart, render_residual_stem_plot, render_well_aquifer_schematic,
};
use crate::site_map::{SiteMapOptions, render_site_map_lang};
use crate::theme::{
    ThemeMode, ThemeTokens, accent_checkbox, asymmetric_columns, card_header, compact_slider_row,
    danger_button, docked_pane, empty_module_guide, engineering_param_row, fmt_compact,
    ghost_button, hairline_h, icon_delete_btn, inspector_section, kpi_typographic_bar, pill_tab,
    regime_pill_badge, secondary_button, segmented_mode_strip, status_badge, surface_card,
};
use aquifer_core::preprocess::{LevelMeasurementMode, TimeLevelSample};
use aquifer_core::project::{
    AquiferKind, DewateringStatus, DischargeStep, PumpingMethod, SlugMethod, Well, WellRole,
    localize_plausibility_warning_zh,
};
use aquifer_core::spatial::evaluate_drawdown_grid;
use aquifer_engine::samples::SampleKind;
use aquifer_engine::{AquiferEngine, EngineCommand};
use aquifer_math::diagnostic::FlowRegimeHint;
use aquifer_math::lithology_catalog;
use aquifer_math::lugeon::LugeonStageInput;
use aquifer_math::pumping::{DualPorosityGeometry, LinearBoundaryKind};
use aquifer_math::slug::HvorslevIntakeGeometry;
use aquifer_math::special::well_function_theis;
use aquifer_units::{LengthUnit, TimeUnit, format_eng};
use egui::{Align, Grid, RichText, ScrollArea, Ui};

fn dual_porosity_geom_label(g: DualPorosityGeometry, lang: Lang) -> &'static str {
    match g {
        DualPorosityGeometry::SlabBlocks => tr(lang, "Slab Blocks", "板状岩块 (Slab)"),
        DualPorosityGeometry::SphereBlocks => tr(lang, "Sphere Blocks", "球状岩块 (Sphere)"),
        DualPorosityGeometry::WarrenRootPseudoSteady => {
            tr(lang, "Warren-Root Pseudo-Steady", "Warren-Root 拟稳态")
        }
    }
}

fn lugeon_regime_label_i18n(r: aquifer_math::lugeon::LugeonFlowRegime, lang: Lang) -> &'static str {
    match r {
        aquifer_math::lugeon::LugeonFlowRegime::Laminar => tr(lang, "Laminar", "层流 (Laminar)"),
        aquifer_math::lugeon::LugeonFlowRegime::Turbulent => {
            tr(lang, "Turbulent", "紊流 (Turbulent)")
        }
        aquifer_math::lugeon::LugeonFlowRegime::Dilation => {
            tr(lang, "Dilation", "扩张流 (Dilation)")
        }
        aquifer_math::lugeon::LugeonFlowRegime::WashOut => tr(lang, "Wash-Out", "冲蚀流 (Wash-Out)"),
        aquifer_math::lugeon::LugeonFlowRegime::VoidFilling => {
            tr(lang, "Void Filling", "裂隙充填")
        }
        aquifer_math::lugeon::LugeonFlowRegime::InsufficientData => {
            tr(lang, "Insufficient", "数据不足")
        }
    }
}

fn horizontal_splitter(
    ui: &mut Ui,
    theme: &ThemeTokens,
    id: &str,
    frac: &mut f32,
    total_h: f32,
    min_f: f32,
    max_f: f32,
    invert: bool,
    default_f: f32,
) {
    let w = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(w, 6.0), egui::Sense::hover());
    let resp = ui.interact(rect, ui.scope_id().with(id), egui::Sense::click_and_drag());
    let hovered = resp.hovered() || resp.dragged();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        let df = dy / total_h.max(120.0);
        *frac = (*frac + if invert { -df } else { df }).clamp(min_f, max_f);
    }
    if resp.double_clicked() {
        *frac = default_f;
    }
    let p = ui.painter();
    let cy = rect.center().y;
    let line_col = if hovered { theme.accent } else { theme.border };
    p.line_segment(
        [egui::Pos2::new(rect.left(), cy), egui::Pos2::new(rect.right(), cy)],
        egui::Stroke::new(if hovered { 1.5 } else { 1.0 }, line_col),
    );
    let grip_w = 46.0;
    let grip_r = egui::Rect::from_center_size(
        egui::Pos2::new(rect.center().x, cy),
        egui::Vec2::new(grip_w, 3.5),
    );
    p.rect_filled(
        grip_r,
        2.0,
        if hovered {
            theme.accent
        } else {
            theme.text_muted.linear_multiply(0.50)
        },
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpingPlotMode {
    LogLog,
    SemiLogTime,
    Linear,
    RecoveryHorner,
    DistanceDrawdown,
    StepSpecificDrawdown,
    Residuals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryDockTab {
    ResidualsData,
    SolverConvergence,
    LithologyMatch,
}

/// State for the interactive Solinst / Diver / HOBO / Excel logger CSV column-mapping wizard.
#[derive(Debug, Clone)]
pub struct LoggerImportWizardState {
    pub open: bool,
    pub raw_text: String,
    pub skip_rows: usize,
    pub time_col: usize,
    pub use_clock_col: bool,
    pub clock_col: usize,
    pub value_col: usize,
    pub time_unit: TimeUnit,
    pub level_unit: LengthUnit,
    pub to_recovery: bool,
}

impl Default for LoggerImportWizardState {
    fn default() -> Self {
        Self {
            open: false,
            raw_text: String::new(),
            skip_rows: 1,
            time_col: 0,
            use_clock_col: false,
            clock_col: 1,
            value_col: 1,
            time_unit: TimeUnit::Minute,
            level_unit: LengthUnit::Meter,
            to_recovery: false,
        }
    }
}

pub struct UiScratchState {
    pub plot_mode: PumpingPlotMode,
    pub dock_tab: TelemetryDockTab,
    pub show_derivative: bool,
    pub visual_match_drag: bool,
    pub selected_series_idx: usize,
    pub water_level_edit_recovery: bool,
    pub csv_paste_buf: String,
    pub pre_test_end_disp: f64,
    pub convert_units_existing: bool,
    pub site_opts: SiteMapOptions,
    pub contour_eval_time_s: f64,
    pub pred_horizon_days: f64,
    /// Active inline edit buffer for a forecast probe name: (probe index, text).
    pub target_rename_edit: Option<(usize, String)>,
    /// Active inline edit buffer for the selected forecast scheme: (scenario index, text).
    pub scheme_rename_edit: Option<(usize, String)>,
    pub new_analysis_method: PumpingMethod,
    pub slug_csv_buf: String,
    pub lugeon_csv_buf: String,
    pub cached_site_grid: Option<(u64, aquifer_core::spatial::DrawdownGrid)>,
    pub show_report_template_panel: bool,
    pub report_show_raw_md: bool,
    pub levels_view_baseline: bool,
    pub slug_time_in_seconds: bool,
    pub site_inspector_tab: u8,
    pub pred_hydrograph_log_x: bool,
    pub analysis_dock_fraction: f32,
    pub levels_plot_fraction: f32,
    pub logger_wizard: LoggerImportWizardState,
    pub report_zoom: f32,
    pub cached_logo_tex: Option<(u64, egui::TextureHandle, [u32; 2])>,
    pub status_banner: String,
    pub hover_telemetry: String,
}

impl Default for UiScratchState {
    fn default() -> Self {
        Self {
            plot_mode: PumpingPlotMode::LogLog,
            dock_tab: TelemetryDockTab::ResidualsData,
            show_derivative: true,
            visual_match_drag: false,
            selected_series_idx: 0,
            water_level_edit_recovery: false,
            csv_paste_buf: String::new(),
            pre_test_end_disp: 0.0,
            convert_units_existing: true,
            site_opts: SiteMapOptions::default(),
            contour_eval_time_s: 86_400.0,
            pred_horizon_days: 30.0,
            target_rename_edit: None,
            scheme_rename_edit: None,
            new_analysis_method: PumpingMethod::CooperJacobTime,
            slug_csv_buf: String::new(),
            lugeon_csv_buf: String::new(),
            cached_site_grid: None,
            show_report_template_panel: false,
            report_show_raw_md: false,
            levels_view_baseline: false,
            slug_time_in_seconds: true,
            site_inspector_tab: 0,
            pred_hydrograph_log_x: true,
            analysis_dock_fraction: 0.295,
            levels_plot_fraction: 0.56,
            logger_wizard: LoggerImportWizardState::default(),
            report_zoom: 1.0,
            cached_logo_tex: None,
            status_banner: String::new(),
            hover_telemetry: String::new(),
        }
    }
}

#[derive(Default)]
pub struct SetupActions {
    pub load_sample: Option<SampleKind>,
    pub open_project: bool,
    pub open_recent: Option<String>,
    pub import_file: bool,
    pub go_to_analysis: bool,
    pub open_cross_section: bool,
}

pub fn show_tab_setup(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    theme: &ThemeTokens,
    lang: Lang,
    _recent_files: &[String],
) -> SetupActions {
    let mut actions = SetupActions::default();
    ScrollArea::vertical().show(ui, |ui| {
        let mut setup_dirty = false;

        // Layer 1: Clean 2-Column Top Cards (Project Info & Stratigraphy | Interactive Cross-Section Preview)
        asymmetric_columns(ui, 0.58, 300.0, 12.0, |left_col, right_col| {
            surface_card(left_col, theme, |ui| {
                ui.set_min_height(166.0);
                card_header(
                    ui,
                    theme,
                    tr(lang, "Project Info & Stratigraphy", "工程基本信息与场地地层"),
                    None,
                );
                let lith_sel = lithology_catalog()
                    .iter()
                    .find(|l| l.name_en == engine.project.metadata.lithology)
                    .map(|l| {
                        if lang == Lang::Zh {
                            format!("{} ({})", l.name_zh, l.name_en)
                        } else {
                            l.name_en.to_owned()
                        }
                    })
                    .unwrap_or_else(|| engine.project.metadata.lithology.clone());
                ui.columns(2, |cols| {
                    let lbl_w = 58.0;
                    let lw = (cols[0].available_width() - lbl_w - 10.0).max(120.0);
                    let rw = (cols[1].available_width() - lbl_w - 10.0).max(120.0);
                    Grid::new("meta_left_grid")
                        .num_columns(2)
                        .min_col_width(lbl_w)
                        .spacing([8.0, 6.0])
                        .show(&mut cols[0], |ui| {
                            ui.label(tr(lang, "Project", "工程名称"));
                            setup_dirty |= ui
                                .add_sized(
                                    [lw, 28.0],
                                    egui::TextEdit::singleline(&mut engine.project.metadata.name)
                                        .hint_text(tr(lang, "e.g. North Valley Test", "例如：某水源地抽水试验工程")),
                                )
                                .changed();
                            ui.end_row();
                            ui.label(tr(lang, "Site", "场地名称"));
                            setup_dirty |= ui
                                .add_sized(
                                    [lw, 28.0],
                                    egui::TextEdit::singleline(&mut engine.project.metadata.site_name)
                                        .hint_text(tr(lang, "e.g. Sector A Wellfield", "例如：A 区试验场地")),
                                )
                                .changed();
                            ui.end_row();
                            ui.label(tr(lang, "Lithology", "主要岩性"));
                            egui::ComboBox::from_id_salt("lith_combo")
                                .width(lw)
                                .truncate()
                                .selected_text(lith_sel)
                                .show_ui(ui, |ui| {
                                    for l in lithology_catalog() {
                                        let label = if lang == Lang::Zh {
                                            format!("{} ({})", l.name_zh, l.name_en)
                                        } else {
                                            l.name_en.to_owned()
                                        };
                                        setup_dirty |= ui
                                            .selectable_value(
                                                &mut engine.project.metadata.lithology,
                                                l.name_en.to_owned(),
                                                label,
                                            )
                                            .changed();
                                    }
                                });
                            ui.end_row();
                        });
                    Grid::new("meta_right_grid")
                        .num_columns(2)
                        .min_col_width(lbl_w)
                        .spacing([8.0, 6.0])
                        .show(&mut cols[1], |ui| {
                            ui.label(tr(lang, "Project ID", "项目编号"));
                            setup_dirty |= ui
                                .add_sized(
                                    [rw, 28.0],
                                    egui::TextEdit::singleline(&mut engine.project.metadata.project_number)
                                        .hint_text(tr(lang, "e.g. AQ-2026-001", "例如：AQ-2026-001")),
                                )
                                .changed();
                            ui.end_row();
                            ui.label(tr(lang, "Date", "编制日期"));
                            setup_dirty |= ui
                                .add_sized(
                                    [rw, 28.0],
                                    egui::TextEdit::singleline(&mut engine.project.metadata.date_str)
                                        .hint_text("YYYY-MM-DD"),
                                )
                                .changed();
                            ui.end_row();
                            ui.label(tr(lang, "CRS", "坐标系"));
                            setup_dirty |= ui
                                .add_sized(
                                    [rw, 28.0],
                                    egui::TextEdit::singleline(&mut engine.project.metadata.coordinate_system)
                                        .hint_text(tr(lang, "Local XY (m)", "局部坐标 XY (m)")),
                                )
                                .changed();
                            ui.end_row();
                        });
                });

                if let Some(pt) = engine.project.pumping_tests.get_mut(engine.active_pumping_test) {
                    ui.add_space(4.0);
                    hairline_h(ui, theme.border_subtle);
                    ui.add_space(4.0);
                    let aq_lbl = |k: AquiferKind| match k {
                        AquiferKind::Confined => tr(lang, "Confined", "承压含水层"),
                        AquiferKind::Unconfined => tr(lang, "Unconfined", "潜水含水层"),
                        AquiferKind::LeakyConfined => tr(lang, "Leaky Confined", "越流承压含水层"),
                        AquiferKind::FracturedDualPorosity => tr(lang, "Dual-Porosity Fractured", "双重介质裂隙含水层"),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            RichText::new(tr(lang, "Aquifer Model:", "含水层概念模型:"))
                                .size(11.2)
                                .color(theme.text_muted),
                        );
                        egui::ComboBox::from_id_salt("aq_kind_combo")
                            .width(142.0)
                            .selected_text(aq_lbl(pt.aquifer_kind))
                            .show_ui(ui, |ui| {
                                for k in [
                                    AquiferKind::Confined,
                                    AquiferKind::Unconfined,
                                    AquiferKind::LeakyConfined,
                                    AquiferKind::FracturedDualPorosity,
                                ] {
                                    setup_dirty |= ui
                                        .selectable_value(&mut pt.aquifer_kind, k, aq_lbl(k))
                                        .changed();
                                }
                            });
                        ui.label(
                            RichText::new(format!(
                                "{} b ({}):",
                                tr(lang, "Thickness", "厚度"),
                                engine.project.units.dimensions
                            ))
                            .size(11.2)
                            .color(theme.text_muted),
                        );
                        let mut b_disp = engine.project.units.dimensions.from_si(pt.aquifer_thickness_m);
                        if ui
                            .add_sized(
                                [72.0, 28.0],
                                egui::DragValue::new(&mut b_disp).speed(0.5).range(0.1..=5000.0),
                            )
                            .changed()
                        {
                            pt.aquifer_thickness_m = engine.project.units.dimensions.to_si(b_disp);
                            setup_dirty = true;
                        }
                    });
                }
            });

            // Right column: Interactive Well & Aquifer Cross-Section Preview (Unit settings live in Band 1 popover)
            surface_card(right_col, theme, |ui| {
                ui.set_min_height(166.0);
                card_header(
                    ui,
                    theme,
                    tr(lang, "Site Cross-Section Overview", "场地钻孔与含水层概览"),
                    None,
                );
                if render_well_aquifer_schematic(
                    ui,
                    theme,
                    &engine.project,
                    engine.active_pumping_test,
                    engine.active_pumping_analysis,
                    lang,
                    124.0,
                ) {
                    actions.open_cross_section = true;
                }
                ui.add_space(3.0);
                let dim = engine.project.units.dimensions;
                let info = if let Some(pt) = engine.project.pumping_tests.get(engine.active_pumping_test) {
                    format!(
                        "{}: {}  ·  b = {} {}  ·  {}: {}",
                        tr(lang, "Wells", "井数"),
                        engine.project.wells.len(),
                        fmt_compact(dim.from_si(pt.aquifer_thickness_m)),
                        dim,
                        tr(lang, "Boundaries", "边界"),
                        engine.project.boundaries.len()
                    )
                } else {
                    format!(
                        "{}: {}  ·  {}: {}",
                        tr(lang, "Wells", "井数"),
                        engine.project.wells.len(),
                        tr(lang, "Boundaries", "边界"),
                        engine.project.boundaries.len()
                    )
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(info).size(10.6).color(theme.text_muted));
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if ghost_button(ui, theme, tr(lang, "Enlarge CAD View", "放大详图")).clicked() {
                            actions.open_cross_section = true;
                        }
                    });
                });
            });
        });

        ui.add_space(8.0);

        // Layer 2: Full-width Well Inventory Table (creation unified in top Ribbon)
        surface_card(ui, theme, |ui| {
            card_header(
                ui,
                theme,
                tr(lang, "Wells Geometry & Locations", "试验井群与钻孔结构台账"),
                None,
            );
            if engine.project.wells.is_empty() {
                ui.add_space(10.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "No wells configured yet — use '+ Add Well ▾' or 'Import CSV/DXF' in the top Ribbon.",
                            "暂无水井数据 — 请点击顶部功能区「+ 添加水井 ▾」或「导入井位/DXF」录入井位台账。",
                        ))
                        .size(11.4)
                        .color(theme.text_muted),
                    );
                });
                ui.add_space(10.0);
            } else {
            let dim = engine.project.units.dimensions;
            let mut remove_idx = None;
            let well_col_w = ((ui.available_width() - 340.0) / 9.2).clamp(46.0, 96.0);
            let pw_origin: Option<(String, f64, f64)> = engine
                .project
                .pumping_tests
                .get(engine.active_pumping_test)
                .and_then(|pt| engine.project.wells.iter().find(|w| w.id == pt.pumping_well_id))
                .or_else(|| engine.project.wells.iter().find(|w| w.role == WellRole::Pumping))
                .map(|w| (w.id.clone(), w.x_m, w.y_m));
            let role_lbl = |r: WellRole| match r {
                WellRole::Pumping => tr(lang, "Pumping", "抽水井"),
                WellRole::Observation => tr(lang, "Observation", "观测井"),
                WellRole::Piezometer => tr(lang, "Piezometer", "测压管"),
                WellRole::SlugWell => tr(lang, "Slug Well", "微水试验井"),
                WellRole::PackerBorehole => tr(lang, "Packer Borehole", "压水钻孔"),
            };
            Grid::new("wells_table")
                .striped(true)
                .min_col_width(well_col_w)
                .spacing([6.0, 3.0])
                .show(ui, |ui| {
                ui.label(RichText::new(tr(lang, "Name", "井号")).strong().size(11.0));
                ui.label(RichText::new(tr(lang, "Role", "类型")).strong().size(11.0));
                ui.label(RichText::new(format!("r ({dim})")).strong().size(11.0));
                ui.label(RichText::new(format!("X ({dim})")).strong().size(11.0));
                ui.label(RichText::new(format!("Y ({dim})")).strong().size(11.0));
                ui.label(RichText::new(format!("{} ({dim})", tr(lang, "Elev.", "地面标高"))).strong().size(11.0));
                ui.label(RichText::new(format!("{} ({dim})", tr(lang, "SWL", "静水位"))).strong().size(11.0));
                ui.label(RichText::new(format!("rc ({dim})")).strong().size(11.0));
                ui.label(RichText::new(format!("rw ({dim})")).strong().size(11.0));
                ui.label(RichText::new(format!("{} ({dim})", tr(lang, "Scr Top", "滤网顶"))).strong().size(11.0));
                ui.label(RichText::new(format!("{} ({dim})", tr(lang, "Scr Bot", "滤网底"))).strong().size(11.0));
                ui.label("");
                ui.end_row();

                for (idx, w) in engine.project.wells.iter_mut().enumerate() {
                    setup_dirty |= ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(104.0)).changed();
                    egui::ComboBox::from_id_salt(format!("wrole_{idx}"))
                        .width(84.0)
                        .selected_text(role_lbl(w.role))
                        .show_ui(ui, |ui| {
                            for r in [
                                WellRole::Pumping,
                                WellRole::Observation,
                                WellRole::Piezometer,
                                WellRole::SlugWell,
                                WellRole::PackerBorehole,
                            ] {
                                setup_dirty |= ui.selectable_value(&mut w.role, r, role_lbl(r)).changed();
                            }
                        });
                    let r_txt = match &pw_origin {
                        Some((pid, _, _)) if pid == &w.id => tr(lang, "PW", "主井").to_owned(),
                        Some((_, px, py)) => fmt_compact(dim.from_si((w.x_m - px).hypot(w.y_m - py))),
                        None => "—".to_owned(),
                    };
                    ui.label(RichText::new(r_txt).monospace().size(10.8).color(theme.accent));
                    let mut x = dim.from_si(w.x_m);
                    if ui.add(egui::DragValue::new(&mut x).speed(0.5)).changed() {
                        w.x_m = dim.to_si(x);
                        setup_dirty = true;
                    }
                    let mut y = dim.from_si(w.y_m);
                    if ui.add(egui::DragValue::new(&mut y).speed(0.5)).changed() {
                        w.y_m = dim.to_si(y);
                        setup_dirty = true;
                    }
                    let mut elev = dim.from_si(w.ground_elevation_m);
                    if ui.add(egui::DragValue::new(&mut elev).speed(0.2)).changed() {
                        w.ground_elevation_m = dim.to_si(elev);
                        setup_dirty = true;
                    }
                    let mut swl = dim.from_si(w.static_water_depth_m);
                    if ui.add(egui::DragValue::new(&mut swl).speed(0.1).range(0.0..=2000.0)).changed() {
                        w.static_water_depth_m = dim.to_si(swl);
                        setup_dirty = true;
                    }
                    let mut rc = dim.from_si(w.casing_radius_m);
                    if ui.add(egui::DragValue::new(&mut rc).speed(0.005).range(0.001..=5.0)).changed() {
                        w.casing_radius_m = dim.to_si(rc);
                        setup_dirty = true;
                    }
                    let mut rw = dim.from_si(w.borehole_radius_m);
                    if ui.add(egui::DragValue::new(&mut rw).speed(0.005).range(0.001..=5.0)).changed() {
                        w.borehole_radius_m = dim.to_si(rw);
                        setup_dirty = true;
                    }
                    let mut st = dim.from_si(w.screen_top_depth_m);
                    if ui.add(egui::DragValue::new(&mut st).speed(0.2)).changed() {
                        w.screen_top_depth_m = dim.to_si(st);
                        setup_dirty = true;
                    }
                    let mut sb = dim.from_si(w.screen_bottom_depth_m);
                    if ui.add(egui::DragValue::new(&mut sb).speed(0.2)).changed() {
                        w.screen_bottom_depth_m = dim.to_si(sb);
                        setup_dirty = true;
                    }
                    if icon_delete_btn(ui, theme).on_hover_text(tr(lang, "Delete well", "删除该水井")).clicked() {
                        remove_idx = Some(idx);
                    }
                    ui.end_row();
                }
            });
            if let Some(idx) = remove_idx {
                engine.dispatch(EngineCommand::RemoveWell(idx));
            }
            // Live inline well-geometry & duplicate-name validation strip
            let mut well_issues: Vec<String> = Vec::new();
            let mut seen_names: Vec<&str> = Vec::new();
            for w in &engine.project.wells {
                let nm = w.name.trim();
                if !nm.is_empty() {
                    if seen_names.contains(&nm) {
                        well_issues.push(if lang == Lang::Zh {
                            format!("重复井号：{nm}")
                        } else {
                            format!("Duplicate well name: {nm}")
                        });
                    } else {
                        seen_names.push(nm);
                    }
                }
                if w.borehole_radius_m + 1e-6 < w.casing_radius_m {
                    well_issues.push(if lang == Lang::Zh {
                        format!("{nm}: 钻孔半径 rw < 套管半径 rc")
                    } else {
                        format!("{nm}: rw < rc")
                    });
                }
                if w.screen_bottom_depth_m <= w.screen_top_depth_m + 1e-4 {
                    well_issues.push(if lang == Lang::Zh {
                        format!("{nm}: 滤网底深 ≤ 滤网顶深")
                    } else {
                        format!("{nm}: screen bottom <= top")
                    });
                }
            }
            if !well_issues.is_empty() {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(theme.bg_panel)
                    .stroke(egui::Stroke::new(1.0, theme.warning.linear_multiply(0.55)))
                    .corner_radius(egui::CornerRadius::same(3))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("⚠ {}", well_issues.join("  ·  ")))
                                .size(10.8)
                                .color(theme.warning),
                        );
                    });
            }
            ui.add_space(4.0);
            hairline_h(ui, theme.border_subtle);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if secondary_button(ui, theme, tr(lang, "+ Observation Well", "+ 添加观测井")).clicked() {
                    let n = engine.project.wells.len() + 1;
                    let swl = engine.project.wells.first().map(|w| w.static_water_depth_m).unwrap_or(5.0);
                    let aq_top = engine.project.wells.first().map(|w| w.aquifer_top_depth_m).unwrap_or(10.0);
                    let aq_b = engine.project.wells.first().map(|w| w.aquifer_thickness_m).unwrap_or(20.0);
                    let res = engine.dispatch(EngineCommand::AddWell(Well {
                        id: format!("mw_{n}"),
                        name: format!("MW-{n}"),
                        role: WellRole::Observation,
                        x_m: (n as f64 - 1.0) * 25.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.05,
                        borehole_radius_m: 0.08,
                        screen_top_depth_m: aq_top,
                        screen_bottom_depth_m: aq_top + aq_b,
                        static_water_depth_m: swl,
                        aquifer_top_depth_m: aq_top,
                        aquifer_thickness_m: aq_b,
                    }));
                    state.status_banner = res.message;
                }
                if secondary_button(ui, theme, tr(lang, "+ Pumping Well", "+ 添加抽水井")).clicked() {
                    let n = engine.project.wells.len() + 1;
                    let swl = engine.project.wells.first().map(|w| w.static_water_depth_m).unwrap_or(5.0);
                    let aq_top = engine.project.wells.first().map(|w| w.aquifer_top_depth_m).unwrap_or(10.0);
                    let aq_b = engine.project.wells.first().map(|w| w.aquifer_thickness_m).unwrap_or(20.0);
                    let res = engine.dispatch(EngineCommand::AddWell(Well {
                        id: format!("pw_{n}"),
                        name: format!("PW-{n}"),
                        role: WellRole::Pumping,
                        x_m: 0.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.15,
                        borehole_radius_m: 0.20,
                        screen_top_depth_m: aq_top,
                        screen_bottom_depth_m: aq_top + aq_b,
                        static_water_depth_m: swl,
                        aquifer_top_depth_m: aq_top,
                        aquifer_thickness_m: aq_b,
                    }));
                    state.status_banner = res.message;
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Units in top-right bar",
                            "右上角可随时切换单位",
                        ))
                        .size(10.4)
                        .color(theme.text_muted),
                    );
                });
            });
            }
        });

        ui.add_space(8.0);

        // Layer 3: Full-width Compact Aquifer Boundaries Card (creation unified in top Ribbon; no redundant mini-map)
        surface_card(ui, theme, |ui| {
            card_header(
                ui,
                theme,
                tr(lang, "Aquifer Boundaries (Image Wells)", "含水层边界条件 (镜像井法)"),
                None,
            );
            let dim = engine.project.units.dimensions;
            let mut rem_b = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if engine.project.boundaries.is_empty() {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Infinite-acting lateral extent (no linear boundaries).",
                            "当前为无限延伸含水层（未设置线状边界）。",
                        ))
                        .small()
                        .color(theme.text_muted),
                    );
                }
                if secondary_button(ui, theme, tr(lang, "+ No-Flow Barrier", "+ 隔水边界")).clicked() {
                    let n = engine.project.boundaries.len() + 1;
                    let res = engine.dispatch(EngineCommand::AddBoundary(
                        aquifer_math::pumping::LinearBoundary2D {
                            name: format!("Barrier {n}"),
                            kind: LinearBoundaryKind::BarrierNoFlow,
                            x1_m: -100.0, y1_m: -120.0, x2_m: -100.0, y2_m: 120.0,
                        },
                    ));
                    state.status_banner = res.message;
                }
                if secondary_button(ui, theme, tr(lang, "+ Recharge River", "+ 补给边界")).clicked() {
                    let n = engine.project.boundaries.len() + 1;
                    let res = engine.dispatch(EngineCommand::AddBoundary(
                        aquifer_math::pumping::LinearBoundary2D {
                            name: format!("Recharge {n}"),
                            kind: LinearBoundaryKind::RechargeConstantHead,
                            x1_m: 100.0, y1_m: -120.0, x2_m: 100.0, y2_m: 120.0,
                        },
                    ));
                    state.status_banner = res.message;
                }
            });
            for (idx, b) in engine.project.boundaries.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized([150.0, 28.0], egui::TextEdit::singleline(&mut b.name));
                    let kind_txt = match b.kind {
                        LinearBoundaryKind::BarrierNoFlow => tr(lang, "Barrier", "隔水"),
                        LinearBoundaryKind::RechargeConstantHead => tr(lang, "Recharge", "补给"),
                    };
                    ui.colored_label(
                        match b.kind {
                            LinearBoundaryKind::BarrierNoFlow => theme.boundary_barrier,
                            LinearBoundaryKind::RechargeConstantHead => theme.boundary_recharge,
                        },
                        kind_txt,
                    );
                    let (mut x1, mut y1, mut x2, mut y2) = (
                        dim.from_si(b.x1_m),
                        dim.from_si(b.y1_m),
                        dim.from_si(b.x2_m),
                        dim.from_si(b.y2_m),
                    );
                    ui.label("P1:");
                    if ui.add(egui::DragValue::new(&mut x1).speed(1.0)).changed() {
                        b.x1_m = dim.to_si(x1);
                        setup_dirty = true;
                    }
                    if ui.add(egui::DragValue::new(&mut y1).speed(1.0)).changed() {
                        b.y1_m = dim.to_si(y1);
                        setup_dirty = true;
                    }
                    ui.label("P2:");
                    if ui.add(egui::DragValue::new(&mut x2).speed(1.0)).changed() {
                        b.x2_m = dim.to_si(x2);
                        setup_dirty = true;
                    }
                    if ui.add(egui::DragValue::new(&mut y2).speed(1.0)).changed() {
                        b.y2_m = dim.to_si(y2);
                        setup_dirty = true;
                    }
                    if icon_delete_btn(ui, theme).clicked() {
                        rem_b = Some(idx);
                    }
                });
            }
            if let Some(i) = rem_b {
                engine.dispatch(EngineCommand::RemoveBoundary(i));
            }
        });

        if setup_dirty {
            engine.mark_dirty_and_recompute();
        }
        actions
    })
    .inner
}

pub fn show_tab_discharge(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    theme: &ThemeTokens,
    lang: Lang,
) -> bool {
    let units = engine.project.units.clone();
    let well_choices: Vec<(String, String)> = engine
        .project
        .wells
        .iter()
        .map(|w| (w.id.clone(), w.name.clone()))
        .collect();
    let Some(pt) = engine.project.pumping_tests.get_mut(engine.active_pumping_test) else {
        let (add_pt, go_setup) = empty_module_guide(
            ui,
            theme,
            tr(lang, "No Pumping Test in Current Project", "当前工程暂无抽水试验数据"),
            tr(
                lang,
                "All top tabs operate on the same project. Dots mark modules without data yet.",
                "顶部页签始终操作同一份工程；带浅圆点的页签表示该模块暂未录入数据。",
            ),
            tr(lang, "+ New Blank Pumping Test", "+ 新建空白抽水试验"),
            tr(lang, "Go to Project & Wells", "返回工程与井群"),
            tr(
                lang,
                "Tip: Use 'Samples ▾' in the toolbar to load a built-in pumping example with data.",
                "提示：如需体验含演示数据的抽水算例，可点击工具栏左上角「示例 ▾」。",
            ),
        );
        if add_pt {
            let wid = Some(crate::pick_well_for_role(
                &engine.project.wells,
                &[WellRole::Pumping],
                "pw1",
            ));
            let n = engine.project.pumping_tests.len() + 1;
            let _ = engine.dispatch(EngineCommand::AddBlankPumpingTest {
                name: format!("Pumping Test {n}"),
                pumping_well_id: wid,
                aquifer_kind: AquiferKind::Confined,
                aquifer_thickness_m: 20.0,
            });
        }
        return go_setup;
    };

    let mut disc_dirty = false;
    let avail_h = ui.available_height().max(480.0);
    asymmetric_columns(ui, 0.36, 480.0, 0.0, |left_col, right_col| {
        let split_x = right_col.max_rect().left();
        let top_y = left_col.max_rect().top();
        let bot_y = left_col.max_rect().bottom().max(top_y + avail_h);
        left_col.painter().line_segment(
            [egui::Pos2::new(split_x, top_y), egui::Pos2::new(split_x, bot_y)],
            egui::Stroke::new(1.0, theme.border),
        );

        let t_total_s = pt.pumping_duration_s.max(
            pt.discharge_schedule.last().map(|s| s.start_time_s).unwrap_or(0.0),
        );
        let mut total_vol_m3 = 0.0_f64;
        for (idx, st) in pt.discharge_schedule.iter().enumerate() {
            let next_t = pt.discharge_schedule.get(idx + 1).map(|n| n.start_time_s).unwrap_or(t_total_s);
            if next_t > st.start_time_s {
                total_vol_m3 += st.rate_m3s * (next_t - st.start_time_s);
            }
        }
        let vol_unit = if units.dimensions == LengthUnit::Foot { "ft³" } else { "m³" };
        let vol_disp = if units.dimensions == LengthUnit::Foot { total_vol_m3 * 35.3146667 } else { total_vol_m3 };

        docked_pane(left_col, theme.bg_card, egui::Margin::symmetric(12, 10), |ui| {
            ui.set_min_height((avail_h - 20.0).max(420.0));
            ScrollArea::vertical().id_salt("disc_left_scroll").show(ui, |ui| {
                card_header(ui, theme, tr(lang, "Pumping Test Schedule", "抽水试验流量调度"), None);
                Grid::new("disc_meta_grid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(RichText::new(tr(lang, "Test Name", "试验名称")).size(11.2).color(theme.text_muted));
                    disc_dirty |= ui.add_sized([(ui.available_width() - 4.0).max(140.0), 28.0], egui::TextEdit::singleline(&mut pt.name)).changed();
                    ui.end_row();
                    let pw_lbl = well_choices.iter().find(|(id, _)| id == &pt.pumping_well_id).map(|(_, n)| n.as_str()).unwrap_or(&pt.pumping_well_id);
                    ui.label(RichText::new(tr(lang, "Pump Well", "主抽水井")).size(11.2).color(theme.text_muted));
                    egui::ComboBox::from_id_salt("disc_pw_combo").width(156.0).selected_text(pw_lbl).show_ui(ui, |ui| {
                        for (wid, wname) in &well_choices {
                            disc_dirty |= ui.selectable_value(&mut pt.pumping_well_id, wid.clone(), wname).changed();
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new(format!("{} ({})", tr(lang, "Duration", "抽水历时"), units.time)).size(11.2).color(theme.text_muted));
                    let mut dur_disp = units.time.from_si(pt.pumping_duration_s);
                    if ui.add_sized([110.0, 28.0], egui::DragValue::new(&mut dur_disp).speed(10.0).range(1.0..=1e9)).changed() {
                        pt.pumping_duration_s = units.time.to_si(dur_disp);
                        disc_dirty = true;
                    }
                    ui.end_row();
                });

                ui.add_space(10.0);
                let n_steps_s = pt.discharge_schedule.len().to_string();
                let dur_s = format!("{} {}", fmt_compact(units.time.from_si(t_total_s)), units.time);
                let vol_s = format!("{} {vol_unit}", fmt_compact(vol_disp));
                kpi_typographic_bar(
                    ui,
                    theme,
                    &[
                        (tr(lang, "Steps", "阶梯数"), &n_steps_s, theme.text_primary),
                        (tr(lang, "Total Dur.", "总历时"), &dur_s, theme.text_primary),
                        (tr(lang, "Cum. Volume", "累计抽水量"), &vol_s, theme.accent),
                    ],
                    |_| {},
                );

                ui.add_space(4.0);
                let mut remove_idx = None;
                let step_meta: Vec<(f64, f64)> = (0..pt.discharge_schedule.len())
                    .map(|i| {
                        let t0 = pt.discharge_schedule[i].start_time_s;
                        let t1 = pt
                            .discharge_schedule
                            .get(i + 1)
                            .map(|s| s.start_time_s)
                            .unwrap_or(t_total_s);
                        let dt = (t1 - t0).max(0.0);
                        (dt, pt.discharge_schedule[i].rate_m3s * dt)
                    })
                    .collect();
                let data_col_w = ((ui.available_width() - 188.0) * 0.5).clamp(58.0, 96.0);
                Grid::new("disc_grid")
                    .striped(true)
                    .num_columns(6)
                    .min_col_width(22.0)
                    .spacing([6.0, 4.5])
                    .show(ui, |ui| {
                        ui.label(RichText::new("#").size(10.5).strong().color(theme.text_muted));
                        ui.label(RichText::new(format!("{} ({})", tr(lang, "Start", "开始"), units.time)).size(10.5).strong().color(theme.text_muted));
                        ui.label(RichText::new(format!("Δt ({})", units.time)).size(10.5).strong().color(theme.text_muted));
                        ui.label(RichText::new(format!("Q ({})", units.discharge)).size(10.5).strong().color(theme.text_muted));
                        ui.label(RichText::new(format!("{} ({vol_unit})", tr(lang, "Vol", "水量"))).size(10.5).strong().color(theme.text_muted));
                        ui.label("");
                        ui.end_row();
                        let n_steps = pt.discharge_schedule.len();
                        for (i, st) in pt.discharge_schedule.iter_mut().enumerate() {
                            let (dt_s, vol_m3) = step_meta[i];
                            let vol_st = if units.dimensions == LengthUnit::Foot {
                                vol_m3 * 35.3146667
                            } else {
                                vol_m3
                            };
                            ui.label(RichText::new(format!("{}", i + 1)).monospace().size(10.8).color(theme.text_muted));
                            let mut t_d = units.time.from_si(st.start_time_s);
                            if ui.add_sized([data_col_w, 24.0], egui::DragValue::new(&mut t_d).speed(1.0).range(0.0..=1e9)).changed() {
                                st.start_time_s = units.time.to_si(t_d);
                                disc_dirty = true;
                            }
                            ui.label(RichText::new(fmt_compact(units.time.from_si(dt_s))).monospace().size(10.6).color(theme.text_muted));
                            let mut q_d = units.discharge.from_si(st.rate_m3s);
                            if ui.add_sized([data_col_w, 24.0], egui::DragValue::new(&mut q_d).speed(1.0).range(0.0..=1e9)).changed() {
                                st.rate_m3s = units.discharge.to_si(q_d);
                                disc_dirty = true;
                            }
                            ui.label(RichText::new(format!("{vol_st:.2}")).monospace().size(10.6).color(theme.accent));
                            if n_steps > 1 {
                                if icon_delete_btn(ui, theme).clicked() {
                                    remove_idx = Some(i);
                                    disc_dirty = true;
                                }
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
                if let Some(i) = remove_idx {
                    pt.discharge_schedule.remove(i);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, theme, tr(lang, "+ Add Step", "+ 添加阶梯")).clicked() {
                        let last_t = pt.discharge_schedule.last().map(|s| s.start_time_s).unwrap_or(0.0);
                        let last_q = pt.discharge_schedule.last().map(|s| s.rate_m3s).unwrap_or(0.01);
                        pt.discharge_schedule.push(DischargeStep {
                            start_time_s: last_t + 3600.0,
                            rate_m3s: last_q * 1.25,
                        });
                        if pt.pumping_duration_s <= last_t + 3600.0 {
                            pt.pumping_duration_s = last_t + 7200.0;
                        }
                        disc_dirty = true;
                    }
                    if let Some((wid, wname)) = well_choices.iter().find(|(id, _)| *id != pt.pumping_well_id && !pt.extra_pumping_wells.iter().any(|(e, _)| e == id))
                        && secondary_button(ui, theme, &format!("+ {}: {wname}", tr(lang, "Joint Well", "联合抽水井"))).clicked()
                    {
                        pt.extra_pumping_wells.push((wid.clone(), vec![DischargeStep { start_time_s: 0.0, rate_m3s: 0.005 }]));
                        disc_dirty = true;
                    }
                });

                if !pt.extra_pumping_wells.is_empty() {
                    ui.add_space(8.0);
                    hairline_h(ui, theme.border_subtle);
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr(lang, "Joint Pumping Wells", "联合抽水井调度")).size(11.0).strong());
                    let mut rem_extra = None;
                    for (ei, (wid, sched)) in pt.extra_pumping_wells.iter_mut().enumerate() {
                        let wname = well_choices.iter().find(|(id, _)| id == wid).map(|(_, n)| n.as_str()).unwrap_or(wid.as_str());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("{wname}:")).strong().size(11.0));
                            if let Some(first) = sched.first_mut() {
                                let mut t_d = units.time.from_si(first.start_time_s);
                                let mut q_d = units.discharge.from_si(first.rate_m3s);
                                ui.label("t₀:");
                                if ui.add_sized([66.0, 26.0], egui::DragValue::new(&mut t_d).speed(10.0).range(0.0..=1e9)).changed() {
                                    first.start_time_s = units.time.to_si(t_d);
                                    disc_dirty = true;
                                }
                                ui.label("Q:");
                                if ui.add_sized([68.0, 20.0], egui::DragValue::new(&mut q_d).speed(1.0).range(0.0..=1e9)).changed() {
                                    first.rate_m3s = units.discharge.to_si(q_d);
                                    disc_dirty = true;
                                }
                            }
                            if icon_delete_btn(ui, theme).clicked() {
                                rem_extra = Some(ei);
                            }
                        });
                    }
                    if let Some(ei) = rem_extra {
                        pt.extra_pumping_wells.remove(ei);
                        disc_dirty = true;
                    }
                }
                if disc_dirty {
                    pt.discharge_schedule.sort_by(|a, b| a.start_time_s.total_cmp(&b.start_time_s));
                    if let Some(last) = pt.discharge_schedule.last() && last.start_time_s >= pt.pumping_duration_s {
                        pt.pumping_duration_s = last.start_time_s + 3600.0;
                    }
                }
            });
        });

        // Right: Full-height Step Hydrograph
        docked_pane(right_col, theme.bg_card, egui::Margin::symmetric(14, 10), |ui| {
            let mut step_pts = Vec::new();
            let t_end = pt.pumping_duration_s.max(3600.0);
            for (idx, st) in pt.discharge_schedule.iter().enumerate() {
                let next_t = pt.discharge_schedule.get(idx + 1).map(|n| n.start_time_s).unwrap_or(t_end);
                let qd = units.discharge.from_si(st.rate_m3s);
                step_pts.push((units.time.from_si(st.start_time_s), qd));
                step_pts.push((units.time.from_si(next_t), qd));
            }
            let cfg = PlotConfig {
                title: tr(lang, "Pumping Rate Step Hydrograph", "抽水流量阶梯过程线").to_owned(),
                x_label: format!("{} ({})", tr(lang, "Elapsed Time", "历时"), units.time),
                y_label: format!("Q ({})", units.discharge),
                x_scale: AxisScale::Linear,
                y_scale: AxisScale::Linear,
                active_x_window: None,
                enable_match_drag: false,
            };
            let series = [PlotSeries {
                label: "Q(t)".to_owned(),
                color: theme.accent,
                points: step_pts,
                draw_line: true,
                draw_markers: true,
                line_width: 2.4,
                dashed: false,
            }];
            let plot_h = (avail_h - 32.0).clamp(320.0, 680.0);
            render_hydro_plot(ui, theme, &cfg, &series, plot_h);
        });
    });
    // Discharge edits mutate the project directly; refresh models & forecast schedules.
    if disc_dirty {
        engine.mark_dirty_and_recompute();
    } else {
        engine.sync_prediction_from_active();
    }
    false
}

pub fn show_tab_water_levels(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    theme: &ThemeTokens,
    lang: Lang,
    on_save_csv: &mut bool,
) -> bool {
    let units = engine.project.units.clone();
    let test_idx = engine.active_pumping_test;
    let Some(pt) = engine.project.pumping_tests.get(test_idx) else {
        let (add_pt, go_setup) = empty_module_guide(
            ui,
            theme,
            tr(lang, "No Pumping Test Water-Level Series", "当前工程暂无抽水试验水位序列"),
            tr(
                lang,
                "All top tabs operate on the same project. Dots mark modules without data yet.",
                "顶部页签始终操作同一份工程；带浅圆点的页签表示该模块暂未录入数据。",
            ),
            tr(lang, "+ New Blank Pumping Test", "+ 新建空白抽水试验"),
            tr(lang, "Go to Project & Wells", "返回工程与井群"),
            tr(
                lang,
                "Tip: Use 'Samples ▾' in the toolbar to load a built-in pumping example with data.",
                "提示：如需体验含演示数据的水位预处理算例，可点击工具栏左上角「示例 ▾」。",
            ),
        );
        if add_pt {
            let wid = Some(crate::pick_well_for_role(
                &engine.project.wells,
                &[WellRole::Pumping],
                "pw1",
            ));
            let n = engine.project.pumping_tests.len() + 1;
            let _ = engine.dispatch(EngineCommand::AddBlankPumpingTest {
                name: format!("Pumping Test {n}"),
                pumping_well_id: wid,
                aquifer_kind: AquiferKind::Confined,
                aquifer_thickness_m: 20.0,
            });
        }
        return go_setup;
    };
    let series_labels: Vec<(usize, String)> = pt
        .series
        .iter()
        .enumerate()
        .map(|(i, ts)| {
            let label = engine
                .project
                .wells
                .iter()
                .find(|w| w.id == ts.well_id)
                .map(|w| w.name.clone())
                .unwrap_or_else(|| ts.well_id.clone());
            (i, label)
        })
        .collect();
    let missing_wells: Vec<(String, String)> = engine
        .project
        .wells
        .iter()
        .filter(|w| !pt.series.iter().any(|s| s.well_id == w.id))
        .map(|w| (w.id.clone(), w.name.clone()))
        .collect();

    let _ = on_save_csv;

    let Some(series_empty) = engine
        .project
        .pumping_tests
        .get(test_idx)
        .map(|p| p.series.is_empty())
    else {
        return false;
    };
    if series_empty {
        let (add_obs, go_setup) = empty_module_guide(
            ui,
            theme,
            tr(lang, "No Observation Well Series in This Test", "当前试验尚未关联观测井水位序列"),
            tr(
                lang,
                "Add wells in 'Project & Wells' or import a CSV/XLSX logger file to populate drawdown readings.",
                "请先在「工程与井群」添加观测井，或点击顶部「导入 ▾ → 水位序列」导入 CSV/XLSX 自动水位计文件。",
            ),
            tr(lang, "Go to Project & Wells", "去添加井位"),
            tr(lang, "+ Create Default PW-1", "+ 快速创建 PW-1"),
            "",
        );
        if go_setup {
            engine.dispatch(EngineCommand::AddWell(Well {
                id: "pw1".to_owned(),
                name: "PW-1".to_owned(),
                role: WellRole::Pumping,
                x_m: 0.0,
                y_m: 0.0,
                ground_elevation_m: 100.0,
                casing_radius_m: 0.15,
                borehole_radius_m: 0.20,
                screen_top_depth_m: 10.0,
                screen_bottom_depth_m: 30.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 10.0,
                aquifer_thickness_m: 20.0,
            }));
            let _ = engine.dispatch(EngineCommand::AddWellSeries {
                test_idx,
                well_id: "pw1".to_owned(),
            });
        }
        return add_obs;
    }
    let Some(series_len) = engine
        .project
        .pumping_tests
        .get(test_idx)
        .map(|p| p.series.len())
    else {
        return false;
    };
    if series_len == 0 {
        return false;
    }
    state.selected_series_idx = state.selected_series_idx.min(series_len - 1);
    let s_idx = state.selected_series_idx;

    let avail_h = ui.available_height().max(480.0);
    let mode_lbl = |m: LevelMeasurementMode| match m {
        LevelMeasurementMode::Drawdown => tr(lang, "Drawdown s", "降深 s"),
        LevelMeasurementMode::DepthToWater => tr(lang, "Depth to Water", "水位埋深"),
        LevelMeasurementMode::HeadElevation => tr(lang, "Head Elevation", "水位标高"),
    };

    let Some(ts_snap) = engine
        .project
        .pumping_tests
        .get(test_idx)
        .and_then(|p| p.series.get(s_idx))
        .cloned()
    else {
        return false;
    };
    // Fixed flush split (~34% compact inspector | 1px divider | ~66% plot + data grid)
    asymmetric_columns(ui, 0.34, 520.0, 0.0, |left_col, right_col| {
        let split_x = right_col.max_rect().left();
        let top_y = left_col.max_rect().top();
        let bot_y = left_col.max_rect().bottom().max(top_y + avail_h);
        left_col.painter().line_segment(
            [egui::Pos2::new(split_x, top_y), egui::Pos2::new(split_x, bot_y)],
            egui::Stroke::new(1.0, theme.border),
        );
        // Left: Preprocessing Controls (Mode + Barometric + Trend) + Paste CSV Import
        docked_pane(left_col, theme.bg_card, egui::Margin::symmetric(12, 8), |ui| {
            ui.set_min_height((avail_h - 16.0).max(420.0));
            card_header(
                ui,
                theme,
                tr(lang, "Measurement Mode & Reference", "水位记录模式与静水位"),
                None,
            );
            let mut mode_next = ts_snap.mode;
            let mut static_disp = units.drawdown.from_si(ts_snap.static_level_m);
            let mut mode_changed = false;
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("wl_mode_combo")
                    .width(132.0)
                    .selected_text(mode_lbl(mode_next))
                    .show_ui(ui, |ui| {
                        for m in [
                            LevelMeasurementMode::Drawdown,
                            LevelMeasurementMode::DepthToWater,
                            LevelMeasurementMode::HeadElevation,
                        ] {
                            mode_changed |= ui.selectable_value(&mut mode_next, m, mode_lbl(m)).changed();
                        }
                    });
                ui.label(format!("{} ({}):", tr(lang, "Static WL", "初始静水位"), units.drawdown));
                mode_changed |= ui
                    .add(egui::DragValue::new(&mut static_disp).speed(0.1).range(-5000.0..=5000.0))
                    .changed();
            });
            if mode_changed {
                let res = engine.dispatch(EngineCommand::SetSeriesMode {
                    test_idx,
                    series_idx: s_idx,
                    mode: mode_next,
                    static_level_m: units.drawdown.to_si(static_disp),
                });
                state.status_banner = res.message;
            }
            ui.separator();
            ui.label(RichText::new(tr(lang, "Barometric & Trend Preprocessing", "气压补偿与背景趋势校正")).strong());
            ui.horizontal(|ui| {
                ui.label(format!("{} ({})", tr(lang, "Pre-test cutoff", "基线截止时间"), units.time));
                ui.add(egui::DragValue::new(&mut state.pre_test_end_disp).speed(1.0));
            });

            // Barometric compensation
            let mut apply_baro = ts_snap.apply_barometric;
            let mut be = ts_snap.barometric_efficiency;
            ui.horizontal(|ui| {
                if accent_checkbox(ui, theme, &mut apply_baro, tr(lang, "Barometric Compensation", "启用气压补偿")).changed() {
                    engine.dispatch(EngineCommand::ToggleBarometric {
                        test_idx,
                        series_idx: s_idx,
                        enabled: apply_baro,
                        efficiency: be,
                    });
                }
                if ui.button(tr(lang, "Auto-Estimate BE", "回归反算 BE")).clicked() {
                    let res = engine.dispatch(EngineCommand::EstimateBarometric {
                        test_idx,
                        series_idx: s_idx,
                        pre_test_end_s: units.time.to_si(state.pre_test_end_disp),
                    });
                    state.status_banner = res.message;
                }
            });
            if compact_slider_row(
                ui,
                theme,
                tr(lang, "BE:", "气压效率 BE:"),
                &mut be,
                0.0,
                1.0,
                false,
                "",
            ) {
                engine.dispatch(EngineCommand::ToggleBarometric {
                    test_idx,
                    series_idx: s_idx,
                    enabled: apply_baro,
                    efficiency: be,
                });
            }
            if !ts_snap.barometric_samples.is_empty() {
                let (mut p_min, mut p_max) = (f64::INFINITY, f64::NEG_INFINITY);
                for bs in &ts_snap.barometric_samples {
                    let pv = units.pressure.from_si(bs.pressure_pa);
                    p_min = p_min.min(pv);
                    p_max = p_max.max(pv);
                }
                ui.label(
                    RichText::new(format!(
                        "{}: {} ({:.2}–{:.2} {})",
                        tr(lang, "Barometric logger", "气压计序列"),
                        ts_snap.barometric_samples.len(),
                        p_min,
                        p_max,
                        units.pressure
                    ))
                    .small()
                    .color(theme.text_muted),
                );
            }

            // Trend correction
            let mut apply_tr = ts_snap.apply_trend;
            let slope = ts_snap.trend_slope_m_per_s;
            ui.horizontal(|ui| {
                if accent_checkbox(ui, theme, &mut apply_tr, tr(lang, "Baseline Trend Removal", "启用区域趋势校正")).changed() {
                    engine.dispatch(EngineCommand::ToggleTrend {
                        test_idx,
                        series_idx: s_idx,
                        enabled: apply_tr,
                        slope_m_per_s: slope,
                    });
                }
                if ui.button(tr(lang, "Fit Pre-Test Trend", "线性拟合背景趋势")).clicked() {
                    let res = engine.dispatch(EngineCommand::EstimateTrend {
                        test_idx,
                        series_idx: s_idx,
                        pre_test_end_s: units.time.to_si(state.pre_test_end_disp),
                    });
                    state.status_banner = res.message;
                }
            });
            ui.label(
                RichText::new(format!(
                    "{}: {} {}/{}",
                    tr(lang, "Trend slope", "趋势斜率"),
                    format_eng(units.drawdown.from_si(slope) * units.time.seconds_per_unit()),
                    units.drawdown,
                    units.time
                ))
                .small()
                .color(theme.text_muted),
            );

            ui.separator();
            let editing_rec = state.water_level_edit_recovery;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(if editing_rec {
                        tr(
                            lang,
                            "Paste Recovery CSV (t', s')",
                            "粘贴停泵恢复期 CSV (t', s')",
                        )
                    } else {
                        tr(
                            lang,
                            "Paste CSV / Logger Data",
                            "粘贴 CSV / 自动水位计数据",
                        )
                    })
                    .strong(),
                );
                status_badge(
                    ui,
                    theme.text_muted,
                    &if editing_rec {
                        tr(lang, "Recovery (t', s')", "停泵恢复期").to_owned()
                    } else {
                        format!(
                            "{}: {}",
                            tr(lang, "Mode", "匹配当前模式"),
                            mode_lbl(ts_snap.mode)
                        )
                    },
                );
            });
            let expected_hdr = if editing_rec {
                format!("# t'({}), s'({})", units.time, units.drawdown)
            } else {
                match (lang, ts_snap.mode) {
                    (Lang::Zh, LevelMeasurementMode::DepthToWater) => {
                        format!("# 时间({}), 埋深({})", units.time, units.drawdown)
                    }
                    (Lang::Zh, LevelMeasurementMode::HeadElevation) => {
                        format!("# 时间({}), 标高({})", units.time, units.drawdown)
                    }
                    (Lang::Zh, LevelMeasurementMode::Drawdown) => {
                        format!("# 时间({}), 降深({})", units.time, units.drawdown)
                    }
                    (Lang::En, LevelMeasurementMode::DepthToWater) => {
                        format!("# time({}), depth({})", units.time, units.drawdown)
                    }
                    (Lang::En, LevelMeasurementMode::HeadElevation) => {
                        format!("# time({}), head({})", units.time, units.drawdown)
                    }
                    (Lang::En, LevelMeasurementMode::Drawdown) => {
                        format!("# time({}), drawdown({})", units.time, units.drawdown)
                    }
                }
            };
            let hint_txt = if editing_rec {
                format!("{expected_hdr}\n1, 1.85\n5, 1.32\n15, 0.88\n60, 0.42")
            } else {
                match ts_snap.mode {
                    LevelMeasurementMode::DepthToWater => {
                        let s0 = units.drawdown.from_si(ts_snap.static_level_m);
                        format!(
                            "{expected_hdr}\n1, {:.2}\n2, {:.2}\n5, {:.2}\n10, {:.2}",
                            s0 + 0.12,
                            s0 + 0.25,
                            s0 + 0.48,
                            s0 + 0.69
                        )
                    }
                    LevelMeasurementMode::HeadElevation => {
                        let s0 = units.drawdown.from_si(ts_snap.static_level_m);
                        format!(
                            "{expected_hdr}\n1, {:.2}\n2, {:.2}\n5, {:.2}\n10, {:.2}",
                            s0 - 0.12,
                            s0 - 0.25,
                            s0 - 0.48,
                            s0 - 0.69
                        )
                    }
                    LevelMeasurementMode::Drawdown => {
                        format!("{expected_hdr}\n1, 0.12\n2, 0.25\n5, 0.48\n10, 0.69")
                    }
                }
            };
            ui.add(
                egui::TextEdit::multiline(&mut state.csv_paste_buf)
                    .hint_text(hint_txt)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                let has_text = !state.csv_paste_buf.trim().is_empty();
                if ui
                    .add_enabled(
                        has_text,
                        egui::Button::new(tr(lang, "Import Pasted Data", "导入粘贴数据")),
                    )
                    .clicked()
                {
                    let res = if editing_rec {
                        engine.dispatch(EngineCommand::ImportRecoveryCsv {
                            test_idx,
                            series_idx: s_idx,
                            csv_text: state.csv_paste_buf.clone(),
                        })
                    } else {
                        engine.dispatch(EngineCommand::ImportDelimitedSeries {
                            test_idx,
                            series_idx: s_idx,
                            csv_text: state.csv_paste_buf.clone(),
                        })
                    };
                    state.status_banner = res.message;
                }
                if secondary_button(ui, theme, tr(lang, "Fill Example", "填入示例")).clicked()
                {
                    state.csv_paste_buf = if editing_rec {
                        format!("{expected_hdr}\n1, 1.85\n5, 1.32\n15, 0.88\n30, 0.62\n60, 0.42\n")
                    } else {
                        match ts_snap.mode {
                            LevelMeasurementMode::DepthToWater => {
                                let s0 = units.drawdown.from_si(ts_snap.static_level_m);
                                format!(
                                    "{expected_hdr}\n1, {:.2}\n2, {:.2}\n5, {:.2}\n10, {:.2}\n30, {:.2}\n60, {:.2}\n180, {:.2}\n",
                                    s0 + 0.12,
                                    s0 + 0.25,
                                    s0 + 0.48,
                                    s0 + 0.69,
                                    s0 + 1.05,
                                    s0 + 1.28,
                                    s0 + 1.65
                                )
                            }
                            LevelMeasurementMode::HeadElevation => {
                                let s0 = units.drawdown.from_si(ts_snap.static_level_m);
                                format!(
                                    "{expected_hdr}\n1, {:.2}\n2, {:.2}\n5, {:.2}\n10, {:.2}\n30, {:.2}\n60, {:.2}\n180, {:.2}\n",
                                    s0 - 0.12,
                                    s0 - 0.25,
                                    s0 - 0.48,
                                    s0 - 0.69,
                                    s0 - 1.05,
                                    s0 - 1.28,
                                    s0 - 1.65
                                )
                            }
                            LevelMeasurementMode::Drawdown => {
                                format!(
                                    "{expected_hdr}\n1, 0.12\n2, 0.25\n5, 0.48\n10, 0.69\n30, 1.05\n60, 1.28\n180, 1.65\n"
                                )
                            }
                        }
                    };
                }
                if has_text
                    && secondary_button(ui, theme, tr(lang, "Clear", "清空")).clicked()
                {
                    state.csv_paste_buf.clear();
                }
                if secondary_button(ui, theme, tr(lang, "Column Wizard", "列映射向导")).clicked() {
                    if !state.csv_paste_buf.trim().is_empty() {
                        state.logger_wizard.raw_text = state.csv_paste_buf.clone();
                    }
                    state.logger_wizard.to_recovery = editing_rec;
                    state.logger_wizard.time_unit = units.time;
                    state.logger_wizard.level_unit = units.drawdown;
                    state.logger_wizard.open = true;
                }
            });
        });

        // Right: Stage Header (Well Series chips + Log/Baseline Plot Switch) + Chart + Data Grid
        docked_pane(right_col, theme.bg_card, egui::Margin::symmetric(12, 8), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for (i, label) in &series_labels {
                    if pill_tab(ui, theme, state.selected_series_idx == *i, label).clicked() {
                        state.selected_series_idx = *i;
                    }
                }
                if let Some((wid, wname)) = missing_wells.first()
                    && secondary_button(ui, theme, &format!("+ {wname}")).on_hover_text(tr(lang, "Add series for well", "为该观测井新增水位序列")).clicked()
                {
                    let res = engine.dispatch(EngineCommand::AddWellSeries { test_idx, well_id: wid.clone() });
                    state.status_banner = res.message;
                    state.selected_series_idx = engine.project.pumping_tests.get(test_idx).map(|p| p.series.len().saturating_sub(1)).unwrap_or(0);
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let modes = [
                        (false, tr(lang, "Log Drawdown", "对数降深对比")),
                        (true, tr(lang, "Linear Baseline", "线性基线诊断")),
                    ];
                    segmented_mode_strip(ui, theme, &mut state.levels_view_baseline, &modes);
                });
            });
            ui.add_space(4.0);

            let is_base = state.levels_view_baseline;
            let raw_dd: Vec<(f64, f64)> = ts_snap
                .raw_samples
                .iter()
                .filter(|s| is_base || s.time_s > 0.0)
                .map(|s| {
                    let raw_d = match ts_snap.mode {
                        aquifer_core::preprocess::LevelMeasurementMode::Drawdown => s.value_m,
                        aquifer_core::preprocess::LevelMeasurementMode::DepthToWater => {
                            s.value_m - ts_snap.static_level_m
                        }
                        aquifer_core::preprocess::LevelMeasurementMode::HeadElevation => {
                            ts_snap.static_level_m - s.value_m
                        }
                    };
                    (units.time.from_si(s.time_s), units.drawdown.from_si(raw_d))
                })
                .collect();
            let proc_dd: Vec<(f64, f64)> = ts_snap
                .drawdown_series
                .iter()
                .map(|&(t, s)| (units.time.from_si(t), units.drawdown.from_si(s)))
                .collect();

            let base_win = if is_base {
                raw_dd.first().map(|p| (p.0, state.pre_test_end_disp.max(p.0 + 1.0)))
            } else {
                None
            };
            let active_w_lbl = series_labels
                .iter()
                .find(|(i, _)| *i == state.selected_series_idx)
                .map(|(_, n)| n.as_str())
                .unwrap_or("—");
            let cfg = PlotConfig {
                title: if is_base {
                    format!(
                        "{active_w_lbl} · {}",
                        tr(lang, "Linear-Time Baseline Diagnostic (t ≤ 0 & Trend)", "线性时间基线诊断图（含 t ≤ 0 气压/趋势段）")
                    )
                } else {
                    format!(
                        "{active_w_lbl} · {}",
                        tr(lang, "Raw vs Preprocessed Drawdown", "原始 vs 校正后降深对比")
                    )
                },
                x_label: format!("t ({})", units.time),
                y_label: format!("s ({})", units.drawdown),
                x_scale: if is_base { AxisScale::Linear } else { AxisScale::Log10 },
                y_scale: AxisScale::Linear,
                active_x_window: base_win,
                enable_match_drag: false,
            };
            let series = [
                PlotSeries {
                    label: tr(lang, "Raw", "原始数据").to_owned(),
                    color: theme.text_muted,
                    points: raw_dd,
                    draw_line: true,
                    draw_markers: true,
                    line_width: 1.2,
                    dashed: true,
                },
                PlotSeries {
                    label: tr(lang, "Corrected", "校正后降深").to_owned(),
                    color: theme.accent,
                    points: proc_dd,
                    draw_line: true,
                    draw_markers: true,
                    line_width: 2.0,
                    dashed: false,
                },
            ];
            let wl_usable = (avail_h - 92.0).max(380.0);
            let wl_plot_h = (wl_usable * state.levels_plot_fraction.clamp(0.34, 0.72)).clamp(200.0, (wl_usable - 120.0).max(200.0));
            let wl_tbl_h = (wl_usable - wl_plot_h).max(116.0);
            render_hydro_plot(ui, theme, &cfg, &series, wl_plot_h);
            horizontal_splitter(
                ui,
                theme,
                "levels_h_splitter",
                &mut state.levels_plot_fraction,
                wl_usable,
                0.34,
                0.72,
                false,
                0.56,
            );
            ui.add_space(2.0);
            let mut row_changed = false;
            let n_raw = ts_snap.raw_samples.len();
            let n_rec = ts_snap.recovery_series.len();
            ui.horizontal_wrapped(|ui| {
                if pill_tab(
                    ui,
                    theme,
                    !state.water_level_edit_recovery,
                    &format!("{} ({n_raw})", tr(lang, "Pumping Phase", "抽水期序列")),
                )
                .clicked()
                {
                    state.water_level_edit_recovery = false;
                }
                if pill_tab(
                    ui,
                    theme,
                    state.water_level_edit_recovery,
                    &format!("{} ({n_rec})", tr(lang, "Recovery (t', s')", "停泵恢复期")),
                )
                .clicked()
                {
                    state.water_level_edit_recovery = true;
                }
                if secondary_button(ui, theme, tr(lang, "+ Add Row", "+ 添加行")).clicked()
                    && let Some(ts_mut) = engine
                        .project
                        .pumping_tests
                        .get_mut(test_idx)
                        .and_then(|p| p.series.get_mut(s_idx))
                {
                    if state.water_level_edit_recovery {
                        let next_tp = ts_mut.recovery_series.last().map(|r| r.0 + 60.0).unwrap_or(60.0);
                        let next_sp = ts_mut.recovery_series.last().map(|r| (r.1 * 0.85).max(0.01)).unwrap_or(0.2);
                        ts_mut.recovery_series.push((next_tp, next_sp));
                    } else {
                        let next_t = ts_mut.raw_samples.last().map(|r| r.time_s + 60.0).unwrap_or(60.0);
                        let next_v = ts_mut.raw_samples.last().map(|r| r.value_m).unwrap_or(0.1);
                        ts_mut.raw_samples.push(TimeLevelSample {
                            time_s: next_t,
                            value_m: next_v,
                        });
                    }
                    row_changed = true;
                }
            });
            let wl_col_w = ((ui.available_width() - 88.0) / 3.05).clamp(72.0, 210.0);
            let mut del_row: Option<usize> = None;
            ScrollArea::vertical()
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .max_height(wl_tbl_h)
                .show(ui, |ui| {
                    let Some(ts_mut) = engine
                        .project
                        .pumping_tests
                        .get_mut(test_idx)
                        .and_then(|p| p.series.get_mut(s_idx))
                    else {
                        return;
                    };
                    if state.water_level_edit_recovery {
                        Grid::new("wl_rec_table")
                            .striped(true)
                            .min_col_width(34.0)
                            .spacing([8.0, 2.0])
                            .show(ui, |ui| {
                                ui.label(RichText::new("#").strong().color(theme.text_muted));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("t' ({})", units.time)).strong().color(theme.text_primary));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{} s' ({})", tr(lang, "Res. Drawdown", "剩余降深"), units.drawdown)).strong().color(theme.text_primary));
                                });
                                ui.label("");
                                ui.end_row();
                                for (ri, (tp, sp)) in ts_mut.recovery_series.iter_mut().enumerate() {
                                    ui.label(RichText::new(format!("{}", ri + 1)).monospace().size(10.5).color(theme.text_muted));
                                    let mut tpd = units.time.from_si(*tp);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::DragValue::new(&mut tpd).speed(0.5).fixed_decimals(2).range(0.001..=1e9)).changed() {
                                            *tp = units.time.to_si(tpd);
                                            row_changed = true;
                                        }
                                    });
                                    let mut spd = units.drawdown.from_si(*sp);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::DragValue::new(&mut spd).speed(0.01).fixed_decimals(3)).changed() {
                                            *sp = units.drawdown.to_si(spd);
                                            row_changed = true;
                                        }
                                    });
                                    if icon_delete_btn(ui, theme).clicked() {
                                        del_row = Some(ri);
                                    }
                                    ui.end_row();
                                }
                            });
                    } else {
                        Grid::new("wl_table")
                            .striped(true)
                            .min_col_width(34.0)
                            .spacing([8.0, 2.0])
                            .show(ui, |ui| {
                                ui.add_sized([26.0, 18.0], egui::Label::new(RichText::new("#").strong().color(theme.text_muted)));
                                ui.add_sized([wl_col_w, 18.0], egui::Label::new(RichText::new(format!("t ({})", units.time)).strong().color(theme.text_primary)));
                                ui.add_sized([wl_col_w, 18.0], egui::Label::new(RichText::new(format!("{} ({})", tr(lang, "Raw", "原始值"), units.drawdown)).strong().color(theme.text_primary)));
                                ui.add_sized([wl_col_w, 18.0], egui::Label::new(RichText::new(format!("{} ({})", tr(lang, "Proc s", "校正降深 s"), units.drawdown)).strong().color(theme.text_primary)));
                                ui.add_sized([22.0, 18.0], egui::Label::new(""));
                                ui.end_row();
                                for (ri, raw) in ts_mut.raw_samples.iter_mut().enumerate() {
                                    ui.add_sized([26.0, 20.0], egui::Label::new(RichText::new(format!("{}", ri + 1)).monospace().size(10.5).color(theme.text_muted)));
                                    let mut td = units.time.from_si(raw.time_s);
                                    if ui.add_sized([wl_col_w, 24.0], egui::DragValue::new(&mut td).speed(0.5).fixed_decimals(2)).changed() {
                                        raw.time_s = units.time.to_si(td);
                                        row_changed = true;
                                    }
                                    let mut vd = units.drawdown.from_si(raw.value_m);
                                    if ui.add_sized([wl_col_w, 24.0], egui::DragValue::new(&mut vd).speed(0.01).fixed_decimals(3)).changed() {
                                        raw.value_m = units.drawdown.to_si(vd);
                                        row_changed = true;
                                    }
                                    let proc_v = ts_snap
                                        .drawdown_series
                                        .iter()
                                        .find(|(t, _)| (*t - raw.time_s).abs() < 1e-6)
                                        .map(|(_, s)| format!("{:.3}", units.drawdown.from_si(*s)))
                                        .unwrap_or_else(|| tr(lang, "pre-test", "基线期").to_owned());
                                    ui.add_sized([wl_col_w, 24.0], egui::Label::new(RichText::new(proc_v).monospace()));
                                    if icon_delete_btn(ui, theme).clicked() {
                                        del_row = Some(ri);
                                    }
                                    ui.end_row();
                                }
                            });
                    }
                });
            if let Some(ri) = del_row
                && let Some(ts_mut) = engine
                    .project
                    .pumping_tests
                    .get_mut(test_idx)
                    .and_then(|p| p.series.get_mut(s_idx))
            {
                if state.water_level_edit_recovery {
                    if ri < ts_mut.recovery_series.len() {
                        ts_mut.recovery_series.remove(ri);
                        row_changed = true;
                    }
                } else if ri < ts_mut.raw_samples.len() {
                    ts_mut.raw_samples.remove(ri);
                    row_changed = true;
                }
            }
            if row_changed {
                if let Some(ts_mut) = engine
                    .project
                    .pumping_tests
                    .get_mut(test_idx)
                    .and_then(|p| p.series.get_mut(s_idx))
                {
                    ts_mut.recompute_processed(0.0);
                }
                engine.mark_dirty_and_recompute();
            }
        });
    });
    false
}

pub fn show_tab_analysis(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    theme: &ThemeTokens,
    lang: Lang,
    on_save_residuals_csv: &mut bool,
) -> Option<bool> {
    let test_idx = engine.active_pumping_test;
    let an_idx = engine.active_pumping_analysis;
    let Some((pt, an)) = engine.active_pumping() else {
        let slug_n = engine.project.slug_tests.len();
        let lug_n = engine.project.lugeon_tests.len();
        let has_other_tests = slug_n > 0 || lug_n > 0;
        let desc = if lug_n > 0 && slug_n == 0 {
            tr(
                lang,
                "Current project contains Lugeon test data only (0 pumping tests). Top tabs share one project; dots indicate empty modules.",
                "当前工程仅包含压水试验数据（0 项抽水试验）。顶部页签始终操作同一份工程；带浅圆点的页签表示该模块暂未录入数据。",
            )
            .to_owned()
        } else if slug_n > 0 {
            tr(
                lang,
                "Current project contains Slug test data only (0 pumping tests). Top tabs share one project; dots indicate empty modules.",
                "当前工程仅包含微水试验数据（0 项抽水试验）。顶部页签始终操作同一份工程；带浅圆点的页签表示该模块暂未录入数据。",
            )
            .to_owned()
        } else {
            tr(
                lang,
                "No pumping test data yet. Create a blank pumping test to enter field data, or pick a sample from 'Samples ▾'.",
                "当前工程暂无抽水试验数据。可新建空白抽水试验录入实测数据，或从左上角「示例 ▾」加载内置工程。",
            )
            .to_owned()
        };
        let (add_pt, go_other) = empty_module_guide(
            ui,
            theme,
            tr(lang, "No Pumping Test Data", "当前工程暂无抽水试验数据"),
            &desc,
            tr(lang, "+ New Blank Pumping Test", "+ 新建空白抽水试验"),
            if has_other_tests {
                tr(lang, "Open Slug & Lugeon", "查看已有微水/压水试验")
            } else {
                tr(lang, "Go to Project & Wells", "返回工程与井群")
            },
            tr(
                lang,
                "Tip: Click 'Samples ▾' in the top-left ribbon to try a built-in pumping example with data.",
                "提示：如需体验含演示数据的抽水算例，可点击工具栏左上角「示例 ▾」。",
            ),
        );
        if add_pt {
            let wid = Some(crate::pick_well_for_role(
                &engine.project.wells,
                &[WellRole::Pumping],
                "pw1",
            ));
            let n = engine.project.pumping_tests.len() + 1;
            let _ = engine.dispatch(EngineCommand::AddBlankPumpingTest {
                name: format!("Pumping Test {n}"),
                pumping_well_id: wid,
                aquifer_kind: AquiferKind::Confined,
                aquifer_thickness_m: 20.0,
            });
        }
        if go_other {
            return Some(has_other_tests);
        }
        return None;
    };
    let pt_snap = pt.clone();
    let an_snap = an.clone();
    let units = engine.project.units.clone();
    let avail_h = ui.available_height().max(560.0);
    let analysis_usable = (avail_h - 82.0).max(460.0);
    let dock_h = (analysis_usable * state.analysis_dock_fraction.clamp(0.20, 0.56)).clamp(150.0, (analysis_usable - 230.0).max(160.0));
    let main_plot_h = (analysis_usable - dock_h).max(230.0);

    // Zero-gap flush CAE Workbench Split (~72% Center Viewport | 1px Hairline | ~28% Right Inspector)
    asymmetric_columns(ui, 0.72, 290.0, 0.0, |left_col, right_col| {
        let split_x = right_col.max_rect().left();
        let top_y = left_col.max_rect().top();
        let bot_y = left_col.max_rect().bottom().max(top_y + avail_h);
        left_col.painter().line_segment(
            [egui::Pos2::new(split_x, top_y), egui::Pos2::new(split_x, bot_y)],
            egui::Stroke::new(1.0, theme.border),
        );
        docked_pane(left_col, theme.bg_card, egui::Margin::symmetric(12, 8), |ui| {
            ui.set_min_height(avail_h - 16.0);
                // 1. Compact Digital Instrument Readout Strip (Design 1 exact telemetry header)
                let t_disp = units.transmissivity.from_si(an_snap.params.transmissivity_m2s);
                let k_ms = an_snap.params.transmissivity_m2s / pt_snap.aquifer_thickness_m.max(0.1);
                let k_disp = units.conductivity.from_si(k_ms);
                let rmse_txt = an_snap
                    .last_fit
                    .as_ref()
                    .map(|f| {
                        format!(
                            "RMSE = {} {}",
                            fmt_compact(units.drawdown.from_si(f.rmse)),
                            units.drawdown
                        )
                    })
                    .unwrap_or_else(|| "RMSE = —".to_owned());
                let r2_txt = an_snap
                    .last_fit
                    .as_ref()
                    .map(|f| format!("R² = {:.4}", f.r_squared))
                    .unwrap_or_else(|| "R² = —".to_owned());

                let regime_txt = an_snap
                    .last_diagnostics
                    .first()
                    .and_then(|(_, d)| d.detected_regimes.first())
                    .map(|r| match r {
                        FlowRegimeHint::InfiniteActingRadialFlow => {
                            tr(lang, "Regime: IARF Radial Flow", "流态: IARF 无限径向流")
                        }
                        FlowRegimeHint::WellboreStorage => {
                            tr(lang, "Regime: Wellbore Storage", "流态: 井筒储集")
                        }
                        FlowRegimeHint::DualPorosityOrDelayedYield => {
                            tr(lang, "Regime: Delayed Yield / Dual-P", "流态: 延迟给水/双重介质")
                        }
                        FlowRegimeHint::BarrierBoundary => {
                            tr(lang, "Regime: Barrier Boundary", "流态: 隔水边界")
                        }
                        FlowRegimeHint::RechargeBoundary => {
                            tr(lang, "Regime: Recharge Boundary", "流态: 补给边界")
                        }
                        FlowRegimeHint::InsufficientData => {
                            tr(lang, "Regime: Evaluating", "流态: 待评估")
                        }
                    })
                    .unwrap_or_else(|| tr(lang, "Regime: Analytical Fit", "流态: 解析配线"));

                let t_val = format!("{} {}", fmt_compact(t_disp), units.transmissivity);
                let k_val = format!("{} {}", fmt_compact(k_disp), units.conductivity);
                let s_val = fmt_compact(an_snap.params.storativity);
                let rmse_v = an_snap
                    .last_fit
                    .as_ref()
                    .map(|f| format!("{} {}", fmt_compact(units.drawdown.from_si(f.rmse)), units.drawdown))
                    .unwrap_or_else(|| "—".to_owned());
                let r2_v = an_snap
                    .last_fit
                    .as_ref()
                    .map(|f| format!("{:.4}", f.r_squared))
                    .unwrap_or_else(|| "—".to_owned());
                kpi_typographic_bar(
                    ui,
                    theme,
                    &[
                        ("T", &t_val, theme.accent),
                        ("K", &k_val, theme.text_primary),
                        ("S", &s_val, theme.text_primary),
                        ("RMSE", &rmse_v, theme.text_primary),
                        ("R²", &r2_v, theme.success),
                    ],
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if secondary_button(ui, theme, tr(lang, "Copy", "复制"))
                            .on_hover_text(tr(lang, "Copy T / K / S / RMSE / R² summary", "复制 T / K / S / RMSE / R² 参数摘要"))
                            .clicked()
                        {
                            let proj_name = if engine.project.metadata.name.trim().is_empty() {
                                "AquiferCraft"
                            } else {
                                engine.project.metadata.name.trim()
                            };
                            let summary = format!(
                                "{proj_name} | {} | T = {t_val} | K = {k_val} | S = {s_val} | {rmse_txt} | {r2_txt} | {regime_txt}",
                                pumping_method_label(an_snap.method, lang),
                            );
                            ui.ctx().copy_text(summary);
                            state.status_banner = tr(lang, "Copied pumping KPIs to clipboard", "已复制抽水解析参数到剪贴板").to_owned();
                        }
                        regime_pill_badge(ui, theme, regime_txt);
                    },
                );

                ui.add_space(5.0);

                let mut series_list = Vec::new();
            let mut t_global_min = f64::INFINITY;
            let mut t_global_max = f64::NEG_INFINITY;

            match state.plot_mode {
                PumpingPlotMode::StepSpecificDrawdown => {
                    if let Some(first_ts) = pt_snap.series.first() {
                        let mut pts = Vec::new();
                        for (idx, step) in pt_snap.discharge_schedule.iter().enumerate() {
                            let next_t = pt_snap
                                .discharge_schedule
                                .get(idx + 1)
                                .map(|s| s.start_time_s)
                                .unwrap_or(f64::INFINITY);
                            if let Some((_, s_end)) = first_ts
                                .drawdown_series
                                .iter()
                                .filter(|(t, _)| *t > step.start_time_s && *t <= next_t)
                                .max_by(|a, b| a.0.total_cmp(&b.0))
                            {
                                let q_d = units.discharge.from_si(step.rate_m3s);
                                let s_d = units.drawdown.from_si(*s_end);
                                if q_d > 0.0 {
                                    pts.push((q_d, s_d / q_d));
                                }
                            }
                        }
                        series_list.push(PlotSeries {
                            label: "Observed s/Q".to_owned(),
                            color: theme.series_palette[0],
                            points: pts.clone(),
                            draw_line: false,
                            draw_markers: true,
                            line_width: 2.0,
                            dashed: false,
                        });
                        if let Some(sr) = &an_snap.last_step_result
                            && pts.len() >= 2
                        {
                            let q_min = pts.first().map(|p| p.0).unwrap_or(0.0);
                            let q_max = pts.last().map(|p| p.0).unwrap_or(1.0);
                            let b_d = units.linear_well_loss_from_si(sr.linear_loss_b);
                            let c_d = units.quad_well_loss_from_si(sr.quad_loss_c);
                            series_list.push(PlotSeries {
                                label: "B + C·Q Fit".to_owned(),
                                color: theme.series_palette[1],
                                points: vec![(q_min, b_d + c_d * q_min), (q_max, b_d + c_d * q_max)],
                                draw_line: true,
                                draw_markers: false,
                                line_width: 2.0,
                                dashed: false,
                            });
                        }
                    }
                }
                PumpingPlotMode::DistanceDrawdown => {
                    if let Some(pw) = engine.project.wells.iter().find(|w| w.id == pt_snap.pumping_well_id) {
                        let t_snap = an_snap.params.snapshot_time_s;
                        let mut pts = Vec::new();
                        let mut r_min_m = f64::INFINITY;
                        let mut r_max_m = 0.0_f64;
                        for ts in &pt_snap.series {
                            if let Some(w) = engine.project.wells.iter().find(|w| w.id == ts.well_id)
                                && let Some((_, s_val)) = ts.drawdown_series.iter().min_by(|a, b| {
                                    (a.0 - t_snap).abs().total_cmp(&(b.0 - t_snap).abs())
                                })
                            {
                                let r = w.radial_distance_to(pw).max(0.1);
                                r_min_m = r_min_m.min(r);
                                r_max_m = r_max_m.max(r);
                                pts.push((units.dimensions.from_si(r), units.drawdown.from_si(*s_val)));
                            }
                        }
                        series_list.push(PlotSeries {
                            label: "Observed s(r)".to_owned(),
                            color: theme.series_palette[0],
                            points: pts,
                            draw_line: false,
                            draw_markers: true,
                            line_width: 2.0,
                            dashed: false,
                        });
                        if r_min_m.is_finite() && r_max_m > r_min_m {
                            let l0 = (0.7 * r_min_m).max(0.1).ln();
                            let l1 = (1.4 * r_max_m).ln();
                            let q = pt_snap.nominal_rate_m3s();
                            let model_pts: Vec<(f64, f64)> = (0..=40)
                                .map(|i| {
                                    let r = (l0 + (i as f64 / 40.0) * (l1 - l0)).exp();
                                    let s = aquifer_math::pumping::theis_drawdown(
                                        q,
                                        an_snap.params.transmissivity_m2s,
                                        an_snap.params.storativity,
                                        r,
                                        t_snap,
                                    );
                                    (units.dimensions.from_si(r), units.drawdown.from_si(s))
                                })
                                .collect();
                            series_list.push(PlotSeries {
                                label: "Analytical s(r)".to_owned(),
                                color: theme.series_palette[1],
                                points: model_pts,
                                draw_line: true,
                                draw_markers: false,
                                line_width: 2.0,
                                dashed: false,
                            });
                        }
                    }
                }
                PumpingPlotMode::RecoveryHorner => {
                    let mut ratio_max = 1.5_f64;
                    for (idx, ts) in pt_snap.series.iter().enumerate() {
                        let pts: Vec<(f64, f64)> = ts
                            .recovery_series
                            .iter()
                            .filter(|(tp, _)| *tp > 0.0)
                            .map(|&(tp, sp)| {
                                let ratio = (pt_snap.pumping_duration_s + tp) / tp;
                                ratio_max = ratio_max.max(ratio);
                                (ratio, units.drawdown.from_si(sp))
                            })
                            .collect();
                        if !pts.is_empty() {
                            let well_name = engine
                                .project
                                .wells
                                .iter()
                                .find(|w| w.id == ts.well_id)
                                .map(|w| w.name.as_str())
                                .unwrap_or(&ts.well_id);
                            series_list.push(PlotSeries {
                                label: format!("{well_name} {}", tr(lang, "Rec", "恢复")),
                                color: theme.series_palette[idx % theme.series_palette.len()],
                                points: pts,
                                draw_line: false,
                                draw_markers: true,
                                line_width: 1.6,
                                dashed: false,
                            });
                        }
                    }
                    if let Some(first_ts) = pt_snap.series.first()
                        && !first_ts.recovery_series.is_empty()
                        && let Some(obs_w) = engine.project.wells.iter().find(|w| w.id == first_ts.well_id)
                        && let Some(pw) = engine.project.wells.iter().find(|w| w.id == pt_snap.pumping_well_id)
                    {
                        let r = obs_w.radial_distance_to(pw).max(pw.borehole_radius_m.max(0.05));
                        let q = pt_snap.nominal_rate_m3s();
                        let l0 = 1.05_f64.ln();
                        let l1 = ratio_max.ln();
                        let rec_curve: Vec<(f64, f64)> = (0..=40)
                            .map(|i| {
                                let ratio = (l0 + (i as f64 / 40.0) * (l1 - l0)).exp();
                                let tp = pt_snap.pumping_duration_s / (ratio - 1.0).max(1e-6);
                                let sp = aquifer_math::pumping::theis_recovery_drawdown(
                                    q,
                                    an_snap.params.transmissivity_m2s,
                                    an_snap.params.storativity,
                                    r,
                                    pt_snap.pumping_duration_s,
                                    tp,
                                );
                                (ratio, units.drawdown.from_si(sp))
                            })
                            .collect();
                        series_list.push(PlotSeries {
                            label: "Theis Recovery".to_owned(),
                            color: theme.series_palette[1],
                            points: rec_curve,
                            draw_line: true,
                            draw_markers: false,
                            line_width: 2.0,
                            dashed: false,
                        });
                    }
                }
                PumpingPlotMode::Residuals => {
                    if let Some(fs) = &an_snap.last_fit {
                        let pts: Vec<(f64, f64)> = fs
                            .residuals
                            .iter()
                            .enumerate()
                            .map(|(i, &r)| ((i + 1) as f64, units.drawdown.from_si(r)))
                            .collect();
                        series_list.push(PlotSeries {
                            label: "Residual (pred - obs)".to_owned(),
                            color: theme.danger,
                            points: pts,
                            draw_line: false,
                            draw_markers: true,
                            line_width: 1.5,
                            dashed: false,
                        });
                    }
                }
                _ => {
                    let use_rec = matches!(
                        an_snap.method,
                        PumpingMethod::TheisRecovery | PumpingMethod::AgarwalRecovery
                    );
                    for (idx, ts) in pt_snap.series.iter().enumerate() {
                        if !an_snap.target_well_ids.is_empty()
                            && !an_snap.target_well_ids.contains(&ts.well_id)
                        {
                            continue;
                        }
                        let wname = engine
                            .project
                            .wells
                            .iter()
                            .find(|w| w.id == ts.well_id)
                            .map(|w| w.name.clone())
                            .unwrap_or_else(|| ts.well_id.clone());
                        let col = theme.series_palette[idx % theme.series_palette.len()];
                        let src = if use_rec && !ts.recovery_series.is_empty() {
                            &ts.recovery_series
                        } else {
                            &ts.drawdown_series
                        };
                        let obs_pts: Vec<(f64, f64)> = src
                            .iter()
                            .enumerate()
                            .filter(|(pi, (t, _))| {
                                *t > 0.0 && !an_snap.params.is_point_excluded(&ts.well_id, *pi)
                            })
                            .map(|(_, &(t, s))| {
                                t_global_min = t_global_min.min(t);
                                t_global_max = t_global_max.max(t);
                                (units.time.from_si(t), units.drawdown.from_si(s))
                            })
                            .collect();
                        let leg_wname = wname.split(" (").next().unwrap_or(&wname);
                        series_list.push(PlotSeries {
                            label: format!("{} ({leg_wname})", tr(lang, "Observed s", "实测 s")),
                            color: col,
                            points: obs_pts,
                            draw_line: false,
                            draw_markers: true,
                            line_width: 1.5,
                            dashed: false,
                        });

                        if t_global_min.is_finite() && t_global_max > t_global_min {
                            let l0 = t_global_min.ln();
                            let l1 = t_global_max.ln();
                            let pred_pts: Vec<(f64, f64)> = (0..=72)
                                .map(|k| {
                                    let t = (l0 + (k as f64 / 72.0) * (l1 - l0)).exp();
                                    let s = pt_snap.predict_well_drawdown(
                                        &an_snap,
                                        &engine.project.wells,
                                        &engine.project.boundaries,
                                        &ts.well_id,
                                        t,
                                    );
                                    (units.time.from_si(t), units.drawdown.from_si(s))
                                })
                                .collect();
                            series_list.push(PlotSeries {
                                label: format!("{} ({leg_wname})", tr(lang, "Model Fit", "理论拟合")),
                                color: col,
                                points: pred_pts,
                                draw_line: true,
                                draw_markers: false,
                                line_width: 2.1,
                                dashed: false,
                            });
                        }
                    }

                    if state.show_derivative
                        && let Some((d_wid, diag)) = an_snap.last_diagnostics.first()
                    {
                        let d_wname = engine
                            .project
                            .wells
                            .iter()
                            .find(|w| w.id == *d_wid)
                            .map(|w| w.name.split(" (").next().unwrap_or(&w.name))
                            .unwrap_or(d_wid.as_str());
                        let d_pts: Vec<(f64, f64)> = diag
                            .points
                            .iter()
                            .filter(|p| p.derivative_m > 0.0)
                            .map(|p| {
                                (
                                    units.time.from_si(p.time_s),
                                    units.drawdown.from_si(p.derivative_m),
                                )
                            })
                            .collect();
                        series_list.push(PlotSeries {
                            label: format!(
                                "{} ({d_wname})",
                                tr(lang, "Bourdet Deriv", "Bourdet 导数")
                            ),
                            color: theme.derivative_color,
                            points: d_pts,
                            draw_line: true,
                            draw_markers: true,
                            line_width: 1.5,
                            dashed: true,
                        });
                        // Horizontal IARF radial-flow plateau reference line (Design 1 exact)
                        if let Some(dp) = diag.radial_plateau_derivative_m
                            && dp > 0.0
                            && t_global_min.is_finite()
                            && t_global_max > t_global_min
                        {
                            let y_plat = units.drawdown.from_si(dp);
                            series_list.push(PlotSeries {
                                label: String::new(),
                                color: theme.derivative_color.linear_multiply(0.55),
                                points: vec![
                                    (units.time.from_si(t_global_min), y_plat),
                                    (units.time.from_si(t_global_max), y_plat),
                                ],
                                draw_line: true,
                                draw_markers: false,
                                line_width: 1.0,
                                dashed: true,
                            });
                        }
                    }
                }
            }

            let (x_scale, y_scale, x_lbl, y_lbl) = match state.plot_mode {
                PumpingPlotMode::LogLog => (
                    AxisScale::Log10,
                    AxisScale::Log10,
                    format!("{} t ({})", tr(lang, "Elapsed Time", "抽水历时"), units.time),
                    format!(
                        "{} ({})",
                        tr(
                            lang,
                            "Drawdown s & Derivative ds/d(ln t)",
                            "降深 s 与对数导数 ds/d(ln t)"
                        ),
                        units.drawdown
                    ),
                ),
                PumpingPlotMode::SemiLogTime => (
                    AxisScale::Log10,
                    AxisScale::Linear,
                    format!("{} t ({})", tr(lang, "Elapsed Time", "抽水历时"), units.time),
                    format!("{} s ({})", tr(lang, "Drawdown", "降深"), units.drawdown),
                ),
                PumpingPlotMode::RecoveryHorner => (
                    AxisScale::Log10,
                    AxisScale::Linear,
                    format!("{} t / t' (-)", tr(lang, "Horner Time Ratio", "Horner 时间比")),
                    format!("{} s' ({})", tr(lang, "Residual Drawdown", "剩余降深"), units.drawdown),
                ),
                PumpingPlotMode::DistanceDrawdown => (
                    AxisScale::Log10,
                    AxisScale::Linear,
                    format!("{} r ({})", tr(lang, "Radial Distance", "径向距离"), units.dimensions),
                    format!("{} s ({})", tr(lang, "Drawdown", "降深"), units.drawdown),
                ),
                PumpingPlotMode::StepSpecificDrawdown => (
                    AxisScale::Linear,
                    AxisScale::Linear,
                    format!("{} Q ({})", tr(lang, "Step Discharge", "阶梯流量"), units.discharge),
                    format!("{} s/Q ({})", tr(lang, "Specific Drawdown", "比降深"), units.linear_well_loss_symbol()),
                ),
                PumpingPlotMode::Residuals => (
                    AxisScale::Linear,
                    AxisScale::Linear,
                    tr(lang, "Sample Index", "观测样本序号").to_owned(),
                    format!("{} Δs ({})", tr(lang, "Residual", "拟合残差"), units.drawdown),
                ),
                PumpingPlotMode::Linear => (
                    AxisScale::Linear,
                    AxisScale::Linear,
                    format!("{} t ({})", tr(lang, "Elapsed Time", "抽水历时"), units.time),
                    format!("{} s ({})", tr(lang, "Drawdown", "降深"), units.drawdown),
                ),
            };

            let time_mode = matches!(
                state.plot_mode,
                PumpingPlotMode::LogLog | PumpingPlotMode::SemiLogTime | PumpingPlotMode::Linear
            );
            let active_win = if time_mode {
                match (an_snap.params.window_t_min_s, an_snap.params.window_t_max_s) {
                    (Some(a), Some(b)) => Some((units.time.from_si(a), units.time.from_si(b))),
                    (Some(a), None) if t_global_max.is_finite() => {
                        Some((units.time.from_si(a), units.time.from_si(t_global_max)))
                    }
                    (None, Some(b)) if t_global_min.is_finite() => {
                        Some((units.time.from_si(t_global_min), units.time.from_si(b)))
                    }
                    _ => an_snap
                        .last_diagnostics
                        .first()
                        .and_then(|(_, d)| d.radial_plateau_window_s)
                        .map(|(a, b)| (units.time.from_si(a), units.time.from_si(b))),
                }
            } else {
                None
            };

            // Docked Plot-Mode Switcher directly on the chart header
            let is_step_test = pt_snap.discharge_schedule.len() > 1;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(pumping_method_label(an_snap.method, lang))
                        .size(11.4)
                        .strong()
                        .color(theme.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if is_step_test {
                        let modes = [
                            (PumpingPlotMode::StepSpecificDrawdown, tr(lang, "s/Q", "s/Q 井损")),
                            (PumpingPlotMode::Linear, tr(lang, "Linear", "线性")),
                            (PumpingPlotMode::LogLog, tr(lang, "Log-Log", "双对数")),
                            (PumpingPlotMode::Residuals, tr(lang, "Residuals", "残差")),
                        ];
                        segmented_mode_strip(ui, theme, &mut state.plot_mode, &modes);
                    } else {
                        let modes = [
                            (PumpingPlotMode::LogLog, tr(lang, "Log-Log", "双对数")),
                            (PumpingPlotMode::SemiLogTime, tr(lang, "Semi-Log", "半对数")),
                            (PumpingPlotMode::RecoveryHorner, "Horner"),
                            (PumpingPlotMode::DistanceDrawdown, "s-r"),
                            (PumpingPlotMode::Linear, tr(lang, "Linear", "线性")),
                            (PumpingPlotMode::Residuals, tr(lang, "Residuals", "残差")),
                        ];
                        segmented_mode_strip(ui, theme, &mut state.plot_mode, &modes);
                    }
                });
            });
            ui.add_space(4.0);
            let cfg = PlotConfig {
                title: String::new(),
                x_label: x_lbl,
                y_label: y_lbl,
                x_scale,
                y_scale,
                active_x_window: active_win,
                enable_match_drag: state.visual_match_drag,
            };
            let inter = render_hydro_plot(ui, theme, &cfg, &series_list, (main_plot_h - 30.0).max(260.0));

            if let Some((hx, hy)) = inter.hovered_data
                && let Some(first_wid) = an_snap
                    .target_well_ids
                    .first()
                    .or_else(|| pt_snap.series.first().map(|s| &s.well_id))
                && let Some(obs_w) = engine.project.wells.iter().find(|w| w.id == *first_wid)
                && let Some(pw) = engine.project.wells.iter().find(|w| w.id == pt_snap.pumping_well_id)
                && hx > 0.0
            {
                let r = obs_w.radial_distance_to(pw).max(pw.borehole_radius_m.max(0.05));
                let t_s = units.time.to_si(hx).max(1e-6);
                let u = (r * r * an_snap.params.storativity)
                    / (4.0 * an_snap.params.transmissivity_m2s * t_s).max(1e-18);
                let wu = well_function_theis(u);
                state.hover_telemetry = format!(
                    "Cursor: t = {} {}  |  y = {} {}  |  r = {} {}  |  u = {:.2e}  |  W(u) = {:.3}",
                    format_eng(hx),
                    units.time,
                    format_eng(hy),
                    units.drawdown,
                    fmt_compact(units.dimensions.from_si(r)),
                    units.dimensions,
                    u,
                    wu
                );
            }

            // Handle live drag curve matching
            if state.visual_match_drag
                && (inter.match_delta_log_x.abs() > 1e-6 || inter.match_delta_log_y.abs() > 1e-6)
            {
                let mut next_p = an_snap.params.clone();
                if x_scale == AxisScale::Log10 {
                    next_p.storativity = (next_p.storativity * 10.0_f64.powf(inter.match_delta_log_x))
                        .clamp(1e-8, 0.5);
                }
                if y_scale == AxisScale::Log10 {
                    next_p.transmissivity_m2s = (next_p.transmissivity_m2s
                        * 10.0_f64.powf(-inter.match_delta_log_y))
                    .clamp(1e-8, 5.0);
                }
                engine.dispatch(EngineCommand::SetPumpingParameters {
                    test_idx,
                    analysis_idx: an_idx,
                    params: next_p,
                    method: an_snap.method,
                });
            }

            // 3. Bottom Docked Tabbed Engineering Telemetry & Residuals Panel (Design 1 exact bottom dock)
            horizontal_splitter(
                ui,
                theme,
                "analysis_dock_h_splitter",
                &mut state.analysis_dock_fraction,
                analysis_usable,
                0.20,
                0.56,
                true,
                0.295,
            );
            ui.add_space(2.0);
            let res_rows = pt_snap.residual_table(
                &an_snap,
                &engine.project.wells,
                &engine.project.boundaries,
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let dock_tabs = [
                    (
                        TelemetryDockTab::ResidualsData,
                        format!(
                            "{} ({} {})",
                            tr(lang, "Residuals & Data", "观测数据与残差表"),
                            res_rows.len(),
                            tr(lang, "pts", "点")
                        ),
                    ),
                    (
                        TelemetryDockTab::SolverConvergence,
                        if an_snap.warnings.is_empty() {
                            tr(lang, "LM Solver Convergence", "求解器收敛与诊断").to_owned()
                        } else {
                            format!(
                                "{} ({})",
                                tr(lang, "Diagnostics & QA", "求解器收敛与诊断"),
                                an_snap.warnings.len()
                            )
                        },
                    ),
                    (
                        TelemetryDockTab::LithologyMatch,
                        tr(lang, "Lithology K-Spectrum", "岩性渗透系数对照").to_owned(),
                    ),
                ];
                for (dtab, dlbl) in dock_tabs {
                    let sel = state.dock_tab == dtab;
                    let txt = if sel {
                        RichText::new(dlbl).size(11.8).strong().color(theme.accent)
                    } else {
                        RichText::new(dlbl).size(11.8).color(theme.text_muted)
                    };
                    let resp = ui.selectable_label(sel, txt);
                    if sel {
                        let r = resp.rect;
                        ui.painter().line_segment(
                            [
                                egui::Pos2::new(r.left(), r.bottom() + 1.0),
                                egui::Pos2::new(r.right(), r.bottom() + 1.0),
                            ],
                            egui::Stroke::new(2.0, theme.accent),
                        );
                    }
                    if resp.clicked() {
                        state.dock_tab = dtab;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if secondary_button(ui, theme, tr(lang, "Export CSV", "导出残差 CSV")).clicked()
                    {
                        *on_save_residuals_csv = true;
                    }
                });
            });

            let (div_r, _) = ui.allocate_exact_size(
                egui::Vec2::new(ui.available_width().max(40.0), 1.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(div_r, 0.0, theme.border);
            ui.add_space(4.0);

            match state.dock_tab {
                TelemetryDockTab::ResidualsData => {
                    let mut toggle_cmd: Option<(String, usize)> = None;
                    asymmetric_columns(ui, 0.59, 210.0, 10.0, |tbl_ui, stem_ui| {
                        tbl_ui.vertical(|ui| {
                                ui.set_min_height((dock_h - 10.0).max(140.0));
                                let res_col_w = ((ui.available_width() - 82.0) / 6.8).max(46.0);
                                let all_active = res_rows.iter().all(|r| r.is_active);
                                let mut toggle_all: Option<bool> = None;
                                ScrollArea::vertical()
                                    .id_salt("residuals_dock_table")
                                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                                    .max_height((dock_h - 10.0).max(162.0))
                                    .show(ui, |ui| {
                                        Grid::new("residuals_data_grid")
                                            .striped(true)
                                            .num_columns(7)
                                            .min_col_width(res_col_w)
                                            .spacing([10.0, 3.0])
                                            .show(ui, |ui| {
                                                for (hi, hdr) in [
                                                    "#",
                                                    tr(lang, "Well", "观测井"),
                                                    &format!("t ({})", units.time),
                                                    &format!("{} ({})", tr(lang, "Obs s", "实测 s"), units.drawdown),
                                                    &format!("{} ({})", tr(lang, "Calc s", "计算 s"), units.drawdown),
                                                    &format!("Δs ({})", units.drawdown),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                {
                                                    if hi >= 2 {
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(
                                                                RichText::new(hdr)
                                                                    .size(10.8)
                                                                    .strong()
                                                                    .color(theme.text_primary),
                                                            );
                                                        });
                                                    } else {
                                                        ui.label(
                                                            RichText::new(hdr)
                                                                .size(10.8)
                                                                .strong()
                                                                .color(theme.text_primary),
                                                        );
                                                    }
                                                }
                                                let mut hdr_act = all_active;
                                                if accent_checkbox(
                                                    ui,
                                                    theme,
                                                    &mut hdr_act,
                                                    tr(lang, "Active", "启用"),
                                                )
                                                .changed()
                                                {
                                                    toggle_all = Some(hdr_act);
                                                }
                                                ui.end_row();

                                                for (ri, row) in res_rows.iter().enumerate() {
                                                    let fg = if row.is_active && row.in_window {
                                                        theme.text_primary
                                                    } else {
                                                        theme.text_muted
                                                    };
                                                    ui.label(
                                                        RichText::new(format!("{}", ri + 1))
                                                            .monospace()
                                                            .size(10.8)
                                                            .color(theme.text_muted),
                                                    );
                                                    ui.label(
                                                        RichText::new(&row.well_name)
                                                            .size(11.0)
                                                            .color(fg),
                                                    );
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(format_eng(
                                                                units.time.from_si(row.time_s),
                                                            ))
                                                            .monospace()
                                                            .size(10.8)
                                                            .color(fg),
                                                        );
                                                    });
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(format_eng(
                                                                units.drawdown.from_si(row.obs_s_m),
                                                            ))
                                                            .monospace()
                                                            .size(10.8)
                                                            .color(fg),
                                                        );
                                                    });
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(format_eng(
                                                                units.drawdown.from_si(row.calc_s_m),
                                                            ))
                                                            .monospace()
                                                            .size(10.8)
                                                            .color(fg),
                                                        );
                                                    });
                                                    let ds = units.drawdown.from_si(row.residual_m);
                                                    let ds_txt = if ds.abs() < 100.0
                                                        && (ds == 0.0 || ds.abs() >= 5e-5)
                                                    {
                                                        format!("{ds:+.4}")
                                                    } else {
                                                        format!("{ds:+.2e}")
                                                    };
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(ds_txt)
                                                                .monospace()
                                                                .size(10.8)
                                                                .color(if ds.abs() > 0.05 {
                                                                    theme.warning
                                                                } else {
                                                                    fg
                                                                }),
                                                        );
                                                    });
                                                    let mut act = row.is_active;
                                                    if accent_checkbox(ui, theme, &mut act, "").changed() {
                                                        toggle_cmd = Some((
                                                            row.well_id.clone(),
                                                            row.point_idx,
                                                        ));
                                                    }
                                                    ui.end_row();
                                                }
                                            });
                                    });
                                if let Some(target_state) = toggle_all {
                                    let res = engine.dispatch(
                                        EngineCommand::SetAllPumpingPointsActive {
                                            test_idx,
                                            analysis_idx: an_idx,
                                            active: target_state,
                                        },
                                    );
                                    state.status_banner = res.message;
                                }
                            });

                        render_residual_stem_plot(
                            stem_ui,
                            theme,
                            &res_rows,
                            &units,
                            lang,
                            (dock_h - 24.0).max(120.0),
                        );
                    });

                    if let Some((wid, pidx)) = toggle_cmd {
                        let out = engine.dispatch(EngineCommand::TogglePumpingPointActive {
                            test_idx,
                            analysis_idx: an_idx,
                            well_id: wid,
                            point_idx: pidx,
                        });
                        state.status_banner = out.message;
                    }
                }
                TelemetryDockTab::SolverConvergence => {
                    ScrollArea::vertical()
                        .id_salt("solver_conv_scroll")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            if let Some((_, diag)) = an_snap.last_diagnostics.first() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Detected Flow Regimes:", "识别水动力流态:"))
                                            .size(11.2)
                                            .strong(),
                                    );
                                    for r in &diag.detected_regimes {
                                        let lbl = match r {
                                            FlowRegimeHint::WellboreStorage => {
                                                tr(lang, "Wellbore Storage", "井筒储集")
                                            }
                                            FlowRegimeHint::InfiniteActingRadialFlow => {
                                                tr(lang, "Radial Flow (IARF)", "无限径向流 IARF")
                                            }
                                            FlowRegimeHint::DualPorosityOrDelayedYield => {
                                                tr(lang, "Delayed Yield / Dual-P", "延迟给水/双重介质")
                                            }
                                            FlowRegimeHint::BarrierBoundary => {
                                                tr(lang, "Barrier Boundary", "隔水边界")
                                            }
                                            FlowRegimeHint::RechargeBoundary => {
                                                tr(lang, "Recharge Boundary", "补给边界")
                                            }
                                            FlowRegimeHint::InsufficientData => {
                                                tr(lang, "Insufficient Data", "样本不足")
                                            }
                                        };
                                        status_badge(ui, theme.accent, lbl);
                                    }
                                    if let Some(t_est) = diag.estimated_t_from_plateau_m2s {
                                        ui.label(
                                            RichText::new(format!(
                                                "Bourdet Plateau T ≈ {} {}",
                                                format_eng(units.transmissivity.from_si(t_est)),
                                                units.transmissivity
                                            ))
                                            .monospace()
                                            .size(11.0),
                                        );
                                    }
                                });
                            }
                            if let Some(cj) = &an_snap.last_cooper_jacob {
                                ui.label(
                                    RichText::new(format!(
                                        "Cooper-Jacob: Δs = {} {}  |  t₀ = {} {}  |  max(u) = {:.4} ({})",
                                        format_eng(units.drawdown.from_si(cj.delta_s_per_log_cycle_m)),
                                        units.drawdown,
                                        format_eng(units.time.from_si(cj.t0_s)),
                                        units.time,
                                        cj.max_u,
                                        if cj.u_assumption_satisfied {
                                            "u ≤ 0.05 valid"
                                        } else {
                                            "u > 0.05 check Theis!"
                                        }
                                    ))
                                    .monospace()
                                    .size(11.0),
                                );
                            }
                            if let Some(sr) = &an_snap.last_step_result {
                                ui.label(
                                    RichText::new(format!(
                                        "Step-Drawdown: B = {} {}  |  C = {} {}  |  n = {:.2}  |  R² = {:.4}",
                                        format_eng(units.linear_well_loss_from_si(sr.linear_loss_b)),
                                        units.linear_well_loss_symbol(),
                                        format_eng(units.quad_well_loss_from_si(sr.quad_loss_c)),
                                        units.quad_well_loss_symbol(),
                                        sr.rorabaugh_exponent_n,
                                        sr.r_squared_quadratic
                                    ))
                                    .monospace()
                                    .size(11.0),
                                );
                            }
                            if let Some(pw) = engine.project.wells.iter().find(|w| w.id == pt_snap.pumping_well_id)
                                && let Some(obs_w) = engine.project.wells.iter().find(|w| w.id != pw.id && w.role == WellRole::Observation)
                            {
                                let r_m = obs_w.radial_distance_to(pw).max(0.1);
                                let t_cj_s = aquifer_core::project::cooper_jacob_onset_time_s(
                                    an_snap.params.transmissivity_m2s,
                                    an_snap.params.storativity,
                                    r_m,
                                );
                                let r0_m = aquifer_core::project::radius_of_influence_m(
                                    an_snap.params.transmissivity_m2s,
                                    an_snap.params.storativity,
                                    pt_snap.pumping_duration_s,
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{}: t(u≤0.05) ≥ {} {}  |  R₀ = {} {}  (r = {} {})",
                                        tr(lang, "Hydro Check", "水动力校核"),
                                        fmt_compact(units.time.from_si(t_cj_s)),
                                        units.time,
                                        fmt_compact(units.dimensions.from_si(r0_m)),
                                        units.dimensions,
                                        fmt_compact(units.dimensions.from_si(r_m)),
                                        units.dimensions,
                                    ))
                                    .monospace()
                                    .size(10.8)
                                    .color(theme.text_muted),
                                );
                            }
                            if an_snap.warnings.is_empty() {
                                ui.colored_label(
                                    theme.success,
                                    tr(
                                        lang,
                                        "✓ All USGS OFR 02-197 physical plausibility checks passed.",
                                        "✓ 全部 USGS OFR 02-197 物理合理性校核均已通过。",
                                    ),
                                );
                            } else {
                                for w in &an_snap.warnings {
                                    let msg = if lang == Lang::Zh {
                                        localize_plausibility_warning_zh(w)
                                    } else {
                                        w.clone()
                                    };
                                    ui.colored_label(theme.warning, format!("⚠ {msg}"));
                                }
                            }
                        });
                }
                TelemetryDockTab::LithologyMatch => {
                    let k_si =
                        an_snap.params.transmissivity_m2s / pt_snap.aquifer_thickness_m.max(0.1);
                    ScrollArea::vertical()
                        .id_salt("lithology_dock_scroll")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            Grid::new("lith_catalog_grid")
                                .striped(true)
                                .num_columns(3)
                                .spacing([16.0, 3.5])
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tr(lang, "Formation", "岩性地层")).size(10.8).strong());
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({})",
                                            tr(lang, "K Range", "渗透系数范围"),
                                            units.conductivity
                                        ))
                                        .size(10.8)
                                        .strong(),
                                    );
                                    ui.label(RichText::new(tr(lang, "Match", "匹配度")).size(10.8).strong());
                                    ui.end_row();
                                    for entry in lithology_catalog() {
                                        let hit = k_si >= entry.likely_min_ms
                                            && k_si <= entry.likely_max_ms;
                                        let col = if hit {
                                            theme.success
                                        } else {
                                            theme.text_muted
                                        };
                                        let fname = if lang == Lang::Zh {
                                            entry.name_zh
                                        } else {
                                            entry.name_en
                                        };
                                        ui.label(RichText::new(fname).size(11.0).color(col));
                                        ui.label(
                                            RichText::new(format!(
                                                "{} .. {}",
                                                fmt_compact(units.conductivity.from_si(entry.likely_min_ms)),
                                                fmt_compact(units.conductivity.from_si(entry.likely_max_ms))
                                            ))
                                            .monospace()
                                            .size(10.8)
                                            .color(col),
                                        );
                                        ui.label(
                                            RichText::new(if hit {
                                                tr(lang, "● Within Range", "● 吻合")
                                            } else {
                                                "—"
                                            })
                                            .size(10.8)
                                            .color(col),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                }
            }
        });

        // Right Flush Docked Property Inspector (zero gap to right edge, top toolstrip, and bottom status bar)
        docked_pane(right_col, theme.bg_card, egui::Margin::symmetric(12, 8), |ui| {
            ui.set_min_height(avail_h - 16.0);
            ScrollArea::vertical()
                .id_salt("right_property_inspector_scroll")
                .max_height((avail_h - 16.0).max(520.0))
                .show(ui, |ui| {
                    let mut params = an_snap.params.clone();
                    let mut changed = false;

                    // 1. HYDRAULIC PARAMETERS
                    inspector_section(
                        ui,
                        theme,
                        "insp_hyd_params",
                        tr(lang, "HYDRAULIC PARAMETERS", "水文地质模型参数"),
                        true,
                        |ui| {
                            let mut t_disp =
                                units.transmissivity.from_si(params.transmissivity_m2s);
                            let t_lo = units.transmissivity.from_si(1e-8);
                            let t_hi = units.transmissivity.from_si(2.0);
                            if engineering_param_row(
                                ui,
                                theme,
                                "sl_t",
                                &format!("T ({})", units.transmissivity),
                                &mut t_disp,
                                t_lo,
                                t_hi,
                                true,
                                Some(&mut params.lock_t),
                            ) {
                                params.transmissivity_m2s =
                                    units.transmissivity.to_si(t_disp).clamp(1e-8, 5.0);
                                changed = true;
                            }

                            if engineering_param_row(
                                ui,
                                theme,
                                "sl_s",
                                "S (-)",
                                &mut params.storativity,
                                1e-8,
                                0.5,
                                true,
                                Some(&mut params.lock_s),
                            ) {
                                changed = true;
                            }

                            let mut b_disp = units.dimensions.from_si(params.leakage_b_m);
                            let b_lo = units.dimensions.from_si(2.0);
                            let b_hi = units.dimensions.from_si(50_000.0);
                            let is_leaky_method = matches!(
                                an_snap.method,
                                PumpingMethod::HantushJacobLeaky
                                    | PumpingMethod::HantushModifiedLeaky
                            );
                            let is_unconfined_method = matches!(
                                an_snap.method,
                                PumpingMethod::TheisJacobUnconfined
                                    | PumpingMethod::NeumanWtaqUnconfined
                            );
                            let is_wellbore_method = matches!(
                                an_snap.method,
                                PumpingMethod::PapadopulosCooperWellbore
                            );

                            if is_leaky_method
                                && engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_leak_b",
                                    &format!("{} ({})", tr(lang, "Leakage B", "越流 B"), units.dimensions),
                                    &mut b_disp,
                                    b_lo,
                                    b_hi,
                                    true,
                                    Some(&mut params.lock_leakage),
                                )
                            {
                                params.leakage_b_m =
                                    units.dimensions.to_si(b_disp).clamp(1.0, 1e6);
                                changed = true;
                            }

                            if is_wellbore_method
                                && engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_skin",
                                    tr(lang, "Skin Sw", "表皮系数 Sw"),
                                    &mut params.wellbore_skin,
                                    -2.0,
                                    20.0,
                                    false,
                                    Some(&mut params.lock_skin),
                                )
                            {
                                changed = true;
                            }

                            if is_unconfined_method
                                && engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_aniso",
                                    "Kz / Kr",
                                    &mut params.anisotropy_kz_kr,
                                    0.005,
                                    2.0,
                                    true,
                                    Some(&mut params.lock_anisotropy),
                                )
                            {
                                changed = true;
                            }

                            if is_unconfined_method
                                && engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_sy",
                                    tr(lang, "Specific Yield Sy", "给水度 Sy"),
                                    &mut params.specific_yield,
                                    0.005,
                                    0.45,
                                    false,
                                    Some(&mut params.lock_sy),
                                )
                            {
                                changed = true;
                            }

                            // Collapse unused optional advanced parameters into a clean 1-line bar
                            if !is_leaky_method || !is_wellbore_method || !is_unconfined_method {
                                ui.add_space(2.0);
                                egui::CollapsingHeader::new(
                                    RichText::new(tr(
                                        lang,
                                        "Optional Parameters (B / Sw / Kz)",
                                        "可选扩展参数 (B / Sw / Kz)",
                                    ))
                                    .size(11.0)
                                    .color(theme.text_muted),
                                )
                                .id_salt("opt_hyd_params_collapse")
                                .default_open(false)
                                .show(ui, |ui| {
                                    if !is_leaky_method {
                                        let mut leak_lock = true;
                                        let _ = engineering_param_row(
                                            ui,
                                            theme,
                                            "sl_leak_b_opt",
                                            &format!("{} ({})", tr(lang, "Leakage B", "越流 B"), units.dimensions),
                                            &mut b_disp,
                                            b_lo,
                                            b_hi,
                                            true,
                                            Some(&mut leak_lock),
                                        );
                                    }
                                    if !is_wellbore_method
                                        && engineering_param_row(
                                            ui,
                                            theme,
                                            "sl_skin_opt",
                                            tr(lang, "Skin Sw", "表皮系数 Sw"),
                                            &mut params.wellbore_skin,
                                            -2.0,
                                            20.0,
                                            false,
                                            Some(&mut params.lock_skin),
                                        )
                                    {
                                        changed = true;
                                    }
                                    if !is_unconfined_method
                                        && engineering_param_row(
                                            ui,
                                            theme,
                                            "sl_aniso_opt",
                                            "Kz / Kr",
                                            &mut params.anisotropy_kz_kr,
                                            0.005,
                                            2.0,
                                            true,
                                            Some(&mut params.lock_anisotropy),
                                        )
                                    {
                                        changed = true;
                                    }
                                });
                            }

                            if an_snap.method == PumpingMethod::HantushModifiedLeaky
                                && engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_aq_rat",
                                    tr(lang, "Aquitard S'/S", "弱透水层储水比 S'/S"),
                                    &mut params.aquitard_storage_ratio,
                                    0.01,
                                    10.0,
                                    true,
                                    None,
                                )
                            {
                                changed = true;
                            }

                            if an_snap.method == PumpingMethod::MoenchFractured {
                                changed |= engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_msig",
                                    tr(lang, "Fracture σ (Sm/Sf)", "基质裂隙储水比 σ"),
                                    &mut params.fracture_sigma,
                                    0.1,
                                    300.0,
                                    true,
                                    None,
                                );
                                changed |= engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_mgam",
                                    tr(lang, "Interporosity γ", "窜流系数 γ"),
                                    &mut params.fracture_gamma,
                                    1e-4,
                                    1.0,
                                    true,
                                    None,
                                );
                                egui::ComboBox::from_id_salt("dp_geom")
                                    .selected_text(dual_porosity_geom_label(
                                        params.fracture_geom,
                                        lang,
                                    ))
                                    .show_ui(ui, |ui| {
                                        for g in [
                                            DualPorosityGeometry::SlabBlocks,
                                            DualPorosityGeometry::SphereBlocks,
                                            DualPorosityGeometry::WarrenRootPseudoSteady,
                                        ] {
                                            changed |= ui
                                                .selectable_value(
                                                    &mut params.fracture_geom,
                                                    g,
                                                    dual_porosity_geom_label(g, lang),
                                                )
                                                .changed();
                                        }
                                    });
                            }

                            if an_snap.method == PumpingMethod::JacobLohmanFlowing {
                                let mut sw_d = units.drawdown.from_si(params.constant_drawdown_m);
                                if engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_jl_sw",
                                    &format!("{} ({})", tr(lang, "Const. s_w", "定降深 s_w"), units.drawdown),
                                    &mut sw_d,
                                    0.05,
                                    200.0,
                                    false,
                                    None,
                                ) {
                                    params.constant_drawdown_m = units.drawdown.to_si(sw_d);
                                    changed = true;
                                }
                            }

                            if matches!(
                                an_snap.method,
                                PumpingMethod::CooperJacobDistance | PumpingMethod::ThiemSteady
                            ) {
                                let mut ts_d = units.time.from_si(params.snapshot_time_s);
                                if engineering_param_row(
                                    ui,
                                    theme,
                                    "sl_snap_t",
                                    &format!("{} ({})", tr(lang, "Snapshot t", "截面时刻 t"), units.time),
                                    &mut ts_d,
                                    1.0,
                                    1e7,
                                    true,
                                    None,
                                ) {
                                    params.snapshot_time_s = units.time.to_si(ts_d);
                                    changed = true;
                                }
                            }
                        },
                    );

                    // 2. MATCHED OBSERVATION WELLS (with radial distance r & color dots)
                    let mut wells_update: Option<Vec<String>> = None;
                    inspector_section(
                        ui,
                        theme,
                        "insp_matched_wells",
                        tr(lang, "MATCHED OBSERVATION WELLS", "参与配线观测井"),
                        true,
                        |ui| {
                            let pw_opt = engine
                                .project
                                .wells
                                .iter()
                                .find(|w| w.id == pt_snap.pumping_well_id);
                            let mut next_targets = if an_snap.target_well_ids.is_empty() {
                                pt_snap.series.iter().map(|s| s.well_id.clone()).collect()
                            } else {
                                an_snap.target_well_ids.clone()
                            };
                            let mut w_changed = false;

                            for (idx, ts) in pt_snap.series.iter().enumerate() {
                                let w_opt =
                                    engine.project.wells.iter().find(|w| w.id == ts.well_id);
                                let lbl = match (w_opt, pw_opt) {
                                    (Some(ow), Some(pw)) if ow.id != pw.id => {
                                        let r_d =
                                            units.dimensions.from_si(ow.radial_distance_to(pw));
                                        format!(
                                            "{} (r = {} {})",
                                            ow.name.split(" (").next().unwrap_or(&ow.name),
                                            fmt_compact((r_d * 10.0).round() / 10.0),
                                            units.dimensions
                                        )
                                    }
                                    (Some(ow), _) => ow.name.clone(),
                                    _ => ts.well_id.clone(),
                                };
                                let col =
                                    theme.series_palette[idx % theme.series_palette.len()];
                                let mut inc = next_targets.contains(&ts.well_id);
                                ui.horizontal(|ui| {
                                    if accent_checkbox(ui, theme, &mut inc, &lbl).changed() {
                                        if inc {
                                            if !next_targets.contains(&ts.well_id) {
                                                next_targets.push(ts.well_id.clone());
                                            }
                                        } else if next_targets.len() > 1 {
                                            next_targets.retain(|id| id != &ts.well_id);
                                        }
                                        w_changed = true;
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let (dr, _) = ui.allocate_exact_size(
                                                egui::Vec2::new(11.0, 11.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(dr.center(), 4.5, col);
                                        },
                                    );
                                });
                            }
                            if w_changed {
                                wells_update = Some(next_targets);
                            }

                            if let (Some(tmin), Some(tmax)) =
                                (params.window_t_min_s, params.window_t_max_s)
                            {
                                let mut d0 = units.time.from_si(tmin);
                                let mut d1 = units.time.from_si(tmax);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("t_min:").size(11.0));
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut d0)
                                                .speed(1.0)
                                                .range(0.0..=1e8),
                                        )
                                        .changed()
                                    {
                                        params.window_t_min_s = Some(units.time.to_si(d0));
                                        changed = true;
                                    }
                                    ui.label(RichText::new("t_max:").size(11.0));
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut d1)
                                                .speed(5.0)
                                                .range(0.0..=1e9),
                                        )
                                        .changed()
                                    {
                                        params.window_t_max_s = Some(units.time.to_si(d1));
                                        changed = true;
                                    }
                                });
                            }
                        },
                    );

                    // 3. 95% CONFIDENCE & STATS (Flush Borderless Engineering Specification Grid)
                    inspector_section(
                        ui,
                        theme,
                        "insp_ci_stats",
                        tr(lang, "95% CONFIDENCE & STATS", "95% 置信区间与统计指标"),
                        true,
                        |ui| {
                            ui.vertical(|ui| {
                                    let w = ui.available_width();
                                    if w.is_finite() && w > 40.0 {
                                        ui.set_min_width(w);
                                    }
                                    let ci_col_w = ((w - 16.0) * 0.46).max(84.0);
                                    Grid::new("ci_stats_spec_grid")
                                        .striped(true)
                                        .num_columns(2)
                                        .min_col_width(ci_col_w)
                                        .spacing([10.0, 3.0])
                                        .show(ui, |ui| {
                                            if let Some(fs) = &an_snap.last_fit {
                                                let n_pts = fs.residuals.len();
                                                let k_par = fs.params.len().max(2);
                                                let dof = n_pts.saturating_sub(k_par);
                                                let aic = if n_pts > 0 && fs.rss > 1e-24 {
                                                    (n_pts as f64)
                                                        * (fs.rss / (n_pts as f64)).ln()
                                                        + 2.0 * (k_par as f64)
                                                } else {
                                                    0.0
                                                };

                                                let t_ci = if fs.ci95_low.len() >= 2
                                                    && fs.iterations > 0
                                                {
                                                    let half = 0.5
                                                        * (units
                                                            .transmissivity
                                                            .from_si(fs.ci95_high[0])
                                                            - units
                                                                .transmissivity
                                                                .from_si(fs.ci95_low[0]))
                                                        .abs();
                                                    format!("±{} {}", fmt_compact(half), units.transmissivity)
                                                } else {
                                                    "—".to_owned()
                                                };
                                                let s_ci = if fs.ci95_low.len() >= 2
                                                    && fs.iterations > 0
                                                {
                                                    let half = 0.5
                                                        * (fs.ci95_high[1] - fs.ci95_low[1])
                                                            .abs();
                                                    format!("±{half:.2e}")
                                                } else {
                                                    "—".to_owned()
                                                };

                                                let diff_si = aquifer_core::project::hydraulic_diffusivity_m2s(
                                                    an_snap.params.transmissivity_m2s,
                                                    an_snap.params.storativity,
                                                );
                                                let ss_si = aquifer_core::project::specific_storage_per_m(
                                                    an_snap.params.storativity,
                                                    pt_snap.aquifer_thickness_m,
                                                );
                                                let r0_m = aquifer_core::project::radius_of_influence_m(
                                                    an_snap.params.transmissivity_m2s,
                                                    an_snap.params.storativity,
                                                    pt_snap.pumping_duration_s,
                                                );
                                                let spec_rows = [
                                                    (tr(lang, "T 95% CI", "T 95% 置信"), t_ci),
                                                    (tr(lang, "S 95% CI", "S 95% 置信"), s_ci),
                                                    (
                                                        tr(lang, "Std. Error", "标准误差"),
                                                        format!(
                                                            "{} {}",
                                                            fmt_compact(
                                                                units.drawdown.from_si(fs.rmse)
                                                            ),
                                                            units.drawdown
                                                        ),
                                                    ),
                                                    (
                                                        tr(lang, "Diffusivity a", "导压系数 a"),
                                                        format!(
                                                            "{} {}",
                                                            fmt_compact(units.transmissivity.from_si(diff_si)),
                                                            units.transmissivity
                                                        ),
                                                    ),
                                                    (
                                                        tr(lang, "Specific Storage Ss", "贮水率 Ss"),
                                                        format!("{} 1/m", fmt_compact(ss_si)),
                                                    ),
                                                    (
                                                        tr(lang, "Radius R₀", "影响半径 R₀"),
                                                        format!(
                                                            "{} {}",
                                                            fmt_compact(units.dimensions.from_si(r0_m)),
                                                            units.dimensions
                                                        ),
                                                    ),
                                                    (tr(lang, "DOF", "自由度 DOF"), format!("{dof}")),
                                                    ("AIC", format!("{aic:.1}")),
                                                    (tr(lang, "LM Iterations", "迭代次数"), format!("{}", fs.iterations)),
                                                ];
                                                for (k, v) in spec_rows {
                                                    ui.label(
                                                        RichText::new(k)
                                                            .size(10.6)
                                                            .color(theme.text_muted),
                                                    );
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(
                                                            RichText::new(v)
                                                                .monospace()
                                                                .size(10.6)
                                                                .strong()
                                                                .color(theme.text_primary),
                                                        );
                                                    });
                                                    ui.end_row();
                                                }
                                            } else {
                                                ui.label("Status");
                                                ui.label("Click Auto-Fit (LM)");
                                                ui.end_row();
                                            }
                                        });
                                });
                        },
                    );

                    if changed {
                        engine.dispatch(EngineCommand::SetPumpingParameters {
                            test_idx,
                            analysis_idx: an_idx,
                            params,
                            method: an_snap.method,
                        });
                    }
                    if let Some(wids) = wells_update {
                        let res = engine.dispatch(EngineCommand::SetPumpingTargetWells {
                            test_idx,
                            analysis_idx: an_idx,
                            well_ids: wids,
                        });
                        state.status_banner = res.message;
                    }
                });
        });
    });
    None
}

pub fn show_tab_slug_lugeon(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    theme: &ThemeTokens,
    lang: Lang,
) {
    let units = engine.project.units.clone();
    let avail_h = ui.available_height().max(520.0);
    let has_both = !engine.project.slug_tests.is_empty() && !engine.project.lugeon_tests.is_empty();
    ScrollArea::vertical().show(ui, |ui| {
        if engine.project.slug_tests.is_empty() && engine.project.lugeon_tests.is_empty() {
            let slug_well = crate::pick_well_for_role(
                &engine.project.wells,
                &[WellRole::SlugWell, WellRole::Observation, WellRole::Piezometer],
                "sw1",
            );
            let lug_well = crate::pick_well_for_role(
                &engine.project.wells,
                &[WellRole::PackerBorehole],
                "bh1",
            );
            let (add_slug, add_lug) = empty_module_guide(
                ui,
                theme,
                tr(lang, "No Slug or Lugeon Test Data", "当前工程暂无微水或压水试验数据"),
                tr(
                    lang,
                    "Create a Slug Test (Hvorslev / Bouwer-Rice / CBP / KGS / van der Kamp) or a 5-Stage Lugeon Rock Packer Test directly below.",
                    "可直接新建微水试验（支持 Hvorslev / Bouwer-Rice / CBP / KGS / van der Kamp 五种方法）或五阶段岩石压水试验，也可从顶部「示例 ▾」加载内置算例。",
                ),
                tr(lang, "+ New Slug Test", "+ 新建微水试验"),
                tr(lang, "+ New Lugeon Test", "+ 新建压水试验"),
                tr(
                    lang,
                    "Tip: Use '+ Slug Test ▾' or '+ Lugeon Test' in the top Ribbon above to pick a specific model.",
                    "提示：请使用上方功能区的「+ 新建微水试验 ▾」或「+ 新建压水试验」按钮新建并指定理论模型。",
                ),
            );
            if add_slug {
                let res = engine.dispatch(EngineCommand::AddSlugTest {
                    name: "Slug Test 1".to_owned(),
                    well_id: slug_well,
                    method: SlugMethod::BouwerRice,
                });
                state.status_banner = res.message;
            }
            if add_lug {
                let res = engine.dispatch(EngineCommand::AddLugeonTest {
                    name: "Lugeon Test 1".to_owned(),
                    borehole_id: lug_well,
                });
                state.status_banner = res.message;
            }
            return;
        }
        // Only show switcher chips when there are multiple slug/lugeon tests (create buttons live in Band 3 ribbon!)
        if engine.project.slug_tests.len() > 1 || engine.project.lugeon_tests.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for (si, s) in engine.project.slug_tests.iter().enumerate() {
                    ui.selectable_value(&mut engine.active_slug_test, si, &s.name);
                }
                if !engine.project.slug_tests.is_empty() && !engine.project.lugeon_tests.is_empty() {
                    ui.separator();
                }
                for (li, l) in engine.project.lugeon_tests.iter().enumerate() {
                    ui.selectable_value(&mut engine.active_lugeon_test, li, &l.name);
                }
            });
            ui.add_space(4.0);
        }

        let mut delete_slug = false;
        if let Some(st) = engine.project.slug_tests.get(engine.active_slug_test).cloned() {
            let a_idx = engine.active_slug_analysis.min(st.analyses.len().saturating_sub(1));
            if let Some(sa) = st.analyses.get(a_idx).cloned() {
                surface_card(ui, theme, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let st_title = if lang == Lang::Zh {
                            st.name
                                .replace("Slug Test", "微水试验")
                                .replace("(Falling Head)", "(降头法)")
                                .replace("(Rising Head)", "(提水法)")
                                .replace("Oscillatory", "振荡法")
                        } else {
                            st.name.clone()
                        };
                        ui.label(RichText::new(st_title).strong().size(12.5));
                        let mut m = sa.method;
                        egui::ComboBox::from_id_salt("slug_m_combo")
                            .width(190.0)
                            .truncate()
                            .selected_text(slug_method_label(m, lang))
                            .show_ui(ui, |ui| {
                                for &sm in SlugMethod::ALL {
                                    ui.selectable_value(&mut m, sm, slug_method_label(sm, lang));
                                }
                            });
                        if m != sa.method {
                            if let Some(st_m) = engine.project.slug_tests.get_mut(engine.active_slug_test)
                                && let Some(an_m) = st_m.analyses.get_mut(a_idx)
                            {
                                an_m.method = m;
                            }
                            engine.is_dirty = true;
                            engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                                test_idx: engine.active_slug_test,
                                analysis_idx: a_idx,
                                auto_fit: true,
                            });
                        }
                        // Primary Fit / Compare actions live in Band 3 Ribbon (no duplicate twin buttons)
                        if st.analyses.len() > 1 {
                            for (si_a, a_item) in st.analyses.iter().enumerate() {
                                let short_m = match a_item.method {
                                    SlugMethod::BouwerRice => "Bouwer-Rice",
                                    SlugMethod::Hvorslev => "Hvorslev",
                                    SlugMethod::CooperBredehoeftPapadopulos => "CBP",
                                    SlugMethod::KgsPartialPenetration => "KGS",
                                    SlugMethod::VanDerKampOscillatory => "Van der Kamp",
                                };
                                ui.selectable_value(
                                    &mut engine.active_slug_analysis,
                                    si_a,
                                    format!("#{} · {short_m}", si_a + 1),
                                )
                                .on_hover_text(slug_method_label(a_item.method, lang));
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if danger_button(ui, theme, tr(lang, "Delete", "删除")).clicked() {
                                delete_slug = true;
                            }
                            if secondary_button(ui, theme, tr(lang, "Copy", "复制"))
                                .on_hover_text(tr(
                                    lang,
                                    "Copy slug KPI summary",
                                    "复制微水解析参数摘要",
                                ))
                                .clicked()
                            {
                                let r2_s = sa
                                    .bouwer_rice_fit
                                    .as_ref()
                                    .map(|f| format!("{:.4}", f.r_squared))
                                    .or_else(|| sa.hvorslev_fit.as_ref().map(|f| format!("{:.4}", f.r_squared)))
                                    .unwrap_or_else(|| "—".to_owned());
                                let extra = if matches!(
                                    sa.method,
                                    SlugMethod::BouwerRice | SlugMethod::Hvorslev
                                ) {
                                    let ln_re = sa
                                        .bouwer_rice_fit
                                        .as_ref()
                                        .map(|f| format!("{:.3}", f.ln_re_over_rw))
                                        .unwrap_or_else(|| "—".to_owned());
                                    format!("ln(Re/rw) = {ln_re}")
                                } else {
                                    format!("S = {}", fmt_compact(sa.storativity))
                                };
                                let summary = format!(
                                    "{} | {} | K = {} {} | {extra} | R² = {r2_s}",
                                    st.name,
                                    slug_method_label(sa.method, lang),
                                    fmt_compact(units.conductivity.from_si(sa.k_ms)),
                                    units.conductivity,
                                );
                                ui.ctx().copy_text(summary);
                                state.status_banner = tr(
                                    lang,
                                    "Copied slug KPIs to clipboard",
                                    "已复制微水解析参数到剪贴板",
                                )
                                .to_owned();
                            }
                        });
                    });

                    ui.add_space(6.0);
                    let slug_r2 = sa
                        .bouwer_rice_fit
                        .as_ref()
                        .map(|f| format!("{:.4}", f.r_squared))
                        .or_else(|| sa.hvorslev_fit.as_ref().map(|f| format!("{:.4}", f.r_squared)))
                        .unwrap_or_else(|| "—".to_owned());
                    let k_val_s = format!("{} {}", fmt_compact(units.conductivity.from_si(sa.k_ms)), units.conductivity);
                    let (p2_lbl, p2_val) = if matches!(sa.method, SlugMethod::BouwerRice | SlugMethod::Hvorslev) {
                        let ln_re = sa.bouwer_rice_fit.as_ref().map(|f| format!("{:.3}", f.ln_re_over_rw)).unwrap_or_else(|| "—".to_owned());
                        (tr(lang, "Shape ln(Re/rw)", "几何因子 ln(Re/rw)"), ln_re)
                    } else {
                        (tr(lang, "Storativity S", "贮水系数 S"), fmt_compact(sa.storativity))
                    };
                    let t37_val = sa.hvorslev_fit.as_ref().map(|f| {
                        if state.slug_time_in_seconds {
                            format!("{:.1} s", f.t37_s)
                        } else {
                            format!("{} {}", fmt_compact(units.time.from_si(f.t37_s)), units.time)
                        }
                    });
                    if let Some(ref t37) = t37_val {
                        kpi_typographic_bar(
                            ui,
                            theme,
                            &[
                                (tr(lang, "Hyd. Conductivity K", "渗透系数 K"), &k_val_s, theme.accent),
                                (p2_lbl, &p2_val, theme.text_primary),
                                (tr(lang, "Basic Lag t₃₇", "基本滞后 t₃₇"), t37, theme.text_primary),
                                (tr(lang, "Fit R²", "拟合优度 R²"), &slug_r2, theme.success),
                            ],
                            |_| {},
                        );
                    } else {
                        kpi_typographic_bar(
                            ui,
                            theme,
                            &[
                                (tr(lang, "Hyd. Conductivity K", "渗透系数 K"), &k_val_s, theme.accent),
                                (p2_lbl, &p2_val, theme.text_primary),
                                (tr(lang, "Fit R²", "拟合优度 R²"), &slug_r2, theme.success),
                            ],
                            |_| {},
                        );
                    }
                    ui.add_space(8.0);

                    asymmetric_columns(ui, 0.60, 280.0, 14.0, |left_col, right_col| {
                        let well = engine.project.wells.iter().find(|w| w.id == st.well_id).cloned();
                        let use_sec = state.slug_time_in_seconds;
                        let to_t_disp = |t_s: f64| -> f64 {
                            if use_sec { t_s } else { units.time.from_si(t_s) }
                        };
                        let t_unit_lbl = if use_sec { "s".to_owned() } else { units.time.to_string() };
                        let raw_norm = st.normalized_ratios();
                        let mut obs_ratios: Vec<(f64, f64)> = Vec::new();
                        let mut excl_ratios: Vec<(f64, f64)> = Vec::new();
                        for (ri, &(t, r)) in raw_norm.iter().enumerate() {
                            if sa.is_point_excluded(ri) {
                                excl_ratios.push((to_t_disp(t), r));
                            } else {
                                obs_ratios.push((to_t_disp(t), r));
                            }
                        }
                        let t_max_s = st.measurements.last().map(|m| m.time_s).unwrap_or(60.0).max(1.0);
                        let pred_ratios: Vec<(f64, f64)> = if let Some(ref w) = well {
                            (0..=80)
                                .map(|i| {
                                    let t = (i as f64 / 80.0) * t_max_s;
                                    (to_t_disp(t), st.predict_ratio(&sa, w, t))
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        let slug_win_disp = match (sa.window_t_min_s, sa.window_t_max_s) {
                            (Some(a), Some(b)) => Some((to_t_disp(a), to_t_disp(b))),
                            (Some(a), None) => Some((to_t_disp(a), to_t_disp(t_max_s))),
                            (None, Some(b)) => Some((0.0, to_t_disp(b))),
                            _ => None,
                        };

                        let y_scale = match sa.method {
                            SlugMethod::Hvorslev | SlugMethod::BouwerRice => AxisScale::Log10,
                            _ => AxisScale::Linear,
                        };
                        let slug_plot_h = if has_both { 248.0 } else { (avail_h - 300.0).clamp(245.0, 340.0) };
                        let cfg = PlotConfig {
                            title: format!(
                                "{} · {}",
                                tr(lang, "Normalized Head H/H₀", "微水归一化水头 H/H₀"),
                                slug_method_label(sa.method, lang)
                            ),
                            x_label: format!("t ({t_unit_lbl})"),
                            y_label: "H(t) / H₀".to_owned(),
                            x_scale: AxisScale::Linear,
                            y_scale,
                            active_x_window: slug_win_disp,
                            enable_match_drag: false,
                        };
                        let mut series = vec![
                            PlotSeries {
                                label: tr(lang, "Observed H/H₀", "实测 H/H₀").to_owned(),
                                color: theme.series_palette[0],
                                points: obs_ratios,
                                draw_line: false,
                                draw_markers: true,
                                line_width: 1.5,
                                dashed: false,
                            },
                            PlotSeries {
                                label: tr(lang, "Model Fit", "理论拟合").to_owned(),
                                color: theme.series_palette[1],
                                points: pred_ratios,
                                draw_line: true,
                                draw_markers: false,
                                line_width: 2.0,
                                dashed: false,
                            },
                        ];
                        if !excl_ratios.is_empty() {
                            series.push(PlotSeries {
                                label: tr(lang, "Excluded", "已剔除").to_owned(),
                                color: theme.text_muted.linear_multiply(0.55),
                                points: excl_ratios,
                                draw_line: false,
                                draw_markers: true,
                                line_width: 1.2,
                                dashed: true,
                            });
                        }
                        render_hydro_plot(left_col, theme, &cfg, &series, slug_plot_h);
                        left_col.add_space(6.0);
                        // Fitting Time Window (Bouwer-Rice / Hvorslev straight-line exclusion)
                        let mut win_changed = false;
                        let mut w_lo = sa.window_t_min_s.unwrap_or(0.0);
                        let mut w_hi = sa.window_t_max_s.unwrap_or(t_max_s);
                        let slug_ti_w = engine.active_slug_test;
                        left_col.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new(tr(lang, "Fit Window (s):", "拟合窗 (s):")).size(10.8).color(theme.text_muted));
                            if ui.add_sized([62.0, 26.0], egui::DragValue::new(&mut w_lo).speed(0.5).range(0.0..=t_max_s)).changed() {
                                win_changed = true;
                            }
                            ui.label("–");
                            if ui.add_sized([62.0, 26.0], egui::DragValue::new(&mut w_hi).speed(0.5).range(0.1..=t_max_s * 1.5)).changed() {
                                win_changed = true;
                            }
                            if (sa.window_t_min_s.is_some() || sa.window_t_max_s.is_some())
                                && ghost_button(ui, theme, tr(lang, "Full", "全时段")).clicked()
                            {
                                if let Some(st_m) = engine.project.slug_tests.get_mut(slug_ti_w)
                                    && let Some(an_m) = st_m.analyses.get_mut(a_idx)
                                {
                                    an_m.window_t_min_s = None;
                                    an_m.window_t_max_s = None;
                                }
                                let _ = engine.dispatch(EngineCommand::EvaluateSlugAnalysis { test_idx: slug_ti_w, analysis_idx: a_idx, auto_fit: true });
                            }
                            if !sa.excluded_indices.is_empty() {
                                status_badge(
                                    ui,
                                    theme.warning,
                                    &format!(
                                        "{}: {}",
                                        tr(lang, "Excluded", "已剔除"),
                                        sa.excluded_indices.len()
                                    ),
                                );
                            }
                        });
                        if win_changed && w_hi > w_lo + 0.1 {
                            if let Some(st_m) = engine.project.slug_tests.get_mut(slug_ti_w)
                                && let Some(an_m) = st_m.analyses.get_mut(a_idx)
                            {
                                an_m.window_t_min_s = Some(w_lo);
                                an_m.window_t_max_s = Some(w_hi);
                            }
                            let _ = engine.dispatch(EngineCommand::EvaluateSlugAnalysis { test_idx: slug_ti_w, analysis_idx: a_idx, auto_fit: true });
                        }
                        left_col.add_space(4.0);
                        // Compact Observation & Residual Table with outlier exclusion checkboxes (parity with Tab 4)
                        let slug_tbl_w = left_col.available_width().max(320.0);
                        let slug_col_w = ((slug_tbl_w - 178.0) / 4.0).clamp(50.0, 120.0);
                        let mut slug_toggle_pt: Option<usize> = None;
                        let mut slug_toggle_all: Option<bool> = None;
                        let all_slug_active = sa.excluded_indices.is_empty();
                        ScrollArea::vertical()
                            .id_salt("slug_obs_residual_tbl")
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                            .max_height(if has_both { 136.0 } else { 206.0 })
                            .show(left_col, |ui| {
                                ui.set_min_width((slug_tbl_w - 20.0).max(280.0));
                                Grid::new("slug_res_grid")
                                    .striped(true)
                                    .num_columns(6)
                                    .min_col_width(30.0)
                                    .spacing([8.0, 2.5])
                                    .show(ui, |ui| {
                                        ui.add_sized([24.0, 18.0], egui::Label::new(RichText::new("#").size(10.6).strong().color(theme.text_muted)));
                                        for h in [
                                            format!("t ({t_unit_lbl})"),
                                            tr(lang, "Obs H/H₀", "实测 H/H₀").to_owned(),
                                            tr(lang, "Fit H/H₀", "拟合 H/H₀").to_owned(),
                                            tr(lang, "Residual", "残差").to_owned(),
                                        ] {
                                            ui.add_sized([slug_col_w, 18.0], egui::Label::new(RichText::new(h).size(10.6).strong().color(theme.text_muted)));
                                        }
                                        let mut hdr_act = all_slug_active;
                                        if accent_checkbox(ui, theme, &mut hdr_act, tr(lang, "Active", "启用")).changed() {
                                            slug_toggle_all = Some(hdr_act);
                                        }
                                        ui.end_row();
                                        for (ri, &(t_s, r_obs)) in raw_norm.iter().enumerate() {
                                            let r_fit = well.as_ref().map(|w| st.predict_ratio(&sa, w, t_s)).unwrap_or(f64::NAN);
                                            let err = r_obs - r_fit;
                                            let in_win = sa.window_t_min_s.is_none_or(|lo| t_s >= lo)
                                                && sa.window_t_max_s.is_none_or(|hi| t_s <= hi);
                                            let is_active = !sa.is_point_excluded(ri);
                                            let rc = if in_win && is_active { theme.text_primary } else { theme.text_muted };
                                            ui.add_sized([24.0, 18.0], egui::Label::new(RichText::new(format!("{}", ri + 1)).monospace().size(10.5).color(theme.text_muted)));
                                            ui.add_sized([slug_col_w, 18.0], egui::Label::new(RichText::new(format!("{:.2}", to_t_disp(t_s))).monospace().size(10.5).color(rc)));
                                            ui.add_sized([slug_col_w, 18.0], egui::Label::new(RichText::new(format!("{r_obs:.4}")).monospace().size(10.5).color(rc)));
                                            ui.add_sized([slug_col_w, 18.0], egui::Label::new(RichText::new(if r_fit.is_finite() { format!("{r_fit:.4}") } else { "—".into() }).monospace().size(10.5).color(rc)));
                                            let err_clean = if err.abs() < 5e-5 { 0.0 } else { err };
                                            ui.add_sized([slug_col_w, 18.0], egui::Label::new(RichText::new(if err.is_finite() { format!("{err_clean:+.4}") } else { "—".into() }).monospace().size(10.5).color(if in_win && is_active && err.abs() > 0.05 { theme.warning } else { rc })));
                                            let mut row_act = is_active;
                                            if accent_checkbox(ui, theme, &mut row_act, "").changed() {
                                                slug_toggle_pt = Some(ri);
                                            }
                                            ui.end_row();
                                        }
                                    });
                                ui.add_space(4.0);
                            });
                        if let Some(active) = slug_toggle_all {
                            let _ = engine.dispatch(EngineCommand::SetAllSlugPointsActive {
                                test_idx: slug_ti_w,
                                analysis_idx: a_idx,
                                active,
                            });
                        } else if let Some(ri) = slug_toggle_pt {
                            let _ = engine.dispatch(EngineCommand::ToggleSlugPointExclusion {
                                test_idx: slug_ti_w,
                                analysis_idx: a_idx,
                                point_idx: ri,
                            });
                        }

                        surface_card(right_col, theme, |ui| {
                            ui.set_min_height((slug_plot_h - 20.0).max(260.0));
                            card_header(
                                ui,
                                theme,
                                tr(lang, "Model Diagnostics & Geometry", "模型诊断与几何参数"),
                                None,
                            );
                            egui::Frame::new()
                                .fill(theme.bg_panel)
                                .stroke(egui::Stroke::new(1.0, theme.border))
                                .corner_radius(egui::CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    let scw = ((ui.available_width() - 18.0) * 0.48).max(80.0);
                                    Grid::new("slug_diag_spec_grid")
                                        .striped(true)
                                        .num_columns(2)
                                        .min_col_width(scw)
                                        .spacing([12.0, 4.0])
                                        .show(ui, |ui| {
                                            if let Some(br) = &sa.bouwer_rice_fit {
                                                ui.label(RichText::new("ln(Re/rw)").size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.3}", br.ln_re_over_rw)).monospace().strong());
                                                });
                                                ui.end_row();
                                                ui.label(RichText::new(tr(lang, "Fit R²", "拟合优度 R²")).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.4}", br.r_squared)).monospace().strong());
                                                });
                                                ui.end_row();
                                            }
                                            if let Some(hv) = &sa.hvorslev_fit {
                                                ui.label(RichText::new(format!("t₃₇ ({})", units.time)).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(fmt_compact(units.time.from_si(hv.t37_s))).monospace().strong());
                                                });
                                                ui.end_row();
                                                ui.label(RichText::new("Shape F (m)").size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.3}", hv.shape_factor_f_m)).monospace().strong());
                                                });
                                                ui.end_row();
                                            }
                                            if let Some(vdk) = &sa.vdk_result {
                                                ui.label(RichText::new(format!("T ({})", units.transmissivity)).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(fmt_compact(units.transmissivity.from_si(vdk.transmissivity_m2s))).monospace().strong());
                                                });
                                                ui.end_row();
                                                ui.label(RichText::new("γ / ω").size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.4} / {:.4}", vdk.damping_gamma_per_s, vdk.frequency_omega_rad_s)).monospace().strong());
                                                });
                                                ui.end_row();
                                            }
                                            if let Some(qr) = &sa.quality_report {
                                                ui.label(RichText::new(format!("{} ({})", tr(lang, "Expected y₀ (theo)", "理论初位 y₀(理)"), units.drawdown)).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.3}", units.drawdown.from_si(qr.theoretical_displacement_m))).monospace().strong());
                                                });
                                                ui.end_row();
                                                ui.label(RichText::new(format!("{} ({})", tr(lang, "Measured y₀ (obs)", "实测初位 y₀(测)"), units.drawdown)).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.3}", units.drawdown.from_si(qr.observed_displacement_m))).monospace().strong());
                                                });
                                                ui.end_row();
                                                ui.label(RichText::new(format!("{} ({})", tr(lang, "Eff. Radius rₑ", "有效管径 rₑ"), units.dimensions)).size(11.0).color(theme.text_muted));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    ui.label(RichText::new(format!("{:.3}", units.dimensions.from_si(qr.effective_casing_radius_m))).monospace().strong());
                                                });
                                                ui.end_row();
                                            }
                                        });
                                });
                            for w in &sa.warnings {
                                let msg = if lang == Lang::Zh {
                                    localize_plausibility_warning_zh(w)
                                } else {
                                    w.clone()
                                };
                                ui.colored_label(theme.warning, format!("⚠ {msg}"));
                            }

                            ui.separator();
                            ui.add_space(4.0);
                            let slug_ti = engine.active_slug_test;
                            let well_choices: Vec<(String, String)> = engine
                                .project
                                .wells
                                .iter()
                                .map(|w| (w.id.clone(), w.name.clone()))
                                .collect();
                            let mut slug_recalc = false;
                            if let Some(st_mut) = engine.project.slug_tests.get_mut(slug_ti) {
                                if !well_choices.is_empty() {
                                    let cur_w_name = well_choices
                                        .iter()
                                        .find(|(id, _)| id == &st_mut.well_id)
                                        .map(|(_, n)| n.as_str())
                                        .unwrap_or(&st_mut.well_id)
                                        .to_owned();
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(tr(lang, "Well:", "井号:"));
                                        egui::ComboBox::from_id_salt("slug_well_combo")
                                            .width(120.0)
                                            .truncate()
                                            .selected_text(cur_w_name)
                                            .show_ui(ui, |ui| {
                                                for (wid, wname) in &well_choices {
                                                    if ui
                                                        .selectable_value(
                                                            &mut st_mut.well_id,
                                                            wid.clone(),
                                                            wname,
                                                        )
                                                        .changed()
                                                    {
                                                        slug_recalc = true;
                                                    }
                                                }
                                            });
                                    });
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(format!("y₀ ({}):", units.drawdown));
                                    let mut y0_disp = units.drawdown.from_si(st_mut.initial_displacement_y0_m);
                                    if ui.add_sized([66.0, 26.0], egui::DragValue::new(&mut y0_disp).speed(0.02).range(0.01..=200.0)).changed() {
                                        st_mut.initial_displacement_y0_m = units.drawdown.to_si(y0_disp);
                                        slug_recalc = true;
                                    }
                                    ui.add_space(6.0);
                                    ui.label(format!("b ({}):", units.dimensions));
                                    let mut b_disp = units.dimensions.from_si(st_mut.aquifer_thickness_m);
                                    if ui.add_sized([66.0, 26.0], egui::DragValue::new(&mut b_disp).speed(0.5).range(0.5..=5000.0)).changed() {
                                        st_mut.aquifer_thickness_m = units.dimensions.to_si(b_disp);
                                        slug_recalc = true;
                                    }
                                });
                                if let Some(an_m) = st_mut.analyses.get_mut(a_idx)
                                    && an_m.method == SlugMethod::Hvorslev
                                {
                                    let mut g = an_m.hvorslev_geom;
                                    let geom_lbl = |hg: HvorslevIntakeGeometry| match hg {
                                        HvorslevIntakeGeometry::WellScreenLong => tr(lang, "Long Screen (L/R > 8)", "长滤水管 (L/R > 8)"),
                                        HvorslevIntakeGeometry::WellScreenGeneral => tr(lang, "General Screen", "一般滤水管"),
                                        HvorslevIntakeGeometry::OpenEndFlushCasing => tr(lang, "Flush Open End", "平齐敞口管底"),
                                        HvorslevIntakeGeometry::OpenEndExtendedHole => tr(lang, "Extended Open Hole", "裸孔延伸段"),
                                    };
                                    egui::ComboBox::from_id_salt("hv_geom_c")
                                        .width(195.0)
                                        .selected_text(geom_lbl(g))
                                        .show_ui(ui, |ui| {
                                            for item in [
                                                HvorslevIntakeGeometry::WellScreenLong,
                                                HvorslevIntakeGeometry::WellScreenGeneral,
                                                HvorslevIntakeGeometry::OpenEndFlushCasing,
                                                HvorslevIntakeGeometry::OpenEndExtendedHole,
                                            ] {
                                                if ui.selectable_value(&mut g, item, geom_lbl(item)).changed() {
                                                    an_m.hvorslev_geom = g;
                                                    slug_recalc = true;
                                                }
                                            }
                                        });
                                }
                            }
                            if slug_recalc {
                                engine.is_dirty = true;
                                engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                                    test_idx: slug_ti,
                                    analysis_idx: a_idx,
                                    auto_fit: true,
                                });
                            }

                            ui.add_space(4.0);
                            hairline_h(ui, theme.border_subtle);
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Paste Slug CSV (t[s], H[m] — auto-converted)",
                                    "粘贴微水 CSV (秒 s, 米 m · 导入自动换算)",
                                ))
                                .small()
                                .strong(),
                            );
                            let slug_hint = if lang == Lang::Zh {
                                "# 时间(s), 水头(m)\n0, 0.80\n5, 0.62\n10, 0.48"
                            } else {
                                "# time(s), head(m)\n0, 0.80\n5, 0.62\n10, 0.48"
                            };
                            ui.add(
                                egui::TextEdit::multiline(&mut state.slug_csv_buf)
                                    .hint_text(slug_hint)
                                    .desired_rows(2)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.horizontal(|ui| {
                                let has_slug_txt = !state.slug_csv_buf.trim().is_empty();
                                if ui
                                    .add_enabled(
                                        has_slug_txt,
                                        egui::Button::new(RichText::new(tr(lang, "Import Slug Data", "导入微水观测数据")).size(11.6))
                                            .min_size(egui::Vec2::new(0.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    let res = engine.dispatch(EngineCommand::ImportSlugCsv {
                                        test_idx: slug_ti,
                                        csv_text: state.slug_csv_buf.clone(),
                                    });
                                    state.status_banner = res.message;
                                }
                                if secondary_button(ui, theme, tr(lang, "Fill Example", "填入示例")).clicked() {
                                    state.slug_csv_buf = if lang == Lang::Zh {
                                        String::from("# 时间(s), 水头(m)\n0, 0.80\n5, 0.62\n10, 0.48\n20, 0.29\n40, 0.11\n60, 0.04\n")
                                    } else {
                                        String::from("# time(s), head(m)\n0, 0.80\n5, 0.62\n10, 0.48\n20, 0.29\n40, 0.11\n60, 0.04\n")
                                    };
                                }
                                if has_slug_txt
                                    && secondary_button(ui, theme, tr(lang, "Clear", "清空")).clicked()
                                {
                                    state.slug_csv_buf.clear();
                                }
                            });
                        });
                    });
                });
            }
        }
        if delete_slug {
            let res = engine.dispatch(EngineCommand::RemoveSlugTest(engine.active_slug_test));
            state.status_banner = res.message;
        }

        let mut delete_lugeon = false;
        let mut import_lugeon_csv: Option<String> = None;
        let lug_well_choices: Vec<(String, String)> = engine
            .project
            .wells
            .iter()
            .map(|w| (w.id.clone(), w.name.clone()))
            .collect();
        if let Some(lt) = engine.project.lugeon_tests.get_mut(engine.active_lugeon_test) {
            if has_both {
                ui.add_space(10.0);
            }
            surface_card(ui, theme, |ui| {
                let mut changed = false;
                let lt_title = if lang == Lang::Zh {
                    lt.name
                        .replace("Packer Test Interval", "止水塞试验段")
                        .replace("Lugeon Test", "压水试验")
                } else {
                    lt.name.clone()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}: {lt_title}",
                            tr(lang, "Lugeon Test", "钻孔压水试验")
                        ))
                        .strong(),
                    );
                    if !lug_well_choices.is_empty() {
                        let cur_bh = lug_well_choices
                            .iter()
                            .find(|(id, _)| id == &lt.borehole_id)
                            .map(|(_, n)| n.as_str())
                            .unwrap_or(&lt.borehole_id)
                            .to_owned();
                        ui.label(tr(lang, "Hole:", "钻孔:"));
                        egui::ComboBox::from_id_salt("lug_bh_combo")
                            .width(105.0)
                            .truncate()
                            .selected_text(cur_bh)
                            .show_ui(ui, |ui| {
                                for (wid, wname) in &lug_well_choices {
                                    changed |= ui
                                        .selectable_value(&mut lt.borehole_id, wid.clone(), wname)
                                        .changed();
                                }
                            });
                    }
                    ui.label(RichText::new("·").color(theme.text_muted));
                    ui.label(tr(lang, "Interval Top/Bot (m):", "试验段顶/底深 (m):"));
                    changed |= ui.add(egui::DragValue::new(&mut lt.interval_top_m).speed(0.2).range(0.0..=2000.0)).changed();
                    changed |= ui.add(egui::DragValue::new(&mut lt.interval_bottom_m).speed(0.2).range(0.1..=2500.0)).changed();
                    if ui.button(tr(lang, "+ Add Stage", "+ 添加压力阶段")).clicked() {
                        let next_i = lt.stages.len() + 1;
                        let init_head_m = if lt.stages.is_empty() {
                            3.0
                        } else {
                            lt.stages.iter().map(|s| s.water_column_head_m).sum::<f64>()
                                / (lt.stages.len() as f64)
                        };
                        lt.stages.push(LugeonStageInput {
                            stage_index: next_i,
                            gauge_pressure_pa: 0.5e6,
                            water_column_head_m: init_head_m,
                            friction_loss_pa: 5_000.0,
                            flow_rate_m3s: 12.0 / 60_000.0,
                        });
                        changed = true;
                    }
                    // Primary compute action unified in Band 3 Ribbon ('拟合重算')
                    ui.menu_button(tr(lang, "Paste CSV ▾", "粘贴 CSV ▾"), |ui| {
                        ui.set_min_width(290.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "P_gauge(MPa), Q(L/min)[, H_w(m), P_loss(MPa)]",
                                "格式：表压(MPa), 流量(L/min)[, H_w(m), 损失(MPa)]",
                            ))
                            .small()
                            .color(theme.text_muted),
                        );
                        ui.add(
                            egui::TextEdit::multiline(&mut state.lugeon_csv_buf)
                                .hint_text("# P_gauge(MPa), Q(L/min), H_w(m), P_loss(MPa)\n0.30, 12.0, 3.0, 0.005")
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal(|ui| {
                            let has_lug_txt = !state.lugeon_csv_buf.trim().is_empty();
                            if ui
                                .add_enabled(
                                    has_lug_txt,
                                    egui::Button::new(RichText::new(tr(lang, "Import Stages", "导入压水阶段")).size(11.6))
                                        .min_size(egui::Vec2::new(0.0, 28.0)),
                                )
                                .clicked()
                            {
                                import_lugeon_csv = Some(state.lugeon_csv_buf.clone());
                                ui.close();
                            }
                            if secondary_button(ui, theme, tr(lang, "Fill Example", "填入示例")).clicked() {
                                state.lugeon_csv_buf = String::from(
                                    "# P_gauge(MPa), Q(L/min), H_w(m), P_loss(MPa)\n0.30, 12.0, 3.0, 0.005\n0.60, 26.0, 3.0, 0.008\n1.00, 58.0, 3.0, 0.014\n0.60, 29.0, 3.0, 0.008\n0.30, 13.0, 3.0, 0.005\n",
                                );
                            }
                            if has_lug_txt
                                && secondary_button(ui, theme, tr(lang, "Clear", "清空")).clicked()
                            {
                                state.lugeon_csv_buf.clear();
                            }
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        if danger_button(ui, theme, tr(lang, "Delete", "删除")).clicked() {
                            delete_lugeon = true;
                        }
                        if let Some(res) = &lt.result
                            && secondary_button(ui, theme, tr(lang, "Copy", "复制"))
                                .on_hover_text(tr(
                                    lang,
                                    "Copy Lugeon test summary",
                                    "复制压水试验结果摘要",
                                ))
                                .clicked()
                        {
                            let regime_name = match res.flow_regime {
                                aquifer_math::lugeon::LugeonFlowRegime::Laminar => {
                                    tr(lang, "Laminar", "层流 (Laminar)")
                                }
                                aquifer_math::lugeon::LugeonFlowRegime::Turbulent => {
                                    tr(lang, "Turbulent", "紊流 (Turbulent)")
                                }
                                aquifer_math::lugeon::LugeonFlowRegime::Dilation => {
                                    tr(lang, "Dilation", "扩张流 (Dilation)")
                                }
                                aquifer_math::lugeon::LugeonFlowRegime::WashOut => {
                                    tr(lang, "Wash-Out", "冲蚀流 (Wash-Out)")
                                }
                                aquifer_math::lugeon::LugeonFlowRegime::VoidFilling => {
                                    tr(lang, "Void Filling", "裂隙充填")
                                }
                                aquifer_math::lugeon::LugeonFlowRegime::InsufficientData => {
                                    tr(lang, "Insufficient", "数据不足")
                                }
                            };
                            let summary = format!(
                                "{} | [{:.1}–{:.1} m] | LU = {:.2} | K = {} {} | {regime_name}",
                                lt.name,
                                lt.interval_top_m,
                                lt.interval_bottom_m,
                                res.representative_lu,
                                fmt_compact(units.conductivity.from_si(res.equivalent_k_ms)),
                                units.conductivity,
                            );
                            ui.ctx().copy_text(summary);
                            state.status_banner = tr(
                                lang,
                                "Copied Lugeon KPIs to clipboard",
                                "已复制压水试验结果到剪贴板",
                            )
                            .to_owned();
                        }
                    });
                });

                let regime_label = |r: aquifer_math::lugeon::LugeonFlowRegime| -> &'static str {
                    use aquifer_math::lugeon::LugeonFlowRegime::*;
                    match r {
                        Laminar => tr(lang, "Laminar", "层流 (Laminar)"),
                        Turbulent => tr(lang, "Turbulent", "紊流 (Turbulent)"),
                        Dilation => tr(lang, "Dilation", "扩张流 (Dilation)"),
                        WashOut => tr(lang, "Wash-Out", "冲蚀流 (Wash-Out)"),
                        VoidFilling => tr(lang, "Void Filling", "裂隙充填"),
                        InsufficientData => tr(lang, "Insufficient", "数据不足"),
                    }
                };
                if let Some(res) = &lt.result {
                    ui.add_space(6.0);
                    let lu_v = format!("{:.2} LU", res.representative_lu);
                    let k_lu_v = format!("{} {}", fmt_compact(units.conductivity.from_si(res.equivalent_k_ms)), units.conductivity);
                    let rg_v = regime_label(res.flow_regime);
                    kpi_typographic_bar(
                        ui,
                        theme,
                        &[
                            (tr(lang, "Representative LU", "代表性吕荣值"), &lu_v, theme.accent),
                            (tr(lang, "Equivalent K", "等效渗透系数 K"), &k_lu_v, theme.success),
                            (tr(lang, "Houlsby Flow Regime", "Houlsby 流态判定"), rg_v, theme.warning),
                        ],
                        |_| {},
                    );
                }

                ui.add_space(3.0);
                let seg_len = (lt.interval_bottom_m - lt.interval_top_m).max(0.0);
                let mut avg_head_m = if lt.stages.is_empty() {
                    3.0
                } else {
                    lt.stages.iter().map(|s| s.water_column_head_m).sum::<f64>()
                        / (lt.stages.len() as f64)
                };
                let avg_loss_mpa = if lt.stages.is_empty() {
                    0.0
                } else {
                    lt.stages.iter().map(|s| s.friction_loss_pa / 1e6).sum::<f64>()
                        / (lt.stages.len() as f64)
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(format!(
                            "{}  L = {:.1} m  ·  {}",
                            tr(lang, "Peff Inputs:", "有效压力参数:"),
                            seg_len,
                            tr(lang, "Water Col. Hw (m):", "静水柱高 Hw (m):")
                        ))
                        .size(10.8)
                        .color(theme.text_muted),
                    );
                    if ui
                        .add_sized(
                            [56.0, 22.0],
                            egui::DragValue::new(&mut avg_head_m)
                                .speed(0.2)
                                .range(0.0..=500.0),
                        )
                        .changed()
                    {
                        for s in &mut lt.stages {
                            s.water_column_head_m = avg_head_m;
                        }
                        changed = true;
                    }
                    ui.label(
                        RichText::new(format!(
                            "·  {} = {:.3} MPa   ({})",
                            tr(lang, "Avg. Loss", "平均管损"),
                            avg_loss_mpa,
                            tr(lang, "Peff = Pgauge + Phead − Ploss", "Peff = P表 + P水柱 − P损")
                        ))
                        .size(10.8)
                        .color(theme.text_muted),
                    );
                });
                ui.add_space(3.0);
                let mut remove_stage: Option<usize> = None;
                let lug_col_w = ((ui.available_width() - 240.0) / 3.3).clamp(78.0, 145.0);
                Grid::new("lug_grid")
                    .striped(true)
                    .num_columns(7)
                    .min_col_width(48.0)
                    .spacing([18.0, 3.0])
                    .show(ui, |ui| {
                    ui.label(RichText::new(tr(lang, "Stage", "阶段")).strong().size(11.0));
                    ui.label(RichText::new(tr(lang, "Pgauge (MPa)", "表压 P表 (MPa)")).strong().size(11.0));
                    ui.label(RichText::new(tr(lang, "Q (L/min)", "压入流量 Q (L/min)")).strong().size(11.0));
                    ui.label(RichText::new(tr(lang, "Ploss (MPa)", "管路损失 P损 (MPa)")).strong().size(11.0));
                    ui.label(RichText::new(tr(lang, "Peff (MPa)", "有效压力 Peff (MPa)")).strong().size(11.0));
                    ui.label(RichText::new(tr(lang, "LU", "吕荣值 LU")).strong().size(11.0));
                    ui.label("");
                    ui.end_row();
                    let n_st = lt.stages.len();
                    for (i, st) in lt.stages.iter_mut().enumerate() {
                        ui.add_sized([38.0, 24.0], egui::Label::new(format!("{}", st.stage_index)));
                        let mut p_mpa = st.gauge_pressure_pa / 1e6;
                        if ui.add_sized([lug_col_w, 24.0], egui::DragValue::new(&mut p_mpa).speed(0.02).range(0.01..=10.0)).changed() {
                            st.gauge_pressure_pa = p_mpa * 1e6;
                            changed = true;
                        }
                        let mut q_lmin = st.flow_rate_m3s * 60_000.0;
                        if ui.add_sized([lug_col_w, 24.0], egui::DragValue::new(&mut q_lmin).speed(0.5).range(0.0..=5000.0)).changed() {
                            st.flow_rate_m3s = q_lmin / 60_000.0;
                            changed = true;
                        }
                        let mut loss_mpa = st.friction_loss_pa / 1e6;
                        if ui.add_sized([lug_col_w * 0.9, 24.0], egui::DragValue::new(&mut loss_mpa).speed(0.001).fixed_decimals(3).range(0.0..=5.0)).changed() {
                            st.friction_loss_pa = loss_mpa * 1e6;
                            changed = true;
                        }
                        if let Some(res) = &lt.result
                            && let Some(sr) = res.stages.get(i)
                        {
                            ui.label(RichText::new(format!("{:.3}", sr.effective_pressure_mpa)).monospace());
                            ui.label(RichText::new(format!("{:.2}", sr.lugeon_lu)).monospace());
                        } else {
                            ui.label("—");
                            ui.label("—");
                        }
                        if n_st > 1 {
                            if icon_delete_btn(ui, theme).clicked() {
                                remove_stage = Some(i);
                            }
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
                if let Some(ri) = remove_stage {
                    lt.stages.remove(ri);
                    for (k, s) in lt.stages.iter_mut().enumerate() {
                        s.stage_index = k + 1;
                    }
                    changed = true;
                }
                if changed {
                    lt.evaluate();
                    engine.is_dirty = true;
                }
                if let Some(res) = &lt.result {
                    ui.add_space(6.0);
                    let pq_pts: Vec<(f64, f64)> = res
                        .stages
                        .iter()
                        .map(|s| (s.effective_pressure_mpa, s.flow_rate_l_per_min))
                        .collect();
                    let cfg = PlotConfig {
                        title: tr(lang, "Lugeon P–Q Loop (Houlsby Flow Regime)", "压水试验 P-Q 曲线 (Houlsby 流态)").to_owned(),
                        x_label: tr(lang, "Peff (MPa)", "有效压力 Peff (MPa)").to_owned(),
                        y_label: tr(lang, "Q (L/min)", "压入流量 Q (L/min)").to_owned(),
                        x_scale: AxisScale::Linear,
                        y_scale: AxisScale::Linear,
                        active_x_window: None,
                        enable_match_drag: false,
                    };
                    let peak_idx = pq_pts
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.0.total_cmp(&b.1.0))
                        .map(|(i, _)| i)
                        .unwrap_or(0);
                    let mut pq_series = Vec::new();
                    if pq_pts.len() >= 3 && peak_idx > 0 && peak_idx + 1 < pq_pts.len() {
                        pq_series.push(PlotSeries {
                            label: tr(lang, "Ascending (1→peak)", "升压阶段 (1→峰值)").to_owned(),
                            color: theme.series_palette[2],
                            points: pq_pts[..=peak_idx].to_vec(),
                            draw_line: true,
                            draw_markers: true,
                            line_width: 2.2,
                            dashed: false,
                        });
                        pq_series.push(PlotSeries {
                            label: tr(lang, "Descending (peak→end)", "降压回程 (峰值→末级)").to_owned(),
                            color: theme.series_palette[1],
                            points: pq_pts[peak_idx..].to_vec(),
                            draw_line: true,
                            draw_markers: true,
                            line_width: 1.9,
                            dashed: true,
                        });
                    } else {
                        pq_series.push(PlotSeries {
                            label: tr(lang, "Stages 1→N", "阶段 1→N").to_owned(),
                            color: theme.series_palette[2],
                            points: pq_pts,
                            draw_line: true,
                            draw_markers: true,
                            line_width: 2.0,
                            dashed: false,
                        });
                    }
                    let lug_plot_h = if has_both {
                        210.0
                    } else {
                        (avail_h - 385.0).clamp(210.0, 330.0)
                    };
                    asymmetric_columns(ui, 0.58, 220.0, 12.0, |pq_ui, bar_ui| {
                        render_hydro_plot_with_origin(pq_ui, theme, &cfg, &pq_series, lug_plot_h, true);
                        render_lugeon_lu_bar_chart(bar_ui, theme, res, lang, lug_plot_h);
                    });
                }
            });
        }
        if let Some(csv_text) = import_lugeon_csv {
            let res = engine.dispatch(EngineCommand::ImportLugeonCsv {
                test_idx: engine.active_lugeon_test,
                csv_text,
            });
            state.status_banner = res.message;
        }
        if delete_lugeon {
            let res = engine.dispatch(EngineCommand::RemoveLugeonTest(engine.active_lugeon_test));
            state.status_banner = res.message;
        }

        if engine.project.slug_tests.is_empty() && engine.project.lugeon_tests.is_empty() {
            ui.label(tr(
                lang,
                "Load a Slug or Lugeon sample project from the top Sample menu to inspect these modules.",
                "请从顶部“示例项目”下拉菜单加载微水试验或压水试验算例。",
            ));
            let _ = &mut state.status_banner;
        }
    });
}

pub fn show_tab_site_plan(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    theme: &ThemeTokens,
    lang: Lang,
    on_export_forecast_csv: &mut bool,
) {
    let units = engine.project.units.clone();
    let avail_h = ui.available_height().max(540.0);
    let map_h = avail_h.max(500.0);
    // Active persisted forecast scenario is the single source of truth for probes & horizon.
    // While a probe is being dragged on the map its live preview position is preserved.
    if state.site_opts.drag_target.is_none() {
        if let Some(pred) = engine.active_prediction() {
            state.site_opts.forecast_targets = pred.target_points.clone();
            state.pred_horizon_days = pred.horizon_s / 86_400.0;
        } else {
            state.site_opts.forecast_targets.clear();
            state.target_rename_edit = None;
        }
    }
    let (t_m2s, s_stor, b_leak, schedules) = if let Some(pred) = engine.active_prediction() {
        (
            pred.transmissivity_m2s,
            pred.storativity,
            pred.leakage_b_m,
            pred.schedules.clone(),
        )
    } else if let Some((pt, an)) = engine.active_pumping() {
        let bl = if pt.aquifer_kind == AquiferKind::LeakyConfined {
            Some(an.params.leakage_b_m)
        } else {
            None
        };
        (
            an.params.transmissivity_m2s,
            an.params.storativity,
            bl,
            pt.pumping_schedules(&engine.project.wells),
        )
    } else {
        (1e-3, 2e-4, None, Vec::new())
    };

    let bounds = engine.project.site_bounds_m();
    let grid = if !schedules.is_empty() {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        mix(t_m2s.to_bits());
        mix(s_stor.to_bits());
        match b_leak {
            Some(b) => {
                mix(1);
                mix(b.to_bits());
            }
            None => mix(0),
        }
        mix(bounds.0.to_bits());
        mix(bounds.1.to_bits());
        mix(bounds.2.to_bits());
        mix(bounds.3.to_bits());
        mix(state.contour_eval_time_s.to_bits());
        mix(schedules.len() as u64);
        for sc in &schedules {
            mix(sc.x_m.to_bits());
            mix(sc.y_m.to_bits());
            mix(sc.r_well_m.to_bits());
            mix(sc.rates.len() as u64);
            for &(ts, q) in &sc.rates {
                mix(ts.to_bits());
                mix(q.to_bits());
            }
        }
        mix(engine.project.boundaries.len() as u64);
        for b in &engine.project.boundaries {
            mix(match b.kind {
                LinearBoundaryKind::BarrierNoFlow => 1,
                LinearBoundaryKind::RechargeConstantHead => 2,
            });
            mix(b.x1_m.to_bits());
            mix(b.y1_m.to_bits());
            mix(b.x2_m.to_bits());
            mix(b.y2_m.to_bits());
        }
        let cache_hit = matches!(&state.cached_site_grid, Some((k, _)) if *k == h);
        if !cache_hit {
            let g = evaluate_drawdown_grid(
                &schedules,
                &engine.project.boundaries,
                t_m2s,
                s_stor,
                b_leak,
                bounds,
                34,
                34,
                state.contour_eval_time_s,
            );
            state.cached_site_grid = Some((h, g));
        }
        state.cached_site_grid.as_ref().map(|(_, g)| g.clone())
    } else {
        state.cached_site_grid = None;
        None
    };

    // Zero-gap flush GIS Map | 1px Hairline | Right Forecast Inspector
    asymmetric_columns(ui, 0.62, 326.0, 0.0, |left_col, right_col| {
        let split_x = right_col.max_rect().left();
        let top_y = left_col.max_rect().top();
        let bot_y = left_col.max_rect().bottom().max(top_y + map_h);
        let map_origin = left_col.cursor().min;
        let map_w = left_col.available_width();
        let map_click = render_site_map_lang(
            left_col,
            theme,
            &engine.project,
            grid.as_ref(),
            &schedules,
            &mut state.site_opts,
            lang,
            map_h,
        );
        // Floating On-Canvas Layer HUD (Top-Left) + Snapshot Timestamp Badge (Top-Right)
        let map_rect = egui::Rect::from_min_size(map_origin, egui::Vec2::new(map_w, map_h));
        let hud_bg = if theme.mode == ThemeMode::Dark {
            egui::Color32::from_rgba_unmultiplied(20, 26, 36, 224)
        } else {
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 232)
        };
        let layer_hud_rect = egui::Rect::from_min_size(
            egui::Pos2::new(map_rect.left() + 10.0, map_rect.top() + 5.0),
            egui::Vec2::new((map_rect.width() - 220.0).clamp(210.0, 290.0), 26.0),
        );
        left_col.scope_builder(egui::UiBuilder::new().max_rect(layer_hud_rect), |ui| {
            egui::Frame::new()
                .fill(hud_bg)
                .stroke(egui::Stroke::new(1.0, theme.border))
                .corner_radius(egui::CornerRadius::same(13))
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let toggle_chip = |ui: &mut Ui, on: &mut bool, lbl: &str| {
                            let fg = if *on { theme.accent } else { theme.text_muted };
                            let fill = if *on { theme.accent_soft } else { egui::Color32::TRANSPARENT };
                            if ui
                                .add(
                                    egui::Button::new(RichText::new(lbl).size(10.5).color(fg))
                                        .fill(fill)
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(egui::CornerRadius::same(10)),
                                )
                                .clicked()
                            {
                                *on = !*on;
                            }
                        };
                        toggle_chip(ui, &mut state.site_opts.show_heatmap, tr(lang, "Field", "降深场"));
                        toggle_chip(ui, &mut state.site_opts.show_contours, tr(lang, "Contours", "等值线"));
                        toggle_chip(ui, &mut state.site_opts.show_streamlines, tr(lang, "Flow", "流线"));
                        toggle_chip(ui, &mut state.site_opts.show_voronoi, tr(lang, "Voronoi", "泰森网"));
                    });
                });
        });
        // Explicit Snapshot Timestamp Badge synced clearly against prediction horizon
        let horizon_s = engine.active_prediction().map(|p| p.horizon_s).unwrap_or(state.pred_horizon_days * 86_400.0).max(60.0);
        let eval_s = state.contour_eval_time_s.max(1.0);
        let is_synced = (eval_s - horizon_s).abs() / horizon_s < 0.02;
        let eval_days = eval_s / 86_400.0;
        let horiz_days = horizon_s / 86_400.0;
        let snap_lbl = if is_synced {
            format!("{} t = {:.1} d", tr(lang, "Snapshot:", "快照:"), eval_days)
        } else {
            format!("{} {:.1}d / {} {:.0}d", tr(lang, "Map:", "图面:"), eval_days, tr(lang, "Horizon", "终期"), horiz_days)
        };
        let badge_rect = egui::Rect::from_min_size(
            egui::Pos2::new(map_rect.right() - 210.0, map_rect.top() + 5.0),
            egui::Vec2::new(198.0, 26.0),
        );
        left_col.scope_builder(egui::UiBuilder::new().max_rect(badge_rect), |ui| {
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                egui::Frame::new()
                    .fill(hud_bg)
                    .stroke(egui::Stroke::new(1.0, if is_synced { theme.border } else { theme.warning }))
                    .corner_radius(egui::CornerRadius::same(13))
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.label(
                                RichText::new(snap_lbl)
                                    .monospace()
                                    .size(10.0)
                                    .color(if is_synced { theme.text_primary } else { theme.warning }),
                            );
                            if !is_synced
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(tr(lang, "Sync", "同步"))
                                                .size(10.6)
                                                .color(theme.accent),
                                        )
                                        .fill(theme.accent_soft)
                                        .stroke(egui::Stroke::NONE)
                                        .min_size(egui::Vec2::new(40.0, 20.0))
                                        .corner_radius(egui::CornerRadius::same(10)),
                                    )
                                    .clicked()
                            {
                                state.contour_eval_time_s = horizon_s;
                            }
                        });
                    });
            });
        });
        if let Some((mi, mx, my)) = state.site_opts.moved_target.take() {
            let out = engine.dispatch(EngineCommand::MovePredictionTarget {
                index: mi,
                x_m: mx,
                y_m: my,
            });
            state.site_opts.forecast_targets = engine
                .active_prediction()
                .map(|p| p.target_points.clone())
                .unwrap_or_default();
            if out.ok {
                state.status_banner = out.message;
            }
        }
        if let Some((cx, cy)) = map_click {
            let next_idx = engine
                .active_prediction()
                .map(|p| p.target_points.len())
                .unwrap_or(state.site_opts.forecast_targets.len())
                + 1;
            let label = format!("Target-{next_idx}");
            let out = engine.dispatch(EngineCommand::AddPredictionTarget {
                name: label.clone(),
                x_m: cx,
                y_m: cy,
            });
            if out.ok {
                state.site_opts.forecast_targets = engine
                    .active_prediction()
                    .map(|p| p.target_points.clone())
                    .unwrap_or_default();
                state.status_banner = format!(
                    "Added forecast target {label}: ({:.2}, {:.2}) m",
                    cx, cy
                );
            } else {
                state.status_banner = out.message;
            }
        }

        // Right: Flush Docked Forward Prediction & Well-Design Inspector (zero gap to window right edge)
        left_col.painter().line_segment(
            [egui::Pos2::new(split_x, top_y), egui::Pos2::new(split_x, bot_y)],
            egui::Stroke::new(1.0, theme.border),
        );
        docked_pane(right_col, theme.bg_card, egui::Margin::symmetric(12, 8), |ui| {
            ui.set_min_height((map_h - 16.0).max(480.0));
            ScrollArea::vertical()
                .id_salt("site_right_inspector_scroll")
                .max_height((map_h - 16.0).max(480.0))
                .show(ui, |ui| {
            ui.horizontal(|ui| {
                let insp_tabs = [
                    (0u8, tr(lang, "Forecast & Schemes", "预测与方案")),
                    (1u8, tr(lang, "Well Design Check", "井设计校核")),
                ];
                segmented_mode_strip(ui, theme, &mut state.site_inspector_tab, &insp_tabs);
            });
            ui.add_space(6.0);
            if state.site_inspector_tab == 1 {
                let design_checks_t = engine
                    .active_prediction()
                    .map(|pred| engine.project.evaluate_well_design(pred))
                    .unwrap_or_default();
                card_header(ui, theme, tr(lang, "Well Design & Dewatering Check", "井设计校核（淹没余量与立管流速）"), None);
                if design_checks_t.is_empty() {
                    ui.label(RichText::new(tr(lang, "No pumping wells configured for dewatering check.", "暂无可校核的试验井位。")).small().color(theme.text_muted));
                } else {
                    Grid::new("site_well_design_tab_grid")
                        .striped(true)
                        .num_columns(5)
                        .min_col_width(44.0)
                        .spacing([10.0, 5.0])
                        .show(ui, |ui| {
                            for h in [
                                tr(lang, "Well", "井号").to_owned(),
                                format!("s ({})", units.drawdown),
                                format!("{} ({})", tr(lang, "WL", "动水位"), units.dimensions),
                                format!("{} ({})", tr(lang, "Margin", "余量"), units.dimensions),
                                tr(lang, "Status", "状态").to_owned(),
                            ] {
                                ui.label(RichText::new(h).size(10.8).strong().color(theme.text_muted));
                            }
                            ui.end_row();
                            for c in &design_checks_t {
                                let col = match c.status {
                                    DewateringStatus::FullySubmerged => theme.success,
                                    DewateringStatus::PartialDewater => theme.warning,
                                    DewateringStatus::DryScreen => theme.danger,
                                };
                                let st_txt = match (lang, c.status) {
                                    (Lang::En, DewateringStatus::FullySubmerged) => "OK".to_owned(),
                                    (Lang::Zh, DewateringStatus::FullySubmerged) => "正常".to_owned(),
                                    (Lang::En, s) => s.label_en().to_owned(),
                                    (Lang::Zh, s) => s.label_zh().to_owned(),
                                };
                                ui.label(RichText::new(&c.well_name).size(11.0).strong());
                                ui.label(RichText::new(format!("{:.2}", units.drawdown.from_si(c.predicted_drawdown_m))).monospace().size(10.8));
                                ui.label(RichText::new(format!("{:.2}", units.dimensions.from_si(c.predicted_water_depth_m))).monospace().size(10.8));
                                ui.colored_label(col, RichText::new(format!("{:+.2}", units.dimensions.from_si(c.headroom_above_screen_m))).monospace().size(10.8));
                                ui.colored_label(col, RichText::new(st_txt).size(10.8));
                                ui.end_row();
                            }
                        });
                    ui.add_space(10.0);
                    hairline_h(ui, theme.border_subtle);
                    ui.add_space(6.0);
                    for c in &design_checks_t {
                        let pump_s = c.suggested_pump_setting_depth_m.map(|d| format!("{:.1} {}", units.dimensions.from_si(d), units.dimensions)).unwrap_or_else(|| "—".to_owned());
                        let vel_s = c.riser_velocity_ms.map(|v| format!("{v:.2} m/s")).unwrap_or_else(|| "—".to_owned());
                        ui.label(
                            RichText::new(format!(
                                "{}  ·  {} {pump_s}  ·  {} {vel_s}",
                                c.well_name,
                                tr(lang, "Pump≥", "建议泵深≥"),
                                tr(lang, "Riser v=", "立管流速="),
                            ))
                            .size(10.6)
                            .color(theme.text_muted),
                        );
                    }
                }
                // Riser pipe hydraulic assumptions moved here from Forecast tab
                if let Some((riser_d, hw_c)) = engine
                    .active_prediction()
                    .map(|p| (p.riser_diameter_m, p.hazen_williams_c))
                {
                    ui.add_space(10.0);
                    hairline_h(ui, theme.border_subtle);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(lang, "Riser Pipe Friction Parameters", "立管摩阻计算参数"))
                            .size(10.8)
                            .strong()
                            .color(theme.text_muted),
                    );
                    let mut d_mm = riser_d * 1000.0;
                    let mut c_val = hw_c;
                    let mut changed_cfg = false;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Riser D (mm):", "泵管径 (mm):"))
                                .size(10.6)
                                .color(theme.text_muted),
                        );
                        changed_cfg |= ui
                            .add(
                                egui::DragValue::new(&mut d_mm)
                                    .range(10.0..=2000.0)
                                    .speed(0.5),
                            )
                            .changed();
                        ui.label(
                            RichText::new(tr(lang, "H-W C:", "海曾-威廉 C:"))
                                .size(10.6)
                                .color(theme.text_muted),
                        );
                        changed_cfg |= ui
                            .add(
                                egui::DragValue::new(&mut c_val)
                                    .range(50.0..=200.0)
                                    .speed(1.0),
                            )
                            .changed();
                    });
                    if changed_cfg {
                        engine.dispatch(EngineCommand::SetPredictionPipeConfig {
                            riser_diameter_m: (d_mm / 1000.0).clamp(0.01, 2.0),
                            hazen_williams_c: c_val.clamp(50.0, 200.0),
                        });
                    }
                }
                return;
            }
            card_header(
                ui,
                theme,
                tr(lang, "Forward Drawdown & Interference Forecast", "远期降深与井间干扰预测"),
                None,
            );
            // Forecast scheme manager: create / switch / rename / delete independent snapshots.
            let scheme_names: Vec<(usize, String)> = engine
                .project
                .predictions
                .iter()
                .enumerate()
                .map(|(i, p)| (i, p.name.clone()))
                .collect();
            let active_pi = engine.active_prediction_index();
            let mut activate_scheme: Option<usize> = None;
            let mut add_scheme = false;
            let mut remove_scheme = false;
            let mut commit_scheme_rename: Option<(usize, String)> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr(lang, "Scheme", "预测方案"))
                        .size(11.0)
                        .color(theme.text_muted),
                );
                let cur_label = scheme_names
                    .iter()
                    .find(|(i, _)| *i == active_pi)
                    .map(|(_, n)| {
                        if lang == Lang::Zh && n == "30-Day Interference Forecast" {
                            "30天干扰预测".to_owned()
                        } else {
                            n.clone()
                        }
                    })
                    .unwrap_or_else(|| tr(lang, "Live Analysis", "实时解析").to_owned());
                ui.spacing_mut().item_spacing.x = 4.0;
                egui::ComboBox::from_id_salt("pred_scheme_combo")
                    .width(126.0)
                    .truncate()
                    .selected_text(cur_label)
                    .show_ui(ui, |ui| {
                        for (i, name) in &scheme_names {
                            let disp = if lang == Lang::Zh && name == "30-Day Interference Forecast" {
                                "30天干扰预测"
                            } else {
                                name.as_str()
                            };
                            if ui.selectable_label(*i == active_pi, disp).clicked() {
                                activate_scheme = Some(*i);
                            }
                        }
                    });
                if secondary_button(ui, theme, tr(lang, "+ Scheme", "+ 方案")).clicked() {
                    add_scheme = true;
                }
                if !scheme_names.is_empty()
                    && secondary_button(ui, theme, tr(lang, "Rename", "重命名")).clicked()
                {
                    if state.scheme_rename_edit.is_some() {
                        state.scheme_rename_edit = None;
                    } else if let Some((_, cur_name)) =
                        scheme_names.iter().find(|(i, _)| *i == active_pi)
                    {
                        state.scheme_rename_edit = Some((active_pi, cur_name.clone()));
                    }
                }
                if !scheme_names.is_empty()
                    && danger_button(ui, theme, tr(lang, "Delete", "删除")).clicked()
                {
                    remove_scheme = true;
                }
                if !scheme_names.is_empty()
                    && secondary_button(ui, theme, tr(lang, "CSV", "导出 CSV"))
                        .on_hover_text(tr(
                            lang,
                            "Export all forecast schemes, probes, and well-design checks as CSV",
                            "将全部预测方案、探针与井设计校核导出为 CSV",
                        ))
                        .clicked()
                {
                    *on_export_forecast_csv = true;
                }
            });
            if let Some((idx, mut name_buf)) = state.scheme_rename_edit.clone()
                && idx == active_pi
                && let Some((_, cur_name)) = scheme_names.iter().find(|(i, _)| *i == active_pi)
            {
                let resp = ui
                    .add(
                        egui::TextEdit::singleline(&mut name_buf)
                            .desired_width(f32::INFINITY)
                            .font(egui::TextStyle::Small),
                    )
                    .on_hover_text(tr(lang, "Press Enter or click away to rename", "输入名称并失焦确认重命名"));
                if resp.changed() {
                    state.scheme_rename_edit = Some((active_pi, name_buf.clone()));
                }
                if resp.lost_focus() {
                    state.scheme_rename_edit = None;
                    let trimmed = name_buf.trim();
                    if !trimmed.is_empty() && trimmed != cur_name.as_str() {
                        commit_scheme_rename = Some((active_pi, trimmed.to_owned()));
                    }
                }
            }
            if add_scheme {
                let name = format!("Scheme {}", engine.project.predictions.len() + 1);
                engine.dispatch(EngineCommand::AddPredictionScenario { name });
                state.target_rename_edit = None;
                state.scheme_rename_edit = None;
            }
            if let Some(i) = activate_scheme {
                engine.dispatch(EngineCommand::SetActivePredictionScenario { index: i });
                state.target_rename_edit = None;
                state.scheme_rename_edit = None;
            }
            if remove_scheme {
                engine.dispatch(EngineCommand::RemovePredictionScenario { index: active_pi });
                state.target_rename_edit = None;
                state.scheme_rename_edit = None;
            }
            if let Some((i, n)) = commit_scheme_rename {
                engine.dispatch(EngineCommand::RenamePredictionScenario { index: i, name: n });
            }
            let mut horizon_days = state.pred_horizon_days.clamp(1.0, 365.0);
            if compact_slider_row(
                ui,
                theme,
                tr(lang, "Horizon (d)", "预测周期"),
                &mut horizon_days,
                1.0,
                365.0,
                true,
                tr(lang, "d", "天"),
            ) {
                state.pred_horizon_days = horizon_days;
                engine.dispatch(EngineCommand::SetPredictionHorizon {
                    horizon_s: horizon_days * 86_400.0,
                });
            }
            let horizon_s = engine
                .active_prediction()
                .map(|p| p.horizon_s)
                .unwrap_or(state.pred_horizon_days * 86_400.0);
            let use_log_x = state.pred_hydrograph_log_x;
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(lang, "Time Axis:", "时间轴:")).size(10.6).color(theme.text_muted));
                let ax_modes = [
                    (true, tr(lang, "Log Time", "对数时间")),
                    (false, tr(lang, "Linear", "线性时间")),
                ];
                segmented_mode_strip(ui, theme, &mut state.pred_hydrograph_log_x, &ax_modes);
            });
            ui.add_space(3.0);
            let sample_times_s: Vec<f64> = if use_log_x {
                let t0 = (horizon_s / 3000.0).clamp(60.0, horizon_s * 0.5).ln();
                let t1 = horizon_s.max(120.0).ln();
                (0..=50)
                    .map(|i| (t0 + ((i as f64) / 50.0) * (t1 - t0)).exp())
                    .collect()
            } else {
                (0..=50)
                    .map(|i| ((i as f64) / 50.0) * horizon_s)
                    .collect()
            };
            let mut pred_series = Vec::new();
            for (idx, w) in engine.project.wells.iter().enumerate() {
                if w.role == WellRole::Observation || w.role == WellRole::Piezometer {
                    let pts: Vec<(f64, f64)> = sample_times_s
                        .iter()
                        .map(|&t| {
                            if t <= 0.0 {
                                return (0.0, 0.0);
                            }
                            let s = aquifer_math::pumping::superpose_drawdown(
                                &schedules,
                                &engine.project.boundaries,
                                t_m2s,
                                s_stor,
                                b_leak,
                                w.x_m,
                                w.y_m,
                                t,
                            );
                            (t / 86_400.0, units.drawdown.from_si(s))
                        })
                        .collect();
                    pred_series.push(PlotSeries {
                        label: w.name.clone(),
                        color: theme.series_palette[idx % theme.series_palette.len()],
                        points: pts,
                        draw_line: true,
                        draw_markers: false,
                        line_width: 2.0,
                        dashed: false,
                    });
                }
            }
            for (idx, (tname, tx, ty)) in state.site_opts.forecast_targets.iter().enumerate() {
                let pts: Vec<(f64, f64)> = sample_times_s
                    .iter()
                    .map(|&t| {
                        if t <= 0.0 {
                            return (0.0, 0.0);
                        }
                        let s = aquifer_math::pumping::superpose_drawdown(
                            &schedules,
                            &engine.project.boundaries,
                            t_m2s,
                            s_stor,
                            b_leak,
                            *tx,
                            *ty,
                            t,
                        );
                        (t / 86_400.0, units.drawdown.from_si(s))
                    })
                    .collect();
                pred_series.push(PlotSeries {
                    label: tname.clone(),
                    color: theme.series_palette[(idx + 4) % theme.series_palette.len()],
                    points: pts,
                    draw_line: true,
                    draw_markers: false,
                    line_width: 2.0,
                    dashed: true,
                });
            }
            let f_plot_h = (map_h - 404.0).clamp(160.0, 198.0);
            let cfg = PlotConfig {
                title: tr(lang, "Predicted Drawdown Hydrographs", "观测井与探针远期降深历时线").to_owned(),
                x_label: tr(lang, "Time (days)", "时间 (天)").to_owned(),
                y_label: format!("s ({})", units.drawdown),
                x_scale: if use_log_x { AxisScale::Log10 } else { AxisScale::Linear },
                y_scale: AxisScale::Linear,
                active_x_window: None,
                enable_match_drag: false,
            };
            render_hydro_plot(ui, theme, &cfg, &pred_series, f_plot_h);
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "PUMPING SCHEDULE & PROBE TABLE",
                    "抽水井群与预测点汇总表",
                ))
                .size(11.0)
                .strong()
                .color(theme.text_muted),
            );
            let probe_tbl_h = (map_h - f_plot_h - 190.0).clamp(174.0, 214.0);
            hairline_h(ui, theme.border);
            ui.add_space(4.0);
            let mut pending_rename: Option<(usize, String)> = None;
            let mut pending_remove: Option<usize> = None;
            ui.vertical(|ui| {
                    let probe_col_w = ((ui.available_width() - 165.0) / 4.4).max(40.0);
                    ScrollArea::vertical()
                        .id_salt("site_probe_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                        .max_height(probe_tbl_h)
                        .show(ui, |ui| {
                            Grid::new("site_probe_spec_grid")
                                .striped(true)
                                .num_columns(6)
                                .min_col_width(probe_col_w)
                                .spacing([6.0, 3.5])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.set_min_width(122.0);
                                        ui.label(RichText::new(tr(lang, "ID", "编号")).size(10.5).strong());
                                    });
                                    ui.label(RichText::new(format!("X ({})", units.dimensions)).size(10.5).strong());
                                    ui.label(RichText::new(format!("Y ({})", units.dimensions)).size(10.5).strong());
                                    ui.label(RichText::new(format!("Q ({})", units.discharge)).size(10.5).strong());
                                    ui.label(RichText::new(format!("{} ({})", tr(lang, "s(end)", "终期降深"), units.drawdown)).size(10.5).strong());
                                    ui.label(RichText::new("").size(10.5));
                                    ui.end_row();
                                    for w in &engine.project.wells {
                                        let q_well = schedules
                                            .iter()
                                            .find(|s| (s.x_m - w.x_m).hypot(s.y_m - w.y_m) < 0.25)
                                            .and_then(|s| s.rates.last())
                                            .map(|&(_, q)| format_eng(units.discharge.from_si(q)))
                                            .unwrap_or_else(|| "—".to_owned());
                                        let s_end = aquifer_math::pumping::superpose_drawdown(
                                            &schedules,
                                            &engine.project.boundaries,
                                            t_m2s,
                                            s_stor,
                                            b_leak,
                                            w.x_m,
                                            w.y_m,
                                            horizon_s,
                                        );
                                        ui.label(RichText::new(&w.name).size(10.8));
                                        ui.label(RichText::new(fmt_compact(units.dimensions.from_si(w.x_m))).monospace().size(10.5));
                                        ui.label(RichText::new(fmt_compact(units.dimensions.from_si(w.y_m))).monospace().size(10.5));
                                        ui.label(RichText::new(
                                            schedules
                                                .iter()
                                                .find(|s| (s.x_m - w.x_m).hypot(s.y_m - w.y_m) < 0.25)
                                                .and_then(|s| s.rates.last())
                                                .map(|&(_, q)| fmt_compact(units.discharge.from_si(q)))
                                                .unwrap_or_else(|| "—".to_owned())
                                        ).monospace().size(10.5));
                                        let _ = q_well;
                                        ui.label(RichText::new(format!("{:.3}", units.drawdown.from_si(s_end))).monospace().size(10.5));
                                        ui.label(RichText::new("").size(10.5));
                                        ui.end_row();
                                    }
                                    for (ti, (tname, tx, ty)) in
                                        state.site_opts.forecast_targets.iter().enumerate()
                                    {
                                        let s_end = aquifer_math::pumping::superpose_drawdown(
                                            &schedules,
                                            &engine.project.boundaries,
                                            t_m2s,
                                            s_stor,
                                            b_leak,
                                            *tx,
                                            *ty,
                                            horizon_s,
                                        );
                                        let mut name_buf = match &state.target_rename_edit {
                                            Some((idx, buf)) if *idx == ti => buf.clone(),
                                            _ => tname.clone(),
                                        };
                                        let resp = ui.add_sized(
                                            [122.0, 20.0],
                                            egui::TextEdit::singleline(&mut name_buf)
                                                .font(egui::TextStyle::Small)
                                                .text_color(theme.warning),
                                        );
                                        if resp.changed() {
                                            state.target_rename_edit = Some((ti, name_buf.clone()));
                                        }
                                        if resp.lost_focus() {
                                            let editing_this = matches!(&state.target_rename_edit, Some((idx, _)) if *idx == ti);
                                            let committed = if editing_this {
                                                state
                                                    .target_rename_edit
                                                    .take()
                                                    .map(|(_, b)| b)
                                                    .unwrap_or_else(|| name_buf.clone())
                                            } else {
                                                name_buf.clone()
                                            };
                                            let trimmed = committed.trim();
                                            if !trimmed.is_empty() && trimmed != tname.as_str() {
                                                pending_rename = Some((ti, trimmed.to_owned()));
                                            }
                                        }
                                        ui.label(RichText::new(fmt_compact(units.dimensions.from_si(*tx))).monospace().size(10.5));
                                        ui.label(RichText::new(fmt_compact(units.dimensions.from_si(*ty))).monospace().size(10.5));
                                        ui.label(RichText::new("—").monospace().size(10.5));
                                        ui.colored_label(
                                            theme.warning,
                                            RichText::new(format!("{:.3}", units.drawdown.from_si(s_end))).monospace().size(10.5),
                                        );
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("x").size(10.0))
                                                    .small(),
                                            )
                                            .on_hover_text(tr(
                                                lang,
                                                "Remove forecast probe",
                                                "删除该预测探针",
                                            ))
                                            .clicked()
                                        {
                                            pending_remove = Some(ti);
                                        }
                                        ui.end_row();
                                    }
                                });
                        });
                });
            let mut targets_changed = false;
            if let Some((idx, new_name)) = pending_rename
                && engine
                    .dispatch(EngineCommand::RenamePredictionTarget {
                        index: idx,
                        name: new_name,
                    })
                    .ok
            {
                targets_changed = true;
            }
            if let Some(idx) = pending_remove
                && engine
                    .dispatch(EngineCommand::RemovePredictionTarget { index: idx })
                    .ok
            {
                targets_changed = true;
            }
            if targets_changed {
                state.site_opts.forecast_targets = engine
                    .active_prediction()
                    .map(|p| p.target_points.clone())
                    .unwrap_or_default();
                state.target_rename_edit = None;
            }
            // Well design check lives cleanly in its own dedicated tab (state.site_inspector_tab == 1)
            let design_cnt = engine
                .active_prediction()
                .map(|pred| engine.project.evaluate_well_design(pred).len())
                .unwrap_or(0);
            if design_cnt > 0 {
                ui.add_space(6.0);
                hairline_h(ui, theme.border_subtle);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}: {} {}",
                            tr(lang, "Well design checks", "井设计校核项"),
                            design_cnt,
                            tr(lang, "wells", "口井")
                        ))
                        .size(10.8)
                        .color(theme.text_muted),
                    );
                    if secondary_button(ui, theme, tr(lang, "Open Well Design Check →", "查看井设计校核 →")).clicked()
                    {
                        state.site_inspector_tab = 1;
                    }
                });
            }
            if state.site_opts.forecast_targets.is_empty() {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Tip: Click anywhere on the Site Plan to add a forecast probe; drag a diamond probe to move it.",
                        "提示：关闭测距尺时点击左侧平面图任意位置可新增预测探针；按住菱形探针可拖动调整位置。",
                    ))
                    .small()
                    .color(theme.text_muted),
                );
            }
                });
        });
    });
}

#[allow(clippy::too_many_arguments)]
pub fn show_tab_reports(
    ui: &mut Ui,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    lang: Lang,
    on_save_pdf: &mut bool,
    on_save_html: &mut bool,
    on_save_md: &mut bool,
    on_save_svg: &mut bool,
    on_pick_logo: &mut bool,
) {
    let _ = (on_save_pdf, on_save_html, on_save_md, on_save_svg);
    let theme = ThemeTokens::from_mode(if ui.visuals().dark_mode {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    });
    let avail_h = ui.available_height().max(540.0);
    let show_raw = state.report_show_raw_md;

    let loc_method = |m: &str| -> String {
        if lang != Lang::Zh {
            return m.to_owned();
        }
        match m {
            "Theis (1935) Confined" => "Theis (1935) 承压非稳定流".to_owned(),
            "Cooper-Jacob Time-Drawdown" => "Cooper-Jacob 时间-降深直线法".to_owned(),
            "Theis Recovery (t/t')" => "Theis 恢复法 (t/t')".to_owned(),
            "Hantush-Jacob Leaky" => "Hantush-Jacob 越流承压".to_owned(),
            "Theis Curve Match" => "Theis 曲线拟合".to_owned(),
            "Cooper-Jacob Straight Line" => "Cooper-Jacob 直线法".to_owned(),
            "Theis Recovery" => "Theis 恢复法".to_owned(),
            other => other.to_owned(),
        }
    };

    let lith_disp = lithology_catalog()
        .iter()
        .find(|l| l.name_en == engine.project.metadata.lithology)
        .map(|l| {
            if lang == Lang::Zh {
                format!("{} ({})", l.name_zh, l.name_en)
            } else {
                l.name_en.to_owned()
            }
        })
        .unwrap_or_else(|| engine.project.metadata.lithology.clone());

    surface_card(ui, &theme, |ui| {
        ui.set_min_height((avail_h - 22.0).max(500.0));
        if engine.project.wells.is_empty()
            && engine.project.pumping_tests.is_empty()
            && engine.project.slug_tests.is_empty()
            && engine.project.lugeon_tests.is_empty()
        {
            ui.vertical_centered(|ui| {
                ui.add_space(((avail_h - 160.0) * 0.42).max(40.0));
                ui.label(
                    RichText::new(tr(
                        lang,
                        "No Report Data Yet",
                        "暂无可生成的试验成果报告",
                    ))
                    .size(15.0)
                    .strong()
                    .color(theme.text_primary),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Add wells and run a Pumping, Slug, or Lugeon test (or open a saved .aqc project / sample) to preview and export A4 PDF, HTML, SVG, and Markdown reports.",
                        "请先在「工程与井群」录入井位并建立抽水/微水/压水试验，或打开已有 .aqc 工程 / 内置示例后，即可在此预览并导出纯 Rust A4 PDF、HTML、SVG 与 Markdown 报告。",
                    ))
                    .size(11.6)
                    .color(theme.text_muted),
                );
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "HYDROGEOLOGICAL ENGINEERING REPORT PREVIEW",
                    "水文地质试验成果报告预览",
                ))
                .size(13.5)
                .strong()
                .color(theme.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let modes = [
                    (false, tr(lang, "A4 Sheet", "A4 排版")),
                    (true, tr(lang, "MD Source", "MD 源码")),
                ];
                segmented_mode_strip(ui, &theme, &mut state.report_show_raw_md, &modes);
                if !show_raw {
                    let zooms = [(0.85_f32, "85%"), (1.0_f32, "100%"), (1.15_f32, "115%")];
                    segmented_mode_strip(ui, &theme, &mut state.report_zoom, &zooms);
                }
            });
        });

        // Collapsible Report Template & Branding Editor (applied live to A4 preview, PDF, HTML, and Markdown)
        if state.show_report_template_panel {
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme.bg_panel)
                .stroke(egui::Stroke::new(1.0, theme.border))
                .corner_radius(egui::CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    let mut meta_dirty = false;
                    let m = &mut engine.project.metadata;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new(tr(lang, "Organization:", "编制单位:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized(
                                [220.0, 28.0],
                                egui::TextEdit::singleline(&mut m.organization)
                                    .hint_text(tr(lang, "e.g. GeoHydro Design Institute", "例如：华东水文地质勘察设计院")),
                            )
                            .changed();
                        ui.label(RichText::new(tr(lang, "Footer:", "页脚说明:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized(
                                [240.0, 28.0],
                                egui::TextEdit::singleline(&mut m.report_footer)
                                    .hint_text(tr(lang, "Optional custom page footer", "可选：自定义页脚声明")),
                            )
                            .changed();
                        if secondary_button(ui, &theme, tr(lang, "Select Logo (PNG)", "选择单位 Logo (PNG)")).clicked() {
                            *on_pick_logo = true;
                        }
                        if m.logo_png_base64.is_some()
                            && danger_button(ui, &theme, tr(lang, "Clear Logo", "清除 Logo")).clicked()
                        {
                            m.logo_png_base64 = None;
                            state.cached_logo_tex = None;
                            meta_dirty = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new(tr(lang, "Prepared:", "计算/编制:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized([110.0, 28.0], egui::TextEdit::singleline(&mut m.author))
                            .changed();
                        ui.label(RichText::new(tr(lang, "Checked:", "复核:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized([110.0, 28.0], egui::TextEdit::singleline(&mut m.checked_by))
                            .changed();
                        ui.label(RichText::new(tr(lang, "Approved:", "审定:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized([110.0, 28.0], egui::TextEdit::singleline(&mut m.approved_by))
                            .changed();
                        ui.label(RichText::new(tr(lang, "Date:", "日期:")).size(11.2));
                        meta_dirty |= ui
                            .add_sized([96.0, 28.0], egui::TextEdit::singleline(&mut m.date_str))
                            .changed();
                    });
                    if meta_dirty {
                        engine.is_dirty = true;
                    }
                });
        }
        ui.separator();

        // Decode & cache optional embedded PNG logo texture for the GUI A4 preview
        let logo_tex_info: Option<(egui::TextureId, egui::Vec2)> =
            if let Some(ref b64) = engine.project.metadata.logo_png_base64 {
                let mut h: u64 = 0xcbf29ce484222325;
                for b in b64.as_bytes() {
                    h ^= *b as u64;
                    h = h.wrapping_mul(0x100000001b3);
                }
                let needs_load = state
                    .cached_logo_tex
                    .as_ref()
                    .is_none_or(|(ch, _, _)| *ch != h);
                if needs_load {
                    state.cached_logo_tex = aquifer_core::project::decode_base64(b64)
                        .and_then(|bytes| image::load_from_memory(&bytes).ok())
                        .map(|img| {
                            let rgba = img.to_rgba8();
                            let size = [rgba.width() as usize, rgba.height() as usize];
                            let color_img =
                                egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                            let tex = ui.ctx().load_texture(
                                format!("aquifercraft_report_logo_{h:x}"),
                                color_img,
                                egui::TextureOptions::LINEAR,
                            );
                            (h, tex, [rgba.width(), rgba.height()])
                        });
                }
                state.cached_logo_tex.as_ref().map(|(_, tex, dims)| {
                    let aspect = (dims[0] as f32) / (dims[1].max(1) as f32);
                    let mut dh = 36.0_f32;
                    let mut dw = dh * aspect;
                    if dw > 96.0 {
                        dw = 96.0;
                        dh = dw / aspect.max(0.1);
                    }
                    (tex.id(), egui::Vec2::new(dw, dh))
                })
            } else {
                state.cached_logo_tex = None;
                None
            };

        let u_clone = engine.project.units.clone();
        let rep_avail_w = ui.available_width();
        let show_composer = !show_raw && rep_avail_w >= 1040.0;
        let desk_bg = if theme.mode == ThemeMode::Dark {
            egui::Color32::from_rgb(15, 20, 28)
        } else {
            egui::Color32::from_rgb(228, 234, 241)
        };
        let render_composer = |ui: &mut Ui, proj: &mut aquifer_core::project::AquiferProject, dirty: &mut bool| {
            ui.vertical(|ui| {
                ui.set_width(188.0);
                ui.set_min_height((avail_h - 92.0).max(420.0));
                card_header(
                    ui,
                    &theme,
                    tr(lang, "Report Composer", "报告章节大纲"),
                    None,
                );
                ui.add_space(4.0);
                let s = &mut proj.metadata.report_sections;
                let mut chg = false;
                chg |= accent_checkbox(ui, &theme, &mut s.include_well_inventory, tr(lang, "1. Well Inventory", "1. 井群与钻孔台账")).changed();
                ui.add_space(4.0);
                chg |= accent_checkbox(ui, &theme, &mut s.include_pumping_results, tr(lang, "2. Pumping Results", "2. 抽水解析成果表")).changed();
                ui.add_space(4.0);
                chg |= accent_checkbox(ui, &theme, &mut s.include_diagnostic_figure, tr(lang, "   Diagnostic Figure", "   附诊断拟合曲线图")).changed();
                ui.add_space(4.0);
                chg |= accent_checkbox(ui, &theme, &mut s.include_slug_lugeon, tr(lang, "3. Slug & Lugeon", "3. 微水与压水成果")).changed();
                ui.add_space(4.0);
                chg |= accent_checkbox(ui, &theme, &mut s.include_qa_check, tr(lang, "   QA Adequacy Check", "   合理性校核结论框")).changed();
                ui.add_space(4.0);
                chg |= accent_checkbox(ui, &theme, &mut s.include_signoff, tr(lang, "4. Sign-Off Block", "4. 复核与成果签署栏")).changed();
                ui.add_space(10.0);
                hairline_h(ui, theme.border_subtle);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if secondary_button(ui, &theme, tr(lang, "All", "全选")).clicked() {
                        *s = aquifer_core::project::ReportSections::default();
                        chg = true;
                    }
                    if secondary_button(ui, &theme, tr(lang, "Brief", "精简版")).clicked() {
                        s.include_well_inventory = true;
                        s.include_pumping_results = true;
                        s.include_diagnostic_figure = false;
                        s.include_slug_lugeon = true;
                        s.include_qa_check = true;
                        s.include_signoff = false;
                        chg = true;
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Changes sync live to A4 preview and PDF / HTML / Markdown exports.",
                        "勾选变更将实时同步至 A4 预览与 PDF / HTML / MD 导出。",
                    ))
                    .size(10.4)
                    .color(theme.text_muted),
                );
                if chg {
                    *dirty = true;
                }
            });
        };
        let sec = engine.project.metadata.report_sections.clone();
        let u = &u_clone;
        egui::Frame::new()
            .fill(desk_bg)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if show_composer {
                egui::Frame::new()
                    .fill(theme.bg_card)
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin::symmetric(12, 12))
                    .show(ui, |ui| {
                        ui.set_width(188.0);
                        render_composer(ui, &mut engine.project, &mut engine.is_dirty);
                    });
                let (vdiv, _) = ui.allocate_exact_size(egui::Vec2::new(1.0, (avail_h - 68.0).max(420.0)), egui::Sense::hover());
                ui.painter().rect_filled(vdiv, 0.0, theme.border);
            }
            let right_desk_w = (rep_avail_w - if show_composer { 237.0 } else { 24.0 }).max(320.0);
            egui::Frame::new()
                .fill(desk_bg)
                .inner_margin(egui::Margin::symmetric(12, 12))
                .show(ui, |ui| {
        ui.vertical(|ui| {
        ui.set_width(right_desk_w);
        ScrollArea::vertical()
            .id_salt("report_preview_scroll")
            .auto_shrink([false, false])
            .max_height((avail_h - 92.0).max(420.0))
            .show(ui, |ui| {
                let inner_desk_w = ui.available_width();
                ui.set_min_width(inner_desk_w.max(300.0));
                if show_raw {
                    let md = engine.export_markdown();
                    ui.add(
                        egui::TextEdit::multiline(&mut md.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    return;
                }

                // Centered A4 paper sheet on cool drafting desk with soft elevation shadow
                let avail_w = ui.available_width();
                let sheet_w = (760.0 * state.report_zoom).clamp(580.0, (avail_w - 16.0).max(580.0));
                let side_pad = ((avail_w - sheet_w) * 0.5).max(0.0);
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if side_pad > 1.0 {
                            ui.add_space(side_pad);
                        }
                        egui::Frame::new()
                            .fill(theme.bg_card)
                            .stroke(egui::Stroke::new(1.0, theme.border))
                            .shadow(egui::Shadow {
                                offset: [0, 4],
                                blur: 14,
                                spread: 0,
                                color: egui::Color32::from_rgba_unmultiplied(15, 23, 42, if theme.mode == ThemeMode::Dark { 90 } else { 28 }),
                            })
                            .corner_radius(egui::CornerRadius::same(2))
                            .inner_margin(egui::Margin::symmetric(22, 18))
                            .show(ui, |ui| {
                                ui.set_width((sheet_w - 36.0).max(560.0));
                                ui.vertical(|ui| {

                            // Header Banner (optional PNG logo + organization eyebrow + title)
                            ui.horizontal(|ui| {
                                if let Some((tid, lsz)) = logo_tex_info {
                                    ui.add(egui::Image::new(egui::load::SizedTexture::new(tid, lsz)));
                                    ui.add_space(6.0);
                                }
                                ui.vertical(|ui| {
                                    if !engine.project.metadata.organization.trim().is_empty() {
                                        ui.label(
                                            RichText::new(engine.project.metadata.organization.trim())
                                                .size(10.8)
                                                .strong()
                                                .color(theme.accent),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(&engine.project.metadata.name)
                                            .size(16.0)
                                            .strong()
                                            .color(theme.text_primary),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            engine.project.metadata.site_name,
                                            tr(lang, "AquiferCraft Technical Report", "AquiferCraft 水文地质计算报告")
                                        ))
                                        .size(11.0)
                                        .color(theme.text_muted),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {}, {}, {}, {}, {}",
                                            tr(lang, "Units", "单位制"),
                                            u.dimensions,
                                            u.time,
                                            u.discharge,
                                            u.transmissivity,
                                            u.conductivity
                                        ))
                                        .monospace()
                                        .size(10.5)
                                        .color(theme.text_muted),
                                    );
                                });
                            });
                            ui.add_space(4.0);
                            egui::Frame::new()
                                .fill(theme.bg_panel)
                                .stroke(egui::Stroke::new(1.0, theme.border))
                                .corner_radius(egui::CornerRadius::same(3))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    let c_w = ((ui.available_width() - 36.0) / 4.0).max(110.0);
                                    Grid::new("rep_meta_grid")
                                        .num_columns(4)
                                        .min_col_width(c_w)
                                        .spacing([12.0, 4.0])
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(tr(lang, "Project ID", "项目编号")).size(10.8).color(theme.text_muted));
                                            ui.label(RichText::new(&engine.project.metadata.project_number).size(11.2).strong());
                                            ui.label(RichText::new(tr(lang, "Lithology", "主要含水层岩性")).size(10.8).color(theme.text_muted));
                                            ui.label(RichText::new(&lith_disp).size(11.2).strong());
                                            ui.end_row();
                                        });
                                });

                            // 1. Well Inventory Table
                            if sec.include_well_inventory {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "1. WELL GEOMETRY & COORDINATES SCHEDULE",
                                    "1. 试验井群几何结构与空间坐标台账",
                                ))
                                .size(11.5)
                                .strong()
                                .color(theme.accent),
                            );
                            ui.add_space(3.0);
                            egui::Frame::new()
                                .fill(theme.bg_card)
                                .stroke(egui::Stroke::new(1.0, theme.border))
                                .corner_radius(egui::CornerRadius::same(3))
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    let wc = ((ui.available_width() - 48.0) / 7.2).max(58.0);
                                    Grid::new("rep_wells_grid")
                                        .striped(true)
                                        .num_columns(7)
                                        .min_col_width(wc)
                                        .spacing([10.0, 4.0])
                                        .show(ui, |ui| {
                                            for (ci, h) in [
                                                tr(lang, "Well ID", "井号").to_owned(),
                                                tr(lang, "Role", "井别").to_owned(),
                                                format!("X ({})", u.dimensions),
                                                format!("Y ({})", u.dimensions),
                                                format!("rc ({})", u.dimensions),
                                                format!("rw ({})", u.dimensions),
                                                format!("{} ({})", tr(lang, "Screen", "滤水管段"), u.dimensions),
                                            ]
                                            .into_iter()
                                            .enumerate()
                                            {
                                                if ci >= 2 {
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(RichText::new(h).size(10.8).strong().color(theme.text_primary));
                                                    });
                                                } else {
                                                    ui.label(RichText::new(h).size(10.8).strong().color(theme.text_primary));
                                                }
                                            }
                                            ui.end_row();
                                            for w in &engine.project.wells {
                                                let r_str = match w.role {
                                                    WellRole::Pumping => tr(lang, "Pumping", "抽水井"),
                                                    WellRole::Observation => tr(lang, "Observation", "观测井"),
                                                    WellRole::Piezometer => tr(lang, "Piezometer", "测压管"),
                                                    WellRole::SlugWell => tr(lang, "Slug Well", "微水井"),
                                                    WellRole::PackerBorehole => tr(lang, "Borehole", "压水孔"),
                                                };
                                                ui.label(RichText::new(&w.name).strong().size(11.0));
                                                ui.label(RichText::new(r_str).size(11.0));
                                                for val in [
                                                    fmt_compact(u.dimensions.from_si(w.x_m)),
                                                    fmt_compact(u.dimensions.from_si(w.y_m)),
                                                    format!("{:.3}", u.dimensions.from_si(w.casing_radius_m)),
                                                    format!("{:.3}", u.dimensions.from_si(w.borehole_radius_m)),
                                                    format!(
                                                        "{:.1} – {:.1}",
                                                        u.dimensions.from_si(w.screen_top_depth_m),
                                                        u.dimensions.from_si(w.screen_bottom_depth_m)
                                                    ),
                                                ] {
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        ui.label(RichText::new(val).monospace().size(10.8));
                                                    });
                                                }
                                                ui.end_row();
                                            }
                                        });
                                });
                            }

                            // 2. Pumping Test Analyses Summary Table + Live Diagnostic Curve Figure
                            if sec.include_pumping_results && !engine.project.pumping_tests.is_empty() {
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "2. PUMPING TEST ANALYTICAL PARAMETERS & FIT DIAGNOSTICS",
                                        "2. 抽水试验解析模型参数反演与拟合优度汇总",
                                    ))
                                    .size(11.5)
                                    .strong()
                                    .color(theme.accent),
                                );
                                ui.add_space(3.0);
                                egui::Frame::new()
                                    .fill(theme.bg_card)
                                    .stroke(egui::Stroke::new(1.0, theme.border))
                                    .corner_radius(egui::CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        let pc = ((ui.available_width() - 48.0) / 7.4).max(58.0);
                                        Grid::new("rep_pump_grid")
                                            .striped(true)
                                            .num_columns(7)
                                            .min_col_width(pc)
                                            .spacing([10.0, 4.0])
                                            .show(ui, |ui| {
                                                for (ci, h) in [
                                                    tr(lang, "Analysis", "解析方案").to_owned(),
                                                    tr(lang, "Method", "理论模型").to_owned(),
                                                    format!("T ({})", u.transmissivity),
                                                    format!("K ({})", u.conductivity),
                                                    "S (-)".to_owned(),
                                                    format!("RMSE ({})", u.drawdown),
                                                    "R²".to_owned(),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                {
                                                    if ci >= 2 {
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            ui.label(RichText::new(h).size(10.8).strong().color(theme.text_primary));
                                                        });
                                                    } else {
                                                        ui.label(RichText::new(h).size(10.8).strong().color(theme.text_primary));
                                                    }
                                                }
                                                ui.end_row();
                                                for pt in &engine.project.pumping_tests {
                                                    let b = pt.aquifer_thickness_m.max(0.1);
                                                    for an in &pt.analyses {
                                                        let td = u.transmissivity.from_si(an.params.transmissivity_m2s);
                                                        let kd = u.conductivity.from_si(an.params.transmissivity_m2s / b);
                                                        let (rmse_s, r2_s) = an
                                                            .last_fit
                                                            .as_ref()
                                                            .map(|f| {
                                                                (
                                                                    format!("{:.4}", u.drawdown.from_si(f.rmse)),
                                                                    format!("{:.4}", f.r_squared),
                                                                )
                                                            })
                                                            .unwrap_or_else(|| ("—".to_owned(), "—".to_owned()));
                                                        ui.label(RichText::new(loc_method(&an.name)).strong().size(11.0));
                                                        ui.label(RichText::new(pumping_method_label(an.method, lang)).size(10.8));
                                                        for (val, col, bold) in [
                                                            (fmt_compact(td), theme.accent, false),
                                                            (fmt_compact(kd), theme.text_primary, false),
                                                            (format!("{:.3e}", an.params.storativity), theme.text_primary, false),
                                                            (rmse_s, theme.text_primary, false),
                                                            (r2_s, theme.success, true),
                                                        ] {
                                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                let mut rt = RichText::new(val).monospace().size(10.8).color(col);
                                                                if bold {
                                                                    rt = rt.strong();
                                                                }
                                                                ui.label(rt);
                                                            });
                                                        }
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    });

                                // Embedded live publication-grade Diagnostic Figure
                                if sec.include_diagnostic_figure
                                    && let Some((pt, an)) = engine.active_pumping()
                                {
                                    ui.add_space(10.0);
                                    let mut rep_series = Vec::new();
                                    let mut tmin = f64::INFINITY;
                                    let mut tmax = f64::NEG_INFINITY;
                                    for (idx, ts) in pt.series.iter().enumerate() {
                                        let wname = engine
                                            .project
                                            .wells
                                            .iter()
                                            .find(|w| w.id == ts.well_id)
                                            .map(|w| w.name.clone())
                                            .unwrap_or_else(|| ts.well_id.clone());
                                        let col = theme.series_palette[idx % theme.series_palette.len()];
                                        let obs: Vec<(f64, f64)> = ts
                                            .drawdown_series
                                            .iter()
                                            .filter(|(t, _)| *t > 0.0)
                                            .map(|&(t, s)| {
                                                tmin = tmin.min(t);
                                                tmax = tmax.max(t);
                                                (u.time.from_si(t), u.drawdown.from_si(s))
                                            })
                                            .collect();
                                        let leg_w = wname.split(" (").next().unwrap_or(&wname);
                                        rep_series.push(PlotSeries {
                                            label: format!("{} {leg_w}", tr(lang, "Obs", "实测")),
                                            color: col,
                                            points: obs,
                                            draw_line: false,
                                            draw_markers: true,
                                            line_width: 1.5,
                                            dashed: false,
                                        });
                                        if tmin.is_finite() && tmax > tmin {
                                            let l0 = tmin.ln();
                                            let l1 = tmax.ln();
                                            let pred: Vec<(f64, f64)> = (0..=48)
                                                .map(|k| {
                                                    let t = (l0 + (k as f64 / 48.0) * (l1 - l0)).exp();
                                                    let s = pt.predict_well_drawdown(
                                                        an,
                                                        &engine.project.wells,
                                                        &engine.project.boundaries,
                                                        &ts.well_id,
                                                        t,
                                                    );
                                                    (u.time.from_si(t), u.drawdown.from_si(s))
                                                })
                                                .collect();
                                            rep_series.push(PlotSeries {
                                                label: format!("{} {leg_w}", tr(lang, "Fit", "拟合")),
                                                color: col,
                                                points: pred,
                                                draw_line: true,
                                                draw_markers: false,
                                                line_width: 2.0,
                                                dashed: false,
                                            });
                                        }
                                    }
                                    let fcfg = PlotConfig {
                                        title: format!(
                                            "{} — {}",
                                            tr(lang, "Figure 1: Type-Curve Fit Diagnostics", "图 1: 抽水试验双对数拟合诊断曲线"),
                                            loc_method(an.method.label())
                                        ),
                                        x_label: format!("{} t ({})", tr(lang, "Elapsed Time", "抽水历时"), u.time),
                                        y_label: format!("{} s ({})", tr(lang, "Drawdown", "降深"), u.drawdown),
                                        x_scale: AxisScale::Log10,
                                        y_scale: AxisScale::Log10,
                                        active_x_window: None,
                                        enable_match_drag: false,
                                    };
                                    render_hydro_plot_static(ui, &theme, &fcfg, &rep_series, 225.0);
                                }
                            }

                            // 3. Slug & Lugeon Summary Table
                            if sec.include_slug_lugeon && (!engine.project.slug_tests.is_empty() || !engine.project.lugeon_tests.is_empty()) {
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "3. SLUG & LUGEON PACKER TEST RESULTS",
                                        "3. 微水试验与钻孔压水(吕荣)试验成果汇总",
                                    ))
                                    .size(11.5)
                                    .strong()
                                    .color(theme.accent),
                                );
                                ui.add_space(3.0);
                                egui::Frame::new()
                                    .fill(theme.bg_card)
                                    .stroke(egui::Stroke::new(1.0, theme.border))
                                    .corner_radius(egui::CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(8, 5))
                                    .show(ui, |ui| {
                                        let sc = ((ui.available_width() - 40.0) / 5.0).max(80.0);
                                        Grid::new("rep_slug_lug_grid")
                                            .striped(true)
                                            .num_columns(5)
                                            .min_col_width(sc)
                                            .spacing([10.0, 4.0])
                                            .show(ui, |ui| {
                                                for h in [
                                                    tr(lang, "Test Suite", "试验名称"),
                                                    tr(lang, "Method / Interval", "方法 / 试验段"),
                                                    &format!("K ({})", u.conductivity),
                                                    tr(lang, "Secondary Metric", "特征参数 / LU"),
                                                    tr(lang, "Fit / Regime", "拟合优度 / 流态"),
                                                ] {
                                                    ui.label(RichText::new(h).size(10.8).strong().color(theme.text_primary));
                                                }
                                                ui.end_row();
                                                for st in &engine.project.slug_tests {
                                                    for sa in &st.analyses {
                                                        let r2 = sa
                                                            .bouwer_rice_fit
                                                            .as_ref()
                                                            .map(|f| format!("R² = {:.4}", f.r_squared))
                                                            .or_else(|| {
                                                                sa.hvorslev_fit
                                                                    .as_ref()
                                                                    .map(|f| format!("R² = {:.4}", f.r_squared))
                                                            })
                                                            .unwrap_or_else(|| tr(lang, "Analytical", "解析解").to_owned());
                                                        ui.label(RichText::new(format!("{} / {}", st.name, sa.name)).strong().size(11.0));
                                                        ui.label(RichText::new(slug_method_label(sa.method, lang)).size(10.8));
                                                        ui.label(RichText::new(fmt_compact(u.conductivity.from_si(sa.k_ms))).monospace().color(theme.accent));
                                                        ui.label(RichText::new(format!("S = {}", fmt_compact(sa.storativity))).monospace());
                                                        ui.label(RichText::new(r2).monospace());
                                                        ui.end_row();
                                                    }
                                                }
                                                for lt in &engine.project.lugeon_tests {
                                                    if let Some(res) = &lt.result {
                                                        ui.label(RichText::new(&lt.name).strong().size(11.0));
                                                        ui.label(format!("{:.1} – {:.1} m", lt.interval_top_m, lt.interval_bottom_m));
                                                        ui.label(RichText::new(fmt_compact(u.conductivity.from_si(res.equivalent_k_ms))).monospace().color(theme.accent));
                                                        ui.label(RichText::new(format!("{:.2} LU", res.representative_lu)).monospace().strong());
                                                        ui.label(lugeon_regime_label_i18n(res.flow_regime, lang));
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    });
                            }

                            // Hydrogeological QA & Expert Recommendations summary
                            let qa_warns: Option<&[String]> = engine
                                .active_pumping()
                                .map(|(_, an)| an.warnings.as_slice())
                                .or_else(|| {
                                    engine
                                        .project
                                        .slug_tests
                                        .get(engine.active_slug_test)
                                        .and_then(|st| st.analyses.get(engine.active_slug_analysis))
                                        .map(|sa| sa.warnings.as_slice())
                                });
                            if sec.include_qa_check && let Some(warns) = qa_warns {
                                ui.add_space(8.0);
                                let qa_col = if warns.is_empty() {
                                    theme.success
                                } else {
                                    theme.warning
                                };
                                egui::Frame::new()
                                    .fill(theme.bg_panel)
                                    .stroke(egui::Stroke::new(1.0, qa_col.linear_multiply(0.45)))
                                    .corner_radius(egui::CornerRadius::same(3))
                                    .inner_margin(egui::Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(tr(
                                                lang,
                                                "HYDROGEOLOGICAL QA & MODEL ADEQUACY CHECK",
                                                "水文地质物理合理性与模型适用性校核",
                                            ))
                                            .size(10.5)
                                            .strong()
                                            .color(qa_col),
                                        );
                                        if warns.is_empty() {
                                            ui.label(
                                                RichText::new(tr(
                                                    lang,
                                                    "✓ Passed lithology K-band, storativity range, penetration, and residual checks.",
                                                    "✓ 已通过岩性渗透系数 K、贮水系数 S、完整井穿透度及多井残差偏差校核。",
                                                ))
                                                .size(10.8)
                                                .color(theme.success),
                                            );
                                        } else {
                                            for w in warns {
                                                let msg = if lang == Lang::Zh {
                                                    localize_plausibility_warning_zh(w)
                                                } else {
                                                    w.clone()
                                                };
                                                ui.label(RichText::new(format!("⚠ {msg}")).size(10.6).color(theme.text_primary));
                                            }
                                        }
                                    });
                            }

                            // Engineering Conclusion & Sign-off Footer
                            if sec.include_signoff {
                            ui.add_space(10.0);
                            egui::Frame::new()
                                .fill(theme.bg_panel)
                                .stroke(egui::Stroke::new(1.0, theme.border))
                                .corner_radius(egui::CornerRadius::same(3))
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "4. ENGINEERING SIGN-OFF & QUALITY ASSURANCE",
                                            "4. 计算复核与成果签署栏",
                                        ))
                                        .size(10.5)
                                        .strong()
                                        .color(theme.text_muted),
                                    );
                                    ui.add_space(2.0);
                                    let prep_v = if engine.project.metadata.author.trim().is_empty() {
                                        "____________"
                                    } else {
                                        engine.project.metadata.author.trim()
                                    };
                                    let chk_v = if engine.project.metadata.checked_by.trim().is_empty() {
                                        "____________"
                                    } else {
                                        engine.project.metadata.checked_by.trim()
                                    };
                                    let app_v = if engine.project.metadata.approved_by.trim().is_empty() {
                                        "____________"
                                    } else {
                                        engine.project.metadata.approved_by.trim()
                                    };
                                    let date_v = if engine.project.metadata.date_str.trim().is_empty() {
                                        "____________"
                                    } else {
                                        engine.project.metadata.date_str.trim()
                                    };
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 28.0;
                                        ui.label(RichText::new(format!("{}: {prep_v}", tr(lang, "Prepared by", "计算/编制"))).size(11.0));
                                        ui.label(RichText::new(format!("{}: {chk_v}", tr(lang, "Checked by", "复核"))).size(11.0));
                                        ui.label(RichText::new(format!("{}: {app_v}", tr(lang, "Approved by", "审定"))).size(11.0));
                                        ui.label(RichText::new(format!("{}: {date_v}", tr(lang, "Date", "日期"))).size(11.0));
                                    });
                                });
                            }
                                if !engine.project.metadata.report_footer.trim().is_empty() {
                                    ui.add_space(6.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new(engine.project.metadata.report_footer.trim())
                                                .size(10.2)
                                                .color(theme.text_muted),
                                        );
                                    });
                                }
                                });
                        });
                    });
                });
            });
        });
        });
        });
        });
    });
}

/// Interactive multi-column logger CSV/TSV import preview & column-mapping wizard modal
/// supporting Solinst Levelogger, Diver, HOBO, and Excel ASCII exports.
pub fn show_logger_import_wizard_modal(
    ctx: &egui::Context,
    theme: &ThemeTokens,
    engine: &mut AquiferEngine,
    state: &mut UiScratchState,
    lang: Lang,
) {
    if !state.logger_wizard.open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.logger_wizard.open = false;
        return;
    }

    let scrim_rect = ctx.content_rect();
    egui::Area::new(ctx.viewport_id().0.with("logger_wiz_scrim"))
        .order(egui::Order::Middle)
        .fade_in(false)
        .fixed_pos(scrim_rect.min)
        .show(ctx, |ui| {
            let (sr, _) = ui.allocate_exact_size(scrim_rect.size(), egui::Sense::click());
            ui.painter().rect_filled(
                sr,
                0.0,
                egui::Color32::from_black_alpha(if theme.mode == ThemeMode::Dark { 165 } else { 96 }),
            );
        });

    let mut is_open = state.logger_wizard.open;
    let mut trigger_import: Option<(Vec<TimeLevelSample>, bool)> = None;
    let mut close_now = false;

    egui::Window::new(tr(
        lang,
        "Logger CSV / TSV Column-Mapping Wizard",
        "水位计日志 CSV/TSV 列映射导入向导",
    ))
    .id(ctx.viewport_id().0.with("logger_wiz_modal_win"))
    .order(egui::Order::Foreground)
    .fade_in(false)
    .open(&mut is_open)
    .collapsible(false)
    .resizable(true)
    .default_size([790.0, 560.0])
    .min_size([640.0, 440.0])
    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
    .frame(
        egui::Frame::new()
            .fill(theme.bg_card)
            .stroke(egui::Stroke::new(1.0, theme.border))
            .corner_radius(egui::CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .shadow(egui::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: egui::Color32::from_black_alpha(if theme.mode == ThemeMode::Dark { 140 } else { 52 }),
            }),
    )
    .show(ctx, |ui| {
        let wz = &mut state.logger_wizard;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(tr(
                    lang,
                    "Supports Solinst Levelogger, Diver, HOBO & Excel multi-column exports.",
                    "支持 Solinst Levelogger / Diver / HOBO / Excel 多列日志文本与日期+时刻分列合并。",
                ))
                .size(11.0)
                .color(theme.text_muted),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, theme, tr(lang, "Clear", "清空")).clicked() {
                    wz.raw_text.clear();
                }
                if secondary_button(ui, theme, tr(lang, "Load Solinst Sample", "加载 Solinst 示例")).clicked() {
                    wz.raw_text = "\
Serial_number: 2048811\n\
Project ID: North Valley MW-1\n\
Date,Time,ms,LEVEL,TEMPERATURE\n\
2026/12/21,08:00:00,0,8.50,14.8\n\
2026/12/21,08:01:00,0,8.92,14.8\n\
2026/12/21,08:02:00,0,9.24,14.8\n\
2026/12/21,08:05:00,0,9.86,14.7\n\
2026/12/21,08:10:00,0,10.32,14.7\n\
2026/12/21,08:30:00,0,11.18,14.7\n"
                        .to_owned();
                    wz.skip_rows = 3;
                    wz.time_col = 0;
                    wz.use_clock_col = true;
                    wz.clock_col = 1;
                    wz.value_col = 3;
                    wz.time_unit = TimeUnit::Second;
                    wz.level_unit = LengthUnit::Meter;
                }
            });
        });
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::multiline(&mut wz.raw_text)
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Date,Time,ms,LEVEL,TEMPERATURE\n2026/12/21,08:00:00,0,8.50,14.8"),
        );
        ui.add_space(8.0);

        // Column Mapping Controls
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(tr(lang, "Skip Rows:", "跳过行数:")).size(11.0));
            ui.add(egui::DragValue::new(&mut wz.skip_rows).range(0..=50));
            ui.label(RichText::new(tr(lang, "Time Col:", "时间列:")).size(11.0).color(theme.accent));
            ui.add(egui::DragValue::new(&mut wz.time_col).range(0..=20));
            accent_checkbox(ui, theme, &mut wz.use_clock_col, tr(lang, "Merge Clock", "合并时刻列"));
            if wz.use_clock_col {
                ui.add(egui::DragValue::new(&mut wz.clock_col).range(0..=20));
            }
            ui.label(RichText::new(tr(lang, "Value Col:", "水位/降深列:")).size(11.0).color(theme.success));
            ui.add(egui::DragValue::new(&mut wz.value_col).range(0..=20));
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new(tr(lang, "Time Unit:", "时间单位:")).size(11.0));
            egui::ComboBox::from_id_salt("lwiz_tunit")
                .width(64.0)
                .selected_text(wz.time_unit.to_string())
                .show_ui(ui, |ui| {
                    for tu in [TimeUnit::Second, TimeUnit::Minute, TimeUnit::Hour, TimeUnit::Day] {
                        ui.selectable_value(&mut wz.time_unit, tu, tu.to_string());
                    }
                });
            ui.label(RichText::new(tr(lang, "Length Unit:", "长度单位:")).size(11.0));
            egui::ComboBox::from_id_salt("lwiz_lunit")
                .width(64.0)
                .selected_text(wz.level_unit.to_string())
                .show_ui(ui, |ui| {
                    for lu in [LengthUnit::Meter, LengthUnit::Foot, LengthUnit::Centimeter] {
                        ui.selectable_value(&mut wz.level_unit, lu, lu.to_string());
                    }
                });
            ui.label(RichText::new(tr(lang, "Target:", "导入目标:")).size(11.0));
            let tgt_opts = [
                (false, tr(lang, "Pumping", "抽水期")),
                (true, tr(lang, "Recovery", "恢复期")),
            ];
            segmented_mode_strip(ui, theme, &mut wz.to_recovery, &tgt_opts);
        });
        ui.add_space(8.0);

        // Live color-coded preview grid
        let preview = aquifer_io::preview_delimited_rows(&wz.raw_text, 8);
        let max_cols = preview.iter().map(Vec::len).max().unwrap_or(0).clamp(1, 10);
        egui::Frame::new()
            .fill(theme.bg_panel)
            .stroke(egui::Stroke::new(1.0, theme.border))
            .corner_radius(egui::CornerRadius::same(4))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ScrollArea::both()
                    .id_salt("lwiz_preview_scroll")
                    .max_height(185.0)
                    .show(ui, |ui| {
                        if preview.is_empty() {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Paste logger text above or click 'Load Solinst Sample' to preview columns.",
                                    "请在上方粘贴日志文本，或点击「加载 Solinst 示例」查看列映射预览。",
                                ))
                                .size(11.0)
                                .color(theme.text_muted),
                            );
                        } else {
                            Grid::new("lwiz_preview_grid")
                                .striped(true)
                                .num_columns(max_cols + 1)
                                .spacing([12.0, 3.0])
                                .show(ui, |ui| {
                                    ui.label(RichText::new(tr(lang, "Row", "行")).size(10.5).strong().color(theme.text_muted));
                                    for c in 0..max_cols {
                                        let (tag, col) = if c == wz.time_col {
                                            (format!("Col {c} [T]"), theme.accent)
                                        } else if wz.use_clock_col && c == wz.clock_col {
                                            (format!("Col {c} [H:M]"), theme.series_palette[5])
                                        } else if c == wz.value_col {
                                            (format!("Col {c} [WL]"), theme.success)
                                        } else {
                                            (format!("Col {c}"), theme.text_muted)
                                        };
                                        ui.label(RichText::new(tag).monospace().size(10.4).strong().color(col));
                                    }
                                    ui.end_row();
                                    for (ri, row) in preview.iter().enumerate() {
                                        let skipped = ri < wz.skip_rows;
                                        ui.label(
                                            RichText::new(if skipped {
                                                format!("{ri} (skip)")
                                            } else {
                                                format!("{ri}")
                                            })
                                            .monospace()
                                            .size(10.2)
                                            .color(theme.text_muted),
                                        );
                                        for c in 0..max_cols {
                                            let txt = row.get(c).map(String::as_str).unwrap_or("");
                                            let fg = if skipped {
                                                theme.text_muted.linear_multiply(0.6)
                                            } else if c == wz.time_col {
                                                theme.accent
                                            } else if wz.use_clock_col && c == wz.clock_col {
                                                theme.series_palette[5]
                                            } else if c == wz.value_col {
                                                theme.success
                                            } else {
                                                theme.text_primary
                                            };
                                            ui.label(RichText::new(txt).monospace().size(10.4).color(fg));
                                        }
                                        ui.end_row();
                                    }
                                });
                        }
                    });
            });

        ui.add_space(8.0);
        // Live parse summary
        let parsed_res = if wz.raw_text.trim().is_empty() {
            None
        } else {
            Some(aquifer_io::parse_time_series_mapped(
                &wz.raw_text,
                wz.skip_rows,
                wz.time_col,
                if wz.use_clock_col { Some(wz.clock_col) } else { None },
                wz.value_col,
                wz.time_unit,
                wz.level_unit,
            ))
        };
        let can_import = matches!(&parsed_res, Some(Ok(v)) if !v.is_empty());
        match &parsed_res {
            Some(Ok(pts)) if !pts.is_empty() => {
                let t0 = pts.first().map(|p| p.time_s).unwrap_or(0.0);
                let t1 = pts.last().map(|p| p.time_s).unwrap_or(0.0);
                let msg = if lang == Lang::Zh {
                    format!("✓ 预解析成功：{} 个数据点，时间范围 {:.1} – {:.1} s", pts.len(), t0, t1)
                } else {
                    format!("✓ Ready: {} points parsed ({:.1} – {:.1} s)", pts.len(), t0, t1)
                };
                ui.colored_label(theme.success, RichText::new(msg).size(11.2));
            }
            Some(Err(e)) => {
                ui.colored_label(theme.danger, RichText::new(format!("⚠ {e}")).size(11.0));
            }
            _ => {
                ui.label(RichText::new(tr(lang, "Waiting for logger data...", "等待输入水位计日志数据…")).size(11.0).color(theme.text_muted));
            }
        }

        ui.add_space(8.0);
        hairline_h(ui, theme.border_subtle);
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if ui
                .add_enabled(
                    can_import,
                    egui::Button::new(
                        RichText::new(tr(lang, "Import to Active Well", "导入至当前井"))
                            .strong()
                            .color(if can_import { theme.text_on_accent } else { theme.text_muted }),
                    )
                    .fill(if can_import { theme.accent } else { theme.bg_panel })
                    .min_size(egui::Vec2::new(112.0, 28.0)),
                )
                .clicked()
                && let Some(Ok(pts)) = parsed_res
            {
                trigger_import = Some((pts, wz.to_recovery));
                close_now = true;
            }
            if secondary_button(ui, theme, tr(lang, "Cancel", "取消")).clicked() {
                close_now = true;
            }
        });
    });

    if let Some((samples, recovery)) = trigger_import {
        let res = engine.dispatch(EngineCommand::ImportMappedSeries {
            test_idx: engine.active_pumping_test,
            series_idx: state.selected_series_idx,
            recovery,
            samples,
        });
        state.status_banner = res.message;
    }
    state.logger_wizard.open = is_open && !close_now;
}
