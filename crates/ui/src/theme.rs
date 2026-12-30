#![forbid(unsafe_code)]

use crate::schematic::{ToolIcon, draw_tool_icon};
use aquifer_units::format_eng;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Margin, Pos2, Rect,
    Response, RichText, Sense, Shadow, Stroke, StrokeKind, TextStyle, Ui, UiBuilder, Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Clone, Debug)]
pub struct ThemeTokens {
    pub mode: ThemeMode,
    pub bg_header_top: Color32,
    pub bg_toolstrip: Color32,
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_status_bar: Color32,
    pub text_status_bar: Color32,
    pub border: Color32,
    pub axis_spine: Color32,
    pub grid_major: Color32,
    pub grid_minor: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub series_palette: [Color32; 6],
    pub derivative_color: Color32,
    pub boundary_barrier: Color32,
    pub boundary_recharge: Color32,
    pub bg_input: Color32,
    pub bg_hover: Color32,
    pub bg_row_alt: Color32,
    pub border_subtle: Color32,
    pub accent_soft: Color32,
    pub accent_hover: Color32,
    pub text_on_accent: Color32,
}

impl ThemeTokens {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                mode,
                bg_header_top: Color32::from_rgb(237, 241, 247),
                bg_toolstrip: Color32::from_rgb(248, 250, 252),
                bg_canvas: Color32::from_rgb(238, 242, 246),
                bg_panel: Color32::from_rgb(245, 247, 250),
                bg_card: Color32::WHITE,
                bg_status_bar: Color32::from_rgb(237, 241, 247),
                text_status_bar: Color32::from_rgb(51, 65, 85),
                border: Color32::from_rgb(217, 224, 234),
                axis_spine: Color32::from_rgb(51, 65, 85),
                grid_major: Color32::from_rgb(230, 236, 244),
                grid_minor: Color32::from_rgb(243, 246, 250),
                text_primary: Color32::from_rgb(15, 23, 42),
                text_muted: Color32::from_rgb(100, 116, 139),
                accent: Color32::from_rgb(29, 99, 237),
                success: Color32::from_rgb(5, 150, 105),
                warning: Color32::from_rgb(217, 119, 6),
                danger: Color32::from_rgb(220, 38, 38),
                series_palette: [
                    Color32::from_rgb(29, 99, 237),
                    Color32::from_rgb(217, 119, 6),
                    Color32::from_rgb(5, 150, 105),
                    Color32::from_rgb(124, 58, 237),
                    Color32::from_rgb(219, 39, 119),
                    Color32::from_rgb(8, 145, 178),
                ],
                derivative_color: Color32::from_rgb(217, 119, 6),
                boundary_barrier: Color32::from_rgb(220, 38, 38),
                boundary_recharge: Color32::from_rgb(14, 165, 233),
                bg_input: Color32::WHITE,
                bg_hover: Color32::from_rgb(232, 238, 248),
                bg_row_alt: Color32::from_rgb(248, 250, 253),
                border_subtle: Color32::from_rgb(230, 236, 244),
                accent_soft: Color32::from_rgb(238, 244, 255),
                accent_hover: Color32::from_rgb(20, 80, 200),
                text_on_accent: Color32::WHITE,
            },
            ThemeMode::Dark => Self {
                mode,
                bg_header_top: Color32::from_rgb(22, 27, 34),
                bg_toolstrip: Color32::from_rgb(28, 34, 43),
                bg_canvas: Color32::from_rgb(15, 20, 26),
                bg_panel: Color32::from_rgb(20, 25, 32),
                bg_card: Color32::from_rgb(24, 30, 39),
                bg_status_bar: Color32::from_rgb(22, 27, 34),
                text_status_bar: Color32::from_rgb(182, 194, 210),
                border: Color32::from_rgb(44, 54, 69),
                axis_spine: Color32::from_rgb(100, 116, 139),
                grid_major: Color32::from_rgb(40, 50, 65),
                grid_minor: Color32::from_rgb(31, 40, 53),
                text_primary: Color32::from_rgb(230, 237, 245),
                text_muted: Color32::from_rgb(127, 143, 164),
                accent: Color32::from_rgb(59, 130, 246),
                success: Color32::from_rgb(52, 211, 153),
                warning: Color32::from_rgb(251, 191, 36),
                danger: Color32::from_rgb(248, 113, 113),
                series_palette: [
                    Color32::from_rgb(59, 130, 246),
                    Color32::from_rgb(245, 158, 11),
                    Color32::from_rgb(52, 211, 153),
                    Color32::from_rgb(167, 139, 250),
                    Color32::from_rgb(244, 114, 182),
                    Color32::from_rgb(34, 211, 238),
                ],
                derivative_color: Color32::from_rgb(245, 158, 11),
                boundary_barrier: Color32::from_rgb(248, 113, 113),
                boundary_recharge: Color32::from_rgb(56, 189, 248),
                bg_input: Color32::from_rgb(18, 23, 30),
                bg_hover: Color32::from_rgb(35, 44, 58),
                bg_row_alt: Color32::from_rgb(27, 34, 44),
                border_subtle: Color32::from_rgb(36, 45, 58),
                accent_soft: Color32::from_rgba_unmultiplied(59, 130, 246, 42),
                accent_hover: Color32::from_rgb(37, 99, 235),
                text_on_accent: Color32::WHITE,
            },
        }
    }
}

