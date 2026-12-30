#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
pub mod file_dialog;
pub mod i18n;
pub mod panels;
pub mod plot;
pub mod schematic;
pub mod site_map;
pub mod theme;

use crate::i18n::{
    BannerSeverity, Lang, classify_banner_severity, localize_status_message,
    pumping_method_label, slug_method_label, tr,
};
use crate::panels::{
    PumpingPlotMode, UiScratchState, show_logger_import_wizard_modal, show_tab_analysis,
    show_tab_discharge, show_tab_reports, show_tab_setup, show_tab_site_plan,
    show_tab_slug_lugeon, show_tab_water_levels,
};
use crate::schematic::{
    CrossSectionModalState, ToolIcon, draw_tool_icon, render_cross_section_modal,
    render_well_aquifer_schematic,
};
use crate::theme::{
    ThemeMode, ThemeTokens, accent_checkbox, apply_theme, band1_ghost_btn, clip_label, docked_tab,
    fmt_compact, primary_button, qat_icon_btn, ribbon_btn, ribbon_group, ribbon_large_btn,
    ribbon_large_menu_btn, ribbon_primary_btn, secondary_button, section_eyebrow,
    segmented_mode_strip,
};
use aquifer_core::preprocess::TimeLevelSample;
use aquifer_core::project::{AquiferKind, PumpingMethod, SlugMethod, Well, WellRole};
use aquifer_engine::samples::SampleKind;
use aquifer_engine::{AquiferEngine, EngineCommand, PumpingTestPreset};
use aquifer_io::extract_series_from_table;
use aquifer_units::{
    ConductivityUnit, FlowUnit, LengthUnit, PressureUnit, TimeUnit, TransmissivityUnit,
    UnitConfig, UnitPreset,
};
use egui::{
    Align, Align2, CentralPanel, Color32, Context, CornerRadius, FontId, Frame, Key, Layout,
    Grid, Margin, Panel, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2,
};

fn nav_tree_row_deletable(
    ui: &mut Ui,
    theme: &ThemeTokens,
    id_salt: impl egui::AsIdSalt,
    icon: ToolIcon,
    selected: bool,
    indented: bool,
    label: &str,
    del_tooltip: &str,
) -> (bool, bool) {
    let w = ui.available_width().max(80.0);
    let h = if indented { 22.5 } else { 25.0 };
    let (full, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let del_rect = Rect::from_center_size(
        Pos2::new(full.right() - 10.0, full.center().y),
        Vec2::new(16.0, 16.0),
    );
    let row_rect = Rect::from_min_max(full.min, Pos2::new((del_rect.left() - 2.0).max(full.left() + 20.0), full.bottom()));
    let id = ui.scope_id().with(id_salt);
    let row_resp = ui.interact(row_rect, id.with("row"), Sense::click()).on_hover_text(label);
    let del_resp = ui.interact(del_rect, id.with("del"), Sense::click()).on_hover_text(del_tooltip);
    if ui.is_rect_visible(full) {
        let p = ui.painter();
        let fill = if selected {
            theme.accent_soft
        } else if row_resp.hovered() {
            theme.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(full, CornerRadius::same(3), fill);
        if selected {
            let bar = Rect::from_min_size(
                Pos2::new(full.left(), full.top() + 3.0),
                Vec2::new(2.5, full.height() - 6.0),
            );
            p.rect_filled(bar, CornerRadius::same(1), theme.accent);
        }
        let x_base = full.left() + if indented { 16.0 } else { 7.0 };
        let icon_col = if selected { theme.accent } else { theme.text_muted };
        let icon_r = Rect::from_center_size(
            Pos2::new(x_base + 6.0, full.center().y),
            Vec2::new(12.5, 12.5),
        );
        draw_tool_icon(p, icon_r, icon, icon_col);
        let fg = if selected {
            theme.accent
        } else if indented {
            theme.text_muted
        } else {
            theme.text_primary
        };
        let font = FontId::proportional(if indented { 11.4 } else { 11.9 });
        let text_x = icon_r.right() + 5.0;
        let max_text_w = (row_rect.right() - text_x - 2.0).max(20.0);
        let mut display = label.to_owned();
        if p.layout_no_wrap(display.clone(), font.clone(), fg).size().x > max_text_w {
            while !display.is_empty()
                && p.layout_no_wrap(format!("{display}…"), font.clone(), fg)
                    .size()
                    .x
                    > max_text_w
            {
                display.pop();
            }
            display.push('…');
        }
        p.text(
            Pos2::new(text_x, full.center().y),
            Align2::LEFT_CENTER,
            display,
            font,
            fg,
        );
        let show_del = row_resp.hovered() || del_resp.hovered();
        if show_del {
            let del_col = if del_resp.hovered() {
                theme.danger
            } else {
                theme.text_muted
            };
            if del_resp.hovered() {
                p.rect_filled(del_rect, CornerRadius::same(2), theme.bg_hover);
            }
            p.text(
                del_rect.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(11.0),
                del_col,
            );
        }
    }
    (row_resp.clicked(), del_resp.clicked())
}

fn nav_tree_row(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    selected: bool,
    indented: bool,
    label: &str,
) -> egui::Response {
    let w = ui.available_width().max(120.0);
    let h = if indented { 22.5 } else { 25.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if selected {
            theme.accent_soft
        } else if response.hovered() {
            theme.bg_hover
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, CornerRadius::same(3), fill);
        if selected {
            let bar = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + 3.0),
                Vec2::new(2.5, rect.height() - 6.0),
            );
            p.rect_filled(bar, CornerRadius::same(1), theme.accent);
        }

        let x_base = rect.left() + if indented { 16.0 } else { 7.0 };
        let icon_col = if selected {
            theme.accent
        } else {
            theme.text_muted
        };
        let icon_r = Rect::from_center_size(
            Pos2::new(x_base + 6.0, rect.center().y),
            Vec2::new(12.5, 12.5),
        );
        draw_tool_icon(p, icon_r, icon, icon_col);

        let fg = if selected {
            theme.accent
        } else if indented {
            theme.text_muted
        } else {
            theme.text_primary
        };
        let font = FontId::proportional(if indented { 11.4 } else { 11.9 });
        let text_x = icon_r.right() + 5.0;
        let max_text_w = (rect.right() - text_x - 4.0).max(24.0);
        let mut display = label.to_owned();
        if p.layout_no_wrap(display.clone(), font.clone(), fg).size().x > max_text_w {
            while !display.is_empty()
                && p.layout_no_wrap(format!("{display}…"), font.clone(), fg)
                    .size()
                    .x
                    > max_text_w
            {
                display.pop();
            }
            display.push('…');
        }
        p.text(
            Pos2::new(text_x, rect.center().y),
            Align2::LEFT_CENTER,
            display,
            font,
            fg,
        );
    }
    response.on_hover_text(label)
}

