#![forbid(unsafe_code)]

use crate::theme::ThemeTokens;
use aquifer_units::format_eng;
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisScale {
    Linear,
    Log10,
}

#[derive(Debug, Clone)]
pub struct PlotSeries {
    pub label: String,
    pub color: Color32,
    pub points: Vec<(f64, f64)>,
    pub draw_line: bool,
    pub draw_markers: bool,
    pub line_width: f32,
    pub dashed: bool,
}

#[derive(Debug, Clone)]
pub struct PlotConfig {
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub x_scale: AxisScale,
    pub y_scale: AxisScale,
    pub active_x_window: Option<(f64, f64)>,
    pub enable_match_drag: bool,
}

#[derive(Debug, Clone, Default)]
pub struct PlotInteraction {
    pub match_delta_log_x: f64,
    pub match_delta_log_y: f64,
    pub hovered_data: Option<(f64, f64)>,
}

fn to_axis(v: f64, scale: AxisScale) -> Option<f64> {
    if !v.is_finite() {
        return None;
    }
    match scale {
        AxisScale::Linear => Some(v),
        AxisScale::Log10 => {
            if v > 0.0 {
                Some(v.log10())
            } else {
                None
            }
        }
    }
}

fn from_axis(a: f64, scale: AxisScale) -> f64 {
    match scale {
        AxisScale::Linear => a,
        AxisScale::Log10 => 10.0_f64.powf(a),
    }
}