/// Applies precision CAE desktop engineering typography, tight 4-5px corners, and crisp hairlines.
pub fn apply_theme(ctx: &egui::Context, theme: &ThemeTokens) {
    let is_dark = theme.mode == ThemeMode::Dark;
    ctx.set_theme(if is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });

    ctx.global_style_mut(|style| {
        if style.visuals.window_fill == theme.bg_card
            && style.visuals.panel_fill == theme.bg_panel
            && (style.spacing.button_padding.x - 11.0).abs() < 0.05
        {
            return;
        }

        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        style.text_styles.insert(TextStyle::Body, FontId::proportional(12.5));
        style.text_styles.insert(TextStyle::Button, FontId::proportional(12.0));
        style.text_styles.insert(TextStyle::Heading, FontId::proportional(15.5));
        style.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.0));

        style.spacing.item_spacing = Vec2::new(7.0, 6.0);
        style.spacing.window_margin = Margin::same(10);
        style.spacing.menu_margin = Margin::same(6);
        style.spacing.button_padding = Vec2::new(11.0, 5.5);
        style.spacing.indent = 14.0;
        style.spacing.interact_size = Vec2::new(36.0, 28.0);
        style.spacing.slider_rail_height = 4.0;
        style.spacing.icon_spacing = 5.0;
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 8.0,
            handle_min_length: 26.0,
            bar_inner_margin: 3.0,
            bar_outer_margin: 2.0,
            foreground_color: true,
            dormant_background_opacity: 0.08,
            active_background_opacity: 0.14,
            interact_background_opacity: 0.20,
            dormant_handle_opacity: 0.52,
            active_handle_opacity: 0.68,
            interact_handle_opacity: 0.85,
            ..egui::style::ScrollStyle::solid()
        };

        let mut visuals = if is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };

        visuals.dark_mode = is_dark;
        visuals.panel_fill = theme.bg_panel;
        visuals.window_fill = theme.bg_card;
        visuals.faint_bg_color = theme.bg_row_alt;
        visuals.extreme_bg_color = theme.bg_input;
        visuals.text_edit_bg_color = Some(theme.bg_input);
        visuals.code_bg_color = theme.bg_row_alt;
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.menu_corner_radius = CornerRadius::same(5);
        visuals.window_stroke = Stroke::new(1.0, theme.border);
        let soft_shadow = Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(if is_dark { 90 } else { 20 }),
        };
        visuals.window_shadow = soft_shadow;
        visuals.popup_shadow = soft_shadow;
        visuals.striped = true;
        visuals.slider_trailing_fill = true;
        visuals.interact_cursor = Some(CursorIcon::PointingHand);
        visuals.selection.bg_fill = theme.accent_soft;
        visuals.selection.stroke = Stroke::new(1.2, theme.accent);
        visuals.warn_fg_color = theme.warning;
        visuals.error_fg_color = theme.danger;

        let cr4 = CornerRadius::same(4);
        visuals.widgets.noninteractive.bg_fill = theme.bg_card;
        visuals.widgets.noninteractive.weak_bg_fill = theme.bg_panel;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, theme.border_subtle);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, theme.text_primary);
        visuals.widgets.noninteractive.corner_radius = cr4;

        visuals.widgets.inactive.bg_fill = theme.bg_input;
        visuals.widgets.inactive.weak_bg_fill = theme.bg_card;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, theme.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.text_primary);
        visuals.widgets.inactive.corner_radius = cr4;
        visuals.widgets.inactive.expansion = 0.0;

        visuals.widgets.hovered.bg_fill = theme.bg_hover;
        visuals.widgets.hovered.weak_bg_fill = theme.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, theme.accent);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, theme.text_primary);
        visuals.widgets.hovered.corner_radius = cr4;
        visuals.widgets.hovered.expansion = 0.0;

        visuals.widgets.active.bg_fill = theme.accent_soft;
        visuals.widgets.active.weak_bg_fill = theme.accent_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.4, theme.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.4, theme.text_primary);
        visuals.widgets.active.corner_radius = cr4;
        visuals.widgets.active.expansion = 0.0;

        visuals.widgets.open.bg_fill = theme.bg_hover;
        visuals.widgets.open.weak_bg_fill = theme.bg_hover;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0, theme.accent);
        visuals.widgets.open.fg_stroke = Stroke::new(1.2, theme.text_primary);
        visuals.widgets.open.corner_radius = cr4;

        style.visuals = visuals;
    });
}

/// Docked IDE-style unnumbered workspace tab (v2.3) with optional hollow-dot indicator for empty modules.
pub fn docked_tab(
    ui: &mut Ui,
    theme: &ThemeTokens,
    label: &str,
    selected: bool,
    _is_empty: bool,
) -> Response {
    let font = FontId::proportional(12.2);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary);
    let w = (galley.size().x + 22.0).max(64.0);
    let h = 30.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if selected {
            let top_cr = CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            };
            p.rect_filled(rect, top_cr, theme.bg_toolstrip);
            // Crisp left/right hairlines + top cobalt accent bar (bottom merges seamlessly into Band 3)
            p.line_segment(
                [Pos2::new(rect.left() + 0.5, rect.top() + 2.0), Pos2::new(rect.left() + 0.5, rect.bottom())],
                Stroke::new(1.0, theme.border),
            );
            p.line_segment(
                [Pos2::new(rect.right() - 0.5, rect.top() + 2.0), Pos2::new(rect.right() - 0.5, rect.bottom())],
                Stroke::new(1.0, theme.border),
            );
            p.line_segment(
                [Pos2::new(rect.left() + 1.0, rect.bottom()), Pos2::new(rect.right() - 1.0, rect.bottom())],
                Stroke::new(2.5, theme.bg_toolstrip),
            );
            let top_bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.2));
            p.rect_filled(top_bar, top_cr, theme.accent);
        } else if resp.hovered() {
            p.rect_filled(
                rect.shrink2(Vec2::new(1.0, 3.0)),
                CornerRadius::same(4),
                theme.bg_hover,
            );
        }

        let fg = if selected {
            theme.accent
        } else if resp.hovered() {
            theme.text_primary
        } else {
            theme.text_muted
        };
        p.text(
            Pos2::new(rect.center().x, rect.center().y + 0.5),
            Align2::CENTER_CENTER,
            label,
            font,
            fg,
        );
    }
    resp
}

/// Primary solid-cobalt stacked-icon ribbon action (e.g., `Auto-Fit` in v2.3).
pub fn ribbon_primary_button(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    label: &str,
) -> Response {
    let font = FontId::proportional(11.0);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x;
    let (w, h) = ((text_w + 20.0).max(56.0), 42.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if resp.hovered() {
            theme.accent_hover
        } else {
            theme.accent
        };
        p.rect_filled(rect, CornerRadius::same(5), bg);
        let icon_r = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 13.0),
            Vec2::new(16.0, 16.0),
        );
        draw_tool_icon(p, icon_r, icon, Color32::WHITE);
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 8.5),
            Align2::CENTER_CENTER,
            label,
            font,
            Color32::WHITE,
        );
    }
    resp
}

/// Zero-gap KPI strip cell with a crisp 3px left semantic accent bar.
pub fn kpi_strip_cell(
    ui: &mut Ui,
    theme: &ThemeTokens,
    accent: Color32,
    label: &str,
    value: &str,
    unit: &str,
    show_left_divider: bool,
) {
    let w = ui.available_width();
    let h = 58.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, theme.bg_card);
        if show_left_divider {
            p.line_segment([rect.left_top(), rect.left_bottom()], Stroke::new(1.0, theme.border));
        }
        let stripe = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        p.rect_filled(stripe, 0.0, accent);
        p.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 17.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(11.0),
            theme.text_muted,
        );
        let vg = p.layout_no_wrap(value.to_owned(), FontId::monospace(18.0), theme.text_primary);
        let vx = rect.left() + 14.0;
        let vy = rect.top() + 39.0;
        p.galley(Pos2::new(vx, vy - vg.size().y * 0.5), vg.clone(), theme.text_primary);
        if !unit.is_empty() {
            p.text(
                Pos2::new(vx + vg.size().x + 6.0, vy + 2.0),
                Align2::LEFT_CENTER,
                unit,
                FontId::proportional(11.0),
                theme.text_muted,
            );
        }
    }
}