fn localize_model_label(raw: &str, lang: Lang) -> String {
    if lang != Lang::Zh {
        return raw.to_owned();
    }
    match raw {
        "Theis Curve Match" => "Theis 曲线拟合".to_owned(),
        "Cooper-Jacob Straight Line" => "Cooper-Jacob 直线法".to_owned(),
        "Theis Recovery" => "Theis 恢复法".to_owned(),
        "Hantush-Jacob Leaky Fit" => "Hantush-Jacob 越流拟合".to_owned(),
        "Hantush-Bierschenk Step Loss" => "阶梯降深井损拟合".to_owned(),
        "Superposition + Image Boundaries" => "多井叠加与镜像边界".to_owned(),
        "Neuman Delayed Yield" => "Neuman 潜水延迟给水".to_owned(),
        "Moench Fractured Fit" => "Moench 双重介质裂隙".to_owned(),
        "Constant-Rate Pumping Test" => "恒定流量抽水试验".to_owned(),
        "Step-Drawdown Pumping Test" => "阶梯降深抽水试验".to_owned(),
        "4-Step Drawdown Test" => "四阶梯流量抽水试验".to_owned(),
        "Multi-Well Boundary Interference Test" | "Multi-Well Boundary Interference" => {
            "多井叠加与边界干扰试验".to_owned()
        }
        "Leaky Aquitard Pumping Test" => "越流承压含水层抽水试验".to_owned(),
        "Unconfined Delayed-Yield Test" => "潜水延迟给水抽水试验".to_owned(),
        other if other.contains("Constant-Rate Pumping Test") => {
            other.replace("Constant-Rate Pumping Test", "恒定流量抽水试验")
        }
        other if other.contains("Step-Drawdown Pumping Test") => {
            other.replace("Step-Drawdown Pumping Test", "阶梯降深抽水试验")
        }
        other if other.contains("4-Step Drawdown Test") => {
            other.replace("4-Step Drawdown Test", "四阶梯流量抽水试验")
        }
        other if other.contains("Multi-Well Boundary Interference Test") => {
            other.replace("Multi-Well Boundary Interference Test", "多井叠加与边界干扰试验")
        }
        other if other.contains("Multi-Well Boundary Interference") => {
            other.replace("Multi-Well Boundary Interference", "多井叠加与边界干扰试验")
        }
        other if other.contains("Unconfined Pumping Test") => {
            other.replace("Unconfined Pumping Test", "潜水抽水试验")
        }
        other if other.contains("Leaky Aquifer Pumping Test") => {
            other.replace("Leaky Aquifer Pumping Test", "越流含水层抽水试验")
        }
        other if other.contains("Recovery Test") => {
            other.replace("Recovery Test", "停泵恢复试验")
        }
        other if other.contains("Fractured Aquifer Pumping Test") => {
            other.replace("Fractured Aquifer Pumping Test", "裂隙含水层抽水试验")
        }
        other if other.contains("Slug Test") => other
            .replace("Slug Test", "微水试验")
            .replace("(Falling Head)", "(降头法)")
            .replace("(Rising Head)", "(提水法)")
            .replace("Oscillatory", "振荡法"),
        other if other.contains("Packer Test Interval") || other.contains("Lugeon Test") => other
            .replace("Packer Test Interval", "止水塞试验段")
            .replace("Lugeon Test", "压水试验"),
        _ => raw.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    Setup,
    Discharge,
    WaterLevels,
    Analysis,
    SlugLugeon,
    SitePlan,
    Reports,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingProjectAction {
    NewProject,
    LoadSample(SampleKind),
    #[cfg(not(target_arch = "wasm32"))]
    OpenFile(std::path::PathBuf),
    CloseWindow,
}

pub(crate) fn pick_well_for_role(
    wells: &[Well],
    preferred: &[WellRole],
    fallback_id: &str,
) -> String {
    for &role in preferred {
        if let Some(w) = wells.iter().find(|w| w.role == role) {
            return w.id.clone();
        }
    }
    wells
        .first()
        .map(|w| w.id.clone())
        .unwrap_or_else(|| fallback_id.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportTarget {
    AutoOrSeries,
    RecoveryCsv,
    WellsDxfCsv,
    DischargeCsv,
    SlugCsv,
    LugeonCsv,
}

#[cfg(not(target_arch = "wasm32"))]
enum PendingDialogKind {
    OpenProject,
    SaveProject {
        then_action: Option<PendingProjectAction>,
    },
    ImportFile(ImportTarget),
    PickLogoPng,
    SavePdf,
    SaveHtml,
    SaveMd,
    SaveSvg,
    SaveCsv {
        is_recovery: bool,
    },
    SaveDischargeCsv,
    SaveResidualsCsv,
    SaveForecastCsv,
}

pub struct AquiferCraftApp {
    pub engine: AquiferEngine,
    pub active_tab: WorkspaceTab,
    pub theme_mode: ThemeMode,
    pub lang: Lang,
    pub state: UiScratchState,
    pub show_sidebar: bool,
    pub show_schematic: bool,
    pub ribbon_collapsed: bool,
    pub show_help_modal: bool,
    pub allow_close: bool,
    pub has_open_project: bool,
    pub cross_section_modal: CrossSectionModalState,
    pub pending_action: Option<PendingProjectAction>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_dialog: Option<(
        PendingDialogKind,
        std::sync::mpsc::Receiver<Option<std::path::PathBuf>>,
    )>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_multi_dialog: Option<std::sync::mpsc::Receiver<Vec<std::path::PathBuf>>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub current_file_path: Option<std::path::PathBuf>,
    pub recent_files: Vec<String>,
    pub last_sidebar_width: f32,
    fonts_configured: bool,
}

#[cfg(not(target_arch = "wasm32"))]
fn recent_files_store_path() -> Option<std::path::PathBuf> {
    if let Ok(appdata) = std::env::var("APPDATA") {
        return Some(std::path::PathBuf::from(appdata).join("AquiferCraft").join("recent_projects.txt"));
    }
    if let Ok(home) = std::env::var("HOME") {
        return Some(std::path::PathBuf::from(home).join(".config").join("aquifercraft").join("recent_projects.txt"));
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn load_recent_files() -> Vec<String> {
    let Some(path) = recent_files_store_path() else {
        return Vec::new();
    };
    let txt = std::fs::read_to_string(&path).or_else(|_| {
        let legacy = path.with_file_name("recent.json");
        std::fs::read_to_string(legacy)
    });
    let Ok(txt) = txt else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in txt.lines() {
        let t = line.trim();
        if !t.is_empty() && std::path::Path::new(t).exists() && !out.contains(&t.to_owned()) {
            out.push(t.to_owned());
        }
    }
    out.truncate(8);
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn record_recent_file(recent: &mut Vec<String>, path: &std::path::Path) {
    let s = path.to_string_lossy().into_owned();
    recent.retain(|e| e != &s);
    recent.insert(0, s);
    recent.truncate(8);
    if let Some(store) = recent_files_store_path() {
        if let Some(parent) = store.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(store, recent.join("\n"));
    }
}

impl Default for AquiferCraftApp {
    fn default() -> Self {
        Self::new()
    }
}

fn localize_sample_project_zh(sk: SampleKind, proj: &mut aquifer_core::project::AquiferProject) {
    proj.metadata.coordinate_system = "局部平面坐标 XY (m)".to_owned();
    let (name, site) = match sk {
        SampleKind::ConfinedTheisMultiWell => ("承压含水层多孔抽水与恢复试验", "北谷试验井群场地"),
        SampleKind::LeakyHantushJacob => ("越流承压含水层抽水试验（Hantush-Jacob）", "弱透水层标准参考场地"),
        SampleKind::UnconfinedNeumanWtaq => ("潜水延迟给水抽水试验（USGS WTAQ）", "USGS 示例 2 参考场地"),
        SampleKind::StepDrawdown => ("四阶梯流量井损试验", "生产井 PW-Step"),
        SampleKind::SlugBouwerRiceHvorslev => ("潜水观测井微水试验", "观测井 MW-Slug1"),
        SampleKind::SlugOscillatoryVanDerKamp => ("高渗透岩溶振荡微水试验（USGS）", "Cocoa C Zone 3 岩溶试验段"),
        SampleKind::LugeonPacker5Stage => ("五阶段岩石压水吕荣试验（Lugeon）", "坝基勘探孔 BH-Rock-01"),
        SampleKind::MultiWellBoundaryInterference => ("多井干扰抽水与镜像边界预测", "河流-断层走廊场地"),
    };
    proj.metadata.name = name.to_owned();
    proj.metadata.site_name = site.to_owned();

    for pt in &mut proj.pumping_tests {
        pt.name = pt
            .name
            .replace("Constant-Rate Pumping Test #1", "恒定流量抽水试验 #1")
            .replace("Leaky Aquifer Test (Hantush-Jacob)", "越流含水层抽水试验 (Hantush-Jacob)")
            .replace("Water-Table Delayed Yield Test", "潜水延迟给水试验")
            .replace("4-Step Drawdown Test", "四阶梯降深井损试验")
            .replace("Multi-Well Boundary Interference Test", "多井干扰与边界叠加试验");
        for an in &mut pt.analyses {
            an.name = an
                .name
                .replace("Theis Curve Match", "Theis 曲线拟合")
                .replace("Cooper-Jacob Straight Line", "Cooper-Jacob 直线法")
                .replace("Theis Recovery", "Theis 停泵恢复法")
                .replace("Hantush-Jacob Leaky Fit", "Hantush-Jacob 越流拟合")
                .replace("Hantush-Bierschenk Step Loss", "Hantush-Bierschenk 井损分析")
                .replace("Neuman / WTAQ Unconfined Fit", "Neuman / WTAQ 潜水拟合");
        }
    }
    for st in &mut proj.slug_tests {
        st.name = st
            .name
            .replace("Slug Test #1 (Falling Head)", "微水试验 #1（注水降头）")
            .replace("Slug Test #1", "微水试验 #1");
        for an in &mut st.analyses {
            an.name = an
                .name
                .replace("van der Kamp Oscillatory Fit", "van der Kamp 振荡拟合");
        }
    }
    for lt in &mut proj.lugeon_tests {
        lt.name = lt
            .name
            .replace("Packer Test Interval", "止水塞压水段");
    }
    for pred in &mut proj.predictions {
        if pred.name == "30-Day Interference Forecast" {
            pred.name = "30天干扰预测".to_owned();
        }
        for (nm, _, _) in &mut pred.target_points {
            if nm == "Planned Well A" {
                *nm = "拟建井 A".to_owned();
            } else if nm == "Property Line B" {
                *nm = "场界控制点 B".to_owned();
            }
        }
    }
}

impl AquiferCraftApp {
    /// Launches cleanly as a blank project (0 wells, 0 tests, no fake sample data).
    pub fn new() -> Self {
        Self {
            engine: AquiferEngine::new_blank(),
            active_tab: WorkspaceTab::Setup,
            theme_mode: ThemeMode::Light,
            lang: Lang::detect(),
            state: UiScratchState::default(),
            show_sidebar: true,
            show_schematic: true,
            ribbon_collapsed: false,
            show_help_modal: false,
            allow_close: false,
            has_open_project: false,
            cross_section_modal: CrossSectionModalState::default(),
            pending_action: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_dialog: None,
            #[cfg(not(target_arch = "wasm32"))]
            pending_multi_dialog: None,
            #[cfg(not(target_arch = "wasm32"))]
            current_file_path: None,
            #[cfg(not(target_arch = "wasm32"))]
            recent_files: load_recent_files(),
            #[cfg(target_arch = "wasm32")]
            recent_files: Vec::new(),
            last_sidebar_width: 0.0,
            fonts_configured: false,
        }
    }

    pub fn request_new_project(&mut self) {
        if self.engine.is_dirty {
            self.pending_action = Some(PendingProjectAction::NewProject);
        } else {
            self.reset_to_new_project();
        }
    }

    pub fn request_load_sample(&mut self, sk: SampleKind) {
        if self.engine.is_dirty {
            self.pending_action = Some(PendingProjectAction::LoadSample(sk));
        } else {
            self.execute_load_sample(sk);
        }
    }

    pub fn execute_load_sample(&mut self, sk: SampleKind) {
        let res = self.engine.dispatch(EngineCommand::LoadSample(sk));
        if self.lang == Lang::Zh {
            localize_sample_project_zh(sk, &mut self.engine.project);
        }
        self.engine.mark_saved();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.current_file_path = None;
        }
        self.state.status_banner = res.message;
        self.has_open_project = true;
        self.cross_section_modal.open = false;
        self.active_tab = match sk {
            SampleKind::SlugBouwerRiceHvorslev
            | SampleKind::SlugOscillatoryVanDerKamp
            | SampleKind::LugeonPacker5Stage => WorkspaceTab::SlugLugeon,
            SampleKind::MultiWellBoundaryInterference => WorkspaceTab::SitePlan,
            _ => WorkspaceTab::Analysis,
        };
    }

    /// Creates a truly blank project and resets all transient UI state so zero old data leaks in.
    pub fn reset_to_new_project(&mut self) {
        let lang = self.lang;
        let _ = self.engine.dispatch(EngineCommand::NewProject);
        self.engine.mark_saved();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.current_file_path = None;
        }
        self.state = UiScratchState::default();
        self.has_open_project = true;
        self.state.status_banner = tr(
            lang,
            "Created blank project (0 wells, 0 tests).",
            "已新建空白工程（0 口井，0 项试验）。",
        )
        .to_owned();
        self.cross_section_modal.open = false;
        self.pending_action = None;
        self.active_tab = WorkspaceTab::Setup;
    }

    fn ensure_fonts(&mut self, ctx: &Context) {
        if self.fonts_configured {
            return;
        }
        self.fonts_configured = true;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut defs = egui::FontDefinitions::default();
            let mut any_loaded = false;

            // 1. Primary modern UI Sans-Serif (replaces default Ubuntu-Light at index 0)
            let sans_candidates = [
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\NotoSans-Regular.ttf",
                "/System/Library/Fonts/SFNS.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            ];
            for path in sans_candidates {
                if let Ok(bytes) = std::fs::read(path) {
                    defs.font_data.insert(
                        "ui_sans".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                    );
                    if let Some(fam) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                        fam.insert(0, "ui_sans".to_owned());
                    }
                    any_loaded = true;
                    break;
                }
            }

            // 2. Primary tabular technical Monospace (replaces default Hack at index 0)
            let mono_candidates = [
                r"C:\Windows\Fonts\CascadiaMono.ttf",
                r"C:\Windows\Fonts\consola.ttf",
                "/System/Library/Fonts/SFNSMono.ttf",
                "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf",
            ];
            for path in mono_candidates {
                if let Ok(bytes) = std::fs::read(path) {
                    defs.font_data.insert(
                        "ui_mono".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                    );
                    if let Some(fam) = defs.families.get_mut(&egui::FontFamily::Monospace) {
                        fam.insert(0, "ui_mono".to_owned());
                    }
                    any_loaded = true;
                    break;
                }
            }

            // 3. Crisp CJK UI Fallback inserted ahead of legacy fallback fonts
            let cjk_candidates = [
                r"C:\Windows\Fonts\msyh.ttc",
                r"C:\Windows\Fonts\NotoSansSC-VF.ttf",
                r"C:\Windows\Fonts\simhei.ttf",
                "/System/Library/Fonts/PingFang.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            ];
            for path in cjk_candidates {
                if let Ok(bytes) = std::fs::read(path) {
                    defs.font_data.insert(
                        "cjk_ui".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                    );
                    if let Some(fam) = defs.families.get_mut(&egui::FontFamily::Proportional) {
                        let pos = usize::from(fam.first().is_some_and(|n| n == "ui_sans"));
                        fam.insert(pos, "cjk_ui".to_owned());
                    }
                    if let Some(fam) = defs.families.get_mut(&egui::FontFamily::Monospace) {
                        let pos = usize::from(fam.first().is_some_and(|n| n == "ui_mono"));
                        fam.insert(pos, "cjk_ui".to_owned());
                    }
                    any_loaded = true;
                    break;
                }
            }

            if any_loaded {
                ctx.set_fonts(defs);
            }
        }
    }

    pub fn update_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.ensure_fonts(&ctx);
        let theme = ThemeTokens::from_mode(self.theme_mode);
        apply_theme(&ctx, &theme);

        let lang = self.lang;
        let mut trigger_open_project = false;
        let mut trigger_open_recent: Option<String> = None;
        let mut trigger_save_project = false;
        let mut trigger_save_project_as = false;
        let mut save_then_action: Option<PendingProjectAction> = None;
        let mut trigger_import_file = false;
        let mut trigger_batch_import_csvs = false;
        let mut trigger_pick_logo = false;
        let mut import_target = ImportTarget::AutoOrSeries;
        let mut trigger_save_pdf = false;
        let mut trigger_save_html = false;
        let mut trigger_save_md = false;
        let mut trigger_save_svg = false;
        let mut trigger_save_csv = false;
        let mut trigger_save_discharge_csv = false;
        let mut trigger_save_residuals_csv = false;
        let mut trigger_save_forecast_csv = false;

        // Auto-promote when external/test code populates the engine directly without calling reset_to_new_project
        if !self.has_open_project
            && (!self.engine.project.wells.is_empty()
                || !self.engine.project.pumping_tests.is_empty()
                || !self.engine.project.slug_tests.is_empty()
                || !self.engine.project.lugeon_tests.is_empty())
        {
            self.has_open_project = true;
        }

        // OS window close guard (intercepts Alt+F4 / taskbar Close when dirty)
        if ctx.input(|i| i.viewport().close_requested()) && self.engine.is_dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending_action = Some(PendingProjectAction::CloseWindow);
        }

        // Cross-platform Desktop Engineering Keyboard Shortcuts (Ctrl/Cmd+Z/Y/N/O/S/Shift+S/F/1..7, F1/Esc)
        ctx.input(|i| {
            if i.key_pressed(Key::F1) {
                self.show_help_modal = !self.show_help_modal;
            }
            if i.key_pressed(Key::Escape) && self.show_help_modal {
                self.show_help_modal = false;
            }
            if i.modifiers.command || i.modifiers.ctrl {
                if i.key_pressed(Key::Z) && i.modifiers.shift {
                    let res = self.engine.dispatch(EngineCommand::Redo);
                    if res.ok {
                        self.state.status_banner = res.message;
                    }
                } else if i.key_pressed(Key::Z) {
                    let res = self.engine.dispatch(EngineCommand::Undo);
                    if res.ok {
                        self.state.status_banner = res.message;
                    }
                } else if i.key_pressed(Key::Y) {
                    let res = self.engine.dispatch(EngineCommand::Redo);
                    if res.ok {
                        self.state.status_banner = res.message;
                    }
                } else if i.key_pressed(Key::N) {
                    self.request_new_project();
                } else if i.key_pressed(Key::O) {
                    trigger_open_project = true;
                } else if i.key_pressed(Key::S) && i.modifiers.shift {
                    trigger_save_project_as = true;
                } else if i.key_pressed(Key::S) {
                    trigger_save_project = true;
                } else if i.key_pressed(Key::F) {
                    let ti = self.engine.active_pumping_test;
                    let ai = self.engine.active_pumping_analysis;
                    let res = self.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
                        test_idx: ti,
                        analysis_idx: ai,
                        auto_fit: true,
                    });
                    self.state.status_banner = res.message;
                } else if i.key_pressed(Key::Num1) {
                    self.active_tab = WorkspaceTab::Setup;
                } else if i.key_pressed(Key::Num2) {
                    self.active_tab = WorkspaceTab::Discharge;
                } else if i.key_pressed(Key::Num3) {
                    self.active_tab = WorkspaceTab::WaterLevels;
                } else if i.key_pressed(Key::Num4) {
                    self.active_tab = WorkspaceTab::Analysis;
                } else if i.key_pressed(Key::Num5) {
                    self.active_tab = WorkspaceTab::SlugLugeon;
                } else if i.key_pressed(Key::Num6) {
                    self.active_tab = WorkspaceTab::SitePlan;
                } else if i.key_pressed(Key::Num7) {
                    self.active_tab = WorkspaceTab::Reports;
                }
            }
        });

        // 1. Unified 3-Band CAE Desktop Header (Design 1 exact top architecture, zero multi-panel clipping):
        //    Band 1: Brand `AquiferCraft` left | Unit Preset, Lang, Theme, Export PDF right
        //    Band 2: Dedicated Docked Workspace Tabs [1..7] with 2.5px cobalt top accent bar
        //    Band 3: Spacious 46px Ribbon Icon Toolstrip (stacked icon + label) & Segmented Plot Mode Strip
        Panel::top("top_chrome")
            .frame(
                Frame::new()
                    .fill(theme.bg_header_top)
                    .inner_margin(Margin::ZERO)
                    .stroke(Stroke::new(1.0, theme.border)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // Band 1: Frameless Draggable Header (`AquiferCraft` + Utility Controls + Window Buttons)
                let band1_resp = Frame::new()
                    .fill(theme.bg_header_top)
                    .inner_margin(Margin {
                        left: 12,
                        right: 6,
                        top: 5,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let proj_open = self.has_open_project;
                        let can_u = self.engine.can_undo();
                        let can_r = self.engine.can_redo();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;

                            let (logo_r, logo_resp) =
                                ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                            if logo_resp.clicked() && proj_open {
                                self.show_sidebar = !self.show_sidebar;
                            }
                            let p = ui.painter();
                            p.rect_filled(logo_r, 5.0, theme.accent);
                            let y1 = logo_r.center().y - 2.3;
                            let y2 = logo_r.center().y + 2.6;
                            for yc in [y1, y2] {
                                p.line_segment(
                                    [
                                        Pos2::new(logo_r.left() + 4.0, yc),
                                        Pos2::new(logo_r.center().x, yc - 1.7),
                                    ],
                                    Stroke::new(1.5, Color32::WHITE),
                                );
                                p.line_segment(
                                    [
                                        Pos2::new(logo_r.center().x, yc - 1.7),
                                        Pos2::new(logo_r.right() - 4.0, yc + 0.6),
                                    ],
                                    Stroke::new(1.5, Color32::WHITE),
                                );
                            }

                            ui.label(
                                RichText::new("AquiferCraft")
                                    .size(14.0)
                                    .strong()
                                    .color(theme.text_primary),
                            );

                            // QAT divider + permanent global Quick Access Toolbar (all 7 tabs)
                            let (qs, _) = ui.allocate_exact_size(Vec2::new(8.0, 16.0), Sense::hover());
                            ui.painter().line_segment(
                                [Pos2::new(qs.center().x, qs.top()), Pos2::new(qs.center().x, qs.bottom())],
                                Stroke::new(1.0, theme.border),
                            );

                            if qat_icon_btn(ui, &theme, ToolIcon::NewDoc, true)
                                .on_hover_text(tr(lang, "New blank project (Ctrl+N)", "新建空白工程 (Ctrl+N)"))
                                .clicked()
                            {
                                self.request_new_project();
                            }
                            let qat_open = qat_icon_btn(ui, &theme, ToolIcon::OpenFolder, true)
                                .on_hover_text(tr(
                                    lang,
                                    "Open .aqc project (Ctrl+O · Right-click for recent)",
                                    "打开 .aqc 工程 (Ctrl+O · 右键打开最近工程)",
                                ));
                            if qat_open.clicked() {
                                trigger_open_project = true;
                            }
                            qat_open.context_menu(|ui| {
                                ui.label(
                                    RichText::new(tr(lang, "Recent Projects", "最近打开的工程"))
                                        .size(10.6)
                                        .strong()
                                        .color(theme.text_muted),
                                );
                                ui.separator();
                                if self.recent_files.is_empty() {
                                    ui.label(
                                        RichText::new(tr(lang, "No recent projects yet", "暂无最近工程记录"))
                                            .size(11.0)
                                            .color(theme.text_muted),
                                    );
                                } else {
                                    for rf in &self.recent_files {
                                        let short = std::path::Path::new(rf)
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or(rf.as_str());
                                        if ui.button(short).on_hover_text(rf).clicked() {
                                            trigger_open_recent = Some(rf.clone());
                                            ui.close();
                                        }
                                    }
                                }
                            });
                            let qat_save = qat_icon_btn(ui, &theme, ToolIcon::SaveDisk, proj_open)
                                .on_hover_text(tr(
                                    lang,
                                    "Save project (Ctrl+S · Right-click for Save As)",
                                    "保存工程 (Ctrl+S · 右键另存为)",
                                ));
                            if proj_open {
                                if qat_save.clicked() {
                                    trigger_save_project = true;
                                } else if qat_save.secondary_clicked() {
                                    trigger_save_project_as = true;
                                }
                            }
                            let (qs2, _) = ui.allocate_exact_size(Vec2::new(6.0, 14.0), Sense::hover());
                            ui.painter().line_segment(
                                [Pos2::new(qs2.center().x, qs2.top()), Pos2::new(qs2.center().x, qs2.bottom())],
                                Stroke::new(1.0, theme.border_subtle),
                            );
                            if qat_icon_btn(ui, &theme, ToolIcon::Undo, can_u)
                                .on_hover_text(tr(lang, "Undo (Ctrl+Z)", "撤销 (Ctrl+Z)"))
                                .clicked()
                            {
                                let res = self.engine.dispatch(EngineCommand::Undo);
                                if res.ok {
                                    self.state.status_banner = res.message;
                                }
                            }
                            if qat_icon_btn(ui, &theme, ToolIcon::Redo, can_r)
                                .on_hover_text(tr(lang, "Redo (Ctrl+Y)", "重做 (Ctrl+Y)"))
                                .clicked()
                            {
                                let res = self.engine.dispatch(EngineCommand::Redo);
                                if res.ok {
                                    self.state.status_banner = res.message;
                                }
                            }

                            // Project Breadcrumb + Dirty Marker + Source Pill
                            let proj_title = if !self.has_open_project {
                                tr(lang, "Start Hub", "起始页").to_owned()
                            } else {
                                self.engine
                                    .active_sample
                                    .map(|sk| {
                                        if lang == Lang::Zh {
                                            sk.title_zh().to_owned()
                                        } else {
                                            sk.title_en().to_owned()
                                        }
                                    })
                                    .unwrap_or_else(|| {
                                        let n = self.engine.project.metadata.name.trim();
                                        if n.is_empty() {
                                            tr(lang, "Untitled Blank Project", "未命名空白工程").to_owned()
                                        } else {
                                            n.to_owned()
                                        }
                                    })
                            };
                            let dirty_mark = if self.has_open_project && self.engine.is_dirty { " *" } else { "" };
                            ui.label(RichText::new("/").size(12.5).color(theme.border));
                            ui.label(
                                RichText::new(format!("{}{dirty_mark}", clip_label(&proj_title, 72)))
                                    .size(12.0)
                                    .color(theme.text_primary),
                            )
                            .on_hover_text(proj_title);
                            let badge_txt = if !self.has_open_project {
                                tr(lang, "Home", "未打开")
                            } else if self.engine.project.wells.is_empty()
                                && self.engine.project.pumping_tests.is_empty()
                                && self.engine.project.slug_tests.is_empty()
                                && self.engine.project.lugeon_tests.is_empty()
                            {
                                tr(lang, "Blank", "空白")
                            } else if self.engine.active_sample.is_some() {
                                tr(lang, "Sample", "示例")
                            } else {
                                tr(lang, "Project", "工程")
                            };
                            let (br, _) = ui.allocate_exact_size(
                                Vec2::new(if lang == Lang::Zh { 40.0 } else { 48.0 }, 17.0),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(br, 3.0, theme.accent_soft);
                            ui.painter().text(
                                br.center(),
                                Align2::CENTER_CENTER,
                                badge_txt,
                                FontId::proportional(9.8),
                                theme.accent,
                            );

                            // Unified borderless right utility chrome + window buttons
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;

                                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                let draw_win_btn = |ui: &mut Ui, kind: u8, tip: &str| {
                                    let (wr, wresp) = ui.allocate_exact_size(Vec2::new(30.0, 24.0), Sense::click());
                                    if ui.is_rect_visible(wr) {
                                        let bg = if wresp.hovered() {
                                            if kind == 2 {
                                                Color32::from_rgb(220, 38, 38)
                                            } else {
                                                theme.bg_hover
                                            }
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let fg = if wresp.hovered() && kind == 2 {
                                            Color32::WHITE
                                        } else {
                                            theme.text_primary
                                        };
                                        ui.painter().rect_filled(wr, 4.0, bg);
                                        let c = wr.center();
                                        let st = Stroke::new(1.25, fg);
                                        match kind {
                                            0 => {
                                                ui.painter().line_segment(
                                                    [Pos2::new(c.x - 4.5, c.y + 1.0), Pos2::new(c.x + 4.5, c.y + 1.0)],
                                                    st,
                                                );
                                            }
                                            1 => {
                                                if is_max {
                                                    let b = Rect::from_center_size(c + Vec2::new(1.5, -1.5), Vec2::splat(7.5));
                                                    ui.painter().rect_stroke(b, 0.5, st, egui::StrokeKind::Inside);
                                                    let f = Rect::from_center_size(c + Vec2::new(-1.0, 1.0), Vec2::splat(7.5));
                                                    ui.painter().rect_filled(f, 0.5, if wresp.hovered() { theme.bg_hover } else { theme.bg_header_top });
                                                    ui.painter().rect_stroke(f, 0.5, st, egui::StrokeKind::Inside);
                                                } else {
                                                    let sq = Rect::from_center_size(c, Vec2::splat(8.5));
                                                    ui.painter().rect_stroke(sq, 0.5, st, egui::StrokeKind::Inside);
                                                }
                                            }
                                            _ => {
                                                ui.painter().line_segment(
                                                    [Pos2::new(c.x - 4.0, c.y - 4.0), Pos2::new(c.x + 4.0, c.y + 4.0)],
                                                    st,
                                                );
                                                ui.painter().line_segment(
                                                    [Pos2::new(c.x + 4.0, c.y - 4.0), Pos2::new(c.x - 4.0, c.y + 4.0)],
                                                    st,
                                                );
                                            }
                                        }
                                    }
                                    wresp.on_hover_text(tip)
                                };

                                if draw_win_btn(ui, 2, tr(lang, "Close", "关闭")).clicked() {
                                    if self.engine.is_dirty {
                                        self.pending_action = Some(PendingProjectAction::CloseWindow);
                                    } else {
                                        self.allow_close = true;
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                                if draw_win_btn(
                                    ui,
                                    1,
                                    if is_max { tr(lang, "Restore", "向下还原") } else { tr(lang, "Maximize", "最大化") },
                                )
                                .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                                }
                                if draw_win_btn(ui, 0, tr(lang, "Minimize", "最小化")).clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                                }

                                let (vsep, _) = ui.allocate_exact_size(Vec2::new(6.0, 16.0), Sense::hover());
                                ui.painter().line_segment(
                                    [Pos2::new(vsep.center().x, vsep.top()), Pos2::new(vsep.center().x, vsep.bottom())],
                                    Stroke::new(1.0, theme.border),
                                );

                                let th_icon = match self.theme_mode {
                                    ThemeMode::Light => ToolIcon::Moon,
                                    ThemeMode::Dark => ToolIcon::Sun,
                                };
                                if band1_ghost_btn(ui, &theme, Some(th_icon), "")
                                    .on_hover_text(tr(lang, "Toggle Light / Dark Theme", "切换明暗主题"))
                                    .clicked()
                                {
                                    self.theme_mode = match self.theme_mode {
                                        ThemeMode::Light => ThemeMode::Dark,
                                        ThemeMode::Dark => ThemeMode::Light,
                                    };
                                }

                                if band1_ghost_btn(ui, &theme, None, "?")
                                    .on_hover_text(tr(lang, "Help, Shortcuts & About (F1)", "帮助、快捷键与关于 (F1)"))
                                    .clicked()
                                {
                                    self.show_help_modal = !self.show_help_modal;
                                }

                                let lang_lbl = if self.lang == Lang::Zh { "中文/EN" } else { "EN/中文" };
                                if band1_ghost_btn(ui, &theme, None, lang_lbl).clicked() {
                                    self.lang = match self.lang {
                                        Lang::Zh => Lang::En,
                                        Lang::En => Lang::Zh,
                                    };
                                    if !self.engine.is_dirty
                                        && let Some(sk) = self.engine.active_sample
                                    {
                                        let tab = self.active_tab;
                                        self.execute_load_sample(sk);
                                        self.active_tab = tab;
                                    }
                                }

                                // Full Global Unit Settings Popover (replaces 38%-width Setup card!)
                                let u_cur = self.engine.project.units.clone();
                                let sys_prefix = if u_cur.dimensions == LengthUnit::Foot {
                                    tr(lang, "US", "英制")
                                } else if u_cur.time == TimeUnit::Second
                                    && u_cur.transmissivity == TransmissivityUnit::M2PerSecond
                                {
                                    "SI"
                                } else if u_cur.time == TimeUnit::Minute
                                    && u_cur.transmissivity == TransmissivityUnit::M2PerDay
                                {
                                    tr(lang, "Metric", "公制")
                                } else {
                                    tr(lang, "Units", "单位")
                                };
                                let unit_badge = format!(
                                    "{sys_prefix}: {}, {}, {} ▾",
                                    u_cur.dimensions, u_cur.time, u_cur.transmissivity
                                );
                                let u_btn = band1_ghost_btn(ui, &theme, Some(ToolIcon::SettingsSliders), &unit_badge)
                                    .on_hover_text(tr(lang, "Configure global unit system & conversions", "配置全局工程单位系统与自动换算"));
                                egui::Popup::menu(&u_btn).show(|ui| {
                                    ui.set_min_width(308.0);
                                    ui.label(
                                        RichText::new(tr(lang, "Global Unit System", "全局单位系统设置"))
                                            .size(11.6)
                                            .strong()
                                            .color(theme.text_primary),
                                    );
                                    ui.add_space(3.0);
                                    accent_checkbox(
                                        ui,
                                        &theme,
                                        &mut self.state.convert_units_existing,
                                        tr(lang, "Auto-convert existing values", "切换单位时自动等值换算"),
                                    );
                                    ui.add_space(4.0);
                                    let is_us = self.engine.project.units.dimensions == LengthUnit::Foot;
                                    let is_si = self.engine.project.units.time == TimeUnit::Second
                                        && self.engine.project.units.transmissivity == TransmissivityUnit::M2PerSecond;
                                    let mut preset_sel: u8 = if is_us { 2 } else if is_si { 1 } else { 0 };
                                    let preset_items = [
                                        (0u8, tr(lang, "Metric", "公制 (m/d)")),
                                        (1u8, tr(lang, "Strict SI", "国际 SI")),
                                        (2u8, tr(lang, "US Field", "英制 (ft)")),
                                    ];
                                    if segmented_mode_strip(ui, &theme, &mut preset_sel, &preset_items) {
                                        let target = match preset_sel {
                                            1 => UnitPreset::MetricSi,
                                            2 => UnitPreset::UsCustomary,
                                            _ => UnitPreset::MetricHydroDay,
                                        };
                                        self.engine.dispatch(EngineCommand::SetUnits {
                                            units: UnitConfig::from_preset(target),
                                            convert_existing: self.state.convert_units_existing,
                                        });
                                    }
                                    ui.separator();
                                    let mut u = self.engine.project.units.clone();
                                    let mut changed = false;
                                    Grid::new("band1_unit_grid")
                                        .num_columns(4)
                                        .spacing([8.0, 5.0])
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(tr(lang, "Coord", "井径/坐标")).size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_dim").width(76.0).selected_text(u.dimensions.symbol()).show_ui(ui, |ui| {
                                                for &item in LengthUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.dimensions, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.label(RichText::new(tr(lang, "Drawdown", "降深")).size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_dd").width(76.0).selected_text(u.drawdown.symbol()).show_ui(ui, |ui| {
                                                for &item in LengthUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.drawdown, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.end_row();
                                            ui.label(RichText::new(tr(lang, "Time", "时间")).size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_t").width(76.0).selected_text(u.time.symbol()).show_ui(ui, |ui| {
                                                for &item in TimeUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.time, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.label(RichText::new(tr(lang, "Flow Q", "流量 Q")).size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_q").width(76.0).selected_text(u.discharge.symbol()).show_ui(ui, |ui| {
                                                for &item in FlowUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.discharge, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.end_row();
                                            ui.label(RichText::new("T").size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_tr").width(76.0).selected_text(u.transmissivity.symbol()).show_ui(ui, |ui| {
                                                for &item in TransmissivityUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.transmissivity, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.label(RichText::new("K").size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_k").width(76.0).selected_text(u.conductivity.symbol()).show_ui(ui, |ui| {
                                                for &item in ConductivityUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.conductivity, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.end_row();
                                            ui.label(RichText::new(tr(lang, "Pressure", "压力")).size(10.8));
                                            egui::ComboBox::from_id_salt("b1_u_p").width(76.0).selected_text(u.pressure.symbol()).show_ui(ui, |ui| {
                                                for &item in PressureUnit::ALL {
                                                    changed |= ui.selectable_value(&mut u.pressure, item, item.symbol()).changed();
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    if changed {
                                        self.engine.dispatch(EngineCommand::SetUnits {
                                            units: u,
                                            convert_existing: self.state.convert_units_existing,
                                        });
                                    }
                                });
                            });
                        });
                    });

                // Subtle hairline separating Band 1 (QAT/Title) and Band 2 (Workflow Tabs)
                let (b1_sep, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(100.0), 1.0), Sense::hover());
                ui.painter().rect_filled(b1_sep, 0.0, theme.border_subtle);

                // Make empty center of Band 1 draggable & double-click to maximize/restore
                let drag_zone = Rect::from_min_max(
                    Pos2::new(band1_resp.response.rect.left() + 310.0, band1_resp.response.rect.top()),
                    Pos2::new((band1_resp.response.rect.right() - 390.0).max(band1_resp.response.rect.left() + 330.0), band1_resp.response.rect.bottom()),
                );
                let title_drag = ui.interact(drag_zone, ui.scope_id().with("frameless_title_drag"), Sense::click_and_drag());
                if title_drag.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if title_drag.double_clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }

                // Band 2: Unnumbered RustGIS Workflow Tabs (30px, active tab merges into Band 3)
                let has_pumping = !self.engine.project.pumping_tests.is_empty();
                let has_slug_or_lu = !self.engine.project.slug_tests.is_empty()
                    || !self.engine.project.lugeon_tests.is_empty();
                let has_wells = !self.engine.project.wells.is_empty();
                let has_any_test = has_pumping || has_slug_or_lu;
                Frame::new()
                    .fill(theme.bg_header_top)
                    .inner_margin(Margin {
                        left: 10,
                        right: 10,
                        top: 2,
                        bottom: 0,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if self.has_open_project && !self.show_sidebar {
                                if qat_icon_btn(ui, &theme, ToolIcon::SidebarToggle, true)
                                    .on_hover_text(tr(lang, "Show Explorer sidebar", "展开工程资源管理器"))
                                    .clicked()
                                {
                                    self.show_sidebar = true;
                                }
                                ui.add_space(4.0);
                            }
                            let tabs = [
                                (WorkspaceTab::Setup, tr(lang, "Project & Wells", "工程与井群"), false),
                                (WorkspaceTab::Discharge, tr(lang, "Discharge", "流量阶段"), !has_pumping),
                                (WorkspaceTab::WaterLevels, tr(lang, "Water Levels", "水位预处理"), !has_pumping),
                                (WorkspaceTab::Analysis, tr(lang, "Pumping Analysis", "抽水解析"), !has_pumping),
                                (WorkspaceTab::SlugLugeon, tr(lang, "Slug & Lugeon", "微水与压水"), !has_slug_or_lu),
                                (WorkspaceTab::SitePlan, tr(lang, "Site Plan GIS", "场地平面 GIS"), !has_wells),
                                (WorkspaceTab::Reports, tr(lang, "Reports", "成果报告"), !has_any_test),
                            ];
                            for (tab, label, is_empty) in tabs {
                                let is_sel = self.has_open_project && self.active_tab == tab;
                                if docked_tab(ui, &theme, label, is_sel, is_empty).clicked() {
                                    self.active_tab = tab;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.has_open_project {
                                    let (ch_ic, ch_lbl) = if self.ribbon_collapsed {
                                        (ToolIcon::ChevronDown, tr(lang, "Expand Ribbon", "展开功能区"))
                                    } else {
                                        (ToolIcon::ChevronUp, tr(lang, "Collapse Ribbon", "收起功能区"))
                                    };
                                    if band1_ghost_btn(ui, &theme, Some(ch_ic), ch_lbl).clicked() {
                                        self.ribbon_collapsed = !self.ribbon_collapsed;
                                    }
                                }
                            });
                        });
                    });

                // Subtle bottom hairline under tab bar when Ribbon is hidden/collapsed
                if !self.has_open_project || self.ribbon_collapsed {
                    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(100.0), 1.0), Sense::hover());
                    ui.painter().rect_filled(sep_r, 0.0, theme.border);
                }

                // Band 3: Uniform 52px All-Large RustGIS Grouped Ribbon (hidden on empty Start Hub)
                if self.has_open_project && !self.ribbon_collapsed {
                    Frame::new()
                        .fill(theme.bg_toolstrip)
                        .inner_margin(Margin {
                            left: 10,
                            right: 10,
                            top: 6,
                            bottom: 5,
                        })
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(68.0);
                            ScrollArea::horizontal()
                                .id_salt("rustgis_ribbon_hscroll")
                                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                                .show(ui, |ui| {
                                    ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        let proj_open = self.has_open_project;

                                        match self.active_tab {
                                            WorkspaceTab::Setup => {
                                                ribbon_group(ui, &theme, tr(lang, "Project & Samples", "工程与示例"), |ui| {
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::SampleGrid, tr(lang, "Samples", "示例工程"), true, |ui| {
                                                        ui.set_min_width(270.0);
                                                        ui.label(
                                                            RichText::new(tr(lang, "Built-In Sample Projects (8)", "内置水文地质示例工程（8 套）"))
                                                                .size(10.6)
                                                                .strong()
                                                                .color(theme.text_muted),
                                                        );
                                                        ui.separator();
                                                        for (idx, &sk) in SampleKind::ALL.iter().enumerate() {
                                                            if idx == 4 {
                                                                ui.separator();
                                                            }
                                                            let label = if lang == Lang::Zh { sk.title_zh() } else { sk.title_en() };
                                                            if ui.selectable_label(self.engine.active_sample == Some(sk), label).clicked() {
                                                                self.request_load_sample(sk);
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::NewDoc, tr(lang, "New Blank", "新建空白"), false, false, true).clicked() {
                                                        self.request_new_project();
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::OpenFolder, tr(lang, "Open .aqc", "打开 .aqc"), false, false, true).clicked() {
                                                        trigger_open_project = true;
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Wells & Boundaries", "井群与边界"), |ui| {
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::WellPump, tr(lang, "Add Well", "添加水井"), proj_open, |ui| {
                                                        ui.set_min_width(178.0);
                                                        let roles = [
                                                            (WellRole::Pumping, tr(lang, "Pumping Well (PW)", "抽水井 (PW)")),
                                                            (WellRole::Observation, tr(lang, "Observation Well (MW)", "观测井 (MW)")),
                                                            (WellRole::Piezometer, tr(lang, "Piezometer (PZ)", "测压管 (PZ)")),
                                                            (WellRole::SlugWell, tr(lang, "Slug Well (SW)", "微水井 (SW)")),
                                                            (WellRole::PackerBorehole, tr(lang, "Packer Borehole (BH)", "压水孔 (BH)")),
                                                        ];
                                                        for (role, lbl) in roles {
                                                            if ui.button(lbl).clicked() {
                                                                let n = self.engine.project.wells.len() + 1;
                                                                let (prefix, x_m, rc, rw) = match role {
                                                                    WellRole::Pumping => ("PW", 0.0, 0.15, 0.20),
                                                                    WellRole::Observation => ("MW", (n as f64 - 1.0) * 25.0, 0.05, 0.08),
                                                                    WellRole::Piezometer => ("PZ", (n as f64 - 1.0) * 20.0, 0.03, 0.05),
                                                                    WellRole::SlugWell => ("SW", (n as f64 - 1.0) * 15.0, 0.05, 0.08),
                                                                    WellRole::PackerBorehole => ("BH", (n as f64 - 1.0) * 15.0, 0.04, 0.05),
                                                                };
                                                                let swl = self.engine.project.wells.first().map(|w| w.static_water_depth_m).unwrap_or(5.0);
                                                                let aq_top = self.engine.project.wells.first().map(|w| w.aquifer_top_depth_m).unwrap_or(10.0);
                                                                let aq_b = self.engine.project.wells.first().map(|w| w.aquifer_thickness_m).unwrap_or(20.0);
                                                                let res = self.engine.dispatch(EngineCommand::AddWell(Well {
                                                                    id: format!("{}_{n}", prefix.to_lowercase()),
                                                                    name: format!("{prefix}-{n}"),
                                                                    role,
                                                                    x_m,
                                                                    y_m: 0.0,
                                                                    ground_elevation_m: 100.0,
                                                                    casing_radius_m: rc,
                                                                    borehole_radius_m: rw,
                                                                    screen_top_depth_m: aq_top,
                                                                    screen_bottom_depth_m: aq_top + aq_b,
                                                                    static_water_depth_m: swl,
                                                                    aquifer_top_depth_m: aq_top,
                                                                    aquifer_thickness_m: aq_b,
                                                                }));
                                                                self.state.status_banner = res.message;
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::BoundaryLine, tr(lang, "Boundary", "添加边界"), proj_open, |ui| {
                                                        ui.set_min_width(188.0);
                                                        if ui.button(tr(lang, "No-Flow Barrier", "隔水边界 (Barrier)")).clicked() {
                                                            let n = self.engine.project.boundaries.len() + 1;
                                                            let res = self.engine.dispatch(EngineCommand::AddBoundary(
                                                                aquifer_math::pumping::LinearBoundary2D {
                                                                    name: format!("Barrier {n}"),
                                                                    kind: aquifer_math::pumping::LinearBoundaryKind::BarrierNoFlow,
                                                                    x1_m: -100.0, y1_m: -120.0, x2_m: -100.0, y2_m: 120.0,
                                                                },
                                                            ));
                                                            self.state.status_banner = res.message;
                                                            ui.close();
                                                        }
                                                        if ui.button(tr(lang, "Constant-Head Recharge", "定水头补给边界 (River)")).clicked() {
                                                            let n = self.engine.project.boundaries.len() + 1;
                                                            let res = self.engine.dispatch(EngineCommand::AddBoundary(
                                                                aquifer_math::pumping::LinearBoundary2D {
                                                                    name: format!("Recharge {n}"),
                                                                    kind: aquifer_math::pumping::LinearBoundaryKind::RechargeConstantHead,
                                                                    x1_m: 100.0, y1_m: -120.0, x2_m: 100.0, y2_m: 120.0,
                                                                },
                                                            ));
                                                            self.state.status_banner = res.message;
                                                            ui.close();
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Import Wells", "导入井位"), false, false, proj_open)
                                                        .on_hover_text(tr(lang, "Import well coordinates & CAD boundaries (CSV / DXF / XLSX)", "导入井位坐标与 CAD 边界 (CSV / DXF / XLSX)"))
                                                        .clicked()
                                                    {
                                                        trigger_import_file = true;
                                                        import_target = ImportTarget::WellsDxfCsv;
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Cross-Section", "视图"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::SectionExpand, tr(lang, "Section", "剖面大图"), false, false, proj_open)
                                                        .on_hover_text(tr(lang, "Open enlarged CAD borehole & stratigraphy cross-section", "放大查看钻孔柱状与含水层剖面大图"))
                                                        .clicked()
                                                    {
                                                        self.cross_section_modal.open = true;
                                                    }
                                                });
                                            }
                                            WorkspaceTab::Discharge => {
                                                let has_pt = self.engine.project.pumping_tests.get(self.engine.active_pumping_test).is_some();
                                                ribbon_group(ui, &theme, tr(lang, "Pumping Test", "抽水试验"), |ui| {
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::StepBars, tr(lang, "New Test", "新建试验"), true, |ui| {
                                                        ui.set_min_width(250.0);
                                                        if ui.button(tr(lang, "Blank Confined Pumping Test (Empty)", "空白承压抽水试验（待录入数据）")).clicked() {
                                                            let pw = pick_well_for_role(&self.engine.project.wells, &[WellRole::Pumping], "pw1");
                                                            let n = self.engine.project.pumping_tests.len() + 1;
                                                            let res = self.engine.dispatch(EngineCommand::AddBlankPumpingTest {
                                                                name: format!("Pumping Test {n}"),
                                                                pumping_well_id: Some(pw),
                                                                aquifer_kind: AquiferKind::Confined,
                                                                aquifer_thickness_m: 20.0,
                                                            });
                                                            self.has_open_project = true;
                                                            self.state.status_banner = res.message;
                                                            ui.close();
                                                        }
                                                        ui.separator();
                                                        for &preset in PumpingTestPreset::ALL {
                                                            let lbl = if lang == Lang::Zh { preset.label_zh() } else { preset.label_en() };
                                                            if ui.button(lbl).clicked() {
                                                                let res = self.engine.dispatch(EngineCommand::AddPumpingTestPreset { preset, pumping_well_id: None });
                                                                self.has_open_project = true;
                                                                self.state.status_banner = res.message;
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::Plus, tr(lang, "Add Step", "添加阶梯"), false, false, has_pt).clicked() {
                                                        let ti = self.engine.active_pumping_test;
                                                        if let Some(pt) = self.engine.project.pumping_tests.get_mut(ti) {
                                                            let last_t = pt.discharge_schedule.last().map(|s| s.start_time_s).unwrap_or(0.0);
                                                            let last_q = pt.discharge_schedule.last().map(|s| s.rate_m3s).unwrap_or(0.01);
                                                            pt.discharge_schedule.push(aquifer_core::project::DischargeStep {
                                                                start_time_s: last_t + 3600.0,
                                                                rate_m3s: last_q * 1.25,
                                                            });
                                                            if pt.pumping_duration_s <= last_t + 3600.0 {
                                                                pt.pumping_duration_s = last_t + 7200.0;
                                                            }
                                                            self.engine.mark_dirty_and_recompute();
                                                        }
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ResetLoop, tr(lang, "Constant Q", "重置恒流"), false, false, has_pt).clicked() {
                                                        let ti = self.engine.active_pumping_test;
                                                        if let Some(pt) = self.engine.project.pumping_tests.get_mut(ti) {
                                                            let q0 = pt.discharge_schedule.first().map(|s| s.rate_m3s).unwrap_or(0.01);
                                                            pt.discharge_schedule = vec![aquifer_core::project::DischargeStep { start_time_s: 0.0, rate_m3s: q0 }];
                                                            self.engine.mark_dirty_and_recompute();
                                                        }
                                                    }
                                                });
                                                ribbon_group(ui, &theme, tr(lang, "Schedule Data", "流量数据"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Import CSV", "导入流量"), false, false, has_pt).clicked() {
                                                        trigger_import_file = true;
                                                        import_target = ImportTarget::DischargeCsv;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ExportArrow, tr(lang, "Export CSV", "导出流量"), false, false, has_pt).clicked() {
                                                        trigger_save_discharge_csv = true;
                                                    }
                                                });
                                            }
                                            WorkspaceTab::WaterLevels => {
                                                let ti = self.engine.active_pumping_test;
                                                let has_pt = self.engine.project.pumping_tests.get(ti).is_some();
                                                let missing_wells: Vec<(String, String)> = self
                                                    .engine
                                                    .project
                                                    .wells
                                                    .iter()
                                                    .filter(|w| {
                                                        self.engine
                                                            .project
                                                            .pumping_tests
                                                            .get(ti)
                                                            .is_some_and(|p| !p.series.iter().any(|s| s.well_id == w.id))
                                                    })
                                                    .map(|w| (w.id.clone(), w.name.clone()))
                                                    .collect();
                                                let (baro_on, trend_on) = self
                                                    .engine
                                                    .project
                                                    .pumping_tests
                                                    .get(ti)
                                                    .and_then(|pt| pt.series.get(self.state.selected_series_idx))
                                                    .map(|s| (s.apply_barometric, s.apply_trend))
                                                    .unwrap_or((false, false));

                                                ribbon_group(ui, &theme, tr(lang, "Observation Data", "观测序列"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Import WL", "导入水位"), false, false, has_pt)
                                                        .on_hover_text(tr(lang, "Import pumping/recovery logger CSV, XLSX or TXT", "导入单井抽水期或恢复期水位 (CSV / XLSX / TXT)"))
                                                        .clicked()
                                                    {
                                                        trigger_import_file = true;
                                                        import_target = if self.state.water_level_edit_recovery {
                                                            ImportTarget::RecoveryCsv
                                                        } else {
                                                            ImportTarget::AutoOrSeries
                                                        };
                                                    }
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::Plus, tr(lang, "Add Series", "新增序列"), has_pt && !missing_wells.is_empty(), |ui| {
                                                        for (wid, wname) in &missing_wells {
                                                            if ui.button(wname).clicked() {
                                                                let res = self.engine.dispatch(EngineCommand::AddWellSeries { test_idx: ti, well_id: wid.clone() });
                                                                self.state.status_banner = res.message;
                                                                self.state.selected_series_idx = self.engine.project.pumping_tests.get(ti).map(|p| p.series.len().saturating_sub(1)).unwrap_or(0);
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::SampleGrid, tr(lang, "Batch CSV", "批量多井"), false, false, has_pt).clicked() {
                                                        trigger_batch_import_csvs = true;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::SettingsSliders, tr(lang, "Logger Wiz", "日志向导"), false, self.state.logger_wizard.open, has_pt)
                                                        .on_hover_text(tr(lang, "Open Solinst / Diver / HOBO CSV column-mapping wizard", "打开 Solinst / Diver / HOBO 多列日志映射导入向导"))
                                                        .clicked()
                                                    {
                                                        if !self.state.csv_paste_buf.trim().is_empty() {
                                                            self.state.logger_wizard.raw_text = self.state.csv_paste_buf.clone();
                                                        }
                                                        self.state.logger_wizard.to_recovery = self.state.water_level_edit_recovery;
                                                        self.state.logger_wizard.time_unit = self.engine.project.units.time;
                                                        self.state.logger_wizard.level_unit = self.engine.project.units.drawdown;
                                                        self.state.logger_wizard.open = true;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ExportArrow, tr(lang, "Export CSV", "导出 CSV"), false, false, has_pt).clicked() {
                                                        trigger_save_csv = true;
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Corrections & Diagnostics", "校正与诊断"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::BaroGauge, tr(lang, "Barometric", "气压补偿"), false, baro_on, has_pt)
                                                        .on_hover_text(tr(lang, "Toggle barometric compensation (synced with inspector)", "切换气压补偿状态（与左侧检查器实时同步）"))
                                                        .clicked()
                                                    {
                                                        let be = self.engine.project.pumping_tests.get(ti).and_then(|p| p.series.get(self.state.selected_series_idx)).map(|s| s.barometric_efficiency).unwrap_or(0.5);
                                                        self.engine.dispatch(EngineCommand::ToggleBarometric {
                                                            test_idx: ti,
                                                            series_idx: self.state.selected_series_idx,
                                                            enabled: !baro_on,
                                                            efficiency: be,
                                                        });
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::TrendLine, tr(lang, "Linear Trend", "区域趋势"), false, trend_on, has_pt)
                                                        .on_hover_text(tr(lang, "Toggle regional linear trend removal", "切换区域线性趋势校正（与左侧检查器实时同步）"))
                                                        .clicked()
                                                    {
                                                        let slope = self.engine.project.pumping_tests.get(ti).and_then(|p| p.series.get(self.state.selected_series_idx)).map(|s| s.trend_slope_m_per_s).unwrap_or(0.0);
                                                        self.engine.dispatch(EngineCommand::ToggleTrend {
                                                            test_idx: ti,
                                                            series_idx: self.state.selected_series_idx,
                                                            enabled: !trend_on,
                                                            slope_m_per_s: slope,
                                                        });
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::CurveModel, tr(lang, "Baseline", "基线诊断"), false, self.state.levels_view_baseline, has_pt)
                                                        .on_hover_text(tr(lang, "Toggle linear-time baseline diagnostic plot (t <= 0)", "切换线性时间基线诊断图（查看 t ≤ 0 气压与趋势拟合）"))
                                                        .clicked()
                                                    {
                                                        self.state.levels_view_baseline = !self.state.levels_view_baseline;
                                                    }
                                                });
                                            }
                                            WorkspaceTab::Analysis => {
                                                let ti = self.engine.active_pumping_test;
                                                let ai = self.engine.active_pumping_analysis;
                                                let has_active_pt = self.engine.project.pumping_tests.get(ti).is_some();
                                                let has_an = self.engine.active_pumping().is_some();

                                                ribbon_group(ui, &theme, tr(lang, "Model & Analysis", "解析模型"), |ui| {
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::CurveModel, tr(lang, "Add Model", "新增分析"), true, |ui| {
                                                        ui.set_min_width(250.0);
                                                        if has_active_pt {
                                                            ui.label(RichText::new(tr(lang, "Add Model to Active Test", "为当前试验新增对比模型")).size(10.4).strong().color(theme.text_muted));
                                                            for &pm in PumpingMethod::ALL {
                                                                if ui.button(pumping_method_label(pm, lang)).clicked() {
                                                                    let count = self.engine.project.pumping_tests.get(ti).map(|p| p.analyses.len() + 1).unwrap_or(1);
                                                                    let name = format!("{} #{count}", pumping_method_label(pm, lang));
                                                                    let res = self.engine.dispatch(EngineCommand::AddPumpingAnalysis { test_idx: ti, name, method: pm });
                                                                    self.state.status_banner = res.message;
                                                                    if matches!(pm, PumpingMethod::TheisRecovery) {
                                                                        self.state.plot_mode = PumpingPlotMode::RecoveryHorner;
                                                                    } else if matches!(pm, PumpingMethod::StepDrawdown) {
                                                                        self.state.plot_mode = PumpingPlotMode::StepSpecificDrawdown;
                                                                    }
                                                                    ui.close();
                                                                }
                                                            }
                                                            ui.separator();
                                                        }
                                                        ui.label(RichText::new(tr(lang, "New Pumping Test", "新建抽水试验")).size(10.4).strong().color(theme.text_muted));
                                                        if ui.button(tr(lang, "Blank Confined Pumping Test", "空白承压抽水试验（待录入数据）")).clicked() {
                                                            let pw = pick_well_for_role(&self.engine.project.wells, &[WellRole::Pumping], "pw1");
                                                            let n = self.engine.project.pumping_tests.len() + 1;
                                                            let res = self.engine.dispatch(EngineCommand::AddBlankPumpingTest {
                                                                name: format!("Pumping Test {n}"),
                                                                pumping_well_id: Some(pw),
                                                                aquifer_kind: AquiferKind::Confined,
                                                                aquifer_thickness_m: 20.0,
                                                            });
                                                            self.has_open_project = true;
                                                            self.state.status_banner = res.message;
                                                            ui.close();
                                                        }
                                                        for &preset in PumpingTestPreset::ALL {
                                                            let lbl = if lang == Lang::Zh { preset.label_zh() } else { preset.label_en() };
                                                            if ui.button(lbl).clicked() {
                                                                let res = self.engine.dispatch(EngineCommand::AddPumpingTestPreset { preset, pumping_well_id: None });
                                                                self.has_open_project = true;
                                                                self.state.status_banner = res.message;
                                                                ui.close();
                                                            }
                                                        }
                                                    });

                                                    if let Some((_, an)) = self.engine.active_pumping() {
                                                        let cur_method = an.method;
                                                        let mut next_m = cur_method;
                                                        let cur_m_lbl = pumping_method_label(next_m, lang);
                                                        let model_short = clip_label(cur_m_lbl, 28);
                                                        ui.vertical(|ui| {
                                                            ui.add_space(5.0);
                                                            ui.label(RichText::new(tr(lang, "Active Governing Equation", "当前理论方程")).size(10.2).color(theme.text_muted));
                                                            egui::ComboBox::from_id_salt("toolstrip_model_combo")
                                                                .width(214.0)
                                                                .height(28.0)
                                                                .truncate()
                                                                .selected_text(RichText::new(model_short).size(11.4))
                                                                .show_ui(ui, |ui| {
                                                                    for &pm in PumpingMethod::ALL {
                                                                        ui.selectable_value(&mut next_m, pm, pumping_method_label(pm, lang));
                                                                    }
                                                                });
                                                        });
                                                        if next_m != cur_method {
                                                            if let Some(pt_mut) = self.engine.project.pumping_tests.get_mut(ti)
                                                                && let Some(an_mut) = pt_mut.analyses.get_mut(ai)
                                                            {
                                                                an_mut.method = next_m;
                                                            }
                                                            self.engine.mark_dirty_and_recompute();
                                                            if matches!(next_m, PumpingMethod::TheisRecovery) {
                                                                self.state.plot_mode = PumpingPlotMode::RecoveryHorner;
                                                            } else if matches!(next_m, PumpingMethod::StepDrawdown) {
                                                                self.state.plot_mode = PumpingPlotMode::StepSpecificDrawdown;
                                                            }
                                                        }
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Fitting & Diagnostics", "智能拟合与诊断"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::AutoFitWand, tr(lang, "Auto-Fit", "自动拟合"), true, false, has_an)
                                                        .on_hover_text(tr(lang, "Run Levenberg-Marquardt nonlinear auto-fit", "执行 Levenberg-Marquardt 非线性自动拟合"))
                                                        .clicked()
                                                    {
                                                        let res = self.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis { test_idx: ti, analysis_idx: ai, auto_fit: true });
                                                        self.state.status_banner = res.message;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::MatchDragNodes, tr(lang, "Visual Drag", "手配拖拽"), false, self.state.visual_match_drag, has_an).clicked() {
                                                        self.state.visual_match_drag = !self.state.visual_match_drag;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::DerivativeSlope, tr(lang, "Derivative", "导数曲线"), false, self.state.show_derivative, has_an).clicked() {
                                                        self.state.show_derivative = !self.state.show_derivative;
                                                    }
                                                });

                                                let has_win = self.engine.active_pumping().is_some_and(|(_, a)| a.params.window_t_min_s.is_some() || a.params.window_t_max_s.is_some());
                                                ribbon_group(ui, &theme, tr(lang, "Window & Export", "时间窗与导出"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::FitWindowBrackets, if has_win { tr(lang, "Clear Win", "清除窗") } else { tr(lang, "Auto Win", "自动窗") }, false, has_win, has_an)
                                                        .on_hover_text(tr(lang, "Auto-detect radial flow window or clear active fitting window", "自动识别径向流拟合时间窗或清除当前时间窗"))
                                                        .clicked()
                                                    {
                                                        if has_win {
                                                            if let Some(pt_mut) = self.engine.project.pumping_tests.get_mut(ti)
                                                                && let Some(an_mut) = pt_mut.analyses.get_mut(ai)
                                                            {
                                                                an_mut.params.window_t_min_s = None;
                                                                an_mut.params.window_t_max_s = None;
                                                            }
                                                            let res = self.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
                                                                test_idx: ti,
                                                                analysis_idx: ai,
                                                                auto_fit: true,
                                                            });
                                                            self.state.status_banner = res.message;
                                                        } else {
                                                            let res = self.engine.dispatch(EngineCommand::AutoDetectFitWindow {
                                                                test_idx: ti,
                                                                analysis_idx: ai,
                                                            });
                                                            self.state.status_banner = res.message;
                                                        }
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ResetLoop, tr(lang, "Re-Fit", "重算拟合"), false, false, has_an).clicked() {
                                                        let res = self.engine.dispatch(EngineCommand::EvaluatePumpingAnalysis { test_idx: ti, analysis_idx: ai, auto_fit: true });
                                                        self.state.status_banner = res.message;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ExportArrow, tr(lang, "Residuals", "导出残差"), false, false, has_an).clicked() {
                                                        trigger_save_residuals_csv = true;
                                                    }
                                                });
                                            }
                                            WorkspaceTab::SlugLugeon => {
                                                let has_slug = !self.engine.project.slug_tests.is_empty();
                                                let has_lug = !self.engine.project.lugeon_tests.is_empty();
                                                let has_slug_win = self.engine.project.slug_tests.get(self.engine.active_slug_test)
                                                    .and_then(|s| s.analyses.get(self.engine.active_slug_analysis))
                                                    .is_some_and(|a| a.window_t_min_s.is_some() || a.window_t_max_s.is_some());

                                                ribbon_group(ui, &theme, tr(lang, "Test Management", "试验管理"), |ui| {
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::SlugDrop, tr(lang, "New Slug", "新建微水"), true, |ui| {
                                                        ui.set_min_width(230.0);
                                                        for &sm in SlugMethod::ALL {
                                                            if ui.button(slug_method_label(sm, lang)).clicked() {
                                                                let wid = pick_well_for_role(&self.engine.project.wells, &[WellRole::SlugWell, WellRole::Observation, WellRole::Piezometer], "sw1");
                                                                let n = self.engine.project.slug_tests.len() + 1;
                                                                let res = self.engine.dispatch(EngineCommand::AddSlugTest {
                                                                    name: format!("Slug Test {n}"),
                                                                    well_id: wid,
                                                                    method: sm,
                                                                });
                                                                self.has_open_project = true;
                                                                self.state.status_banner = res.message;
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::CurveModel, tr(lang, "Compare", "微水对比"), has_slug, |ui| {
                                                        for &sm in SlugMethod::ALL {
                                                            if ui.button(slug_method_label(sm, lang)).clicked() {
                                                                let res = self.engine.dispatch(EngineCommand::AddSlugAnalysis {
                                                                    test_idx: self.engine.active_slug_test,
                                                                    name: slug_method_label(sm, lang).to_owned(),
                                                                    method: sm,
                                                                });
                                                                self.state.status_banner = res.message;
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::PackerRings, tr(lang, "New Lugeon", "新建压水"), false, false, true).clicked() {
                                                        let wid = pick_well_for_role(&self.engine.project.wells, &[WellRole::PackerBorehole], "bh1");
                                                        let n = self.engine.project.lugeon_tests.len() + 1;
                                                        let res = self.engine.dispatch(EngineCommand::AddLugeonTest {
                                                            name: format!("Lugeon Test {n}"),
                                                            borehole_id: wid,
                                                        });
                                                        self.has_open_project = true;
                                                        self.state.status_banner = res.message;
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Import Data", "数据导入"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Slug CSV", "导入微水"), false, false, true).clicked() {
                                                        trigger_import_file = true;
                                                        import_target = ImportTarget::SlugCsv;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Lugeon CSV", "导入压水"), false, false, true).clicked() {
                                                        trigger_import_file = true;
                                                        import_target = ImportTarget::LugeonCsv;
                                                    }
                                                });

                                                let can_eval = has_slug || has_lug;
                                                ribbon_group(ui, &theme, tr(lang, "Compute & Axis", "计算与坐标"), |ui| {
                                                    let eval_lbl = if !has_slug && has_lug {
                                                        tr(lang, "Recompute LU", "重算吕荣")
                                                    } else {
                                                        tr(lang, "Fit / Eval", "拟合重算")
                                                    };
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::AutoFitWand, eval_lbl, true, false, can_eval).clicked() {
                                                        if has_slug {
                                                            let _ = self.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                                                                test_idx: self.engine.active_slug_test,
                                                                analysis_idx: self.engine.active_slug_analysis,
                                                                auto_fit: true,
                                                            });
                                                        }
                                                        if has_lug {
                                                            let _ = self.engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: self.engine.active_lugeon_test });
                                                        }
                                                        self.state.status_banner = "Recomputed slug & Lugeon models".to_owned();
                                                    }
                                                    if has_slug {
                                                        if ribbon_large_btn(ui, &theme, ToolIcon::TrendLine, tr(lang, "Sec Axis", "秒坐标轴"), false, self.state.slug_time_in_seconds, true).clicked() {
                                                            self.state.slug_time_in_seconds = !self.state.slug_time_in_seconds;
                                                        }
                                                        if ribbon_large_btn(ui, &theme, ToolIcon::ResetLoop, tr(lang, "Clear Win", "清除窗"), false, false, has_slug_win).clicked() {
                                                            if let Some(st) = self.engine.project.slug_tests.get_mut(self.engine.active_slug_test)
                                                                && let Some(an) = st.analyses.get_mut(self.engine.active_slug_analysis)
                                                            {
                                                                an.window_t_min_s = None;
                                                                an.window_t_max_s = None;
                                                            }
                                                            let _ = self.engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                                                                test_idx: self.engine.active_slug_test,
                                                                analysis_idx: self.engine.active_slug_analysis,
                                                                auto_fit: true,
                                                            });
                                                        }
                                                    }
                                                });
                                            }
                                            WorkspaceTab::SitePlan => {
                                                let units = self.engine.project.units.clone();
                                                ribbon_group(ui, &theme, tr(lang, "Snapshot & Schemes", "快照与方案"), |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.spacing_mut().item_spacing.y = 3.0;
                                                        ui.add_space(7.0);
                                                        ui.label(RichText::new(format!("{} ({})", tr(lang, "Eval t", "时刻 t"), units.time)).size(10.2).color(theme.text_muted));
                                                        let mut t_eval_disp = units.time.from_si(self.state.contour_eval_time_s);
                                                        if ui.add_sized([104.0, 28.0], egui::DragValue::new(&mut t_eval_disp).speed(10.0).range(1.0..=1e8)).changed() {
                                                            self.state.contour_eval_time_s = units.time.to_si(t_eval_disp);
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ResetLoop, tr(lang, "= Horizon", "同步终期"), false, false, proj_open)
                                                        .on_hover_text(tr(lang, "Sync map contour time to forecast horizon", "将等值线时刻同步至预测周期终期"))
                                                        .clicked()
                                                    {
                                                        self.state.contour_eval_time_s = self.engine.active_prediction().map(|p| p.horizon_s).unwrap_or(self.state.pred_horizon_days * 86_400.0).max(60.0);
                                                    }
                                                    ui.vertical(|ui| {
                                                        ui.spacing_mut().item_spacing.y = 3.0;
                                                        ui.add_space(7.0);
                                                        ui.label(RichText::new(tr(lang, "Levels", "等值线级数")).size(10.2).color(theme.text_muted));
                                                        ui.add_sized([74.0, 28.0], egui::DragValue::new(&mut self.state.site_opts.contour_levels).range(3..=16).speed(0.2));
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::Plus, tr(lang, "New Scheme", "新建方案"), false, false, proj_open).clicked() {
                                                        let next_n = self.engine.project.predictions.len() + 1;
                                                        let res = self.engine.dispatch(EngineCommand::AddPredictionScenario { name: format!("Scheme {next_n}") });
                                                        self.state.status_banner = res.message;
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Map Tools", "图面工具"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::RulerMeasure, tr(lang, "Ruler", "距离测量"), false, self.state.site_opts.ruler_mode, proj_open).clicked() {
                                                        self.state.site_opts.ruler_mode = !self.state.site_opts.ruler_mode;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::CrosshairPin, tr(lang, "Clear Probes", "清除探针"), false, false, !self.state.site_opts.forecast_targets.is_empty()).clicked() {
                                                        self.engine.dispatch(EngineCommand::ClearPredictionTargets);
                                                        self.state.site_opts.forecast_targets.clear();
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Export", "成果导出"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ExportArrow, tr(lang, "Map SVG", "导出 SVG"), false, false, proj_open).clicked() {
                                                        trigger_save_svg = true;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImportTable, tr(lang, "Forecast CSV", "预测 CSV"), false, false, proj_open).clicked() {
                                                        trigger_save_forecast_csv = true;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::SectionExpand, tr(lang, "Section", "剖面大图"), false, false, proj_open).clicked() {
                                                        self.cross_section_modal.open = true;
                                                    }
                                                });
                                            }
                                            WorkspaceTab::Reports => {
                                                let has_rep = proj_open && (has_wells || has_any_test);
                                                ribbon_group(ui, &theme, tr(lang, "Export Report", "报告导出"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ReportDoc, tr(lang, "Export PDF", "导出 PDF"), true, false, has_rep).clicked() {
                                                        trigger_save_pdf = true;
                                                    }
                                                    ribbon_large_menu_btn(ui, &theme, ToolIcon::ExportArrow, tr(lang, "More", "更多格式"), has_rep, |ui| {
                                                        ui.set_min_width(178.0);
                                                        if ui.button(tr(lang, "HTML Web Report (.html)", "HTML 网页报告 (.html)")).clicked() {
                                                            trigger_save_html = true;
                                                            ui.close();
                                                        }
                                                        if ui.button(tr(lang, "Vector Plot (.svg)", "SVG 矢量图 (.svg)")).clicked() {
                                                            trigger_save_svg = true;
                                                            ui.close();
                                                        }
                                                        if ui.button(tr(lang, "Markdown Source (.md)", "Markdown 源码 (.md)")).clicked() {
                                                            trigger_save_md = true;
                                                            ui.close();
                                                        }
                                                    });
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::CopyDoc, tr(lang, "Copy MD", "复制 MD"), false, false, has_rep).clicked() {
                                                        ui.ctx().copy_text(self.engine.export_markdown());
                                                        self.state.status_banner = tr(lang, "Copied Markdown report to clipboard", "已复制 Markdown 报告到剪贴板").to_owned();
                                                    }
                                                });

                                                ribbon_group(ui, &theme, tr(lang, "Template & Sign-Off", "模板与签审"), |ui| {
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::SettingsSliders, tr(lang, "Template", "模板签审"), false, self.state.show_report_template_panel, proj_open)
                                                        .on_hover_text(tr(lang, "Configure organization header, PNG logo, sign-off names, and footer", "展开或收起编制单位抬头、Logo、四栏签审与页脚设置"))
                                                        .clicked()
                                                    {
                                                        self.state.show_report_template_panel = !self.state.show_report_template_panel;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ImageFrame, tr(lang, "Logo PNG", "单位 Logo"), false, false, proj_open).clicked() {
                                                        trigger_pick_logo = true;
                                                    }
                                                    if ribbon_large_btn(ui, &theme, ToolIcon::ResetLoop, tr(lang, "Reset Tpl", "重置模板"), false, false, proj_open).clicked() {
                                                        let m = &mut self.engine.project.metadata;
                                                        m.organization.clear();
                                                        m.checked_by.clear();
                                                        m.approved_by.clear();
                                                        m.report_footer.clear();
                                                        m.logo_png_base64 = None;
                                                        self.state.cached_logo_tex = None;
                                                        self.state.report_show_raw_md = false;
                                                        self.engine.is_dirty = true;
                                                        self.state.status_banner = "Reset report template to default".to_owned();
                                                    }
                                                });
                                            }
                                        }
                                    });
                                });
                        });
                }
            });

        // 3. Bottom Full-Width High-Contrast Dark-Slate Engineering Telemetry Status Bar (#1A2332)
        Panel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(theme.bg_status_bar)
                    .inner_margin(Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0, theme.border)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    // Green/Amber status LED
                    let (led_r, _) = ui.allocate_exact_size(Vec2::new(9.0, 9.0), Sense::hover());
                    let led_col = if let Some((_, an)) = self.engine.active_pumping() {
                        let fit_ok = an
                            .last_fit
                            .as_ref()
                            .is_some_and(|f| f.r_squared >= 0.99);
                        if fit_ok {
                            Color32::from_rgb(16, 185, 129)
                        } else {
                            Color32::from_rgb(245, 158, 11)
                        }
                    } else {
                        Color32::from_rgb(16, 185, 129)
                    };
                    ui.painter().circle_filled(led_r.center(), 3.6, led_col);

                    let (status_phrase, status_metrics): (String, Option<String>) =
                        if let Some((_, an)) = self.engine.active_pumping()
                            && let Some(fs) = &an.last_fit
                        {
                            if fs.iterations > 0 {
                                if lang == Lang::Zh {
                                    (
                                        "求解器已收敛".to_owned(),
                                        Some(format!("(LM, {} iter, R²={:.4})", fs.iterations, fs.r_squared)),
                                    )
                                } else {
                                    (
                                        "Solver Converged".to_owned(),
                                        Some(format!("(LM, {} iter, R²={:.4})", fs.iterations, fs.r_squared)),
                                    )
                                }
                            } else if lang == Lang::Zh {
                                ("解析模型已就绪".to_owned(), Some(format!("(R²={:.4})", fs.r_squared)))
                            } else {
                                ("Analytical Model Ready".to_owned(), Some(format!("(R²={:.4})", fs.r_squared)))
                            }
                        } else if let Some(st) = self
                            .engine
                            .project
                            .slug_tests
                            .get(self.engine.active_slug_test)
                            && let Some(sa) = st.analyses.get(self.engine.active_slug_analysis)
                        {
                            let r2 = sa
                                .bouwer_rice_fit
                                .as_ref()
                                .map(|f| f.r_squared)
                                .or_else(|| sa.hvorslev_fit.as_ref().map(|f| f.r_squared));
                            match (lang, r2) {
                                (Lang::Zh, Some(rv)) => ("微水模型已拟合".to_owned(), Some(format!("(R²={rv:.4})"))),
                                (Lang::En, Some(rv)) => ("Slug Model Fitted".to_owned(), Some(format!("(R²={rv:.4})"))),
                                (Lang::Zh, None) => ("微水解析已就绪".to_owned(), None),
                                (Lang::En, None) => ("Slug Analysis Ready".to_owned(), None),
                            }
                        } else if let Some(lt) = self
                            .engine
                            .project
                            .lugeon_tests
                            .get(self.engine.active_lugeon_test)
                        {
                            match (lang, &lt.result) {
                                (Lang::Zh, Some(res)) => ("压水模型已计算".to_owned(), Some(format!("(LU={:.2})", res.representative_lu))),
                                (Lang::En, Some(res)) => ("Lugeon Evaluated".to_owned(), Some(format!("(LU={:.2})", res.representative_lu))),
                                (Lang::Zh, None) => ("压水试验已就绪".to_owned(), None),
                                (Lang::En, None) => ("Lugeon Test Ready".to_owned(), None),
                            }
                        } else if lang == Lang::Zh {
                            ("工作台就绪".to_owned(), None)
                        } else {
                            ("Workbench Ready".to_owned(), None)
                        };
                    ui.label(
                        RichText::new(status_phrase)
                            .size(11.5)
                            .color(theme.text_status_bar),
                    );
                    if let Some(m) = status_metrics {
                        ui.label(
                            RichText::new(m)
                                .monospace()
                                .size(11.0)
                                .color(theme.text_status_bar.linear_multiply(0.92)),
                        );
                    }
                    ui.add_space(6.0);

                    let center_telem = if self.active_tab == WorkspaceTab::Analysis
                        && !self.state.hover_telemetry.is_empty()
                    {
                        self.state.hover_telemetry.clone()
                    } else if let Some((pt, an)) = self.engine.active_pumping() {
                        if an.method == PumpingMethod::StepDrawdown
                            && let Some(sr) = &an.last_step_result
                        {
                            let eff_pct = sr.step_efficiencies.last().copied().unwrap_or(0.0) * 100.0;
                            format!(
                                "B = {}  |  C = {}  |  Eff = {:.1}%",
                                fmt_compact(sr.linear_loss_b),
                                fmt_compact(sr.quad_loss_c),
                                eff_pct
                            )
                        } else {
                            let u = &self.engine.project.units;
                            let t_d = u.transmissivity.from_si(an.params.transmissivity_m2s);
                            let k_d = u.conductivity.from_si(
                                an.params.transmissivity_m2s / pt.aquifer_thickness_m.max(0.1),
                            );
                            format!(
                                "T = {} {}  |  K = {} {}  |  S = {}",
                                fmt_compact(t_d),
                                u.transmissivity,
                                fmt_compact(k_d),
                                u.conductivity,
                                fmt_compact(an.params.storativity)
                            )
                        }
                    } else if let Some(st) = self
                        .engine
                        .project
                        .slug_tests
                        .get(self.engine.active_slug_test)
                        && let Some(sa) = st.analyses.get(self.engine.active_slug_analysis)
                    {
                        let u = &self.engine.project.units;
                        if matches!(
                            sa.method,
                            aquifer_core::project::SlugMethod::BouwerRice
                                | aquifer_core::project::SlugMethod::Hvorslev
                        ) {
                            let ln_re = sa
                                .bouwer_rice_fit
                                .as_ref()
                                .map(|f| format!("{:.3}", f.ln_re_over_rw))
                                .unwrap_or_else(|| "—".to_owned());
                            format!(
                                "K = {} {}  |  ln(Re/rw) = {ln_re}",
                                fmt_compact(u.conductivity.from_si(sa.k_ms)),
                                u.conductivity
                            )
                        } else {
                            format!(
                                "K = {} {}  |  S = {}",
                                fmt_compact(u.conductivity.from_si(sa.k_ms)),
                                u.conductivity,
                                fmt_compact(sa.storativity)
                            )
                        }
                    } else if let Some(lt) = self
                        .engine
                        .project
                        .lugeon_tests
                        .get(self.engine.active_lugeon_test)
                        && let Some(res) = &lt.result
                    {
                        let u = &self.engine.project.units;
                        format!(
                            "LU = {:.2}  |  K = {} {}",
                            res.representative_lu,
                            fmt_compact(u.conductivity.from_si(res.equivalent_k_ms)),
                            u.conductivity
                        )
                    } else {
                        String::new()
                    };

                    if !center_telem.is_empty() {
                        ui.label(RichText::new("|").size(11.0).color(theme.border));
                        ui.label(
                            RichText::new(center_telem)
                                .monospace()
                                .size(11.0)
                                .color(if theme.mode == ThemeMode::Dark {
                                    Color32::from_rgb(120, 169, 255)
                                } else {
                                    theme.accent
                                }),
                        );
                    }
                    if !self.state.status_banner.is_empty() {
                        ui.label(RichText::new("|").size(11.0).color(theme.border));
                        let localized = localize_status_message(&self.state.status_banner, lang);
                        let sev_col = match classify_banner_severity(&self.state.status_banner) {
                            BannerSeverity::Error => theme.danger,
                            BannerSeverity::Warning => theme.warning,
                            BannerSeverity::Info => theme.success,
                        };
                        let msg = clip_label(&localized, 48);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("{msg} ×"))
                                        .size(10.8)
                                        .color(sev_col),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                            )
                            .on_hover_text(format!(
                                "{localized}\n{}",
                                tr(lang, "Click to dismiss", "点击关闭提示")
                            ))
                            .clicked()
                        {
                            self.state.status_banner.clear();
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let u = &self.engine.project.units;
                        let aq_info = if let Some(lt) = self
                            .engine
                            .project
                            .lugeon_tests
                            .get(self.engine.active_lugeon_test)
                            && (self.active_tab == WorkspaceTab::SlugLugeon
                                && self.engine.project.slug_tests.is_empty()
                                || self.engine.project.pumping_tests.is_empty()
                                    && self.engine.project.slug_tests.is_empty())
                        {
                            format!(
                                "{}: {:.1}–{:.1} m  |  {}: MPa, L/min, LU",
                                tr(lang, "Packer", "压水段"),
                                lt.interval_top_m,
                                lt.interval_bottom_m,
                                tr(lang, "Units", "单位"),
                            )
                        } else if let Some(pt) = self
                            .engine
                            .project
                            .pumping_tests
                            .get(self.engine.active_pumping_test)
                        {
                            let aq_str = match pt.aquifer_kind {
                                AquiferKind::Confined => tr(lang, "Confined", "承压"),
                                AquiferKind::Unconfined => tr(lang, "Unconfined", "潜水"),
                                AquiferKind::LeakyConfined => tr(lang, "Leaky", "越流"),
                                AquiferKind::FracturedDualPorosity => tr(lang, "Fractured", "裂隙"),
                            };
                            format!(
                                "{}: {} (b = {} {})  |  {}: {}, {}, {}",
                                tr(lang, "Aquifer", "含水层"),
                                aq_str,
                                fmt_compact(u.dimensions.from_si(pt.aquifer_thickness_m)),
                                u.dimensions,
                                tr(lang, "Units", "单位"),
                                u.dimensions,
                                u.time,
                                u.transmissivity
                            )
                        } else if let Some(st) = self
                            .engine
                            .project
                            .slug_tests
                            .get(self.engine.active_slug_test)
                        {
                            let slug_aq = if st
                                .analyses
                                .first()
                                .is_some_and(|a| a.method == aquifer_core::project::SlugMethod::BouwerRice)
                            {
                                tr(lang, "Unconfined", "潜水")
                            } else {
                                tr(lang, "Confined", "承压")
                            };
                            let t_lbl = if self.state.slug_time_in_seconds {
                                "s".to_owned()
                            } else {
                                u.time.to_string()
                            };
                            format!(
                                "{}: {} (b = {} {})  |  {}: {}, {t_lbl}, {}",
                                tr(lang, "Aquifer", "含水层"),
                                slug_aq,
                                fmt_compact(u.dimensions.from_si(st.aquifer_thickness_m)),
                                u.dimensions,
                                tr(lang, "Units", "单位"),
                                u.dimensions,
                                u.conductivity
                            )
                        } else {
                            format!(
                                "{}: {}, {}, {}",
                                tr(lang, "Units", "单位"),
                                u.dimensions,
                                u.time,
                                u.transmissivity
                            )
                        };
                        ui.label(
                            RichText::new(aq_info)
                                .monospace()
                                .size(11.0)
                                .color(theme.text_status_bar.linear_multiply(0.88)),
                        );
                    });
                });
            });

        // 4. Left Docked Split Panel: Top = PROJECT EXPLORER | Bottom = WELL & AQUIFER SCHEMATIC
        if self.show_sidebar && self.has_open_project {
            Panel::left("project_navigator")
                .frame(
                    Frame::new()
                        .fill(theme.bg_panel)
                        .inner_margin(Margin::symmetric(8, 8))
                        .stroke(Stroke::NONE),
                )
                .resizable(true)
                .default_size(224.0)
                .size_range(196.0..=320.0)
                .show(ui, |ui| {
                    let pr = ui.max_rect();
                    self.last_sidebar_width = pr.right();
                    ui.painter().line_segment(
                        [Pos2::new(pr.right(), pr.top() - 8.0), Pos2::new(pr.right(), pr.bottom() + 8.0)],
                        Stroke::new(1.0, theme.border),
                    );
                    let avail_h = ui.available_height().max(320.0);
                    let avail_w = ui.available_width().max(150.0);
                    let show_schem_here = !matches!(self.active_tab, WorkspaceTab::Reports | WorkspaceTab::Setup);
                    let schematic_h = if show_schem_here && self.show_schematic {
                        (avail_h * 0.30).clamp(158.0, 206.0)
                    } else {
                        0.0
                    };
                    let schem_reserve = if !show_schem_here {
                        26.0
                    } else if self.show_schematic {
                        schematic_h + 60.0
                    } else {
                        54.0
                    };
                    let tree_h = (avail_h - schem_reserve).max(120.0);

                    ui.horizontal(|ui| {
                        section_eyebrow(ui, &theme, tr(lang, "PROJECT EXPLORER", "工程资源管理器"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if qat_icon_btn(ui, &theme, ToolIcon::SidebarToggle, true)
                                .on_hover_text(tr(lang, "Collapse Explorer sidebar", "收起工程资源管理器"))
                                .clicked()
                            {
                                self.show_sidebar = false;
                            }
                        });
                    });

                    let pw_coord = self
                        .engine
                        .project
                        .pumping_tests
                        .get(self.engine.active_pumping_test)
                        .and_then(|pt| {
                            self.engine
                                .project
                                .wells
                                .iter()
                                .find(|w| w.id == pt.pumping_well_id)
                        })
                        .map(|w| (w.id.clone(), w.x_m, w.y_m));

                    // Fixed-height tree container so WELL & AQUIFER SCHEMATIC docks flush at bottom!
                    ui.allocate_ui_with_layout(
                        Vec2::new(avail_w, tree_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_height(tree_h);
                            ScrollArea::vertical()
                                .id_salt("explorer_tree_scroll")
                                .max_height(tree_h)
                                .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;

                            // Wells group expanded by default to eliminate sidebar dead space
                            egui::CollapsingHeader::new(
                                RichText::new(format!(
                                    "{} ({})",
                                    tr(lang, "Wells & Boreholes", "试验井群"),
                                    self.engine.project.wells.len()
                                ))
                                .size(11.8)
                                .strong()
                                .color(theme.text_primary),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                let dim_u = self.engine.project.units.dimensions;
                                for w in &self.engine.project.wells {
                                    let is_pw = w.role == aquifer_core::project::WellRole::Pumping;
                                    let lbl = if is_pw {
                                        format!("{} ({})", w.name, tr(lang, "Pumping", "抽水井"))
                                    } else if let Some((ref pwid, px, py)) = pw_coord
                                        && *pwid != w.id
                                    {
                                        let r_m =
                                            ((w.x_m - px).powi(2) + (w.y_m - py).powi(2)).sqrt();
                                        format!(
                                            "{} (r={}{})",
                                            w.name.split(" (").next().unwrap_or(&w.name),
                                            fmt_compact(dim_u.from_si(r_m)),
                                            dim_u
                                        )
                                    } else {
                                        w.name.clone()
                                    };
                                    let ic = if is_pw {
                                        ToolIcon::WellPump
                                    } else {
                                        ToolIcon::WellObs
                                    };
                                    if nav_tree_row(ui, &theme, ic, false, true, &lbl).clicked() {
                                        self.active_tab = WorkspaceTab::Setup;
                                    }
                                }
                            });

                            // Pumping Tests & Analysis Schemes hierarchy (pure navigation + delete; creation unified in top Ribbon)
                            let n_tests = self.engine.project.pumping_tests.len();
                            let mut remove_scheme: Option<(usize, usize)> = None;
                            let mut remove_pumping_test: Option<usize> = None;
                            ui.label(
                                RichText::new(format!(
                                    "▾ {} ({n_tests})",
                                    tr(lang, "Pumping Tests", "抽水试验")
                                ))
                                .size(11.6)
                                .strong()
                                .color(theme.text_primary),
                            );
                            for (ti, pt) in
                                self.engine.project.pumping_tests.iter().enumerate()
                            {
                                ui.horizontal(|ui| {
                                    ui.add_space(10.0);
                                    let t_lbl = format!(
                                        "▾ {}",
                                        clip_label(&localize_model_label(&pt.name, lang), 18)
                                    );
                                    if ui
                                        .selectable_label(
                                            self.engine.active_pumping_test == ti,
                                            RichText::new(t_lbl)
                                                .size(10.8)
                                                .strong()
                                                .color(theme.text_muted),
                                        )
                                        .on_hover_text(&pt.name)
                                        .clicked()
                                    {
                                        self.engine.active_pumping_test = ti;
                                        self.engine.active_pumping_analysis = 0;
                                        self.active_tab = WorkspaceTab::Analysis;
                                    }
                                    let pt_row_hovered = ui.rect_contains_pointer(
                                        Rect::from_min_size(ui.cursor().min - Vec2::new(avail_w, 4.0), Vec2::new(avail_w + 40.0, 22.0)),
                                    );
                                    if pt_row_hovered {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add_sized(
                                                    [16.0, 16.0],
                                                    egui::Button::new(
                                                        RichText::new("×")
                                                            .size(10.0)
                                                            .color(theme.text_muted),
                                                    )
                                                    .min_size(Vec2::ZERO)
                                                    .fill(Color32::TRANSPARENT)
                                                    .stroke(Stroke::NONE),
                                                )
                                                .on_hover_text(tr(lang, "Remove this pumping test", "删除该抽水试验"))
                                                .clicked()
                                            {
                                                remove_pumping_test = Some(ti);
                                            }
                                        });
                                    }
                                });
                                for (ai, an) in pt.analyses.iter().enumerate() {
                                    let sel = self.active_tab == WorkspaceTab::Analysis
                                        && self.engine.active_pumping_test == ti
                                        && self.engine.active_pumping_analysis == ai;
                                    let tag = localize_model_label(&an.name, lang);
                                    if pt.analyses.len() > 1 {
                                        let (open_a, del_a) = nav_tree_row_deletable(
                                            ui,
                                            &theme,
                                            ("an_row", ti, ai),
                                            ToolIcon::CurveModel,
                                            sel,
                                            true,
                                            &tag,
                                            tr(lang, "Delete analysis scheme", "删除该解析方案"),
                                        );
                                        if open_a {
                                            self.engine.active_pumping_test = ti;
                                            self.engine.active_pumping_analysis = ai;
                                            self.active_tab = WorkspaceTab::Analysis;
                                        }
                                        if del_a {
                                            remove_scheme = Some((ti, ai));
                                        }
                                    } else if nav_tree_row(
                                        ui,
                                        &theme,
                                        ToolIcon::CurveModel,
                                        sel,
                                        true,
                                        &tag,
                                    )
                                    .clicked()
                                    {
                                        self.engine.active_pumping_test = ti;
                                        self.engine.active_pumping_analysis = ai;
                                        self.active_tab = WorkspaceTab::Analysis;
                                    }
                                }
                            }
                            if let Some((ti, ai)) = remove_scheme {
                                let res = self.engine.dispatch(EngineCommand::RemovePumpingAnalysis {
                                    test_idx: ti,
                                    analysis_idx: ai,
                                });
                                self.state.status_banner = res.message;
                            }
                            if let Some(ti) = remove_pumping_test {
                                let res = self.engine.dispatch(EngineCommand::RemovePumpingTest(ti));
                                self.state.status_banner = res.message;
                            }

                            // Slug & Lugeon Tests tree (pure navigation + delete; creation unified in top Ribbon)
                            let n_sl = self.engine.project.slug_tests.len();
                            let n_lu = self.engine.project.lugeon_tests.len();
                            ui.label(
                                RichText::new(format!(
                                    "▾ {} ({n_sl}/{n_lu})",
                                    tr(lang, "Slug & Lugeon", "微水与压水")
                                ))
                                .size(11.6)
                                .strong()
                                .color(theme.text_primary),
                            );
                            let mut rem_slug: Option<usize> = None;
                            for (si, st) in self.engine.project.slug_tests.iter().enumerate() {
                                let sel = self.active_tab == WorkspaceTab::SlugLugeon
                                    && self.engine.active_slug_test == si;
                                let st_lbl = localize_model_label(&st.name, lang);
                                let (open_s, del_s) = nav_tree_row_deletable(
                                    ui,
                                    &theme,
                                    ("slug_row", si),
                                    ToolIcon::SlugDrop,
                                    sel,
                                    true,
                                    &st_lbl,
                                    tr(lang, "Remove slug test", "删除该微水试验"),
                                );
                                if open_s {
                                    self.engine.active_slug_test = si;
                                    self.engine.active_slug_analysis = 0;
                                    self.active_tab = WorkspaceTab::SlugLugeon;
                                }
                                if del_s {
                                    rem_slug = Some(si);
                                }
                            }
                            let mut rem_lug: Option<usize> = None;
                            for (li, lt) in self.engine.project.lugeon_tests.iter().enumerate() {
                                let sel = self.active_tab == WorkspaceTab::SlugLugeon
                                    && self.engine.active_lugeon_test == li;
                                let lt_lbl = localize_model_label(&lt.name, lang);
                                let (open_l, del_l) = nav_tree_row_deletable(
                                    ui,
                                    &theme,
                                    ("lug_row", li),
                                    ToolIcon::SlugDrop,
                                    sel,
                                    true,
                                    &lt_lbl,
                                    tr(lang, "Remove Lugeon test", "删除该压水试验"),
                                );
                                if open_l {
                                    self.engine.active_lugeon_test = li;
                                    self.active_tab = WorkspaceTab::SlugLugeon;
                                }
                                if del_l {
                                    rem_lug = Some(li);
                                }
                            }
                            if let Some(si) = rem_slug {
                                let res = self.engine.dispatch(EngineCommand::RemoveSlugTest(si));
                                self.state.status_banner = res.message;
                            }
                            if let Some(li) = rem_lug {
                                let res = self.engine.dispatch(EngineCommand::RemoveLugeonTest(li));
                                self.state.status_banner = res.message;
                            }


                        });
                        },
                    );

                    if show_schem_here {
                        ui.add_space(6.0);
                        let (sep_r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width().max(60.0), 1.0),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(sep_r, 0.0, theme.border);
                        ui.add_space(4.0);
                        let sc_lbl = if self.show_schematic {
                            format!("▾ {}", tr(lang, "WELL & AQUIFER SCHEMATIC", "钻孔与含水层剖面示意"))
                        } else {
                            format!("▸ {}", tr(lang, "WELL & AQUIFER SCHEMATIC", "钻孔与含水层剖面示意"))
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(sc_lbl)
                                        .size(10.0)
                                        .strong()
                                        .color(theme.text_muted),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            self.show_schematic = !self.show_schematic;
                        }
                        if self.show_schematic
                            && render_well_aquifer_schematic(
                                ui,
                                &theme,
                                &self.engine.project,
                                self.engine.active_pumping_test,
                                self.engine.active_pumping_analysis,
                                lang,
                                schematic_h,
                            )
                        {
                            self.cross_section_modal.open = true;
                        }
                    }
                });
        }

        // 5. Central Docked Workspace — UNIFIED ZERO-GAP FLUSH LAYOUT across ALL tabs (v2.3)
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(if self.active_tab == WorkspaceTab::Reports {
                        theme.bg_canvas
                    } else {
                        theme.bg_card
                    })
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                if !self.has_open_project {
                    Frame::new()
                        .fill(theme.bg_canvas)
                        .inner_margin(Margin::symmetric(28, 22))
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            ScrollArea::vertical().show(ui, |ui| {
                                let hub_w = ui.available_width().min(960.0).max(520.0);
                                let side_pad = ((ui.available_width() - hub_w) * 0.5).max(0.0);
                                let top_pad = ((ui.available_height() - 420.0) * 0.30).max(16.0);
                                ui.add_space(top_pad);
                                ui.horizontal(|ui| {
                                    if side_pad > 0.5 {
                                        ui.add_space(side_pad);
                                    }
                                    ui.vertical(|ui| {
                                        ui.set_width(hub_w);
                                        // Hero Banner
                                        ui.horizontal(|ui| {
                                            let (ic_r, _) = ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
                                            ui.painter().rect_filled(ic_r, 9.0, theme.accent);
                                            for dy in [-3.5_f32, 3.8_f32] {
                                                let yc = ic_r.center().y + dy;
                                                ui.painter().line_segment(
                                                    [Pos2::new(ic_r.left() + 8.0, yc), Pos2::new(ic_r.center().x, yc - 2.6)],
                                                    Stroke::new(2.0, Color32::WHITE),
                                                );
                                                ui.painter().line_segment(
                                                    [Pos2::new(ic_r.center().x, yc - 2.6), Pos2::new(ic_r.right() - 8.0, yc + 1.1)],
                                                    Stroke::new(2.0, Color32::WHITE),
                                                );
                                            }
                                            ui.add_space(10.0);
                                            ui.vertical(|ui| {
                                                ui.label(RichText::new("AquiferCraft").size(22.0).strong().color(theme.text_primary));
                                                ui.label(
                                                    RichText::new(tr(
                                                        lang,
                                                        "Hydrogeological Pumping, Slug, Lugeon & Wellfield GIS Workbench",
                                                        "水文地质抽水 / 微水 / 压水试验解析与井群 GIS 工作台",
                                                    ))
                                                    .size(12.0)
                                                    .color(theme.text_muted),
                                                );
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ribbon_btn(ui, &theme, Some(ToolIcon::OpenFolder), tr(lang, "Open .aqc", "打开 .aqc"), false, true).clicked() {
                                                    trigger_open_project = true;
                                                }
                                                if ribbon_primary_btn(ui, &theme, Some(ToolIcon::NewDoc), tr(lang, "New Blank Project", "新建空白工程"), true).clicked() {
                                                    self.reset_to_new_project();
                                                }
                                            });
                                        });
                                        ui.add_space(18.0);

                                        // 2-Column Hub Grid: Recent Projects (34%) | Built-In Templates (66%)
                                        crate::theme::asymmetric_columns(ui, 0.34, 380.0, 16.0, |left_col, right_col| {
                                            Frame::new()
                                                .fill(theme.bg_card)
                                                .stroke(Stroke::new(1.0, theme.border))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(16, 14))
                                                .show(left_col, |ui| {
                                                    ui.set_min_height(268.0);
                                                    section_eyebrow(ui, &theme, tr(lang, "RECENT PROJECTS", "最近打开的工程"));
                                                    ui.add_space(4.0);
                                                    if self.recent_files.is_empty() {
                                                        ui.add_space(10.0);
                                                        Frame::new()
                                                            .fill(theme.bg_panel)
                                                            .stroke(Stroke::new(1.0, theme.border_subtle))
                                                            .corner_radius(CornerRadius::same(6))
                                                            .inner_margin(Margin::symmetric(14, 34))
                                                            .show(ui, |ui| {
                                                                ui.set_min_width(ui.available_width());
                                                                ui.vertical_centered(|ui| {
                                                                    let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                                                                    draw_tool_icon(ui.painter(), ic_r, ToolIcon::OpenFolder, theme.text_muted.linear_multiply(0.75));
                                                                    ui.add_space(8.0);
                                                                    ui.label(
                                                                        RichText::new(tr(lang, "No recent projects yet", "暂无最近工程记录"))
                                                                            .size(12.0)
                                                                            .color(theme.text_primary.linear_multiply(0.78)),
                                                                    );
                                                                    ui.add_space(5.0);
                                                                    ui.label(
                                                                        RichText::new(tr(
                                                                            lang,
                                                                            "Drag & drop an .aqc file or CSV logger data here to open.",
                                                                            "可将 .aqc 工程或 CSV 数据拖放至此打开。",
                                                                        ))
                                                                        .size(10.8)
                                                                        .color(theme.text_muted),
                                                                    );
                                                                });
                                                            });
                                                    } else {
                                                        for rf in self.recent_files.iter().take(6) {
                                                            let path = std::path::Path::new(rf);
                                                            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or(rf.as_str());
                                                            let dir = path.parent().and_then(|s| s.to_str()).unwrap_or("");
                                                            let (rr, rresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                                                            if rresp.hovered() {
                                                                ui.painter().rect_filled(rr, 4.0, theme.bg_hover);
                                                            }
                                                            draw_tool_icon(ui.painter(), Rect::from_center_size(Pos2::new(rr.left() + 14.0, rr.center().y), Vec2::splat(14.0)), ToolIcon::OpenFolder, theme.accent);
                                                            ui.painter().text(Pos2::new(rr.left() + 28.0, rr.center().y - 6.0), Align2::LEFT_CENTER, clip_label(fname, 28), FontId::proportional(11.8), theme.text_primary);
                                                            ui.painter().text(Pos2::new(rr.left() + 28.0, rr.center().y + 7.5), Align2::LEFT_CENTER, clip_label(dir, 34), FontId::proportional(9.8), theme.text_muted);
                                                            if rresp.on_hover_text(rf).clicked() {
                                                                trigger_open_recent = Some(rf.clone());
                                                            }
                                                        }
                                                    }
                                                });

                                            Frame::new()
                                                .fill(theme.bg_card)
                                                .stroke(Stroke::new(1.0, theme.border))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(16, 14))
                                                .show(right_col, |ui| {
                                                    ui.set_min_height(268.0);
                                                    section_eyebrow(ui, &theme, tr(lang, "BUILT-IN HYDROGEOLOGY SAMPLES (8)", "内置水文地质示例模板（8 套）"));
                                                    ui.add_space(6.0);
                                                    let metas: [(SampleKind, ToolIcon, &str, &str); 8] = [
                                                        (SampleKind::ConfinedTheisMultiWell, ToolIcon::CurveModel, tr(lang, "Confined Multi-Well", "承压多孔抽水与恢复"), "Theis / Cooper-Jacob"),
                                                        (SampleKind::LeakyHantushJacob, ToolIcon::DerivativeSlope, tr(lang, "Leaky Confined", "越流承压含水层"), "Hantush-Jacob"),
                                                        (SampleKind::UnconfinedNeumanWtaq, ToolIcon::WavePulse, tr(lang, "Unconfined Delayed", "潜水延迟给水"), "Neuman / USGS WTAQ"),
                                                        (SampleKind::StepDrawdown, ToolIcon::StepBars, tr(lang, "4-Step Well Loss", "阶梯流量井损试验"), "Hantush-Bierschenk"),
                                                        (SampleKind::SlugBouwerRiceHvorslev, ToolIcon::SlugDrop, tr(lang, "Unconfined Slug", "潜水微水试验"), "Bouwer-Rice / Hvorslev"),
                                                        (SampleKind::SlugOscillatoryVanDerKamp, ToolIcon::OscPulse, tr(lang, "Oscillatory Slug", "高渗透振荡微水"), "van der Kamp"),
                                                        (SampleKind::LugeonPacker5Stage, ToolIcon::PackerRings, tr(lang, "5-Stage Lugeon", "五阶段岩石压水"), "Houlsby Packer Loop"),
                                                        (SampleKind::MultiWellBoundaryInterference, ToolIcon::ContourMap, tr(lang, "Multi-Well GIS", "多井干扰与边界预测"), "Superposition / GIS"),
                                                    ];
                                                    let card_gap = 8.0_f32;
                                                    let cw = ((ui.available_width() - card_gap) * 0.5).max(150.0);
                                                    for row in metas.chunks(2) {
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = card_gap;
                                                            for &(sk, ic, title, sub) in row {
                                                                let (cr, cresp) = ui.allocate_exact_size(Vec2::new(cw, 50.0), Sense::click());
                                                                let fill = if cresp.hovered() { theme.accent_soft } else { theme.bg_panel };
                                                                let st_col = if cresp.hovered() { theme.accent } else { theme.border_subtle };
                                                                ui.painter().rect_filled(cr, 5.0, fill);
                                                                ui.painter().rect_stroke(cr, 5.0, Stroke::new(1.0, st_col), egui::StrokeKind::Inside);
                                                                let ic_bg = Rect::from_center_size(Pos2::new(cr.left() + 24.0, cr.center().y), Vec2::splat(28.0));
                                                                ui.painter().rect_filled(ic_bg, 5.0, theme.bg_card);
                                                                draw_tool_icon(ui.painter(), Rect::from_center_size(ic_bg.center(), Vec2::splat(15.0)), ic, theme.accent);
                                                                ui.painter().text(Pos2::new(cr.left() + 46.0, cr.center().y - 7.0), Align2::LEFT_CENTER, title, FontId::proportional(11.8), theme.text_primary);
                                                                ui.painter().text(Pos2::new(cr.left() + 46.0, cr.center().y + 7.5), Align2::LEFT_CENTER, sub, FontId::monospace(9.8), theme.text_muted);
                                                                if cresp.clicked() {
                                                                    self.execute_load_sample(sk);
                                                                }
                                                            }
                                                        });
                                                        ui.add_space(6.0);
                                                    }
                                                });
                                        });
                                    });
                                });
                            });
                        });
                    return;
                }
                match self.active_tab {
                WorkspaceTab::Setup => {
                    let act = show_tab_setup(
                        ui,
                        &mut self.engine,
                        &mut self.state,
                        &theme,
                        lang,
                        &self.recent_files,
                    );
                    if let Some(sk) = act.load_sample {
                        self.request_load_sample(sk);
                    }
                    if act.open_project {
                        trigger_open_project = true;
                    }
                    if let Some(p) = act.open_recent {
                        trigger_open_recent = Some(p);
                    }
                    if act.import_file {
                        trigger_import_file = true;
                        import_target = ImportTarget::WellsDxfCsv;
                    }
                    if act.go_to_analysis {
                        self.active_tab = WorkspaceTab::Analysis;
                    }
                    if act.open_cross_section {
                        self.cross_section_modal.open = true;
                    }
                }
                WorkspaceTab::Discharge => {
                    if show_tab_discharge(ui, &mut self.engine, &theme, lang) {
                        self.active_tab = WorkspaceTab::Setup;
                    }
                }
                WorkspaceTab::WaterLevels => {
                    if show_tab_water_levels(
                        ui,
                        &mut self.engine,
                        &mut self.state,
                        &theme,
                        lang,
                        &mut trigger_save_csv,
                    ) {
                        self.active_tab = WorkspaceTab::Setup;
                    }
                }
                WorkspaceTab::Analysis => {
                    if let Some(go_slug) = show_tab_analysis(
                        ui,
                        &mut self.engine,
                        &mut self.state,
                        &theme,
                        lang,
                        &mut trigger_save_residuals_csv,
                    ) {
                        self.active_tab = if go_slug {
                            WorkspaceTab::SlugLugeon
                        } else {
                            WorkspaceTab::Setup
                        };
                    }
                }
                WorkspaceTab::SlugLugeon => {
                    show_tab_slug_lugeon(ui, &mut self.engine, &mut self.state, &theme, lang)
                }
                WorkspaceTab::SitePlan => show_tab_site_plan(
                    ui,
                    &mut self.engine,
                    &mut self.state,
                    &theme,
                    lang,
                    &mut trigger_save_forecast_csv,
                ),
                WorkspaceTab::Reports => show_tab_reports(
                    ui,
                    &mut self.engine,
                    &mut self.state,
                    lang,
                    &mut trigger_save_pdf,
                    &mut trigger_save_html,
                    &mut trigger_save_md,
                    &mut trigger_save_svg,
                    &mut trigger_pick_logo,
                ),
                }
            });

        // Unsaved Changes Confirmation Modal (v2.3)
        if let Some(pending) = self.pending_action.clone() {
            let sr = ctx.content_rect();
            let scrim = egui::Area::new(egui::Id::unique("unsaved_confirm_scrim"))
                .order(egui::Order::Middle)
                .fixed_pos(sr.min)
                .show(&ctx, |ui| {
                    let (r, _) = ui.allocate_exact_size(sr.size(), Sense::click());
                    ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(72));
                });
            let _ = scrim;
            let target_lbl = match &pending {
                PendingProjectAction::NewProject => {
                    tr(lang, "a new blank project", "新建空白工程").to_owned()
                }
                PendingProjectAction::LoadSample(sk) => {
                    if lang == Lang::Zh {
                        format!("「{}」", sk.title_zh())
                    } else {
                        format!("'{}'", sk.title_en())
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                PendingProjectAction::OpenFile(p) => p
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_owned())
                    .unwrap_or_else(|| p.display().to_string()),
                PendingProjectAction::CloseWindow => {
                    tr(lang, "Exit AquiferCraft", "退出 AquiferCraft").to_owned()
                }
            };
            egui::Window::new(tr(lang, "Unsaved Changes", "当前工程有未保存的修改"))
                .id(egui::Id::unique("unsaved_confirm_modal"))
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(450.0, 155.0))
                .fade_in(false)
                .frame(
                    Frame::new()
                        .fill(theme.bg_card)
                        .stroke(Stroke::new(1.0, theme.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(18, 16)),
                )
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Current project has unsaved edits. Save before switching?",
                            "当前正在编辑的工程尚有未保存修改。切换到新工程前是否先保存？",
                        ))
                        .size(12.2)
                        .color(theme.text_primary),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{}: {target_lbl}",
                            tr(lang, "Target", "目标工程")
                        ))
                        .size(11.2)
                        .color(theme.text_muted),
                    );
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if secondary_button(ui, &theme, tr(lang, "Cancel", "取消")).clicked() {
                            self.pending_action = None;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary_button(
                                ui,
                                &theme,
                                tr(lang, "Save & Switch", "保存并切换"),
                            )
                            .clicked()
                            {
                                trigger_save_project = true;
                                save_then_action = Some(pending.clone());
                                self.pending_action = None;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(tr(
                                            lang,
                                            "Discard & Switch",
                                            "不保存并切换",
                                        ))
                                        .size(11.6)
                                        .color(theme.danger),
                                    )
                                    .stroke(Stroke::new(1.0, theme.danger.linear_multiply(0.45)))
                                    .fill(theme.danger.linear_multiply(0.08)),
                                )
                                .clicked()
                            {
                                self.pending_action = None;
                                match pending {
                                    PendingProjectAction::NewProject => self.reset_to_new_project(),
                                    PendingProjectAction::LoadSample(sk) => {
                                        self.execute_load_sample(sk)
                                    }
                                    #[cfg(not(target_arch = "wasm32"))]
                                    PendingProjectAction::OpenFile(p) => {
                                        self.open_project_from_path(&p);
                                    }
                                    PendingProjectAction::CloseWindow => {
                                        self.allow_close = true;
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                            }
                        });
                    });
                });
        }

        // Enlarged CAD Borehole & Aquifer Cross-Section Modal Viewer (called ONCE per frame!)
        render_cross_section_modal(
            &ctx,
            &theme,
            &self.engine.project,
            self.engine.active_pumping_test,
            self.engine.active_pumping_analysis,
            &mut self.cross_section_modal,
            lang,
        );

        show_logger_import_wizard_modal(
            &ctx,
            &theme,
            &mut self.engine,
            &mut self.state,
            lang,
        );

        // In-App Help, Keyboard Shortcuts & About Modal (F1)
        if self.show_help_modal {
            let sr = ctx.content_rect();
            let scrim_resp = egui::Area::new(egui::Id::unique("help_about_scrim"))
                .order(egui::Order::Middle)
                .fixed_pos(sr.min)
                .show(&ctx, |ui| {
                    let (r, resp) = ui.allocate_exact_size(sr.size(), Sense::click());
                    ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(72));
                    resp
                });
            if scrim_resp.inner.clicked() {
                self.show_help_modal = false;
            }
            let version_str = format!("v{}", env!("CARGO_PKG_VERSION"));
            let crash_log_path = if cfg!(windows) {
                "%APPDATA%\\AquiferCraft\\crash.log"
            } else {
                "~/.config/aquifercraft/crash.log"
            };
            egui::Window::new(tr(lang, "Help, Shortcuts & About", "帮助、快捷键与关于"))
                .id(egui::Id::unique("help_about_modal"))
                .order(egui::Order::Foreground)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(530.0, 420.0))
                .fade_in(false)
                .frame(
                    Frame::new()
                        .fill(theme.bg_card)
                        .stroke(Stroke::new(1.0, theme.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(18, 16)),
                )
                .show(&ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("AquiferCraft")
                                .size(17.5)
                                .strong()
                                .color(theme.text_primary),
                        );
                        egui::Frame::new()
                            .fill(theme.accent_soft)
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(&version_str)
                                        .monospace()
                                        .size(11.0)
                                        .color(theme.accent),
                                );
                            });
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Pure-Rust Cross-Platform Hydrogeology Workbench · Native Vector PDF Engine",
                            "纯 Rust 跨平台水文地质试验分析工作台 · 内置纯矢量 PDF 引擎",
                        ))
                        .size(11.4)
                        .color(theme.text_muted),
                    );
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);

                    section_eyebrow(
                        ui,
                        &theme,
                        tr(lang, "KEYBOARD SHORTCUTS", "快捷键速查"),
                    );
                    ui.add_space(4.0);
                    egui::Grid::new("help_shortcuts_grid")
                        .num_columns(2)
                        .spacing([18.0, 5.0])
                        .show(ui, |ui| {
                            let rows = [
                                ("Ctrl + N", tr(lang, "New blank project", "新建空白工程")),
                                ("Ctrl + O", tr(lang, "Open .aqc project file", "打开 .aqc 工程文件")),
                                (
                                    "Ctrl + S / Ctrl + Shift + S",
                                    tr(lang, "Save / Save As project", "保存 / 另存为工程"),
                                ),
                                ("Ctrl + Z / Ctrl + Y", tr(lang, "Undo / Redo", "撤销 / 重做")),
                                (
                                    "Ctrl + F",
                                    tr(
                                        lang,
                                        "Auto-fit active pumping model",
                                        "一键自动拟合当前抽水模型",
                                    ),
                                ),
                                (
                                    "Ctrl + 1 .. 7",
                                    tr(lang, "Switch workspace tabs 1..7", "快速切换 7 个工作区标签"),
                                ),
                                (
                                    "F1 / Esc",
                                    tr(
                                        lang,
                                        "Toggle / close Help & About",
                                        "打开或关闭帮助与关于窗口",
                                    ),
                                ),
                            ];
                            for (key, desc) in rows {
                                ui.label(
                                    RichText::new(key)
                                        .monospace()
                                        .size(11.0)
                                        .color(theme.accent),
                                );
                                ui.label(
                                    RichText::new(desc)
                                        .size(11.4)
                                        .color(theme.text_primary),
                                );
                                ui.end_row();
                            }
                        });

                    ui.add_space(10.0);
                    section_eyebrow(
                        ui,
                        &theme,
                        tr(lang, "RECOMMENDED WORKFLOW", "推荐工作流"),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Setup & Wells → Discharge → Water Levels → Pumping Analysis / Slug & Lugeon → Site Plan GIS → Reports (PDF/HTML/SVG/MD)",
                            "工程与井群 → 流量阶段 → 水位预处理 → 抽水解析 / 微水与压水 → 场地平面 GIS → 成果报告 (PDF/HTML/SVG/MD)",
                        ))
                        .size(11.2)
                        .color(theme.text_primary),
                    );

                    ui.add_space(10.0);
                    section_eyebrow(
                        ui,
                        &theme,
                        tr(lang, "MANUAL & DIAGNOSTICS", "手册与诊断"),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(format!(
                            "{}: docs/USER_MANUAL.md",
                            tr(lang, "User Manual", "用户手册")
                        ))
                        .monospace()
                        .size(11.0)
                        .color(theme.text_muted),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{}: {crash_log_path}",
                            tr(lang, "Crash Log", "崩溃日志")
                        ))
                        .monospace()
                        .size(11.0)
                        .color(theme.text_muted),
                    );

                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if secondary_button(
                            ui,
                            &theme,
                            tr(lang, "Copy Diagnostics", "复制诊断信息"),
                        )
                        .clicked()
                        {
                            let p = &self.engine.project;
                            let diag = format!(
                                "AquiferCraft {version_str}\nOS/Arch: {}/{}\nActive Tab: {:?}\nWells: {} | Pumping Tests: {} | Slug Tests: {} | Lugeon Tests: {}\nCrash Log: {crash_log_path}",
                                std::env::consts::OS,
                                std::env::consts::ARCH,
                                self.active_tab,
                                p.wells.len(),
                                p.pumping_tests.len(),
                                p.slug_tests.len(),
                                p.lugeon_tests.len(),
                            );
                            ctx.copy_text(diag);
                            self.state.status_banner = tr(
                                lang,
                                "Copied diagnostics to clipboard",
                                "已复制诊断信息到剪贴板",
                            )
                            .to_owned();
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primary_button(ui, &theme, tr(lang, "Close", "关闭")).clicked() {
                                self.show_help_modal = false;
                            }
                        });
                    });
                });
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            // Visual drop target overlay when hovering external files over the window
            let has_hovered_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
            if has_hovered_files {
                let sr = ctx.content_rect();
                egui::Area::new(egui::Id::unique("file_drop_overlay"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(sr.min)
                    .interactable(false)
                    .show(&ctx, |ui| {
                        let (r, _) = ui.allocate_exact_size(sr.size(), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(15, 98, 254, 34));
                        let box_r = Rect::from_center_size(r.center(), Vec2::new(460.0, 118.0));
                        p.rect_filled(box_r, CornerRadius::same(8), theme.bg_card);
                        p.rect_stroke(
                            box_r,
                            CornerRadius::same(8),
                            Stroke::new(2.0, theme.accent),
                            egui::StrokeKind::Inside,
                        );
                        p.text(
                            box_r.center() - Vec2::new(0.0, 12.0),
                            Align2::CENTER_CENTER,
                            tr(
                                lang,
                                "Drop File to Open or Import",
                                "释放文件以打开工程或导入数据",
                            ),
                            FontId::proportional(15.0),
                            theme.accent,
                        );
                        p.text(
                            box_r.center() + Vec2::new(0.0, 16.0),
                            Align2::CENTER_CENTER,
                            tr(
                                lang,
                                "Supports .aqc project · Single or batch multi-well .csv / .tsv / .xlsx / .dxf",
                                "支持 .aqc 工程文件 · 单文件或批量多井 .csv / .tsv / .xlsx / .dxf 实测数据",
                            ),
                            FontId::proportional(11.4),
                            theme.text_muted,
                        );
                    });
            }

            // Native Drag-and-Drop file dispatch (supports single file + batch multi-well CSV drop)
            let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect()
            });
            let mut batch_csvs: Vec<std::path::PathBuf> = Vec::new();
            let mut other_drops: Vec<std::path::PathBuf> = Vec::new();
            let mut dropped_project: Option<std::path::PathBuf> = None;
            for path in dropped {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext == "aqc" || ext == "json" {
                    dropped_project = Some(path);
                    break;
                } else if matches!(ext.as_str(), "csv" | "tsv" | "txt") {
                    batch_csvs.push(path);
                } else {
                    other_drops.push(path);
                }
            }
            if let Some(proj_path) = dropped_project {
                if self.engine.is_dirty {
                    self.pending_action = Some(PendingProjectAction::OpenFile(proj_path));
                } else {
                    self.open_project_from_path(&proj_path);
                }
            } else {
                if batch_csvs.len() >= 2
                    && !matches!(self.active_tab, WorkspaceTab::Discharge | WorkspaceTab::SlugLugeon)
                {
                    self.apply_batch_well_csv_import(&batch_csvs);
                } else {
                    other_drops.extend(batch_csvs);
                }
                for path in other_drops {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if matches!(ext.as_str(), "csv" | "tsv" | "txt" | "xlsx" | "dxf") {
                        let target = if ext == "dxf" {
                            ImportTarget::WellsDxfCsv
                        } else {
                            match self.active_tab {
                                WorkspaceTab::Discharge => ImportTarget::DischargeCsv,
                                WorkspaceTab::SlugLugeon => {
                                    if self.engine.project.slug_tests.is_empty()
                                        && !self.engine.project.lugeon_tests.is_empty()
                                    {
                                        ImportTarget::LugeonCsv
                                    } else {
                                        ImportTarget::SlugCsv
                                    }
                                }
                                _ => ImportTarget::AutoOrSeries,
                            }
                        };
                        self.apply_import_from_path(target, &path);
                    } else if ext == "png" && self.active_tab == WorkspaceTab::Reports {
                        self.apply_logo_png_from_path(&path);
                    } else {
                        self.state.status_banner = format!(
                            "{}: .{}",
                            tr(lang, "Unsupported dropped file", "不支持的拖放文件类型"),
                            ext
                        );
                    }
                }
            }

            if let Some(rp) = trigger_open_recent {
                let path = std::path::PathBuf::from(rp);
                if self.engine.is_dirty {
                    self.pending_action = Some(PendingProjectAction::OpenFile(path));
                } else {
                    self.open_project_from_path(&path);
                }
            }
            if let Some(act) = self.handle_native_file_actions(
                &ctx,
                trigger_open_project,
                trigger_save_project,
                trigger_save_project_as,
                save_then_action,
                trigger_import_file,
                trigger_batch_import_csvs,
                trigger_pick_logo,
                import_target,
                trigger_save_pdf,
                trigger_save_html,
                trigger_save_md,
                trigger_save_svg,
                trigger_save_csv,
                trigger_save_discharge_csv,
                trigger_save_residuals_csv,
                trigger_save_forecast_csv,
            ) {
                match act {
                    PendingProjectAction::NewProject => self.reset_to_new_project(),
                    PendingProjectAction::LoadSample(sk) => self.execute_load_sample(sk),
                    PendingProjectAction::OpenFile(p) => self.open_project_from_path(&p),
                    PendingProjectAction::CloseWindow => {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }

        // Edge/corner resize hit-zones for frameless desktop window
        let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_max {
            let sr = ctx.content_rect();
            let edge = 5.0_f32;
            let corner = 12.0_f32;
            let zones = [
                (Rect::from_min_max(sr.left_top(), Pos2::new(sr.left() + corner, sr.top() + corner)), egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe),
                (Rect::from_min_max(Pos2::new(sr.right() - corner, sr.top()), Pos2::new(sr.right(), sr.top() + corner)), egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw),
                (Rect::from_min_max(Pos2::new(sr.left(), sr.bottom() - corner), Pos2::new(sr.left() + corner, sr.bottom())), egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw),
                (Rect::from_min_max(Pos2::new(sr.right() - corner, sr.bottom() - corner), sr.right_bottom()), egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe),
                (Rect::from_min_max(Pos2::new(sr.left(), sr.top() + corner), Pos2::new(sr.left() + edge, sr.bottom() - corner)), egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal),
                (Rect::from_min_max(Pos2::new(sr.right() - edge, sr.top() + corner), Pos2::new(sr.right(), sr.bottom() - corner)), egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal),
                (Rect::from_min_max(Pos2::new(sr.left() + corner, sr.bottom() - edge), Pos2::new(sr.right() - corner, sr.bottom())), egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical),
            ];
            for (zi, (zr, rdir, cursor)) in zones.into_iter().enumerate() {
                let zresp = ui.interact(zr, ui.scope_id().with(("frameless_resize", zi)), Sense::click_and_drag());
                if zresp.hovered() || zresp.dragged() {
                    ctx.set_cursor_icon(cursor);
                }
                if zresp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(rdir));
                }
            }
            ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                ui.scope_id().with("frameless_outer_border"),
            ))
            .rect_stroke(sr, 0.0, Stroke::new(1.0, theme.border), egui::StrokeKind::Inside);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_project_from_path(&mut self, path: &std::path::Path) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let res = self.engine.dispatch(EngineCommand::LoadProjectJson(text));
                if res.ok {
                    self.has_open_project = true;
                    self.engine.mark_saved();
                    self.current_file_path = Some(path.to_path_buf());
                    record_recent_file(&mut self.recent_files, path);
                    self.active_tab = if !self.engine.project.pumping_tests.is_empty() {
                        WorkspaceTab::Analysis
                    } else if !self.engine.project.slug_tests.is_empty()
                        || !self.engine.project.lugeon_tests.is_empty()
                    {
                        WorkspaceTab::SlugLugeon
                    } else {
                        WorkspaceTab::Setup
                    };
                    self.state.status_banner = format!(
                        "{}: {}",
                        tr(self.lang, "Opened project", "已打开工程"),
                        path.display()
                    );
                } else {
                    self.state.status_banner = res.message;
                }
            }
            Err(e) => self.state.status_banner = format!("Read error: {e}"),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_save_project_to_path(&mut self, path: &std::path::Path) -> bool {
        match self.engine.export_json() {
            Ok(json) => match std::fs::write(path, json) {
                Ok(()) => {
                    self.engine.mark_saved();
                    self.current_file_path = Some(path.to_path_buf());
                    record_recent_file(&mut self.recent_files, path);
                    self.state.status_banner = format!(
                        "{}: {}",
                        tr(self.lang, "Saved", "已保存"),
                        path.display()
                    );
                    true
                }
                Err(e) => {
                    self.state.status_banner = format!("Save error: {e}");
                    false
                }
            },
            Err(e) => {
                self.state.status_banner = format!("Serialize error: {e}");
                false
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_import_from_path(&mut self, import_target: ImportTarget, path: &std::path::Path) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "xlsx" => match std::fs::read(path) {
                Ok(bytes) => match aquifer_io::read_xlsx_tables(&bytes) {
                    Ok(tables) => {
                        if let Some(first) = tables.first() {
                            let sheet_to_csv = |rows: &[Vec<String>]| -> String {
                                rows.iter()
                                    .map(|r| {
                                        r.iter()
                                            .map(|cell| {
                                                if cell.contains(',') || cell.contains('"') {
                                                    format!("\"{}\"", cell.replace('"', "\"\""))
                                                } else {
                                                    cell.clone()
                                                }
                                            })
                                            .collect::<Vec<_>>()
                                            .join(",")
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            };
                            match import_target {
                                ImportTarget::WellsDxfCsv => {
                                    self.active_tab = WorkspaceTab::Setup;
                                    let res = self.engine.dispatch(EngineCommand::ImportWellsCsv {
                                        csv_text: sheet_to_csv(&first.rows),
                                    });
                                    self.state.status_banner = res.message;
                                }
                                ImportTarget::DischargeCsv => {
                                    self.active_tab = WorkspaceTab::Discharge;
                                    let res = self.engine.dispatch(EngineCommand::ImportDischargeCsv {
                                        test_idx: self.engine.active_pumping_test,
                                        csv_text: sheet_to_csv(&first.rows),
                                    });
                                    self.state.status_banner = res.message;
                                }
                                ImportTarget::SlugCsv => {
                                    self.active_tab = WorkspaceTab::SlugLugeon;
                                    let res = self.engine.dispatch(EngineCommand::ImportSlugCsv {
                                        test_idx: self.engine.active_slug_test,
                                        csv_text: sheet_to_csv(&first.rows),
                                    });
                                    self.state.status_banner = res.message;
                                }
                                ImportTarget::LugeonCsv => {
                                    self.active_tab = WorkspaceTab::SlugLugeon;
                                    let res = self.engine.dispatch(EngineCommand::ImportLugeonCsv {
                                        test_idx: self.engine.active_lugeon_test,
                                        csv_text: sheet_to_csv(&first.rows),
                                    });
                                    self.state.status_banner = res.message;
                                }
                                ImportTarget::RecoveryCsv => {
                                    self.active_tab = WorkspaceTab::WaterLevels;
                                    self.state.water_level_edit_recovery = true;
                                    let res = self.engine.dispatch(EngineCommand::ImportRecoveryCsv {
                                        test_idx: self.engine.active_pumping_test,
                                        series_idx: self.state.selected_series_idx,
                                        csv_text: sheet_to_csv(&first.rows),
                                    });
                                    self.state.status_banner = res.message;
                                }
                                ImportTarget::AutoOrSeries => {
                                    if self.active_tab == WorkspaceTab::WaterLevels
                                        && self.state.water_level_edit_recovery
                                    {
                                        let res = self.engine.dispatch(EngineCommand::ImportRecoveryCsv {
                                            test_idx: self.engine.active_pumping_test,
                                            series_idx: self.state.selected_series_idx,
                                            csv_text: sheet_to_csv(&first.rows),
                                        });
                                        self.state.status_banner = res.message;
                                    } else {
                                        match extract_series_from_table(
                                            first,
                                            0,
                                            1,
                                            self.engine.project.units.time,
                                            self.engine.project.units.drawdown,
                                        ) {
                                            Ok(samples) => self.import_samples_to_active(samples),
                                            Err(e) => {
                                                self.state.status_banner = format!("XLSX parse error: {e}")
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            self.state.status_banner =
                                tr(self.lang, "XLSX workbook contains no sheets", "XLSX 文件中未找到工作表")
                                    .to_owned();
                        }
                    }
                    Err(e) => self.state.status_banner = format!("XLSX read error: {e}"),
                },
                Err(e) => self.state.status_banner = format!("Read error: {e}"),
            },
            "dxf" => match std::fs::read_to_string(path) {
                Ok(txt) => {
                    let dxf = aquifer_io::parse_ascii_dxf(
                        &txt,
                        self.engine.project.units.dimensions,
                    );
                    let mut added_wells = 0usize;
                    for (wx, wy) in &dxf.points {
                        let dup = self
                            .engine
                            .project
                            .wells
                            .iter()
                            .any(|w| (w.x_m - wx).hypot(w.y_m - wy) < 0.1);
                        if !dup {
                            let n = self.engine.project.wells.len() + 1;
                            self.engine.dispatch(EngineCommand::AddWell(
                                aquifer_core::project::Well {
                                    id: format!("dxf_w_{n}"),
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
                                },
                            ));
                            added_wells += 1;
                        }
                    }
                    let bounds = aquifer_io::dxf_lines_to_boundaries(
                        &dxf.polylines,
                        aquifer_math::pumping::LinearBoundaryKind::BarrierNoFlow,
                    );
                    let added_bounds = bounds.len();
                    for b in bounds {
                        self.engine.dispatch(EngineCommand::AddBoundary(b));
                    }
                    self.active_tab = WorkspaceTab::Setup;
                    self.state.status_banner = format!(
                        "{}: {} {} / {} {}",
                        tr(self.lang, "Imported DXF", "已导入 DXF"),
                        added_wells,
                        tr(self.lang, "wells", "口井"),
                        added_bounds,
                        tr(self.lang, "boundaries", "条边界")
                    );
                }
                Err(e) => self.state.status_banner = format!("DXF read error: {e}"),
            },
            _ => match std::fs::read_to_string(path) {
                Ok(txt) => match import_target {
                    ImportTarget::SlugCsv => {
                        self.active_tab = WorkspaceTab::SlugLugeon;
                        let res = self.engine.dispatch(EngineCommand::ImportSlugCsv {
                            test_idx: self.engine.active_slug_test,
                            csv_text: txt,
                        });
                        self.state.status_banner = res.message;
                    }
                    ImportTarget::DischargeCsv => {
                        self.active_tab = WorkspaceTab::Discharge;
                        let res = self.engine.dispatch(EngineCommand::ImportDischargeCsv {
                            test_idx: self.engine.active_pumping_test,
                            csv_text: txt,
                        });
                        self.state.status_banner = res.message;
                    }
                    ImportTarget::LugeonCsv => {
                        self.active_tab = WorkspaceTab::SlugLugeon;
                        let res = self.engine.dispatch(EngineCommand::ImportLugeonCsv {
                            test_idx: self.engine.active_lugeon_test,
                            csv_text: txt,
                        });
                        self.state.status_banner = res.message;
                    }
                    ImportTarget::WellsDxfCsv => {
                        self.active_tab = WorkspaceTab::Setup;
                        let res = self.engine.dispatch(EngineCommand::ImportWellsCsv {
                            csv_text: txt,
                        });
                        self.state.status_banner = res.message;
                    }
                    ImportTarget::RecoveryCsv => {
                        self.active_tab = WorkspaceTab::WaterLevels;
                        self.state.water_level_edit_recovery = true;
                        let res = self.engine.dispatch(EngineCommand::ImportRecoveryCsv {
                            test_idx: self.engine.active_pumping_test,
                            series_idx: self.state.selected_series_idx,
                            csv_text: txt,
                        });
                        self.state.status_banner = res.message;
                    }
                    ImportTarget::AutoOrSeries => {
                        let res = if self.active_tab == WorkspaceTab::WaterLevels
                            && self.state.water_level_edit_recovery
                        {
                            self.engine.dispatch(EngineCommand::ImportRecoveryCsv {
                                test_idx: self.engine.active_pumping_test,
                                series_idx: self.state.selected_series_idx,
                                csv_text: txt,
                            })
                        } else {
                            self.engine.dispatch(EngineCommand::ImportDelimitedSeries {
                                test_idx: self.engine.active_pumping_test,
                                series_idx: self.state.selected_series_idx,
                                csv_text: txt,
                            })
                        };
                        self.state.status_banner = res.message;
                    }
                },
                Err(e) => self.state.status_banner = format!("File read error: {e}"),
            },
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_batch_well_csv_import(&mut self, paths: &[std::path::PathBuf]) {
        let mut files: Vec<(String, String)> = Vec::new();
        for p in paths {
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("unknown.csv")
                .to_owned();
            match std::fs::read_to_string(p) {
                Ok(txt) => files.push((fname, txt)),
                Err(e) => {
                    self.state.status_banner = format!("File read error: {fname}: {e}");
                    return;
                }
            }
        }
        let res = self.engine.dispatch(EngineCommand::BatchImportWellCsvs {
            test_idx: self.engine.active_pumping_test,
            files,
        });
        if res.ok && !matches!(self.active_tab, WorkspaceTab::Analysis | WorkspaceTab::WaterLevels)
        {
            self.active_tab = WorkspaceTab::WaterLevels;
        }
        self.state.status_banner = res.message;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn apply_logo_png_from_path(&mut self, path: &std::path::Path) {
        match std::fs::read(path) {
            Ok(bytes) => {
                if bytes.len() > 2 * 1024 * 1024 {
                    self.state.status_banner = tr(
                        self.lang,
                        "Logo PNG error: file exceeds 2 MB limit",
                        "Logo 加载失败: PNG 文件不能超过 2 MB",
                    )
                    .to_owned();
                    return;
                }
                match image::load_from_memory(&bytes) {
                    Ok(img) => {
                        let (w, h) = (img.width(), img.height());
                        self.engine.project.metadata.logo_png_base64 =
                            Some(aquifer_core::project::encode_base64(&bytes));
                        self.state.cached_logo_tex = None;
                        self.engine.is_dirty = true;
                        self.state.status_banner = if self.lang == Lang::Zh {
                            format!("已加载单位 Logo ({w}×{h} PNG)")
                        } else {
                            format!("Loaded organization logo ({w}x{h} PNG)")
                        };
                    }
                    Err(e) => {
                        self.state.status_banner = format!("Logo PNG error: {e}");
                    }
                }
            }
            Err(e) => {
                self.state.status_banner = format!("Read error: {e}");
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::too_many_arguments)]
    fn handle_native_file_actions(
        &mut self,
        ctx: &Context,
        open_proj: bool,
        save_proj: bool,
        save_proj_as: bool,
        save_then_action: Option<PendingProjectAction>,
        import_file: bool,
        batch_import_csvs: bool,
        pick_logo: bool,
        import_target: ImportTarget,
        save_pdf: bool,
        save_html: bool,
        save_md: bool,
        save_svg: bool,
        save_csv: bool,
        save_discharge_csv: bool,
        save_residuals_csv: bool,
        save_forecast_csv: bool,
    ) -> Option<PendingProjectAction> {
        let mut completed_action: Option<PendingProjectAction> = None;

        // 1. Poll any in-flight asynchronous OS file dialog without blocking the UI thread.
        let recv_state = self
            .pending_dialog
            .as_ref()
            .map(|(_, rx)| rx.try_recv());
        match recv_state {
            Some(Ok(Some(path))) => {
                if let Some((kind, _)) = self.pending_dialog.take() {
                    match kind {
                        PendingDialogKind::OpenProject => self.open_project_from_path(&path),
                        PendingDialogKind::SaveProject { then_action } => {
                            if self.apply_save_project_to_path(&path) {
                                completed_action = then_action;
                            }
                        }
                        PendingDialogKind::ImportFile(target) => {
                            self.apply_import_from_path(target, &path);
                        }
                        PendingDialogKind::PickLogoPng => {
                            self.apply_logo_png_from_path(&path);
                        }
                        PendingDialogKind::SavePdf => {
                            let bytes = self.engine.export_pdf_lang(self.lang == Lang::Zh);
                            let kb = (bytes.len() as f64) / 1024.0;
                            self.state.status_banner = match std::fs::write(&path, &bytes) {
                                Ok(()) => format!(
                                    "{} ({kb:.1} KB): {}",
                                    tr(self.lang, "Exported Pure-Rust PDF", "已导出 PDF 报告"),
                                    path.display()
                                ),
                                Err(e) => format!("PDF export error: {e}"),
                            };
                        }
                        PendingDialogKind::SaveHtml => {
                            let html = self.engine.export_html();
                            self.state.status_banner = match std::fs::write(&path, html) {
                                Ok(()) => format!("Exported HTML: {}", path.display()),
                                Err(e) => format!("HTML export error: {e}"),
                            };
                        }
                        PendingDialogKind::SaveMd => {
                            let md = self.engine.export_markdown();
                            self.state.status_banner = match std::fs::write(&path, md) {
                                Ok(()) => format!("Exported Markdown: {}", path.display()),
                                Err(e) => format!("Markdown export error: {e}"),
                            };
                        }
                        PendingDialogKind::SaveSvg => {
                            let svg = self.engine.export_svg();
                            self.state.status_banner = match std::fs::write(&path, svg) {
                                Ok(()) => format!("Exported SVG: {}", path.display()),
                                Err(e) => format!("SVG export error: {e}"),
                            };
                        }
                        PendingDialogKind::SaveCsv { is_recovery } => {
                            if let Some(pt) = self
                                .engine
                                .project
                                .pumping_tests
                                .get(self.engine.active_pumping_test)
                                && let Some(ts) = pt.series.get(self.state.selected_series_idx)
                            {
                                let u = &self.engine.project.units;
                                let (x_hdr, y_hdr, pts): (String, String, Vec<(f64, f64)>) =
                                    if is_recovery {
                                        (
                                            format!("t'_{}", u.time),
                                            format!("s'_{}", u.drawdown),
                                            ts.recovery_series
                                                .iter()
                                                .map(|&(tp, sp)| {
                                                    (u.time.from_si(tp), u.drawdown.from_si(sp))
                                                })
                                                .collect(),
                                        )
                                    } else {
                                        (
                                            format!("t_{}", u.time),
                                            format!("s_{}", u.drawdown),
                                            ts.drawdown_series
                                                .iter()
                                                .map(|&(t, s)| {
                                                    (u.time.from_si(t), u.drawdown.from_si(s))
                                                })
                                                .collect(),
                                        )
                                    };
                                let csv = aquifer_io::export_series_csv(&x_hdr, &y_hdr, &pts);
                                self.state.status_banner = match std::fs::write(&path, csv) {
                                    Ok(()) => format!("Exported CSV: {}", path.display()),
                                    Err(e) => format!("CSV export error: {e}"),
                                };
                            }
                        }
                        PendingDialogKind::SaveDischargeCsv => {
                            if let Some(pt) = self
                                .engine
                                .project
                                .pumping_tests
                                .get(self.engine.active_pumping_test)
                            {
                                let u = &self.engine.project.units;
                                let pts: Vec<(f64, f64)> = pt
                                    .discharge_schedule
                                    .iter()
                                    .map(|s| (u.time.from_si(s.start_time_s), u.discharge.from_si(s.rate_m3s)))
                                    .collect();
                                let csv = aquifer_io::export_series_csv(
                                    &format!("t_{}", u.time),
                                    &format!("Q_{}", u.discharge),
                                    &pts,
                                );
                                self.state.status_banner = match std::fs::write(&path, csv) {
                                    Ok(()) => format!("Exported Discharge CSV: {}", path.display()),
                                    Err(e) => format!("Discharge CSV export error: {e}"),
                                };
                            }
                        }
                        PendingDialogKind::SaveResidualsCsv => {
                            let csv = self.engine.export_residuals_csv();
                            self.state.status_banner = match std::fs::write(&path, csv) {
                                Ok(()) => format!("Exported Residuals CSV: {}", path.display()),
                                Err(e) => format!("Residuals CSV export error: {e}"),
                            };
                        }
                        PendingDialogKind::SaveForecastCsv => {
                            let csv = self.engine.export_forecast_csv();
                            self.state.status_banner = match std::fs::write(&path, csv) {
                                Ok(()) => format!("Exported Forecast CSV: {}", path.display()),
                                Err(e) => format!("Forecast CSV export error: {e}"),
                            };
                        }
                    }
                }
            }
            Some(Ok(None)) | Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.pending_dialog = None;
                self.state.status_banner.clear();
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            None => {}
        }

        // 1b. Poll any in-flight multi-file batch CSV picker.
        let multi_state = self.pending_multi_dialog.as_ref().map(|rx| rx.try_recv());
        match multi_state {
            Some(Ok(paths)) => {
                self.pending_multi_dialog = None;
                if paths.is_empty() {
                    self.state.status_banner.clear();
                } else {
                    self.apply_batch_well_csv_import(&paths);
                }
            }
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.pending_multi_dialog = None;
                self.state.status_banner.clear();
            }
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            None => {}
        }

        // 2. Direct save to known path executes immediately without opening a dialog.
        if save_proj && !save_proj_as
            && let Some(existing) = self.current_file_path.clone()
        {
            if self.apply_save_project_to_path(&existing) {
                return save_then_action.or(completed_action);
            }
            return completed_action;
        }

        // 3. Determine whether any requested action needs a new native file dialog.
        let any_dialog_req = open_proj
            || save_proj
            || save_proj_as
            || import_file
            || batch_import_csvs
            || pick_logo
            || save_pdf
            || save_html
            || save_md
            || save_svg
            || save_csv
            || save_discharge_csv
            || save_residuals_csv
            || save_forecast_csv;
        if !any_dialog_req {
            return completed_action;
        }
        if self.pending_dialog.is_some() || self.pending_multi_dialog.is_some() {
            self.state.status_banner = tr(
                self.lang,
                "A file dialog is already open — finish or cancel it first",
                "已有文件对话框处于打开状态，请先完成或关闭",
            )
            .to_owned();
            return completed_action;
        }

        if batch_import_csvs {
            self.pending_multi_dialog = Some(crate::file_dialog::pick_files_async(
                crate::file_dialog::OwnedFileFilter::new(
                    "Multi-Well Water Level CSVs (CSV/TSV/TXT)",
                    &["csv", "tsv", "txt"],
                ),
            ));
            self.state.status_banner = tr(
                self.lang,
                "File dialog opened...",
                "已打开系统文件对话框...",
            )
            .to_owned();
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
            return completed_action;
        }

        let start_open = |filter: crate::file_dialog::OwnedFileFilter, kind: PendingDialogKind| {
            (kind, crate::file_dialog::pick_file_async(filter))
        };
        let start_save = |filter: crate::file_dialog::OwnedFileFilter,
                          default_name: &str,
                          kind: PendingDialogKind| {
            (
                kind,
                crate::file_dialog::save_file_async(filter, default_name.to_owned()),
            )
        };

        let spawned = if open_proj {
            Some(start_open(
                crate::file_dialog::OwnedFileFilter::new(
                    "AquiferCraft Project",
                    &["aqc", "json"],
                ),
                PendingDialogKind::OpenProject,
            ))
        } else if save_proj || save_proj_as {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new(
                    "AquiferCraft Project",
                    &["aqc", "json"],
                ),
                "project.aqc",
                PendingDialogKind::SaveProject {
                    then_action: save_then_action,
                },
            ))
        } else if import_file {
            let filter = match import_target {
                ImportTarget::WellsDxfCsv => crate::file_dialog::OwnedFileFilter::new(
                    "Wells & Boundaries (CSV/DXF/XLSX)",
                    &["csv", "txt", "dxf", "xlsx"],
                ),
                ImportTarget::DischargeCsv => crate::file_dialog::OwnedFileFilter::new(
                    "Discharge Schedule (CSV/XLSX/TXT)",
                    &["csv", "txt", "xlsx"],
                ),
                ImportTarget::SlugCsv => crate::file_dialog::OwnedFileFilter::new(
                    "Slug Test Data (CSV/XLSX/TXT)",
                    &["csv", "txt", "xlsx"],
                ),
                ImportTarget::LugeonCsv => crate::file_dialog::OwnedFileFilter::new(
                    "Lugeon Packer Stages (CSV/XLSX/TXT)",
                    &["csv", "txt", "xlsx"],
                ),
                ImportTarget::AutoOrSeries => crate::file_dialog::OwnedFileFilter::new(
                    "Water Levels (CSV/XLSX/TXT/ASC)",
                    &["csv", "txt", "asc", "xlsx", "dxf"],
                ),
                ImportTarget::RecoveryCsv => crate::file_dialog::OwnedFileFilter::new(
                    "Recovery Time Series (CSV/XLSX/TXT)",
                    &["csv", "txt", "asc", "xlsx"],
                ),
            };
            Some(start_open(filter, PendingDialogKind::ImportFile(import_target)))
        } else if pick_logo {
            Some(start_open(
                crate::file_dialog::OwnedFileFilter::new("Organization Logo (PNG)", &["png"]),
                PendingDialogKind::PickLogoPng,
            ))
        } else if save_pdf {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("PDF Report", &["pdf"]),
                "AquiferCraft_Report.pdf",
                PendingDialogKind::SavePdf,
            ))
        } else if save_html {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("HTML Report", &["html"]),
                "AquiferCraft_Report.html",
                PendingDialogKind::SaveHtml,
            ))
        } else if save_md {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("Markdown Report", &["md"]),
                "AquiferCraft_Report.md",
                PendingDialogKind::SaveMd,
            ))
        } else if save_svg {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("Vector SVG Figure", &["svg"]),
                "AquiferCraft_Figure.svg",
                PendingDialogKind::SaveSvg,
            ))
        } else if save_csv {
            let has_series = self
                .engine
                .project
                .pumping_tests
                .get(self.engine.active_pumping_test)
                .and_then(|pt| pt.series.get(self.state.selected_series_idx))
                .is_some();
            if has_series {
                let is_recovery = self.state.water_level_edit_recovery;
                let default_name = if is_recovery {
                    "well_recovery.csv"
                } else {
                    "well_series.csv"
                };
                Some(start_save(
                    crate::file_dialog::OwnedFileFilter::new("CSV Time Series", &["csv"]),
                    default_name,
                    PendingDialogKind::SaveCsv { is_recovery },
                ))
            } else {
                None
            }
        } else if save_discharge_csv {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("Discharge Schedule CSV", &["csv"]),
                "discharge_schedule.csv",
                PendingDialogKind::SaveDischargeCsv,
            ))
        } else if save_residuals_csv {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new("Residuals & Fit Table CSV", &["csv"]),
                "pumping_residuals.csv",
                PendingDialogKind::SaveResidualsCsv,
            ))
        } else if save_forecast_csv {
            Some(start_save(
                crate::file_dialog::OwnedFileFilter::new(
                    "Forecast Schemes & Well Design CSV",
                    &["csv"],
                ),
                "forecast_schemes.csv",
                PendingDialogKind::SaveForecastCsv,
            ))
        } else {
            None
        };

        if let Some(pair) = spawned {
            self.pending_dialog = Some(pair);
            self.state.status_banner = tr(
                self.lang,
                "File dialog opened...",
                "已打开系统文件对话框...",
            )
            .to_owned();
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }

        completed_action
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn import_samples_to_active(&mut self, samples: Vec<TimeLevelSample>) {
        let res = self.engine.dispatch(EngineCommand::ImportSeriesSamples {
            test_idx: self.engine.active_pumping_test,
            series_idx: self.state.selected_series_idx,
            samples,
        });
        self.state.status_banner = res.message;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headless_ui_renders_all_tabs_and_samples_without_panic() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.lang = Lang::En;

        let tabs = [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
            WorkspaceTab::Analysis,
            WorkspaceTab::SlugLugeon,
            WorkspaceTab::SitePlan,
            WorkspaceTab::Reports,
        ];

        for (i, &kind) in SampleKind::ALL.iter().enumerate() {
            let out = app.engine.dispatch(EngineCommand::LoadSample(kind));
            assert!(out.ok);
            app.lang = if i % 2 == 0 { Lang::En } else { Lang::Zh };
            app.theme_mode = if i % 2 == 0 {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            for tab in tabs {
                app.active_tab = tab;
                let mut full_output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    app.update_ui(ui);
                });
                assert!(
                    !full_output.shapes.is_empty(),
                    "expected rendered shapes for {kind:?} tab {tab:?}"
                );
                full_output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn user_journey_e2e_covers_full_workflow_and_edge_cases() {
        use aquifer_core::project::{SlugMethod, Well, WellRole};
        use aquifer_math::pumping::{LinearBoundary2D, LinearBoundaryKind};
        use egui::{Pos2, Rect, RawInput};

        let ctx = egui::Context::default();
        let raw_1440 = || RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            ..Default::default()
        };
        let mut app = AquiferCraftApp::new();
        app.lang = Lang::Zh;

        // 1. Blank project via reset_to_new_project() -> verify truly empty (0 wells, 0 tests, empty metadata & telemetry)
        app.state.hover_telemetry = "stale telemetry".to_owned();
        app.reset_to_new_project();
        assert_eq!(app.active_tab, WorkspaceTab::Setup);
        assert!(app.engine.project.wells.is_empty());
        assert!(app.engine.project.pumping_tests.is_empty());
        assert!(app.engine.project.slug_tests.is_empty());
        assert!(app.engine.project.lugeon_tests.is_empty());
        assert!(app.engine.project.metadata.name.is_empty());
        assert!(app.state.hover_telemetry.is_empty());
        app.engine.project.metadata.name = "E2E 用户全流程测试".to_owned();
        app.engine.project.metadata.lithology = "Fine Sand".to_owned();
        let _ = app.engine.dispatch(EngineCommand::AddWell(Well {
            id: "pw_e2e".to_owned(),
            name: "PW-E2E".to_owned(),
            role: WellRole::Pumping,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 105.0,
            casing_radius_m: 0.15,
            borehole_radius_m: 0.22,
            screen_top_depth_m: 10.0,
            screen_bottom_depth_m: 34.0,
            static_water_depth_m: 4.5,
            aquifer_top_depth_m: 8.0,
            aquifer_thickness_m: 28.0,
        }));
        let _ = app.engine.dispatch(EngineCommand::AddWell(Well {
            id: "mw_1".to_owned(),
            name: "MW-1".to_owned(),
            role: WellRole::Observation,
            x_m: 20.0,
            y_m: 0.0,
            ground_elevation_m: 105.2,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.09,
            screen_top_depth_m: 14.0,
            screen_bottom_depth_m: 24.0, // partial penetration
            static_water_depth_m: 4.5,
            aquifer_top_depth_m: 8.0,
            aquifer_thickness_m: 28.0,
        }));
        let _ = app.engine.dispatch(EngineCommand::AddWell(Well {
            id: "mw_2".to_owned(),
            name: "MW-2".to_owned(),
            role: WellRole::Observation,
            x_m: 55.0,
            y_m: 15.0,
            ground_elevation_m: 104.8,
            casing_radius_m: 0.05,
            borehole_radius_m: 0.09,
            screen_top_depth_m: 10.0,
            screen_bottom_depth_m: 34.0,
            static_water_depth_m: 4.6,
            aquifer_top_depth_m: 8.0,
            aquifer_thickness_m: 28.0,
        }));

        // 2. Render blank-turned-custom project across ALL tabs (verifies zero empty-state panics!)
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
            let mut out = ctx.run_ui(raw_1440(), |ui| app.update_ui(ui));
            out.textures_delta.clear();
        }

        // 3. Add boundaries, pumping test, slug test, lugeon test, CSV import, unit conversions
        let _ = app.engine.dispatch(EngineCommand::AddBoundary(LinearBoundary2D {
            name: "West Fault".to_owned(),
            kind: LinearBoundaryKind::BarrierNoFlow,
            x1_m: -80.0,
            y1_m: -120.0,
            x2_m: -80.0,
            y2_m: 120.0,
        }));
        let _ = app.engine.dispatch(EngineCommand::AddPumpingTest {
            name: "E2E Pumping".to_owned(),
            pumping_well_id: "pw_e2e".to_owned(),
            aquifer_kind: AquiferKind::Confined,
            aquifer_thickness_m: 28.0,
        });
        let _ = app.engine.dispatch(EngineCommand::AddSlugTest {
            name: "E2E Slug".to_owned(),
            well_id: "mw_1".to_owned(),
            method: SlugMethod::Hvorslev,
        });
        let slug_csv = "# 时间(s), 水头(m)\n0, 0.85\n5, 0.64\n12, 0.45\n25, 0.27\n45, 0.13\n75, 0.05\n";
        assert!(
            app.engine
                .dispatch(EngineCommand::ImportSlugCsv {
                    test_idx: 0,
                    csv_text: slug_csv.to_owned(),
                })
                .ok
        );
        let _ = app.engine.dispatch(EngineCommand::AddLugeonTest {
            name: "E2E Lugeon".to_owned(),
            borehole_id: "mw_2".to_owned(),
        });

        // 4. Unit switching roundtrip preserves physical aquifer thickness b
        let b_si_before = app.engine.project.pumping_tests[0].aquifer_thickness_m;
        for preset in [UnitPreset::MetricSi, UnitPreset::UsCustomary, UnitPreset::MetricHydroDay] {
            assert!(
                app.engine
                    .dispatch(EngineCommand::SetUnits {
                        units: UnitConfig::from_preset(preset),
                        convert_existing: true,
                    })
                    .ok
            );
        }
        let b_si_after = app.engine.project.pumping_tests[0].aquifer_thickness_m;
        assert!(
            (b_si_after - b_si_before).abs() < 1e-6,
            "unit roundtrip drifted b: {b_si_before} vs {b_si_after}"
        );

        // 5. Enlarged cross-section modal opens, renders in both scale modes & themes, and closes cleanly
        app.cross_section_modal.open = true;
        for true_scale in [false, true] {
            app.cross_section_modal.true_distance_scale = true_scale;
            app.theme_mode = if true_scale { ThemeMode::Dark } else { ThemeMode::Light };
            let mut out = ctx.run_ui(raw_1440(), |ui| app.update_ui(ui));
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }
        app.cross_section_modal.open = false;

        // 6. Plot modes, exports, and JSON save/reload roundtrip on a complex boundary sample
        assert!(
            app.engine
                .dispatch(EngineCommand::LoadSample(SampleKind::MultiWellBoundaryInterference))
                .ok
        );
        app.active_tab = WorkspaceTab::Analysis;
        for mode in [
            PumpingPlotMode::LogLog,
            PumpingPlotMode::SemiLogTime,
            PumpingPlotMode::RecoveryHorner,
            PumpingPlotMode::DistanceDrawdown,
            PumpingPlotMode::StepSpecificDrawdown,
            PumpingPlotMode::Residuals,
        ] {
            app.state.plot_mode = mode;
            let mut out = ctx.run_ui(raw_1440(), |ui| app.update_ui(ui));
            out.textures_delta.clear();
        }
        assert!(
            app.engine
                .dispatch(EngineCommand::AddPredictionTarget {
                    name: "E2E Probe".to_owned(),
                    x_m: 15.0,
                    y_m: -10.0,
                })
                .ok
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::RenamePredictionTarget {
                    index: 2,
                    name: "Wellhead C".to_owned(),
                })
                .ok
        );
        let json = app.engine.export_json().expect("export json");
        let mut reloaded = AquiferCraftApp::new();
        assert!(reloaded.engine.dispatch(EngineCommand::LoadProjectJson(json)).ok);
        assert_eq!(reloaded.engine.project.wells.len(), app.engine.project.wells.len());
        assert_eq!(
            reloaded.engine.project.boundaries.len(),
            app.engine.project.boundaries.len()
        );
        assert!(reloaded.engine.export_html().contains("AquiferCraft"));
        assert!(!reloaded.engine.export_svg().is_empty());
        assert!(!reloaded.engine.export_markdown().is_empty());
        assert!(!reloaded.engine.export_residuals_csv().is_empty());
        assert!(!reloaded.engine.export_forecast_csv().is_empty());
        let pdf = reloaded.engine.export_pdf();
        assert!(pdf.starts_with(b"%PDF-"));

        // 7. Undo/Redo + sidebar toggle + edge deletion stability
        assert!(reloaded.engine.dispatch(EngineCommand::RemovePredictionTarget { index: 0 }).ok);
        assert!(reloaded.engine.dispatch(EngineCommand::Undo).ok);
        assert!(reloaded.engine.dispatch(EngineCommand::Redo).ok);
        reloaded.show_sidebar = false;
        let mut out = ctx.run_ui(raw_1440(), |ui| reloaded.update_ui(ui));
        out.textures_delta.clear();
    }

    #[test]
    fn interactive_analysis_site_plan_and_series_mode_flows_work() {
        use crate::panels::TelemetryDockTab;
        use aquifer_core::preprocess::LevelMeasurementMode;

        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        assert_eq!(app.active_tab, WorkspaceTab::Setup);
        assert!(app.engine.project.wells.is_empty());
        assert!(app.engine.project.pumping_tests.is_empty());
        assert!(app.engine.active_sample.is_none());
        assert!(!app.engine.is_dirty);

        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        assert_eq!(app.active_tab, WorkspaceTab::Analysis);

        // 1. Add and remove secondary pumping analysis, toggle matched wells, undo/redo
        let orig_analyses = app.engine.project.pumping_tests[0].analyses.len();
        assert!(
            app.engine
                .dispatch(EngineCommand::AddPumpingAnalysis {
                    test_idx: 0,
                    name: "Secondary CJ".into(),
                    method: PumpingMethod::CooperJacobTime,
                })
                .ok
        );
        assert_eq!(
            app.engine.project.pumping_tests[0].analyses.len(),
            orig_analyses + 1
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::SetPumpingTargetWells {
                    test_idx: 0,
                    analysis_idx: 0,
                    well_ids: vec!["mw1".into()],
                })
                .ok
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::RemovePumpingAnalysis {
                    test_idx: 0,
                    analysis_idx: 1,
                })
                .ok
        );
        assert_eq!(
            app.engine.project.pumping_tests[0].analyses.len(),
            orig_analyses
        );
        assert!(app.engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(
            app.engine.project.pumping_tests[0].analyses.len(),
            orig_analyses + 1
        );

        // 1b. Test Auto-Detect Fit Window, Outlier Point Masking, and Residuals CSV export
        app.engine.active_pumping_analysis = 0;
        assert!(
            app.engine
                .dispatch(EngineCommand::AutoDetectFitWindow {
                    test_idx: 0,
                    analysis_idx: 0,
                })
                .ok
        );
        assert!(
            app.engine.project.pumping_tests[0].analyses[0]
                .params
                .window_t_min_s
                .is_some()
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::TogglePumpingPointActive {
                    test_idx: 0,
                    analysis_idx: 0,
                    well_id: "mw1".into(),
                    point_idx: 0,
                })
                .ok
        );
        let res_csv = app.engine.export_residuals_csv();
        assert!(res_csv.contains("false"), "point 0 should be inactive");

        // 2. Render all specialized plot modes & bottom telemetry dock tabs in Analysis tab
        app.active_tab = WorkspaceTab::Analysis;
        for mode in [
            PumpingPlotMode::LogLog,
            PumpingPlotMode::SemiLogTime,
            PumpingPlotMode::Linear,
            PumpingPlotMode::RecoveryHorner,
            PumpingPlotMode::DistanceDrawdown,
            PumpingPlotMode::StepSpecificDrawdown,
            PumpingPlotMode::Residuals,
        ] {
            app.state.plot_mode = mode;
            for dock in [
                TelemetryDockTab::ResidualsData,
                TelemetryDockTab::SolverConvergence,
                TelemetryDockTab::LithologyMatch,
            ] {
                app.state.dock_tab = dock;
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    app.update_ui(ui);
                });
                assert!(!out.shapes.is_empty());
                out.textures_delta.clear();
            }
        }

        // 3. Switch WaterLevels measurement mode
        assert!(
            app.engine
                .dispatch(EngineCommand::SetSeriesMode {
                    test_idx: 0,
                    series_idx: 0,
                    mode: LevelMeasurementMode::DepthToWater,
                    static_level_m: 10.0,
                })
                .ok
        );
        app.active_tab = WorkspaceTab::WaterLevels;
        let mut wl_out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.update_ui(ui);
        });
        assert!(!wl_out.shapes.is_empty());
        wl_out.textures_delta.clear();

        // 4. Site Plan forecast targets & ruler render cleanly
        app.active_tab = WorkspaceTab::SitePlan;
        app.state
            .site_opts
            .forecast_targets
            .push(("Target-1".into(), 45.0, 20.0));
        app.state.site_opts.ruler_start = Some((0.0, 0.0));
        app.state.site_opts.ruler_end = Some((50.0, 30.0));
        let mut sp_out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.update_ui(ui);
        });
        assert!(!sp_out.shapes.is_empty());
        sp_out.textures_delta.clear();

        // 5. Multi-scheme forecast: the newly created scheme becomes active and the
        // Site Plan scratch probes mirror that scheme's persisted probe list.
        assert!(
            app.engine
                .dispatch(EngineCommand::AddPredictionScenario {
                    name: "Scheme 2".into(),
                })
                .ok
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::AddPredictionTarget {
                    name: "Probe-B".into(),
                    x_m: 12.0,
                    y_m: 8.0,
                })
                .ok
        );
        let mut sc_out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.update_ui(ui);
        });
        assert!(!sc_out.shapes.is_empty());
        sc_out.textures_delta.clear();
        assert_eq!(app.state.site_opts.forecast_targets.len(), 1);
        assert_eq!(app.state.site_opts.forecast_targets[0].0, "Probe-B");
    }

    #[test]
    fn blank_project_creation_and_slug_lugeon_reports_work() {
        use aquifer_core::project::SlugMethod;

        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();

        assert!(app.engine.dispatch(EngineCommand::NewProject).ok);
        assert!(app.engine.project.pumping_tests.is_empty());

        assert!(
            app.engine
                .dispatch(EngineCommand::AddPumpingTest {
                    name: "Field Pumping 1".into(),
                    pumping_well_id: "pw1".into(),
                    aquifer_kind: AquiferKind::Confined,
                    aquifer_thickness_m: 18.0,
                })
                .ok
        );
        assert_eq!(app.engine.project.pumping_tests.len(), 1);
        assert!(!app.engine.project.wells.is_empty());

        for tab in [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
        ] {
            app.active_tab = tab;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                app.update_ui(ui);
            });
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }

        assert!(
            app.engine
                .dispatch(EngineCommand::AddSlugTest {
                    name: "Slug-Blank".into(),
                    well_id: "sw1".into(),
                    method: SlugMethod::BouwerRice,
                })
                .ok
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::ImportSlugCsv {
                    test_idx: 0,
                    csv_text: "0, 0.90\n5, 0.65\n15, 0.35\n30, 0.14\n60, 0.03\n".into(),
                })
                .ok
        );
        assert!(
            app.engine
                .dispatch(EngineCommand::AddLugeonTest {
                    name: "Lugeon-Blank".into(),
                    borehole_id: "sw1".into(),
                })
                .ok
        );
        app.active_tab = WorkspaceTab::SlugLugeon;
        let mut slug_out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.update_ui(ui);
        });
        assert!(!slug_out.shapes.is_empty());
        slug_out.textures_delta.clear();

        let pdf = app.engine.export_pdf();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        let pdf_txt = String::from_utf8_lossy(&pdf);
        assert!(pdf_txt.contains("Slug Normalized Head Response"));
        assert!(pdf_txt.contains("Lugeon P-Q Stage Curve"));

        // Pure Slug project SVG export check
        assert!(app.engine.dispatch(EngineCommand::NewProject).ok);
        assert!(
            app.engine
                .dispatch(EngineCommand::AddSlugTest {
                    name: "Slug-Only".into(),
                    well_id: "sw1".into(),
                    method: SlugMethod::BouwerRice,
                })
                .ok
        );
        let svg = app.engine.export_svg();
        assert!(svg.contains("Slug Response H(t)/H0"));
    }

    #[test]
    fn desktop_wide_theme_tokens_and_responsive_tabs_render_cleanly() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        app.lang = Lang::Zh;

        let tabs = [
            WorkspaceTab::Setup,
            WorkspaceTab::Discharge,
            WorkspaceTab::WaterLevels,
            WorkspaceTab::Analysis,
            WorkspaceTab::SlugLugeon,
            WorkspaceTab::SitePlan,
            WorkspaceTab::Reports,
        ];

        for (mode, width, height, show_sidebar) in [
            (ThemeMode::Light, 1440.0_f32, 900.0_f32, true),
            (ThemeMode::Dark, 1440.0_f32, 900.0_f32, true),
            (ThemeMode::Light, 1024.0_f32, 700.0_f32, false),
        ] {
            app.theme_mode = mode;
            app.show_sidebar = show_sidebar;
            let tokens = ThemeTokens::from_mode(mode);

            for tab in tabs {
                app.active_tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height))),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    app.update_ui(ui);
                });
                assert!(!out.shapes.is_empty());
                out.textures_delta.clear();
            }

            let style = ctx.global_style();
            assert_eq!(style.visuals.dark_mode, mode == ThemeMode::Dark);
            assert_eq!(style.visuals.panel_fill, tokens.bg_panel);
            assert_eq!(style.visuals.window_fill, tokens.bg_card);
            assert!((style.spacing.button_padding.x - 11.0).abs() < 0.01);
            assert!(style.spacing.interact_size.y >= 28.0);
        }
    }

    #[test]
    fn help_modal_and_localized_banners_render_cleanly() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        assert!(!app.show_help_modal);

        // Press F1 to open Help & About modal
        let mut t = 0.0_f64;
        let f1_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            events: vec![egui::Event::Key {
                key: Key::F1,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(f1_input, |ui| app.update_ui(ui));
        out.textures_delta.clear();
        assert!(app.show_help_modal);

        // Render modal across Light/Dark & Zh/En with error/warning/info banners
        for (mode, lang, banner) in [
            (ThemeMode::Light, Lang::Zh, "Created blank project"),
            (ThemeMode::Dark, Lang::Zh, "PDF export error: disk full"),
            (ThemeMode::Light, Lang::En, "File dialog already open"),
        ] {
            app.theme_mode = mode;
            app.lang = lang;
            app.state.status_banner = banner.to_owned();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
                time: Some({ t += 0.1; t }),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.update_ui(ui));
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }

        assert_eq!(
            localize_status_message("Created blank project", Lang::Zh),
            "已新建空白工程"
        );
        assert_eq!(
            classify_banner_severity("PDF export error: disk full"),
            BannerSeverity::Error
        );
        assert_eq!(
            classify_banner_severity("File dialog already open"),
            BannerSeverity::Warning
        );

        // Press Escape to close Help & About modal
        let esc_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            events: vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(esc_input, |ui| app.update_ui(ui));
        out.textures_delta.clear();
        assert!(!app.show_help_modal);
    }

    #[test]
    fn close_guard_drag_drop_and_sidebar_localization_work() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.lang = Lang::Zh;
        let mut t = 0.0_f64;

        // 1. Sidebar test name localization covers pumping, slug, and Lugeon sample titles
        assert_eq!(
            localize_model_label("4-Step Drawdown Test", Lang::Zh),
            "四阶梯流量抽水试验"
        );
        assert_eq!(
            localize_model_label("Slug Test #1 (Falling Head)", Lang::Zh),
            "微水试验 #1 (降头法)"
        );
        assert_eq!(
            localize_model_label("Packer Test Interval 30-35 m", Lang::Zh),
            "止水塞试验段 30-35 m"
        );

        // 2. OS close guard intercepts close_requested when project is dirty
        let _ = app.engine.dispatch(EngineCommand::AddWell(Well {
            id: "pw1".to_owned(),
            name: "PW-1".to_owned(),
            role: WellRole::Pumping,
            x_m: 0.0,
            y_m: 0.0,
            ground_elevation_m: 100.0,
            casing_radius_m: 0.1,
            borehole_radius_m: 0.15,
            screen_top_depth_m: 10.0,
            screen_bottom_depth_m: 30.0,
            static_water_depth_m: 5.0,
            aquifer_top_depth_m: 8.0,
            aquifer_thickness_m: 22.0,
        }));
        assert!(app.engine.is_dirty);
        let mut close_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            ..Default::default()
        };
        if let Some(vp) = close_input.viewports.get_mut(&egui::ViewportId::ROOT) {
            vp.events.push(egui::ViewportEvent::Close);
        }
        let mut out = ctx.run_ui(close_input, |ui| app.update_ui(ui));
        out.textures_delta.clear();
        assert_eq!(app.pending_action, Some(PendingProjectAction::CloseWindow));
        app.pending_action = None;

        // 3. Hovered file overlay renders cleanly without panic
        let hover_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            hovered_files: vec![egui::HoveredFile {
                path: Some(std::path::PathBuf::from("demo.aqc")),
                mime: String::new(),
            }],
            ..Default::default()
        };
        let mut out = ctx.run_ui(hover_input, |ui| app.update_ui(ui));
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();

        // 4. Dropped .aqc on dirty project triggers PendingProjectAction::OpenFile
        #[derive(Debug)]
        struct MockDropped(std::path::PathBuf);
        impl egui::DroppedFile for MockDropped {
            fn path(&self) -> &std::path::Path {
                &self.0
            }
            #[cfg(not(target_arch = "wasm32"))]
            fn bytes(&self) -> Result<Vec<u8>, String> {
                Ok(Vec::new())
            }
        }
        let drop_aqc = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            dropped_files: vec![std::sync::Arc::new(MockDropped(std::path::PathBuf::from(
                "other_project.aqc",
            )))],
            ..Default::default()
        };
        let mut out = ctx.run_ui(drop_aqc, |ui| app.update_ui(ui));
        out.textures_delta.clear();
        assert_eq!(
            app.pending_action,
            Some(PendingProjectAction::OpenFile(std::path::PathBuf::from(
                "other_project.aqc"
            )))
        );
    }

    #[test]
    fn report_template_panel_logo_and_batch_csv_drop_work() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        app.lang = Lang::Zh;
        app.active_tab = WorkspaceTab::Reports;
        app.state.show_report_template_panel = true;
        app.engine.project.metadata.organization = "华东水文地质勘察设计院".to_owned();
        app.engine.project.metadata.author = "张工".to_owned();
        app.engine.project.metadata.checked_by = "李高工".to_owned();
        app.engine.project.metadata.approved_by = "王总工".to_owned();
        app.engine.project.metadata.report_footer = "院控技术成果 · 内部资料".to_owned();

        // Embed a valid 4x4 PNG logo and verify GUI A4 preview + PDF/HTML/MD all render cleanly
        let mut png_bytes = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([15, 98, 254, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .expect("encode png");
        app.engine.project.metadata.logo_png_base64 =
            Some(aquifer_core::project::encode_base64(&png_bytes));

        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some(0.1),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.update_ui(ui));
        assert!(!out.shapes.is_empty());
        assert!(app.state.cached_logo_tex.is_some());
        out.textures_delta.clear();

        let pdf = app.engine.export_pdf_lang(true);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.windows(7).any(|w| w == b"/ImLogo"));
        assert!(app.engine.export_html().contains("华东水文地质勘察设计院"));
        assert!(app.engine.export_markdown().contains("王总工"));

        // Batch multi-well CSV import via real temp files + drag-drop dispatch
        let tmp_dir = std::env::temp_dir().join("aquifercraft_v020_batch_test");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let p1 = tmp_dir.join("MW-1_drawdown.csv");
        let p2 = tmp_dir.join("MW-2_drawdown.csv");
        std::fs::write(&p1, "t(min),s(m)\n1,0.35\n5,0.88\n20,1.52\n60,2.10\n").unwrap();
        std::fs::write(&p2, "t(min),s(m)\n1,0.12\n5,0.45\n20,0.95\n60,1.48\n").unwrap();
        app.active_tab = WorkspaceTab::WaterLevels;
        app.apply_batch_well_csv_import(&[p1.clone(), p2.clone()]);
        assert!(
            app.state.status_banner.contains("Batch imported 2 wells"),
            "unexpected banner: {}",
            app.state.status_banner
        );
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn logger_wizard_modal_renders_and_imports_solinst_data() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        app.active_tab = WorkspaceTab::WaterLevels;
        app.state.logger_wizard.open = true;
        app.state.logger_wizard.raw_text = "\
Serial_number: 2048811\n\
Date,Time,ms,LEVEL\n\
2026/12/21,08:00:00,0,0.00\n\
2026/12/21,08:01:00,0,0.35\n\
2026/12/21,08:05:00,0,0.78\n".to_owned();
        app.state.logger_wizard.skip_rows = 2;
        app.state.logger_wizard.time_col = 0;
        app.state.logger_wizard.use_clock_col = true;
        app.state.logger_wizard.clock_col = 1;
        app.state.logger_wizard.value_col = 3;
        app.state.logger_wizard.time_unit = TimeUnit::Second;
        app.state.logger_wizard.level_unit = LengthUnit::Meter;

        for (i, lg) in [Lang::Zh, Lang::En].into_iter().enumerate() {
            app.lang = lg;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
                time: Some(0.1 * (i as f64 + 1.0)),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.update_ui(ui));
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }

        let parsed = aquifer_io::parse_time_series_mapped(
            &app.state.logger_wizard.raw_text,
            2,
            0,
            Some(1),
            3,
            TimeUnit::Second,
            LengthUnit::Meter,
        )
        .expect("parse solinst");
        let res = app.engine.dispatch(EngineCommand::ImportMappedSeries {
            test_idx: 0,
            series_idx: 0,
            recovery: false,
            samples: parsed,
        });
        assert!(res.ok);
        assert_eq!(app.engine.project.pumping_tests[0].series[0].raw_samples.len(), 3);
    }

    #[test]
    fn fresh_launch_starts_closed_and_unified_ribbons_render_cleanly() {
        let ctx = egui::Context::default();
        let mut app = AquiferCraftApp::new();
        assert!(!app.has_open_project);
        app.lang = Lang::Zh;
        let mut t = 0.0_f64;

        // Fresh launch empty welcome state renders cleanly on every tab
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
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
                time: Some({ t += 0.1; t }),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.update_ui(ui));
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }

        // Clicking New opens a blank project with the 3-layer decluttered Setup workspace
        app.reset_to_new_project();
        assert!(app.has_open_project);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.update_ui(ui));
        assert!(!out.shapes.is_empty());
        out.textures_delta.clear();

        // Exercise v35 RustGIS ribbon collapse, collapsible schematic, baseline plot, slug seconds axis, and GIS inspector tabs
        app.execute_load_sample(SampleKind::ConfinedTheisMultiWell);
        app.ribbon_collapsed = true;
        app.show_schematic = false;
        app.active_tab = WorkspaceTab::WaterLevels;
        app.state.levels_view_baseline = true;
        let inp2 = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            ..Default::default()
        };
        let mut out2 = ctx.run_ui(inp2, |ui| app.update_ui(ui));
        assert!(!out2.shapes.is_empty());
        out2.textures_delta.clear();

        app.ribbon_collapsed = false;
        app.show_schematic = true;
        app.active_tab = WorkspaceTab::SitePlan;
        app.state.site_inspector_tab = 1;
        let inp3 = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            ..Default::default()
        };
        let mut out3 = ctx.run_ui(inp3, |ui| app.update_ui(ui));
        assert!(!out3.shapes.is_empty());
        out3.textures_delta.clear();

        app.execute_load_sample(SampleKind::SlugBouwerRiceHvorslev);
        app.state.slug_time_in_seconds = true;
        app.active_tab = WorkspaceTab::SlugLugeon;
        let inp4 = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 900.0))),
            time: Some({ t += 0.1; t }),
            ..Default::default()
        };
        let mut out4 = ctx.run_ui(inp4, |ui| app.update_ui(ui));
        assert!(!out4.shapes.is_empty());
        out4.textures_delta.clear();
    }
}