fn format_linear_tick(v: f64, step: f64) -> String {
    if v.abs() <= step * 1e-6 {
        return "0".to_owned();
    }
    let abs_s = step.abs();
    let abs_v = v.abs();
    if abs_v >= 1e5 || (abs_v > 0.0 && abs_s < 1e-3) {
        format!("{v:.1e}")
    } else if abs_s >= 0.999 {
        format!("{v:.0}")
    } else if abs_s >= 0.0999 {
        format!("{v:.1}")
    } else if abs_s >= 0.00999 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

fn draw_log10_label(
    painter: &Painter,
    anchor: Pos2,
    is_x: bool,
    exp: i32,
    color: Color32,
) {
    let base_galley = painter.layout_no_wrap("10".to_owned(), FontId::monospace(10.5), color);
    let exp_galley =
        painter.layout_no_wrap(exp.to_string(), FontId::monospace(8.2), color);
    let total_w = base_galley.size().x + exp_galley.size().x + 0.5;
    let x0 = if is_x {
        anchor.x - 0.5 * total_w
    } else {
        anchor.x - total_w
    };
    let y0 = if is_x {
        anchor.y + 2.0
    } else {
        anchor.y - 0.5 * base_galley.size().y
    };
    painter.galley(Pos2::new(x0, y0), base_galley.clone(), color);
    painter.galley(
        Pos2::new(x0 + base_galley.size().x + 0.5, y0 - 3.5),
        exp_galley,
        color,
    );
}

/// Renders a 4-sided USGS / OriginPro technical scientific hydrograph with inward ticks on all 4 spines,
/// rotated vertical Y-axis caption, shaded fitting window bracket, hollow circles/triangles, and crosshair box.
pub fn render_hydro_plot(
    ui: &mut Ui,
    theme: &ThemeTokens,
    cfg: &PlotConfig,
    series: &[PlotSeries],
    height: f32,
) -> PlotInteraction {
    render_hydro_plot_impl(ui, theme, cfg, series, height, true, false)
}

/// Renders an interactive scientific hydrograph with optional `(0, 0)` linear origin anchoring
/// (ideal for Lugeon P–Q Houlsby flow-regime diagnostics).
pub fn render_hydro_plot_with_origin(
    ui: &mut Ui,
    theme: &ThemeTokens,
    cfg: &PlotConfig,
    series: &[PlotSeries],
    height: f32,
    include_origin: bool,
) -> PlotInteraction {
    render_hydro_plot_impl(ui, theme, cfg, series, height, true, include_origin)
}

/// Renders a print-ready static hydrograph without hover crosshairs or floating tooltips (for A4 report preview).
pub fn render_hydro_plot_static(
    ui: &mut Ui,
    theme: &ThemeTokens,
    cfg: &PlotConfig,
    series: &[PlotSeries],
    height: f32,
) -> PlotInteraction {
    render_hydro_plot_impl(ui, theme, cfg, series, height, false, false)
}

fn render_hydro_plot_impl(
    ui: &mut Ui,
    theme: &ThemeTokens,
    cfg: &PlotConfig,
    series: &[PlotSeries],
    height: f32,
    interactive: bool,
    include_origin: bool,
) -> PlotInteraction {
    let mut result = PlotInteraction::default();
    let desired_size = Vec2::new(ui.available_width().max(240.0), height.max(180.0));
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::empty()
    };
    let (outer_rect, response) = ui.allocate_exact_size(desired_size, sense);
    if !ui.is_rect_visible(outer_rect) {
        return result;
    }

    let painter = ui.painter_at(outer_rect);
    painter.rect_filled(outer_rect, 4.0, theme.bg_card);
    painter.rect_stroke(
        outer_rect,
        4.0,
        Stroke::new(1.0, theme.border),
        StrokeKind::Inside,
    );

    let has_title = !cfg.title.is_empty();
    let pad_left = 78.0;
    let pad_right = 18.0;
    let pad_top = if has_title {
        28.0
    } else if cfg.active_x_window.is_some() {
        18.0
    } else {
        12.0
    };
    let pad_bottom = 38.0;
    let plot_rect = Rect::from_min_max(
        Pos2::new(outer_rect.left() + pad_left, outer_rect.top() + pad_top),
        Pos2::new(outer_rect.right() - pad_right, outer_rect.bottom() - pad_bottom),
    );
    if plot_rect.width() <= 24.0 || plot_rect.height() <= 24.0 {
        return result;
    }

    if has_title {
        painter.text(
            Pos2::new(plot_rect.left(), outer_rect.top() + 7.0),
            Align2::LEFT_TOP,
            &cfg.title,
            FontId::proportional(12.2),
            theme.text_primary,
        );
    }

    // Compute bounds in axis-transformed space
    let mut ax_min = f64::INFINITY;
    let mut ax_max = f64::NEG_INFINITY;
    let mut ay_min = f64::INFINITY;
    let mut ay_max = f64::NEG_INFINITY;

    for s in series {
        for &(x, y) in &s.points {
            if let (Some(ax), Some(ay)) = (to_axis(x, cfg.x_scale), to_axis(y, cfg.y_scale)) {
                ax_min = ax_min.min(ax);
                ax_max = ax_max.max(ax);
                ay_min = ay_min.min(ay);
                ay_max = ay_max.max(ay);
            }
        }
    }

    if !ax_min.is_finite() || !ay_min.is_finite() {
        ax_min = 0.0;
        ax_max = 2.0;
        ay_min = -2.0;
        ay_max = 1.0;
    }
    if include_origin && cfg.x_scale == AxisScale::Linear && cfg.y_scale == AxisScale::Linear {
        ax_min = ax_min.min(0.0);
        ay_min = ay_min.min(0.0);
    }
    let has_markers = series.iter().any(|s| s.draw_markers && !s.points.is_empty());
    if cfg.x_scale == AxisScale::Log10 {
        ax_min = ax_min.floor();
        ax_max = ax_max.ceil().max(ax_min + 1.0);
    } else if (ax_max - ax_min).abs() < 1e-12 {
        ax_min -= 1.0;
        ax_max += 1.0;
    } else {
        let span = ax_max - ax_min;
        let pad_l = span * if has_markers { 0.045 } else { 0.025 };
        let pad_r = span * 0.045;
        if include_origin && ax_min == 0.0 {
            // Keep exact zero origin on linear P–Q diagnostics
        } else if !has_markers && ax_min >= 0.0 && ax_min - pad_l < 0.0 {
            ax_min = 0.0;
        } else {
            ax_min -= pad_l;
        }
        ax_max += pad_r;
    }

    if cfg.y_scale == AxisScale::Log10 {
        ay_min = (ay_min - 0.12).floor();
        if (-0.1..=0.015).contains(&ay_max) {
            ay_max = 0.16;
        } else {
            ay_max = (ay_max + 0.15).ceil().max(ay_min + 1.0);
        }
    } else if (ay_max - ay_min).abs() < 1e-12 {
        ay_min -= 0.5;
        ay_max += 0.5;
    } else {
        let span = ay_max - ay_min;
        let pad_b = span * 0.08;
        let pad_t = span * 0.12;
        if (include_origin && ay_min == 0.0)
            || (ay_min >= 0.0 && (ay_min - pad_b < 0.0 || cfg.y_label.starts_with("Q ")))
        {
            ay_min = 0.0;
        } else {
            ay_min -= pad_b;
        }
        ay_max += pad_t;
    }

    let map_x = |ax: f64| -> f32 {
        plot_rect.left() + (((ax - ax_min) / (ax_max - ax_min)) as f32) * plot_rect.width()
    };
    let map_y = |ay: f64| -> f32 {
        plot_rect.bottom() - (((ay - ay_min) / (ay_max - ay_min)) as f32) * plot_rect.height()
    };

    // Plot interior background
    painter.rect_filled(plot_rect, 0.0, theme.bg_card);

    // Optional shaded fitting time window + top bracket (exact Design 1)
    let mut deferred_win_pill: Option<(f32, f32)> = None;
    if let Some((w0, w1)) = cfg.active_x_window
        && let (Some(aw0), Some(aw1)) = (to_axis(w0, cfg.x_scale), to_axis(w1, cfg.x_scale))
    {
        let sx0 = map_x(aw0).clamp(plot_rect.left(), plot_rect.right());
        let sx1 = map_x(aw1).clamp(plot_rect.left(), plot_rect.right());
        if sx1 > sx0 + 2.0 {
            let w_rect = Rect::from_min_max(
                Pos2::new(sx0, plot_rect.top()),
                Pos2::new(sx1, plot_rect.bottom()),
            );
            painter.rect_filled(w_rect, 0.0, theme.accent_soft);
            let b_stroke = Stroke::new(1.0, theme.accent.linear_multiply(0.55));
            draw_dashed_line(&painter, Pos2::new(sx0, plot_rect.top()), Pos2::new(sx0, plot_rect.bottom()), b_stroke);
            draw_dashed_line(&painter, Pos2::new(sx1, plot_rect.top()), Pos2::new(sx1, plot_rect.bottom()), b_stroke);
            if sx1 - sx0 >= 76.0 {
                deferred_win_pill = Some((sx0, sx1));
            }

            // Top bracket handle above plot_rect
            let by = plot_rect.top() - 5.0;
            if by > outer_rect.top() + 3.0 {
                let brk_col = Stroke::new(1.0, theme.text_muted.linear_multiply(0.75));
                painter.line_segment([Pos2::new(sx0, by + 3.0), Pos2::new(sx0, by)], brk_col);
                painter.line_segment([Pos2::new(sx0, by), Pos2::new(sx1, by)], brk_col);
                painter.line_segment([Pos2::new(sx1, by), Pos2::new(sx1, by + 3.0)], brk_col);
                let xm = 0.5 * (sx0 + sx1);
                painter.line_segment([Pos2::new(xm, by), Pos2::new(xm, by - 2.5)], brk_col);
            }
        }
    }

    // Major & minor grid + 4-sided inward ticks
    draw_four_sided_axes_and_grid(
        &painter,
        theme,
        plot_rect,
        cfg.x_scale,
        ax_min,
        ax_max,
        true,
    );
    draw_four_sided_axes_and_grid(
        &painter,
        theme,
        plot_rect,
        cfg.y_scale,
        ay_min,
        ay_max,
        false,
    );

    // Closed 4-sided technical border frame
    painter.rect_stroke(
        plot_rect,
        0.0,
        Stroke::new(1.1, theme.axis_spine),
        StrokeKind::Inside,
    );

    // Clipped data curves; slightly expanded clip for markers so (0, y) rings aren't half-sliced
    let clip_painter = painter.with_clip_rect(plot_rect.shrink(0.5));
    let marker_clip = painter.with_clip_rect(plot_rect.expand(4.2));
    let mut all_plotted_pts: Vec<Pos2> = Vec::new();
    for s in series {
        let mut screen_pts = Vec::with_capacity(s.points.len());
        for &(x, y) in &s.points {
            if let (Some(ax), Some(ay)) = (to_axis(x, cfg.x_scale), to_axis(y, cfg.y_scale)) {
                screen_pts.push(Pos2::new(map_x(ax), map_y(ay)));
            }
        }
        if screen_pts.is_empty() {
            continue;
        }
        all_plotted_pts.extend(screen_pts.iter().copied());
        if s.draw_line && screen_pts.len() >= 2 {
            if s.dashed {
                for seg in screen_pts.windows(2) {
                    draw_dashed_line(
                        &clip_painter,
                        seg[0],
                        seg[1],
                        Stroke::new(s.line_width, s.color),
                    );
                }
            } else {
                clip_painter.add(Shape::line(
                    screen_pts.clone(),
                    Stroke::new(s.line_width, s.color),
                ));
            }
        }
        if s.draw_markers {
            let is_triangle = s.dashed;
            for pt in &screen_pts {
                if is_triangle {
                    draw_hollow_triangle(&marker_clip, *pt, 3.8, theme.bg_card, s.color);
                } else {
                    marker_clip.circle_filled(*pt, 3.2, theme.bg_card);
                    marker_clip.circle_stroke(*pt, 3.2, Stroke::new(1.65, s.color));
                }
            }
        }
    }

    // Draw IARF fit-window pill AFTER gridlines & data curves so gridlines never slice the 'I'
    if let Some((sx0, sx1)) = deferred_win_pill {
        let win_lbl = if cfg.x_label.chars().any(|c| !c.is_ascii()) {
            "IARF 拟合区间"
        } else {
            "IARF Fit Window"
        };
        let win_lbl_col = if theme.mode == crate::theme::ThemeMode::Dark {
            Color32::from_rgb(168, 208, 255)
        } else {
            theme.accent
        };
        let win_font = FontId::proportional(10.4);
        let win_g = painter.layout_no_wrap(win_lbl.to_owned(), win_font, win_lbl_col);
        let win_pos = Pos2::new(0.5 * (sx0 + sx1), plot_rect.top() + 13.5);
        let pill_r = Rect::from_center_size(win_pos, win_g.size() + Vec2::new(12.0, 4.0));
        let pill_bg = if theme.mode == crate::theme::ThemeMode::Dark {
            Color32::from_rgba_unmultiplied(18, 24, 34, 248)
        } else {
            Color32::from_rgba_unmultiplied(242, 247, 255, 250)
        };
        painter.rect_filled(pill_r, 3.0, pill_bg);
        painter.rect_stroke(pill_r, 3.0, Stroke::new(0.7, theme.accent.linear_multiply(0.35)), StrokeKind::Inside);
        painter.galley(win_pos - 0.5 * win_g.size(), win_g, win_lbl_col);
    }

    // Top-left crisp bordered Legend Box (1:1 match to Design 1)
    let mut placed_leg_rect: Option<Rect> = None;
    let legend_items: Vec<&PlotSeries> = series
        .iter()
        .filter(|s| !s.label.is_empty())
        .take(6)
        .collect();
    if !legend_items.is_empty() && plot_rect.width() > 200.0 {
        let leg_font = FontId::proportional(10.8);
        let max_text_w = legend_items
            .iter()
            .map(|s| {
                painter
                    .layout_no_wrap(s.label.clone(), leg_font.clone(), theme.text_primary)
                    .size()
                    .x
            })
            .fold(60.0_f32, f32::max);
        let box_w = (max_text_w + 42.0).clamp(115.0, (plot_rect.width() * 0.55).max(160.0));
        let box_h = (legend_items.len() as f32) * 16.5 + 10.0;
        let candidates = [
            Rect::from_min_size(
                Pos2::new(plot_rect.right() - box_w - 10.0, plot_rect.bottom() - box_h - 10.0),
                Vec2::new(box_w, box_h),
            ),
            Rect::from_min_size(
                Pos2::new(plot_rect.left() + 10.0, plot_rect.top() + 9.0),
                Vec2::new(box_w, box_h),
            ),
            Rect::from_min_size(
                Pos2::new(plot_rect.right() - box_w - 10.0, plot_rect.top() + 9.0),
                Vec2::new(box_w, box_h),
            ),
            Rect::from_min_size(
                Pos2::new(plot_rect.left() + 10.0, plot_rect.bottom() - box_h - 10.0),
                Vec2::new(box_w, box_h),
            ),
        ];
        let leg_rect = candidates
            .into_iter()
            .min_by_key(|cand| {
                let test_r = cand.expand(8.0);
                all_plotted_pts.iter().filter(|&&pt| test_r.contains(pt)).count()
            })
            .unwrap();
        placed_leg_rect = Some(leg_rect);
        let leg_bg = Color32::from_rgba_unmultiplied(
            theme.bg_card.r(),
            theme.bg_card.g(),
            theme.bg_card.b(),
            242,
        );
        painter.rect_filled(leg_rect, 3.0, leg_bg);
        painter.rect_stroke(
            leg_rect,
            3.0,
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );

        let mut ly = leg_rect.top() + 5.5;
        let lx = leg_rect.left() + 8.0;
        for s in legend_items {
            let cy = ly + 6.5;
            if s.draw_line {
                if s.dashed {
                    draw_dashed_line(
                        &painter,
                        Pos2::new(lx, cy),
                        Pos2::new(lx + 18.0, cy),
                        Stroke::new(1.6, s.color),
                    );
                } else {
                    painter.line_segment(
                        [Pos2::new(lx, cy), Pos2::new(lx + 18.0, cy)],
                        Stroke::new(2.0, s.color),
                    );
                }
            }
            if s.draw_markers {
                let mc = Pos2::new(lx + 9.0, cy);
                if s.dashed {
                    draw_hollow_triangle(&painter, mc, 3.6, theme.bg_card, s.color);
                } else {
                    painter.circle_filled(mc, 3.0, theme.bg_card);
                    painter.circle_stroke(mc, 3.0, Stroke::new(1.5, s.color));
                }
            }
            painter.text(
                Pos2::new(lx + 23.0, cy),
                Align2::LEFT_CENTER,
                &s.label,
                FontId::proportional(10.8),
                theme.text_primary,
            );
            ly += 16.5;
        }
    }

    // Bottom X-axis caption
    painter.text(
        Pos2::new(plot_rect.center().x, outer_rect.bottom() - 5.0),
        Align2::CENTER_BOTTOM,
        &cfg.x_label,
        FontId::proportional(11.5),
        theme.text_primary,
    );

    // Rotated -90° vertical Y-axis caption along left spine
    if !cfg.y_label.is_empty() {
        let galley = painter.layout_no_wrap(
            cfg.y_label.clone(),
            FontId::proportional(11.5),
            theme.text_primary,
        );
        let text_len = galley.size().x;
        let rot_pos = Pos2::new(
            outer_rect.left() + 8.0,
            plot_rect.center().y + 0.5 * text_len,
        );
        let mut tshape = egui::epaint::TextShape::new(rot_pos, galley, theme.text_primary);
        tshape.angle = -std::f32::consts::FRAC_PI_2;
        painter.add(Shape::Text(tshape));
    }

    // Drag interaction for Visual Curve Matching
    if cfg.enable_match_drag && response.dragged() {
        let delta = response.drag_delta();
        let d_ax = (delta.x as f64 / plot_rect.width().max(1.0) as f64) * (ax_max - ax_min);
        let d_ay = (-delta.y as f64 / plot_rect.height().max(1.0) as f64) * (ay_max - ay_min);
        result.match_delta_log_x = d_ax;
        result.match_delta_log_y = d_ay;
    }

    // Hover crosshair + crisp bordered coordinate box (Design 1 style)
    if interactive
        && let Some(pos) = response.hover_pos()
        && plot_rect.contains(pos)
    {
        let fx = ((pos.x - plot_rect.left()) / plot_rect.width()) as f64;
        let fy = ((plot_rect.bottom() - pos.y) / plot_rect.height()) as f64;
        let ax = ax_min + fx * (ax_max - ax_min);
        let ay = ay_min + fy * (ay_max - ay_min);
        let dx = from_axis(ax, cfg.x_scale);
        let dy = from_axis(ay, cfg.y_scale);
        result.hovered_data = Some((dx, dy));

        let cross = Stroke::new(0.9, theme.axis_spine.linear_multiply(0.45));
        clip_painter.line_segment(
            [Pos2::new(pos.x, plot_rect.top()), Pos2::new(pos.x, plot_rect.bottom())],
            cross,
        );
        clip_painter.line_segment(
            [Pos2::new(plot_rect.left(), pos.y), Pos2::new(plot_rect.right(), pos.y)],
            cross,
        );
        // Crisp '+' reticle at cursor
        clip_painter.line_segment(
            [pos - Vec2::new(4.0, 0.0), pos + Vec2::new(4.0, 0.0)],
            Stroke::new(1.4, theme.text_primary),
        );
        clip_painter.line_segment(
            [pos - Vec2::new(0.0, 4.0), pos + Vec2::new(0.0, 4.0)],
            Stroke::new(1.4, theme.text_primary),
        );

        let parse_axis_sym_unit = |lbl: &str, fallback: &str| -> (String, String) {
            let trimmed = lbl.trim();
            if let Some(pos) = trimmed.rfind('(') {
                let sym = trimmed[..pos].trim();
                let unit = trimmed[pos + 1..].trim_end_matches(')').trim();
                let s = if sym.is_empty() { fallback } else { sym };
                (s.to_owned(), unit.to_owned())
            } else if trimmed.is_empty() {
                (fallback.to_owned(), String::new())
            } else {
                (trimmed.to_owned(), String::new())
            }
        };
        let (xsym, xunit) = parse_axis_sym_unit(&cfg.x_label, "x");
        let (ysym, yunit) = parse_axis_sym_unit(&cfg.y_label, "y");
        let readout = format!(
            "{xsym} = {}{}{}, {ysym} = {}{}{}",
            format_eng(dx),
            if xunit.is_empty() { "" } else { " " },
            xunit,
            format_eng(dy),
            if yunit.is_empty() { "" } else { " " },
            yunit,
        );
        let tip_font = FontId::monospace(10.5);
        let tip_galley = painter.layout_no_wrap(readout.clone(), tip_font.clone(), theme.text_primary);
        let tip_w = (tip_galley.size().x + 16.0).clamp(110.0, (plot_rect.width() - 16.0).max(160.0));
        let tip_h = 21.0;
        let tip_candidates = [
            Pos2::new(pos.x + 12.0, pos.y + 12.0),
            Pos2::new(pos.x - 12.0 - tip_w, pos.y + 12.0),
            Pos2::new(pos.x + 12.0, pos.y - 12.0 - tip_h),
            Pos2::new(pos.x - 12.0 - tip_w, pos.y - 12.0 - tip_h),
            Pos2::new(plot_rect.left() + 8.0, plot_rect.top() + 8.0),
            Pos2::new(plot_rect.right() - tip_w - 8.0, plot_rect.top() + 8.0),
            Pos2::new(plot_rect.left() + 8.0, plot_rect.bottom() - tip_h - 8.0),
        ];
        let clamp_tip = |p: Pos2| -> Rect {
            let max_x = (plot_rect.right() - tip_w - 4.0).max(plot_rect.left() + 4.0);
            let max_y = (plot_rect.bottom() - tip_h - 4.0).max(plot_rect.top() + 4.0);
            Rect::from_min_size(
                Pos2::new(p.x.clamp(plot_rect.left() + 4.0, max_x), p.y.clamp(plot_rect.top() + 4.0, max_y)),
                Vec2::new(tip_w, tip_h),
            )
        };
        let tip_rect = tip_candidates
            .into_iter()
            .map(clamp_tip)
            .find(|r| placed_leg_rect.is_none_or(|lr| !r.intersects(lr.expand(4.0))))
            .unwrap_or_else(|| clamp_tip(tip_candidates[0]));
        let tip_bg = Color32::from_rgba_unmultiplied(
            theme.bg_card.r(),
            theme.bg_card.g(),
            theme.bg_card.b(),
            245,
        );
        painter.rect_filled(tip_rect, 3.0, tip_bg);
        painter.rect_stroke(
            tip_rect,
            3.0,
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
        painter.text(
            tip_rect.center(),
            Align2::CENTER_CENTER,
            readout,
            FontId::monospace(10.5),
            theme.text_primary,
        );
    }

    result
}

fn draw_hollow_triangle(
    painter: &Painter,
    center: Pos2,
    r: f32,
    fill: Color32,
    stroke_col: Color32,
) {
    let top = Pos2::new(center.x, center.y - r * 1.1);
    let bl = Pos2::new(center.x - r, center.y + r * 0.78);
    let br = Pos2::new(center.x + r, center.y + r * 0.78);
    painter.add(Shape::convex_polygon(
        vec![top, br, bl],
        fill,
        Stroke::new(1.5, stroke_col),
    ));
}

fn draw_dashed_line(painter: &Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let dir = b - a;
    let len = dir.length();
    if !len.is_finite() || len < 0.5 {
        return;
    }
    let u = dir / len;
    let dash = 5.0_f32;
    let gap = 3.5_f32;
    let step = (dash + gap).max(len / 400.0);
    let mut t = 0.0;
    let mut n = 0usize;
    while t < len && n < 400 {
        let t1 = (t + dash.min(step)).min(len);
        painter.line_segment([a + u * t, a + u * t1], stroke);
        t += step;
        n += 1;
    }
}

fn draw_four_sided_axes_and_grid(
    painter: &Painter,
    theme: &ThemeTokens,
    plot_rect: Rect,
    scale: AxisScale,
    a_min: f64,
    a_max: f64,
    is_x: bool,
) {
    let span = a_max - a_min;
    if !a_min.is_finite() || !a_max.is_finite() || !span.is_finite() || span <= 1e-12 {
        return;
    }
    let major_tick_len = 5.5_f32;
    let minor_tick_len = 3.0_f32;
    let tick_stroke = Stroke::new(1.0, theme.axis_spine);
    let minor_tick_stroke = Stroke::new(0.85, theme.axis_spine.linear_multiply(0.75));

    match scale {
        AxisScale::Log10 => {
            let k_start = (a_min.floor() as i32).clamp(-32, 32);
            let k_end = (a_max.ceil() as i32).clamp(k_start, 32);
            let step = ((k_end - k_start) / 8).max(1);
            for k in k_start..=k_end {
                let ak = k as f64;
                if ak >= a_min - 1e-9 && ak <= a_max + 1e-9 {
                    let frac = ((ak - a_min) / span) as f32;
                    if is_x {
                        let sx = plot_rect.left() + frac * plot_rect.width();
                        painter.line_segment(
                            [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.bottom())],
                            Stroke::new(0.9, theme.grid_major),
                        );
                        // Bottom & top inward major ticks
                        painter.line_segment(
                            [Pos2::new(sx, plot_rect.bottom()), Pos2::new(sx, plot_rect.bottom() - major_tick_len)],
                            tick_stroke,
                        );
                        painter.line_segment(
                            [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.top() + major_tick_len)],
                            tick_stroke,
                        );
                        if (k - k_start) % step == 0 {
                            draw_log10_label(
                                painter,
                                Pos2::new(sx, plot_rect.bottom() + 4.0),
                                true,
                                k,
                                theme.text_primary,
                            );
                        }
                    } else {
                        let sy = plot_rect.bottom() - frac * plot_rect.height();
                        painter.line_segment(
                            [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.right(), sy)],
                            Stroke::new(0.9, theme.grid_major),
                        );
                        // Left & right inward major ticks
                        painter.line_segment(
                            [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.left() + major_tick_len, sy)],
                            tick_stroke,
                        );
                        painter.line_segment(
                            [Pos2::new(plot_rect.right(), sy), Pos2::new(plot_rect.right() - major_tick_len, sy)],
                            tick_stroke,
                        );
                        if (k - k_start) % step == 0 {
                            draw_log10_label(
                                painter,
                                Pos2::new(plot_rect.left() - 6.0, sy),
                                false,
                                k,
                                theme.text_primary,
                            );
                        }
                    }
                }
                // Minor log sub-ticks & sub-grid 2..=9
                if (k_end - k_start) <= 9 {
                    for m in 2..=9 {
                        let am = (k as f64) + (m as f64).log10();
                        if am > a_min && am < a_max {
                            let frac = ((am - a_min) / span) as f32;
                            if is_x {
                                let sx = plot_rect.left() + frac * plot_rect.width();
                                painter.line_segment(
                                    [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.bottom())],
                                    Stroke::new(0.6, theme.grid_minor),
                                );
                                painter.line_segment(
                                    [Pos2::new(sx, plot_rect.bottom()), Pos2::new(sx, plot_rect.bottom() - minor_tick_len)],
                                    minor_tick_stroke,
                                );
                                painter.line_segment(
                                    [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.top() + minor_tick_len)],
                                    minor_tick_stroke,
                                );
                            } else {
                                let sy = plot_rect.bottom() - frac * plot_rect.height();
                                painter.line_segment(
                                    [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.right(), sy)],
                                    Stroke::new(0.6, theme.grid_minor),
                                );
                                painter.line_segment(
                                    [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.left() + minor_tick_len, sy)],
                                    minor_tick_stroke,
                                );
                                painter.line_segment(
                                    [Pos2::new(plot_rect.right(), sy), Pos2::new(plot_rect.right() - minor_tick_len, sy)],
                                    minor_tick_stroke,
                                );
                            }
                        }
                    }
                }
            }
        }
        AxisScale::Linear => {
            let raw_step = span / 5.0;
            let mag = 10.0_f64.powf(raw_step.log10().floor());
            let norm = raw_step / mag;
            let mut nice = if norm < 1.5 {
                1.0
            } else if norm < 3.5 {
                2.0
            } else if norm < 7.5 {
                5.0
            } else {
                10.0
            } * mag;
            if !nice.is_finite() || nice <= 0.0 {
                return;
            }
            if span / nice > 64.0 {
                nice = span / 64.0;
            }
            let first = (a_min / nice).ceil() as i64;
            let last = (a_max / nice).floor() as i64;
            let mut tick_count = 0usize;
            for i in first..=last {
                if tick_count >= 64 {
                    break;
                }
                tick_count += 1;
                let v = (i as f64) * nice;
                let frac = ((v - a_min) / span) as f32;
                let lbl = format_linear_tick(v, nice);
                if is_x {
                    let sx = plot_rect.left() + frac * plot_rect.width();
                    painter.line_segment(
                        [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.bottom())],
                        Stroke::new(0.85, theme.grid_major),
                    );
                    painter.line_segment(
                        [Pos2::new(sx, plot_rect.bottom()), Pos2::new(sx, plot_rect.bottom() - major_tick_len)],
                        tick_stroke,
                    );
                    painter.line_segment(
                        [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.top() + major_tick_len)],
                        tick_stroke,
                    );
                    painter.text(
                        Pos2::new(sx, plot_rect.bottom() + 4.0),
                        Align2::CENTER_TOP,
                        lbl,
                        FontId::monospace(10.0),
                        theme.text_primary,
                    );
                } else {
                    let sy = plot_rect.bottom() - frac * plot_rect.height();
                    painter.line_segment(
                        [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.right(), sy)],
                        Stroke::new(0.85, theme.grid_major),
                    );
                    painter.line_segment(
                        [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.left() + major_tick_len, sy)],
                        tick_stroke,
                    );
                    painter.line_segment(
                        [Pos2::new(plot_rect.right(), sy), Pos2::new(plot_rect.right() - major_tick_len, sy)],
                        tick_stroke,
                    );
                    painter.text(
                        Pos2::new(plot_rect.left() - 6.0, sy),
                        Align2::RIGHT_CENTER,
                        lbl,
                        FontId::monospace(10.0),
                        theme.text_primary,
                    );
                }
            }
        }
    }
}