/// Centered v2.3 empty-module guidance card when a tab has no data in the current project.
pub fn empty_module_guide(
    ui: &mut Ui,
    theme: &ThemeTokens,
    title: &str,
    desc: &str,
    primary_lbl: &str,
    secondary_lbl: &str,
    hint: &str,
) -> (bool, bool) {
    let mut clicked_primary = false;
    let mut clicked_secondary = false;
    Frame::new()
        .fill(theme.bg_row_alt)
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.vertical_centered(|ui| {
                let pad_top = ((ui.available_height() - 230.0) * 0.42).max(24.0);
                ui.add_space(pad_top);
                Frame::new()
                    .fill(theme.bg_card)
                    .stroke(Stroke::new(1.0, theme.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(30, 26))
                    .show(ui, |ui| {
                        ui.set_width(510.0);
                        ui.vertical_centered(|ui| {
                            let (ic_r, _) = ui.allocate_exact_size(Vec2::new(42.0, 42.0), Sense::hover());
                            ui.painter().rect_filled(ic_r, 9.0, theme.accent_soft);
                            ui.painter().rect_stroke(ic_r, 9.0, Stroke::new(1.0, theme.accent), StrokeKind::Inside);
                            draw_tool_icon(
                                ui.painter(),
                                Rect::from_center_size(ic_r.center(), Vec2::splat(20.0)),
                                ToolIcon::CurveModel,
                                theme.accent,
                            );
                            ui.add_space(10.0);
                            ui.label(RichText::new(title).size(15.0).strong().color(theme.text_primary));
                            ui.add_space(6.0);
                            ui.label(RichText::new(desc).size(11.6).color(theme.text_muted));
                            ui.add_space(14.0);
                            let font = FontId::proportional(12.0);
                            let w1 = ui
                                .painter()
                                .layout_no_wrap(primary_lbl.to_owned(), font.clone(), theme.text_on_accent)
                                .size()
                                .x
                                + 20.0;
                            let w2 = ui
                                .painter()
                                .layout_no_wrap(secondary_lbl.to_owned(), font, theme.text_primary)
                                .size()
                                .x
                                + 20.0;
                            let pair_w = w1 + 8.0 + w2;
                            let side_pad = ((ui.available_width() - pair_w) * 0.5).max(0.0);
                            ui.horizontal(|ui| {
                                ui.add_space(side_pad);
                                if primary_button(ui, theme, primary_lbl).clicked() {
                                    clicked_primary = true;
                                }
                                ui.add_space(8.0);
                                if secondary_button(ui, theme, secondary_lbl).clicked() {
                                    clicked_secondary = true;
                                }
                            });
                            if !hint.is_empty() {
                                ui.add_space(12.0);
                                hairline_h(ui, theme.border_subtle);
                                ui.add_space(8.0);
                                ui.label(RichText::new(hint).size(10.8).color(theme.text_muted));
                            }
                        });
                    });
            });
        });
    (clicked_primary, clicked_secondary)
}

/// Design-1 Ribbon Toolstrip Button:
/// When `label` is non-empty, renders an 18x18 vector icon STACKED ABOVE a crisp centered label
/// using exact font galley measurement (zero CJK overflow). When `label` is empty, renders a compact 28x28 icon button.
pub fn toolstrip_button(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(11.0);
    let text_w = if label.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary)
            .size()
            .x
    };
    let (w, h) = if label.is_empty() {
        (28.0, 28.0)
    } else {
        ((text_w + 18.0).max(52.0), 42.0)
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, stroke) = if !enabled {
            (Color32::TRANSPARENT, Stroke::NONE)
        } else if active {
            (theme.accent_soft, Stroke::new(1.0, theme.accent))
        } else if resp.hovered() {
            (theme.bg_hover, Stroke::new(1.0, theme.border))
        } else {
            (Color32::TRANSPARENT, Stroke::NONE)
        };
        p.rect_filled(rect, CornerRadius::same(5), fill);
        if stroke != Stroke::NONE {
            p.rect_stroke(rect, CornerRadius::same(5), stroke, StrokeKind::Inside);
        }

        let fg = if !enabled {
            theme.text_muted.linear_multiply(0.42)
        } else if active {
            theme.accent
        } else {
            theme.text_primary
        };

        if label.is_empty() {
            let icon_r = Rect::from_center_size(rect.center(), Vec2::new(14.5, 14.5));
            draw_tool_icon(p, icon_r, icon, fg);
        } else {
            let icon_r = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() + 13.0),
                Vec2::new(16.5, 16.5),
            );
            draw_tool_icon(
                p,
                icon_r,
                icon,
                if !enabled {
                    fg
                } else if active {
                    theme.accent
                } else {
                    theme.axis_spine
                },
            );
            p.text(
                Pos2::new(rect.center().x, rect.bottom() - 8.5),
                Align2::CENTER_CENTER,
                label,
                font,
                fg,
            );
        }
    }
    resp
}

/// Vertical 1px divider inside the unified 40px engineering Ribbon.
pub fn toolstrip_divider(ui: &mut Ui, theme: &ThemeTokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 24.0), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [Pos2::new(x, rect.top() + 3.0), Pos2::new(x, rect.bottom() - 3.0)],
        Stroke::new(1.0, theme.border),
    );
}

/// Unified 28x28 square icon button for Ribbon history controls (Undo / Redo).
pub fn ribbon_icon_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    active: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, stroke) = if !enabled {
            (Color32::TRANSPARENT, Stroke::NONE)
        } else if active {
            (theme.accent_soft, Stroke::new(1.0, theme.accent))
        } else if resp.hovered() {
            (theme.bg_hover, Stroke::new(1.0, theme.border))
        } else {
            (theme.bg_card, Stroke::new(1.0, theme.border_subtle))
        };
        p.rect_filled(rect, CornerRadius::same(4), fill);
        if stroke != Stroke::NONE {
            p.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);
        }
        let fg = if !enabled {
            theme.text_muted.linear_multiply(0.42)
        } else if active {
            theme.accent
        } else {
            theme.text_primary
        };
        draw_tool_icon(
            p,
            Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
            icon,
            fg,
        );
    }
    resp
}

/// Unified 28px horizontal engineering Ribbon button (optional 13.5x13.5 icon + crisp single-line label).
pub fn ribbon_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: Option<ToolIcon>,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(11.4);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary);
    let icon_w = if icon.is_some() { 13.5 + 5.0 } else { 0.0 };
    let w = (16.0 + icon_w + galley.size().x).max(40.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, stroke, fg) = if !enabled {
            (
                theme.bg_card.linear_multiply(0.55),
                Stroke::new(1.0, theme.border_subtle),
                theme.text_muted.linear_multiply(0.52),
            )
        } else if active {
            (
                theme.accent_soft,
                Stroke::new(1.0, theme.accent),
                theme.accent,
            )
        } else if resp.hovered() {
            (
                theme.bg_hover,
                Stroke::new(1.0, theme.border),
                theme.text_primary,
            )
        } else {
            (
                theme.bg_card,
                Stroke::new(1.0, theme.border),
                theme.text_primary,
            )
        };
        p.rect_filled(rect, CornerRadius::same(4), fill);
        p.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);

        let mut x = rect.left() + 8.0;
        if let Some(ic) = icon {
            let ic_col = if !enabled || active { fg } else { theme.axis_spine };
            let ir = Rect::from_center_size(
                Pos2::new(x + 6.75, rect.center().y),
                Vec2::splat(13.5),
            );
            draw_tool_icon(p, ir, ic, ic_col);
            x += 13.5 + 5.0;
        }
        p.text(
            Pos2::new(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    resp
}

/// Unified 28px solid-cobalt primary action button for the Ribbon (at most 1 per tab).
pub fn ribbon_primary_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: Option<ToolIcon>,
    label: &str,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(11.4);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let icon_w = if icon.is_some() { 13.5 + 5.0 } else { 0.0 };
    let w = (18.0 + icon_w + galley.size().x).max(52.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, fg) = if !enabled {
            (theme.border, theme.text_muted)
        } else if resp.hovered() {
            (theme.accent_hover, Color32::WHITE)
        } else {
            (theme.accent, Color32::WHITE)
        };
        p.rect_filled(rect, CornerRadius::same(4), fill);
        let mut x = rect.left() + 9.0;
        if let Some(ic) = icon {
            let ir = Rect::from_center_size(
                Pos2::new(x + 6.75, rect.center().y),
                Vec2::splat(13.5),
            );
            draw_tool_icon(p, ir, ic, fg);
            x += 13.5 + 5.0;
        }
        p.text(
            Pos2::new(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    resp
}

/// Unified 28px horizontal dropdown menu button for the Ribbon.
pub fn ribbon_menu_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: Option<ToolIcon>,
    label: &str,
    enabled: bool,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let resp = ribbon_btn(ui, theme, icon, label, false, enabled);
    if enabled {
        egui::Popup::menu(&resp).show(add_contents);
    }
    resp
}

// =========================================================================
// RustGIS / ArcGIS Pro Borderless Ghost Ribbon & QAT Primitives (v35)
// =========================================================================

/// Borderless 28x26 Quick Access Toolbar icon button (Band 1 global commands).
pub fn qat_icon_btn(ui: &mut Ui, theme: &ThemeTokens, icon: ToolIcon, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(28.0, 26.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if enabled && resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(4), theme.bg_hover);
        }
        let fg = if !enabled {
            theme.text_muted.linear_multiply(0.38)
        } else if resp.hovered() {
            theme.text_primary
        } else {
            theme.axis_spine
        };
        draw_tool_icon(
            p,
            Rect::from_center_size(rect.center(), Vec2::splat(14.5)),
            icon,
            fg,
        );
    }
    resp
}

/// Borderless 26px ghost utility button for Band 1 right chrome (units, lang, help, theme).
pub fn band1_ghost_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: Option<ToolIcon>,
    label: &str,
) -> Response {
    let font = FontId::proportional(11.3);
    let text_w = if label.is_empty() {
        0.0
    } else {
        ui.painter()
            .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary)
            .size()
            .x
    };
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() { 5.0 } else { 0.0 };
    let w = (icon_w + gap + text_w + 14.0).max(28.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(4), theme.bg_hover);
        }
        let fg = if resp.hovered() || theme.mode == ThemeMode::Dark {
            theme.text_primary
        } else {
            theme.axis_spine
        };
        let mut x = rect.left() + (rect.width() - (icon_w + gap + text_w)) * 0.5;
        if let Some(ic) = icon {
            draw_tool_icon(
                p,
                Rect::from_center_size(Pos2::new(x + 7.0, rect.center().y), Vec2::splat(14.0)),
                ic,
                fg,
            );
            x += icon_w + gap;
        }
        if !label.is_empty() {
            p.text(Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, label, font, fg);
        }
    }
    resp
}

/// RustGIS-style semantic Ribbon group: 52px uniform large-button lane + centered 9.8px caption + divider.
pub fn ribbon_group(
    ui: &mut Ui,
    theme: &ThemeTokens,
    title: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let lane = ui.horizontal(|ui| {
            ui.set_min_height(52.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            add_contents(ui);
        });
        let w = lane.response.rect.width().max(58.0);
        let (cap_r, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
        if ui.is_rect_visible(cap_r) {
            ui.painter().text(
                cap_r.center(),
                Align2::CENTER_CENTER,
                title,
                FontId::proportional(9.8),
                theme.text_muted.linear_multiply(0.84),
            );
        }
    });
    let r = inner.response.rect;
    let (sep_r, _) = ui.allocate_exact_size(Vec2::new(12.0, r.height().max(64.0)), Sense::hover());
    if ui.is_rect_visible(sep_r) {
        let x = sep_r.center().x;
        ui.painter().line_segment(
            [Pos2::new(x, sep_r.top() + 4.0), Pos2::new(x, sep_r.bottom() - 4.0)],
            Stroke::new(1.0, theme.border_subtle),
        );
    }
}

/// Uniform 52px borderless large vertical Ribbon command button (20x20 icon above crisp 11.4px label).
pub fn ribbon_large_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    label: &str,
    primary_accent: bool,
    active: bool,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(11.4);
    let lw = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary)
        .size()
        .x;
    let w = (lw + 18.0).max(58.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 52.0), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, stroke, ic_col, fg) = if !enabled {
            let m = theme.text_muted.linear_multiply(0.42);
            (Color32::TRANSPARENT, Stroke::NONE, m, m)
        } else if primary_accent {
            let f = if resp.hovered() {
                theme.accent_hover
            } else {
                theme.accent
            };
            (f, Stroke::NONE, Color32::WHITE, Color32::WHITE)
        } else if active {
            (
                theme.accent_soft,
                Stroke::new(1.0, theme.accent),
                theme.accent,
                theme.accent,
            )
        } else if resp.hovered() {
            (
                theme.bg_hover,
                Stroke::NONE,
                theme.accent,
                theme.text_primary,
            )
        } else {
            (
                Color32::TRANSPARENT,
                Stroke::NONE,
                theme.axis_spine,
                theme.text_primary,
            )
        };
        if fill != Color32::TRANSPARENT {
            p.rect_filled(rect, CornerRadius::same(5), fill);
        }
        if stroke != Stroke::NONE {
            p.rect_stroke(rect, CornerRadius::same(5), stroke, StrokeKind::Inside);
        }
        let icon_r = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 19.0),
            Vec2::splat(20.0),
        );
        draw_tool_icon(p, icon_r, icon, ic_col);
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 10.5),
            Align2::CENTER_CENTER,
            label,
            font,
            fg,
        );
    }
    resp
}

/// Uniform 52px large dropdown command button.
pub fn ribbon_large_menu_btn(
    ui: &mut Ui,
    theme: &ThemeTokens,
    icon: ToolIcon,
    label: &str,
    enabled: bool,
    add_contents: impl FnOnce(&mut Ui),
) -> Response {
    let full = format!("{label} ▾");
    let resp = ribbon_large_btn(ui, theme, icon, &full, false, false, enabled);
    if enabled {
        egui::Popup::menu(&resp).show(add_contents);
    }
    resp
}

/// Sleek borderless typographic KPI readout bar (stacked muted caption over crisp mono value).
pub fn kpi_typographic_bar(
    ui: &mut Ui,
    theme: &ThemeTokens,
    items: &[(&str, &str, Color32)],
    trailing: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (idx, &(caption, value, val_col)) in items.iter().enumerate() {
            if idx > 0 {
                let (sr, _) = ui.allocate_exact_size(Vec2::new(1.0, 26.0), Sense::hover());
                ui.painter().line_segment(
                    [Pos2::new(sr.center().x, sr.top() + 2.0), Pos2::new(sr.center().x, sr.bottom() - 2.0)],
                    Stroke::new(1.0, theme.border_subtle),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(caption).size(9.8).color(theme.text_muted));
                ui.label(RichText::new(value).monospace().strong().size(13.2).color(val_col));
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            trailing(ui);
        });
    });
    ui.add_space(3.0);
    hairline_h(ui, theme.border_subtle);
    ui.add_space(4.0);
}

/// Joined rectangular segmented mode switcher (28px height matching unified Ribbon controls).
pub fn segmented_mode_strip<T: Copy + PartialEq>(
    ui: &mut Ui,
    theme: &ThemeTokens,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    let mut changed = false;
    let font = FontId::proportional(11.3);
    let item_widths: Vec<f32> = items
        .iter()
        .map(|(_, lbl)| {
            ui.painter()
                .layout_no_wrap((*lbl).to_owned(), font.clone(), theme.text_primary)
                .size()
                .x
                + 15.0
        })
        .collect();
    let total_w = item_widths.iter().sum::<f32>() + ((items.len().saturating_sub(1)) as f32) * 1.0 + 4.0;
    let (outer, _) = ui.allocate_exact_size(Vec2::new(total_w, 28.0), Sense::hover());
    if ui.is_rect_visible(outer) {
        ui.painter()
            .rect_filled(outer, CornerRadius::same(4), theme.bg_card);
        ui.painter().rect_stroke(
            outer,
            CornerRadius::same(4),
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
    }
    let mut cx = outer.left() + 2.0;
    for (idx, &(val, label)) in items.iter().enumerate() {
        let bw = item_widths[idx];
        let br = Rect::from_min_size(Pos2::new(cx, outer.top() + 2.0), Vec2::new(bw, 24.0));
        let resp = ui.interact(br, ui.scope_id().with(("seg_item", idx, label)), Sense::click());
        let sel = *current == val;
        if ui.is_rect_visible(br) {
            let bg = if sel {
                theme.accent
            } else if resp.hovered() {
                theme.bg_hover
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(br, CornerRadius::same(3), bg);
            let fg = if sel {
                theme.text_on_accent
            } else {
                theme.text_primary
            };
            ui.painter().text(
                br.center(),
                Align2::CENTER_CENTER,
                label,
                font.clone(),
                fg,
            );
        }
        if resp.clicked() && !sel {
            *current = val;
            changed = true;
        }
        cx += bw + 1.0;
    }
    changed
}

#[allow(dead_code)]
fn _unused_seg_placeholder() -> Layout {
    Layout::left_to_right(Align::Center)
}

/// Recessed monospace digital telemetry cell (`T = 1.842e-03 m²/s`) for top of plot viewport.
pub fn instrument_readout_cell(ui: &mut Ui, theme: &ThemeTokens, label_eq_val: &str) {
    Frame::new()
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label_eq_val)
                    .monospace()
                    .size(11.5)
                    .strong()
                    .color(theme.text_primary),
            );
        });
}

/// Emerald regime badge (`✓ Regime: IARF Radial Flow`) matching Design 1 readout strip.
/// Self-painted with exact height so it stays pixel-flush inside both LTR and RTL horizontal rows.
pub fn regime_pill_badge(ui: &mut Ui, theme: &ThemeTokens, text: &str) {
    let c = theme.success;
    let bg = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 24);
    let brd = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 110);
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, c);
    let h = (galley.size().y + 8.0).max(22.0);
    let w = 8.0 + 12.0 + 5.0 + galley.size().x + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(4), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, brd),
            egui::StrokeKind::Inside,
        );
        let chk_r = Rect::from_center_size(
            Pos2::new(rect.left() + 8.0 + 6.0, rect.center().y),
            Vec2::new(12.0, 12.0),
        );
        p.rect_filled(chk_r, CornerRadius::same(2), c);
        p.line_segment(
            [
                Pos2::new(chk_r.left() + 2.5, chk_r.center().y),
                Pos2::new(chk_r.left() + 5.0, chk_r.bottom() - 3.0),
            ],
            Stroke::new(1.5, Color32::WHITE),
        );
        p.line_segment(
            [
                Pos2::new(chk_r.left() + 5.0, chk_r.bottom() - 3.0),
                Pos2::new(chk_r.right() - 2.2, chk_r.top() + 3.0),
            ],
            Stroke::new(1.5, Color32::WHITE),
        );
        let text_pos = Pos2::new(chk_r.right() + 5.0, rect.center().y - galley.size().y * 0.5);
        p.galley(text_pos, galley, c);
    }
}

/// Zero-gap flush docked pane container (`0px` corners, zero outer borders — separated only by 1px hairlines).
pub fn docked_pane<R>(
    ui: &mut Ui,
    bg: Color32,
    margin: Margin,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(margin)
        .show(ui, |ui| {
            let w = ui.available_width();
            if w.is_finite() && w > 40.0 {
                ui.set_min_width(w);
            }
            add_contents(ui)
        })
        .inner
}

/// Crisp 1px horizontal structural divider spanning the full available width.
pub fn hairline_h(ui: &mut Ui, color: Color32) {
    let w = ui.available_width().max(16.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    if ui.is_rect_visible(r) {
        ui.painter().rect_filled(r, 0.0, color);
    }
}

/// Solid cobalt `#0F62FE` active checkbox with crisp white checkmark (Design System v1.0).
pub fn accent_checkbox(
    ui: &mut Ui,
    theme: &ThemeTokens,
    checked: &mut bool,
    label: &str,
) -> Response {
    let box_sz = 14.0_f32;
    let font = FontId::proportional(11.4);
    let text_g = if label.is_empty() {
        None
    } else {
        Some(ui.painter().layout_no_wrap(label.to_owned(), font.clone(), theme.text_primary))
    };
    let text_w = text_g.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0);
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(box_sz + text_w, 19.0), Sense::click());
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let br = Rect::from_min_size(
            Pos2::new(rect.left(), rect.center().y - 0.5 * box_sz),
            Vec2::splat(box_sz),
        );
        if *checked {
            let fill = if resp.hovered() {
                theme.accent_hover
            } else {
                theme.accent
            };
            p.rect_filled(br, CornerRadius::same(3), fill);
            p.line_segment(
                [
                    Pos2::new(br.left() + 3.0, br.center().y + 0.3),
                    Pos2::new(br.left() + 5.7, br.bottom() - 3.3),
                ],
                Stroke::new(1.7, theme.text_on_accent),
            );
            p.line_segment(
                [
                    Pos2::new(br.left() + 5.7, br.bottom() - 3.3),
                    Pos2::new(br.right() - 2.9, br.top() + 3.6),
                ],
                Stroke::new(1.7, theme.text_on_accent),
            );
        } else {
            p.rect_filled(
                br,
                CornerRadius::same(3),
                if resp.hovered() {
                    theme.bg_hover
                } else {
                    theme.bg_input
                },
            );
            p.rect_stroke(
                br,
                CornerRadius::same(3),
                Stroke::new(
                    1.0,
                    if resp.hovered() {
                        theme.accent
                    } else {
                        theme.border
                    },
                ),
                StrokeKind::Inside,
            );
        }
        if let Some(g) = text_g {
            p.galley(
                Pos2::new(br.right() + 6.0, rect.center().y - 0.5 * g.size().y),
                g,
                theme.text_primary,
            );
        }
    }
    resp
}

/// COMSOL / AutoCAD style collapsible property inspector section.
pub fn inspector_section(
    ui: &mut Ui,
    theme: &ThemeTokens,
    id_salt: &str,
    title: &str,
    default_open: bool,
    add_body: impl FnOnce(&mut Ui),
) {
    let id = ui.make_persistent_id(id_salt);
    let mut open = ui.ctx().data_mut(|d| *d.get_persisted_mut_or(id, default_open));
    let w = ui.available_width().max(120.0);
    let (hdr_rect, resp) = ui.allocate_exact_size(Vec2::new(w, 21.0), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.ctx().data_mut(|d| d.insert_persisted(id, open));
    }
    if ui.is_rect_visible(hdr_rect) {
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(hdr_rect, CornerRadius::same(2), theme.bg_hover);
        }
        let tri = if open { "▾" } else { "▸" };
        p.text(
            Pos2::new(hdr_rect.left() + 1.0, hdr_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{tri} {title}"),
            FontId::proportional(11.0),
            theme.text_primary,
        );
    }
    if open {
        ui.add_space(2.0);
        add_body(ui);
        ui.add_space(4.0);
    }
    hairline_h(ui, theme.border);
    ui.add_space(3.0);
}

/// Precision engineering parameter row:
/// Row 1: Symbol (`T (m²/s)`) left | Editable scientific value box + Lock icon `[🔒]` right
/// Row 2: Thin precision trackbar slider (log-space or linear-space).
#[allow(clippy::too_many_arguments)]
pub fn engineering_param_row(
    ui: &mut Ui,
    theme: &ThemeTokens,
    id_salt: &str,
    label: &str,
    value_disp: &mut f64,
    min_disp: f64,
    max_disp: f64,
    log_scale: bool,
    locked: Option<&mut bool>,
) -> bool {
    let mut changed = false;
    let mut is_locked = false;

    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(11.8).color(theme.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if let Some(lck) = locked {
                let (lrect, lresp) = ui.allocate_exact_size(Vec2::new(20.0, 20.0), Sense::click());
                if lresp.clicked() {
                    *lck = !*lck;
                    changed = true;
                }
                if ui.is_rect_visible(lrect) {
                    if lresp.hovered() {
                        ui.painter().rect_filled(lrect, CornerRadius::same(3), theme.bg_hover);
                    }
                    let icon = if *lck {
                        ToolIcon::LockClosed
                    } else {
                        ToolIcon::LockOpen
                    };
                    // Quiet monochrome slate padlock for locked (fixed), crisp cobalt/dark for unlocked (fitted)
                    let col = if *lck {
                        theme.text_muted.linear_multiply(0.85)
                    } else {
                        theme.axis_spine
                    };
                    draw_tool_icon(
                        ui.painter(),
                        Rect::from_center_size(lrect.center(), Vec2::new(12.5, 12.5)),
                        icon,
                        col,
                    );
                }
                is_locked = *lck;
            }

            // Editable monospace box with scientific formatting
            let speed = if log_scale {
                (*value_disp).abs().max(1e-9) * 0.02
            } else {
                ((max_disp - min_disp) * 0.005).max(1e-4)
            };
            let dv = egui::DragValue::new(value_disp)
                .range(min_disp..=max_disp)
                .speed(speed)
                .custom_formatter(move |n, _| {
                    if !log_scale && (max_disp - min_disp) <= 50.0 {
                        format!("{n:.2}")
                    } else {
                        fmt_compact(n)
                    }
                });
            if ui.add_enabled(!is_locked, dv).changed() {
                changed = true;
            }
        });
    });

    // Custom crisp thin engineering slider rail
    let w = ui.available_width().max(100.0);
    let (srect, sresp) = ui.allocate_exact_size(
        Vec2::new(w, 12.5),
        if is_locked {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        },
    );
    let _ = id_salt;
    let mut frac = if log_scale {
        let lo = min_disp.max(1e-12).ln();
        let hi = max_disp.max(min_disp.max(1e-12) * 1.0001).ln();
        let denom = (hi - lo).max(1e-9);
        ((value_disp.max(1e-12).ln() - lo) / denom).clamp(0.0, 1.0) as f32
    } else {
        ((*value_disp - min_disp) / (max_disp - min_disp).max(1e-12)).clamp(0.0, 1.0) as f32
    };

    if !is_locked && (sresp.dragged() || sresp.clicked())
        && let Some(pos) = sresp.interact_pointer_pos()
    {
        let pad = 6.0;
        let span = (srect.width() - 2.0 * pad).max(1.0);
        frac = ((pos.x - (srect.left() + pad)) / span).clamp(0.0, 1.0);
        *value_disp = if log_scale {
            let lo = min_disp.max(1e-12).ln();
            let hi = max_disp.max(lo + 1e-9).ln();
            (lo + (frac as f64) * (hi - lo)).exp()
        } else {
            min_disp + (frac as f64) * (max_disp - min_disp)
        };
        changed = true;
    }

    if ui.is_rect_visible(srect) {
        let p = ui.painter();
        let pad = 6.0;
        let y = srect.center().y;
        let x0 = srect.left() + pad;
        let x1 = srect.right() - pad;
        let xm = x0 + frac * (x1 - x0);

        let rail_bg = Rect::from_min_max(Pos2::new(x0, y - 1.5), Pos2::new(x1, y + 1.5));
        p.rect_filled(rail_bg, CornerRadius::same(2), theme.border);

        let fill_col = if is_locked {
            theme.text_muted.linear_multiply(0.5)
        } else {
            theme.accent
        };
        let rail_fg = Rect::from_min_max(Pos2::new(x0, y - 1.5), Pos2::new(xm, y + 1.5));
        p.rect_filled(rail_fg, CornerRadius::same(2), fill_col);

        let knob_c = Pos2::new(xm, y);
        p.circle_filled(knob_c, 5.5, theme.bg_card);
        p.circle_stroke(
            knob_c,
            5.5,
            Stroke::new(
                if sresp.hovered() || sresp.dragged() {
                    2.0
                } else {
                    1.5
                },
                if is_locked {
                    theme.border
                } else {
                    theme.accent
                },
            ),
        );
    }
    ui.add_space(1.0);
    changed
}

/// Clean trailing zeros for UI KPIs, badges, status bar, and table summaries (`22.000` -> `22`, `350.440` -> `350.44`).
pub fn fmt_compact(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    let abs = value.abs();
    if abs == 0.0 {
        return "0".to_owned();
    }
    if !(1e-3..1e5).contains(&abs) {
        let s = format!("{value:.3e}");
        if let Some((m, e)) = s.split_once('e') {
            let mt = m.trim_end_matches('0').trim_end_matches('.');
            return format!("{mt}e{e}");
        }
        return s;
    }
    let raw = if abs >= 1000.0 {
        format!("{value:.1}")
    } else if abs >= 10.0 {
        format!("{value:.2}")
    } else if abs >= 1.0 {
        format!("{value:.3}")
    } else {
        format!("{value:.4}")
    };
    if raw.contains('.') {
        raw.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        raw
    }
}

/// Truncate Unicode / CJK strings safely by character count with ellipsis so toolstrip combos never overflow.
pub fn clip_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}

/// Crisp cobalt-and-slate trackbar row matching Design 1 (replaces faint white-on-white egui::Slider).
pub fn compact_slider_row(
    ui: &mut Ui,
    theme: &ThemeTokens,
    label: &str,
    value: &mut f64,
    min: f64,
    max: f64,
    log_scale: bool,
    unit_suffix: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(label).size(11.4).color(theme.text_muted));
        let drag_w = 56.0;
        let rail_w = (ui.available_width() - drag_w - 14.0).clamp(72.0, 260.0);
        let (srect, sresp) = ui.allocate_exact_size(Vec2::new(rail_w, 18.0), Sense::click_and_drag());
        let mut frac = if log_scale {
            let lo = min.max(1e-9).ln();
            let hi = max.max(lo + 1e-6).ln();
            ((value.max(1e-9).ln() - lo) / (hi - lo)).clamp(0.0, 1.0) as f32
        } else {
            ((*value - min) / (max - min).max(1e-12)).clamp(0.0, 1.0) as f32
        };
        if (sresp.dragged() || sresp.clicked())
            && let Some(pos) = sresp.interact_pointer_pos()
        {
            let pad = 5.5;
            let span = (srect.width() - 2.0 * pad).max(1.0);
            frac = ((pos.x - (srect.left() + pad)) / span).clamp(0.0, 1.0);
            *value = if log_scale {
                let lo = min.max(1e-9).ln();
                let hi = max.max(lo + 1e-6).ln();
                (lo + (frac as f64) * (hi - lo)).exp()
            } else {
                min + (frac as f64) * (max - min)
            };
            changed = true;
        }
        if ui.is_rect_visible(srect) {
            let p = ui.painter();
            let pad = 5.5;
            let y = srect.center().y;
            let x0 = srect.left() + pad;
            let x1 = srect.right() - pad;
            let xm = x0 + frac * (x1 - x0);
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x0, y - 1.8), Pos2::new(x1, y + 1.8)),
                CornerRadius::same(2),
                theme.border,
            );
            p.rect_filled(
                Rect::from_min_max(Pos2::new(x0, y - 1.8), Pos2::new(xm, y + 1.8)),
                CornerRadius::same(2),
                theme.accent,
            );
            let kc = Pos2::new(xm, y);
            p.circle_filled(kc, 5.2, theme.bg_card);
            p.circle_stroke(kc, 5.2, Stroke::new(1.6, theme.accent));
        }
        let speed = if log_scale {
            (*value).abs().max(0.05) * 0.05
        } else {
            ((max - min) * 0.01).max(0.005)
        };
        let suffix = unit_suffix.to_owned();
        let dv = egui::DragValue::new(value)
            .range(min..=max)
            .speed(speed)
            .custom_formatter(move |n, _| {
                if suffix.is_empty() {
                    fmt_compact(n)
                } else {
                    format!("{} {suffix}", fmt_compact(n))
                }
            });
        if ui.add_sized([drag_w, 20.0], dv).changed() {
            changed = true;
        }
    });
    changed
}

/// Silence unused import warning when `format_eng` is replaced by `fmt_compact`.
#[allow(dead_code)]
fn _keep_format_eng_ref(v: f64) -> String {
    format_eng(v)
}

/// Zero-gap flat technical panel frame (v2.3 unified docked aesthetic — single 1px hairline).
pub fn card_frame(theme: &ThemeTokens) -> Frame {
    Frame::new()
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::ZERO)
        .inner_margin(Margin::symmetric(14, 11))
}

pub fn surface_card<R>(
    ui: &mut Ui,
    theme: &ThemeTokens,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    card_frame(theme)
        .show(ui, |ui| {
            let w = ui.available_width();
            if w.is_finite() && w > 40.0 {
                ui.set_min_width(w);
            }
            add_contents(ui)
        })
        .inner
}

pub fn card_header(ui: &mut Ui, theme: &ThemeTokens, title: &str, subtitle: Option<&str>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.5;
        ui.label(
            RichText::new(title)
                .size(13.0)
                .strong()
                .color(theme.text_primary),
        );
        if let Some(sub) = subtitle {
            ui.label(RichText::new(sub).size(11.0).color(theme.text_muted));
        }
    });
    ui.add_space(4.0);
}

pub fn section_eyebrow(ui: &mut Ui, theme: &ThemeTokens, label: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(label)
            .size(10.8)
            .strong()
            .color(theme.text_muted),
    );
    ui.add_space(2.0);
}

pub fn primary_button(ui: &mut Ui, theme: &ThemeTokens, label: &str) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .size(11.8)
            .strong()
            .color(theme.text_on_accent),
    )
    .fill(theme.accent)
    .stroke(Stroke::NONE)
    .min_size(Vec2::new(0.0, 28.0))
    .corner_radius(CornerRadius::same(4));
    ui.add(btn)
}

pub fn secondary_button(ui: &mut Ui, theme: &ThemeTokens, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(11.8).color(theme.text_primary))
        .fill(theme.bg_input)
        .stroke(Stroke::new(1.0, theme.border))
        .min_size(Vec2::new(0.0, 28.0))
        .corner_radius(CornerRadius::same(4));
    ui.add(btn)
}

/// Unified 28px destructive text button (Delete / Clear Logo).
pub fn danger_button(ui: &mut Ui, theme: &ThemeTokens, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(11.6).color(theme.danger))
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border))
        .min_size(Vec2::new(0.0, 28.0))
        .corner_radius(CornerRadius::same(4));
    ui.add(btn)
}

/// Unified 28px borderless ghost utility button (Copy, Fill Example, Clear, Full, Enlarge).
pub fn ghost_button(ui: &mut Ui, theme: &ThemeTokens, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(11.6).color(theme.text_primary))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .min_size(Vec2::new(0.0, 28.0))
        .corner_radius(CornerRadius::same(4));
    ui.add(btn)
}

/// Unified 24x24 ghost square row-delete button (crisp centered ×, red tint on hover).
pub fn icon_delete_btn(ui: &mut Ui, theme: &ThemeTokens) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fg = if resp.hovered() {
            p.rect_filled(
                rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(220, 38, 38, 26),
            );
            theme.danger
        } else {
            theme.text_muted
        };
        let c = rect.center();
        let d = 3.8;
        let st = Stroke::new(1.3, fg);
        p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], st);
        p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], st);
    }
    resp
}

pub fn pill_tab(ui: &mut Ui, theme: &ThemeTokens, selected: bool, label: &str) -> Response {
    let (fill, stroke, text_color) = if selected {
        (
            theme.accent_soft,
            Stroke::new(1.0, theme.accent),
            theme.accent,
        )
    } else {
        (
            theme.bg_input,
            Stroke::new(1.0, theme.border),
            theme.text_primary,
        )
    };
    let text = if selected {
        RichText::new(label).size(11.8).strong().color(text_color)
    } else {
        RichText::new(label).size(11.8).color(text_color)
    };
    ui.add(
        egui::Button::new(text)
            .fill(fill)
            .stroke(stroke)
            .min_size(Vec2::new(0.0, 28.0))
            .corner_radius(CornerRadius::same(4)),
    )
}

pub fn status_badge(ui: &mut Ui, color: Color32, text: &str) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 22);
    let border = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 100);
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(color));
        });
}

pub fn kpi_card(
    ui: &mut Ui,
    theme: &ThemeTokens,
    label: &str,
    value: &str,
    unit: &str,
    accent: Color32,
) {
    Frame::new()
        .fill(theme.bg_card)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            let w = ui.available_width();
            if w.is_finite() && w > 40.0 {
                ui.set_min_width(w);
            }
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                ui.painter().rect_filled(dot_rect, 1.5, accent);
                ui.label(RichText::new(label).size(11.0).color(theme.text_muted));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(value)
                        .monospace()
                        .size(14.5)
                        .strong()
                        .color(theme.text_primary),
                );
                if !unit.is_empty() {
                    ui.label(RichText::new(unit).size(11.0).color(theme.text_muted));
                }
            });
        });
}

/// Asymmetric two-pane split using a single closure.
pub fn asymmetric_columns<R>(
    ui: &mut Ui,
    left_fraction: f32,
    min_right_width: f32,
    gap: f32,
    add_contents: impl FnOnce(&mut Ui, &mut Ui) -> R,
) -> R {
    let avail = ui.available_width().max(260.0);
    let usable = (avail - gap).max(240.0);
    let target_right = ((1.0 - left_fraction) * usable).max(min_right_width);
    let right_w = target_right.min((usable - 260.0).max(180.0)).max(usable * 0.24);
    let left_w = (usable - right_w).max(160.0);
    let top_left = ui.cursor().min;

    let r0 = Rect::from_min_max(top_left, Pos2::new(top_left.x + left_w, ui.max_rect().bottom()));
    let r1 = Rect::from_min_max(
        Pos2::new(top_left.x + left_w + gap, top_left.y),
        Pos2::new(top_left.x + left_w + gap + right_w, ui.max_rect().bottom()),
    );
    let mut left_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(r0)
            .layout(Layout::top_down(Align::Min)),
    );
    left_ui.set_width(left_w);
    let mut right_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(r1)
            .layout(Layout::top_down(Align::Min)),
    );
    right_ui.set_width(right_w);

    let res = add_contents(&mut left_ui, &mut right_ui);

    let max_h = left_ui.min_size().y.max(right_ui.min_size().y);
    ui.advance_cursor_after_rect(Rect::from_min_size(top_left, Vec2::new(avail, max_h)));
    res
}
