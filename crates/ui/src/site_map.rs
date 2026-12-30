#![forbid(unsafe_code)]

use crate::i18n::{Lang, tr};
use crate::theme::ThemeTokens;
use aquifer_core::project::{AquiferProject, WellRole};
use aquifer_core::spatial::{
    DrawdownGrid, active_barrier_side, compute_voronoi_cells, extract_contour_segments,
    is_point_in_active_domain, trace_streamlines_bounded,
};
use aquifer_math::pumping::{LinearBoundaryKind, PumpingWellSchedule};
use aquifer_units::format_eng;
use egui::{
    Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Debug, Clone)]
pub struct SiteMapOptions {
    pub show_heatmap: bool,
    pub show_contours: bool,
    pub show_streamlines: bool,
    pub show_voronoi: bool,
    pub contour_levels: usize,
    pub ruler_mode: bool,
    pub ruler_start: Option<(f64, f64)>,
    pub ruler_end: Option<(f64, f64)>,
    pub forecast_targets: Vec<(String, f64, f64)>,
    /// Index of the forecast probe currently being dragged on the map.
    pub drag_target: Option<usize>,
    /// Set once when a probe drag finishes: (probe index, new x_m, new y_m) for commit.
    pub moved_target: Option<(usize, f64, f64)>,
}

impl Default for SiteMapOptions {
    fn default() -> Self {
        Self {
            show_heatmap: true,
            show_contours: true,
            show_streamlines: true,
            show_voronoi: false,
            contour_levels: 7,
            ruler_mode: false,
            ruler_start: None,
            ruler_end: None,
            forecast_targets: Vec::new(),
            drag_target: None,
            moved_target: None,
        }
    }
}

fn nearest_probe_within(screen_targets: &[(f32, f32)], pointer: Pos2, hit_r: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (idx, &(sx, sy)) in screen_targets.iter().enumerate() {
        let d = ((pointer.x - sx).powi(2) + (pointer.y - sy).powi(2)).sqrt();
        if d <= hit_r && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((idx, d));
        }
    }
    best.map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_probe_hit_testing_prefers_closest_within_radius() {
        let targets = [(10.0, 10.0), (20.0, 10.0), (100.0, 100.0)];
        assert_eq!(
            nearest_probe_within(&targets, Pos2::new(12.0, 10.0), 11.0),
            Some(0)
        );
        assert_eq!(
            nearest_probe_within(&targets, Pos2::new(18.0, 10.0), 11.0),
            Some(1)
        );
        assert_eq!(
            nearest_probe_within(&targets, Pos2::new(50.0, 50.0), 11.0),
            None
        );
        assert_eq!(nearest_probe_within(&[], Pos2::new(0.0, 0.0), 11.0), None);
        // Equidistant probes resolve to the earliest index.
        let ties = [(0.0, 0.0), (10.0, 0.0)];
        assert_eq!(
            nearest_probe_within(&ties, Pos2::new(5.0, 0.0), 6.0),
            Some(0)
        );
        // Hit radius is inclusive at the boundary and excludes just outside it.
        let edge = [(0.0, 0.0)];
        assert_eq!(
            nearest_probe_within(&edge, Pos2::new(11.0, 0.0), 11.0),
            Some(0)
        );
        assert_eq!(
            nearest_probe_within(&edge, Pos2::new(11.01, 0.0), 11.0),
            None
        );
    }

    #[test]
    fn pointer_drag_moves_probe_and_clicks_respect_hit_radius() {
        use crate::theme::{ThemeMode, ThemeTokens};
        use egui::{Event, Modifiers, PointerButton, RawInput};

        let ctx = egui::Context::default();
        let theme = ThemeTokens::from_mode(ThemeMode::Light);
        // Empty project -> site_bounds_m() = (-100..100)^2, so world (0,0) is the map centre.
        let project = AquiferProject::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0));
        let mut opts = SiteMapOptions {
            forecast_targets: vec![("P".to_owned(), 0.0, 0.0)],
            ..SiteMapOptions::default()
        };

        // First frame: derive the inner world frame exactly like render_site_map does.
        let mut map_center = Pos2::ZERO;
        let mut px_per_m = 0.0_f32;
        let mut first_click: Option<(f64, f64)> = None;
        let input0 = RawInput {
            screen_rect: Some(screen),
            ..RawInput::default()
        };
        let mut out0 = ctx.run_ui(input0, |ui| {
            let start = ui.next_widget_position();
            let desired = Vec2::new(ui.available_width().max(260.0), 600.0_f32.max(260.0));
            let rect = Rect::from_min_size(start, desired);
            first_click = render_site_map(ui, &theme, &project, None, &[], &mut opts, 600.0);
            let max_box = Rect::from_min_max(
                Pos2::new(rect.left() + 62.0, rect.top() + 46.0),
                Pos2::new(rect.right() - 52.0, rect.bottom() - 36.0),
            );
            let (xmin, xmax, ymin, ymax) = project.site_bounds_m();
            let dx = (xmax - xmin).max(10.0);
            let dy = (ymax - ymin).max(10.0);
            let scale = ((max_box.width() as f64) / dx).min((max_box.height() as f64) / dy);
            px_per_m = scale as f32;
            map_center = max_box.center();
        });
        out0.textures_delta.clear();
        assert!(first_click.is_none(), "no click on an empty interaction frame");
        assert!(px_per_m > 0.0);
        let to_screen =
            |wx: f64, wy: f64| Pos2::new(map_center.x + wx as f32 * px_per_m, map_center.y - wy as f32 * px_per_m);

        let run = |opts: &mut SiteMapOptions, events: Vec<Event>, t: f64| -> Option<(f64, f64)> {
            let mut click = None;
            let input = RawInput {
                screen_rect: Some(screen),
                time: Some(t),
                events,
                ..RawInput::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                click = render_site_map(ui, &theme, &project, None, &[], opts, 600.0);
            });
            out.textures_delta.clear();
            click
        };
        let press = |pos: Pos2| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let release = |pos: Pos2| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };

        // Press on the probe diamond, drag to world (25, 12.5), release.
        let p0 = to_screen(0.0, 0.0);
        let p_end = p0 + Vec2::new(25.0 * px_per_m, -12.5 * px_per_m);
        let _ = run(
            &mut opts,
            vec![Event::PointerMoved(p0), press(p0)],
            1.0,
        );
        let _ = run(&mut opts, vec![Event::PointerMoved(p0 + Vec2::new(8.0, 0.0))], 1.05);
        assert_eq!(opts.drag_target, Some(0), "press near probe starts dragging it");
        let _ = run(&mut opts, vec![Event::PointerMoved(p_end)], 1.1);
        let preview = opts.forecast_targets[0].clone();
        assert!(
            (preview.1 - 25.0).abs() < 0.4 && (preview.2 - 12.5).abs() < 0.4,
            "preview should follow pointer: {preview:?}"
        );
        let click_during = run(&mut opts, vec![Event::PointerMoved(p_end), release(p_end)], 1.15);
        assert!(click_during.is_none(), "drag release must not register as click-add");
        assert_eq!(opts.drag_target, None);
        let (mi, mx, my) = opts.moved_target.take().expect("drag release emits moved_target");
        assert_eq!(mi, 0);
        assert!((mx - 25.0).abs() < 0.4 && (my - 12.5).abs() < 0.4, "moved to ({mx}, {my})");

        // Plain click on the probe diamond is suppressed (no duplicate probe added).
        opts.forecast_targets = vec![("P".to_owned(), 0.0, 0.0)];
        opts.drag_target = None;
        opts.moved_target = None;
        let p0 = to_screen(0.0, 0.0);
        let _ = run(&mut opts, vec![Event::PointerMoved(p0), press(p0)], 2.0);
        let click_on_probe = run(&mut opts, vec![release(p0)], 2.05);
        assert!(click_on_probe.is_none(), "click on existing probe must be ignored");
        assert!(opts.moved_target.is_none());

        // Plain click far from any probe adds a new probe at the clicked world coordinate.
        let p_far = to_screen(50.0, -40.0);
        let _ = run(&mut opts, vec![Event::PointerMoved(p_far), press(p_far)], 3.0);
        let click_far = run(&mut opts, vec![release(p_far)], 3.05);
        let (wx, wy) = click_far.expect("click away from probes should add a probe");
        assert!((wx - 50.0).abs() < 0.4 && (wy + 40.0).abs() < 0.4, "click world ({wx}, {wy})");
    }
}

fn format_map_coord(v: f64, step: f64) -> String {
    if v.abs() <= step * 1e-6 {
        "0".to_owned()
    } else if step >= 0.999 {
        format!("{v:+.0}")
    } else if step >= 0.0999 {
        format!("{v:+.1}")
    } else {
        format!("{v:+.2}")
    }
}

fn format_contour_val(v: f64, step: f64) -> String {
    if step >= 0.999 {
        format!("{v:.1}")
    } else if step >= 0.0999 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

/// Renders a 2D Hydrogeologic CAD/GIS Spatial Viewport with aspect-fitted 4-sided Easting/Northing frame
/// (zero internal letterbox bars), rounded contour intervals, collision-avoiding labels, parallel rotated
/// fault annotations, North arrow, graphic scale bar, and quantitative vertical colorbar.
pub fn render_site_map(
    ui: &mut Ui,
    theme: &ThemeTokens,
    project: &AquiferProject,
    grid: Option<&DrawdownGrid>,
    schedules: &[PumpingWellSchedule],
    opts: &mut SiteMapOptions,
    height: f32,
) -> Option<(f64, f64)> {
    render_site_map_lang(ui, theme, project, grid, schedules, opts, Lang::En, height)
}

#[allow(clippy::too_many_arguments)]
pub fn render_site_map_lang(
    ui: &mut Ui,
    theme: &ThemeTokens,
    project: &AquiferProject,
    grid: Option<&DrawdownGrid>,
    schedules: &[PumpingWellSchedule],
    opts: &mut SiteMapOptions,
    lang: Lang,
    height: f32,
) -> Option<(f64, f64)> {
    let desired = Vec2::new(ui.available_width().max(220.0), height.max(128.0));
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return None;
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, theme.bg_card);

    let has_colorbar = opts.show_heatmap && grid.map(|g| g.max_s_m > 1e-9).unwrap_or(false);
    let is_compact = height < 170.0 && !project.wells.is_empty();
    let pad_l = 62.0_f32;
    let pad_r = if has_colorbar { 104.0_f32 } else { 52.0_f32 };
    let pad_t = if is_compact { 18.0_f32 } else { 46.0_f32 };
    let pad_b = if is_compact { 30.0_f32 } else { 36.0_f32 };
    let max_box = Rect::from_min_max(
        Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
        Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
    );
    if max_box.width() < 40.0 || max_box.height() < 40.0 {
        return None;
    }

    let (xmin, xmax, ymin, ymax) = if let Some(g) = grid {
        (g.x_min_m, g.x_max_m, g.y_min_m, g.y_max_m)
    } else if project.wells.is_empty() {
        project.site_bounds_m()
    } else {
        let (x0, x1, y0, y1) = project.site_bounds_m();
        let px = ((x1 - x0).max(10.0)) * 0.22;
        let py = ((y1 - y0).max(10.0)) * 0.24;
        let (mut wx0, mut wx1, mut wy0, mut wy1) = (x0 - px, x1 + px, y0 - py, y1 + py);
        // In compact mini-map cards, expand world bounds symmetrically to fill the wide
        // card frame while keeping exact 1:1 isotropic scale (no distortion, room for labels).
        if is_compact {
            let box_aspect = (max_box.width() / max_box.height().max(1.0)) as f64;
            let span_x = (wx1 - wx0).max(10.0);
            let span_y = (wy1 - wy0).max(10.0);
            if span_x / span_y < box_aspect {
                let target_x = span_y * box_aspect;
                let extra = 0.5 * (target_x - span_x);
                wx0 -= extra;
                wx1 += extra;
            } else {
                let target_y = span_x / box_aspect;
                let extra = 0.5 * (target_y - span_y);
                wy0 -= extra;
                wy1 += extra;
            }
        }
        (wx0, wx1, wy0, wy1)
    };
    let dx_w = (xmax - xmin).max(10.0);
    let dy_w = (ymax - ymin).max(10.0);
    let scale = ((max_box.width() as f64) / dx_w).min((max_box.height() as f64) / dy_w);

    // Aspect-exact inner frame hugging the raster domain 100% edge-to-edge (zero white letterbox bars!)
    let inner_w = (dx_w * scale) as f32;
    let inner_h = (dy_w * scale) as f32;
    let inner = Rect::from_center_size(max_box.center(), Vec2::new(inner_w, inner_h));

    let cx_w = 0.5 * (xmin + xmax);
    let cy_w = 0.5 * (ymin + ymax);
    let cx_s = inner.center().x;
    let cy_s = inner.center().y;

    let to_screen = |x: f64, y: f64| -> Pos2 {
        Pos2::new(
            cx_s + ((x - cx_w) * scale) as f32,
            cy_s - ((y - cy_w) * scale) as f32,
        )
    };
    let to_world = |pos: Pos2| -> (f64, f64) {
        (
            cx_w + ((pos.x - cx_s) as f64) / scale,
            cy_w - ((pos.y - cy_s) as f64) / scale,
        )
    };

    painter.rect_filled(inner, 0.0, theme.bg_row_alt);
    let clip = painter.with_clip_rect(inner);

    // Compute clean round display-unit contour interval
    let (nice_step_disp, max_disp_ceil) = if let Some(g) = grid
        && g.max_s_m > g.min_s_m + 1e-6
    {
        let max_d = project.units.drawdown.from_si(g.max_s_m);
        let raw_step = (max_d / (opts.contour_levels.clamp(3, 14) as f64)).max(1e-6);
        let mag = 10.0_f64.powf(raw_step.log10().floor());
        let norm = raw_step / mag;
        let nice = if norm < 1.4 {
            1.0
        } else if norm < 2.2 {
            2.0
        } else if norm < 3.5 {
            2.5
        } else if norm < 7.0 {
            5.0
        } else {
            10.0
        } * mag;
        let ceil_d = (max_d / nice).ceil() * nice;
        (nice, ceil_d.max(nice))
    } else {
        (0.5, 4.0)
    };

    // 1. Continuous Smooth Vertex-Interpolated Drawdown Raster Mesh
    if opts.show_heatmap
        && let Some(g) = grid
        && g.max_s_m > 1e-9
        && g.nx >= 2
        && g.ny >= 2
    {
        let dx = g.dx();
        let dy = g.dy();
        let cb_max_si = project.units.drawdown.to_si(max_disp_ceil).max(g.max_s_m);
        let span = (cb_max_si - g.min_s_m).max(1e-9);
        let mut mesh = Mesh::default();
        mesh.vertices.reserve(g.nx * g.ny);
        for iy in 0..g.ny {
            let y = g.y_min_m + (iy as f64) * dy;
            for ix in 0..g.nx {
                let x = g.x_min_m + (ix as f64) * dx;
                let v = g.value_at(ix, iy);
                let t = ((v - g.min_s_m) / span).clamp(0.0, 1.0) as f32;
                mesh.colored_vertex(to_screen(x, y), hydro_heatmap_color(t));
            }
        }
        let stride = g.nx as u32;
        for iy in 0..(g.ny as u32 - 1) {
            for ix in 0..(g.nx as u32 - 1) {
                let i0 = iy * stride + ix;
                let i1 = i0 + 1;
                let i2 = i0 + stride;
                let i3 = i2 + 1;
                mesh.add_triangle(i0, i2, i1);
                mesh.add_triangle(i1, i2, i3);
            }
        }
        clip.add(Shape::mesh(mesh));
    }

    // 1b. CAD/GIS Coordinate Grid & 4-Sided Easting/Northing Frame Ticks + Rotated Northing Title
    draw_gis_coordinate_ticks(
        &painter,
        &clip,
        theme,
        inner,
        (xmin, xmax, ymin, ymax),
        &project.units,
        lang,
        &to_screen,
    );

    // 2. Voronoi Influence Cells
    if opts.show_voronoi && !project.wells.is_empty() {
        let sites: Vec<(String, f64, f64)> = project
            .wells
            .iter()
            .map(|w| (w.name.clone(), w.x_m, w.y_m))
            .collect();
        let cells = compute_voronoi_cells(&sites, (xmin, xmax, ymin, ymax));
        for cell in cells {
            if cell.polygon.len() >= 3 {
                let pts: Vec<Pos2> = cell.polygon.iter().map(|&(x, y)| to_screen(x, y)).collect();
                clip.add(Shape::closed_line(
                    pts,
                    Stroke::new(1.0, theme.text_muted.linear_multiply(0.5)),
                ));
            }
        }
    }

    // Reserve occupied label zones (North arrow top-left, Scale bar bottom-left, HUD top-right)
    let mut occupied_rects: Vec<Rect> = vec![
        Rect::from_min_size(inner.left_top(), Vec2::new(46.0, 50.0)),
        Rect::from_min_size(
            Pos2::new(inner.left(), inner.bottom() - 36.0),
            Vec2::new(185.0, 36.0),
        ),
        Rect::from_min_size(
            Pos2::new(inner.right() - 210.0, inner.top()),
            Vec2::new(210.0, 32.0),
        ),
    ];

    // 3. Clean Sparse Groundwater Streamlines clipped at No-Flow Barriers
    if opts.show_streamlines
        && let Some(g) = grid
        && !schedules.is_empty()
    {
        let lines = trace_streamlines_bounded(g, schedules, &project.boundaries, 5);
        let stream_stroke = Stroke::new(1.1, theme.accent.linear_multiply(0.72));
        for line in lines {
            let pts: Vec<Pos2> = line.iter().map(|&(x, y)| to_screen(x, y)).collect();
            if pts.len() >= 2 {
                clip.add(Shape::line(pts.clone(), stream_stroke));
                let idx = (pts.len() * 55) / 100;
                if let (Some(&a), Some(&b)) = (pts.get(idx.saturating_sub(1)), pts.get(idx)) {
                    let dir = (b - a).normalized();
                    if dir.length_sq() > 0.5 {
                        let perp = Vec2::new(-dir.y, dir.x);
                        clip.line_segment([b, b - dir * 5.2 + perp * 2.6], stream_stroke);
                        clip.line_segment([b, b - dir * 5.2 - perp * 2.6], stream_stroke);
                    }
                }
            }
        }
    }

    // 3b. Mask the dry/impermeable bedrock side of No-Flow Barrier faults (hides virtual image well!)
    let fault_mask_fill = if theme.mode == crate::theme::ThemeMode::Dark {
        Color32::from_rgb(24, 30, 42)
    } else {
        Color32::from_rgb(233, 238, 245)
    };
    let hatch_col = theme.text_muted.linear_multiply(0.28);
    for b in &project.boundaries {
        if let Some(active_sign) = active_barrier_side(b, schedules) {
            let a_coef = (b.y2_m - b.y1_m) * (-active_sign);
            let b_coef = -(b.x2_m - b.x1_m) * (-active_sign);
            // active side satisfies: (x2-x1)(y-y1) - (y2-y1)(x-x1) * active_sign >= 0
            // inactive side satisfies: -(y2-y1)*active_sign * x + (x2-x1)*active_sign * y <= -(y2-y1)*active_sign*x1 + (x2-x1)*active_sign*y1
            let dx = b.x2_m - b.x1_m;
            let dy = b.y2_m - b.y1_m;
            let (ca, cb) = (-dy * active_sign, dx * active_sign);
            let cc = ca * b.x1_m + cb * b.y1_m;
            let _ = (a_coef, b_coef);
            let base = vec![(xmin, ymin), (xmax, ymin), (xmax, ymax), (xmin, ymax)];
            let inactive_poly = clip_poly_halfplane(&base, ca, cb, cc);
            if inactive_poly.len() >= 3 {
                let spts: Vec<Pos2> = inactive_poly.iter().map(|&(x, y)| to_screen(x, y)).collect();
                let mut m = Mesh::default();
                let c0 = spts[0];
                m.colored_vertex(c0, fault_mask_fill);
                for sp in &spts[1..] {
                    m.colored_vertex(*sp, fault_mask_fill);
                }
                for i in 1..(spts.len() as u32 - 1) {
                    m.add_triangle(0, i, i + 1);
                }
                clip.add(Shape::mesh(m));

                let mut min_px = f32::INFINITY;
                let mut max_px = f32::NEG_INFINITY;
                let mut min_py = f32::INFINITY;
                let mut max_py = f32::NEG_INFINITY;
                for sp in &spts {
                    min_px = min_px.min(sp.x);
                    max_px = max_px.max(sp.x);
                    min_py = min_py.min(sp.y);
                    max_py = max_py.max(sp.y);
                }
                let mask_rect = Rect::from_min_max(Pos2::new(min_px, min_py), Pos2::new(max_px, max_py))
                    .intersect(inner);
                if mask_rect.is_positive() {
                    let hatch_clip = clip.with_clip_rect(mask_rect);
                    let h_step = 11.0_f32.max((mask_rect.width() + mask_rect.height()) / 300.0);
                    let mut k = mask_rect.left() - mask_rect.height();
                    let mut h_n = 0usize;
                    while k < mask_rect.right() + mask_rect.height() && h_n < 300 {
                        hatch_clip.line_segment(
                            [Pos2::new(k, mask_rect.top()), Pos2::new(k + mask_rect.height(), mask_rect.bottom())],
                            Stroke::new(0.85, hatch_col),
                        );
                        k += h_step;
                        h_n += 1;
                    }
                }
            }
        }
    }

    // 4. Geological Image Boundaries with Opaque-Halo Rotated Labels
    for b in &project.boundaries {
        let p1 = to_screen(b.x1_m, b.y1_m);
        let p2 = to_screen(b.x2_m, b.y2_m);
        let is_barrier = b.kind == LinearBoundaryKind::BarrierNoFlow;
        let col = if is_barrier {
            theme.boundary_barrier
        } else {
            theme.boundary_recharge
        };
        let dir = p2 - p1;
        let (ext_p1, ext_p2) = if dir.length_sq() > 1.0 {
            let u = dir.normalized();
            let ext = inner.width().max(inner.height()) * 1.5;
            (p1 - u * ext, p2 + u * ext)
        } else {
            (p1, p2)
        };
        if is_barrier {
            // Extend infinite no-flow fault line & chevrons cleanly across full viewport height
            draw_hatched_fault_line(&clip, ext_p1, ext_p2, col);
        } else {
            // Extend infinite constant-head river boundary solidly to viewport edges
            clip.line_segment([ext_p1, ext_p2], Stroke::new(2.3, col));
        }

        let b_lbl = if lang == Lang::Zh {
            match b.name.as_str() {
                "West Fault (No-Flow Barrier)" => "西侧断层 (隔水边界)",
                "East River (Constant-Head Recharge)" => "东侧河流 (定水头补给)",
                other => other,
            }
        } else {
            b.name.as_str()
        };

        let mid_raw = Pos2::new(0.5 * (p1.x + p2.x), 0.5 * (p1.y + p2.y));
        let min_lbl_x = inner.left() + 20.0;
        let max_lbl_x = (inner.right() - 20.0).max(min_lbl_x);
        let min_lbl_y = inner.top() + 58.0;
        let max_lbl_y = (inner.bottom() - 58.0).max(min_lbl_y);
        let mid = Pos2::new(
            mid_raw.x.clamp(min_lbl_x, max_lbl_x),
            mid_raw.y.clamp(min_lbl_y, max_lbl_y),
        );
        let mut dir = p2 - p1;
        if dir.length_sq() > 1.0 {
            if dir.x < -0.01 || (dir.x.abs() <= 0.01 && dir.y < 0.0) {
                dir = -dir;
            }
            let angle = dir.y.atan2(dir.x);
            let normal = Vec2::new(-dir.y, dir.x).normalized();
            // Place barrier label on the masked bedrock side so it stays crisp and clear of contours
            let offset_sign = if is_barrier {
                if (inner.center() - mid).dot(normal) >= 0.0 {
                    -1.0
                } else {
                    1.0
                }
            } else if (inner.center() - mid).dot(normal) >= 0.0 {
                -1.0
            } else {
                1.0
            };
            let font = FontId::proportional(9.8);
            let galley = clip.layout_no_wrap(b_lbl.to_owned(), font, col);
            let gsz = galley.size();
            let u = dir.normalized();
            let center_lbl = mid + normal * (offset_sign * 15.0);
            let hw = 0.5 * gsz.x + 5.0;
            let hh = 0.5 * gsz.y + 2.5;
            let corners = vec![
                center_lbl - u * hw - normal * hh,
                center_lbl + u * hw - normal * hh,
                center_lbl + u * hw + normal * hh,
                center_lbl - u * hw + normal * hh,
            ];
            let halo_bg = Color32::from_rgba_unmultiplied(
                theme.bg_card.r(),
                theme.bg_card.g(),
                theme.bg_card.b(),
                238,
            );
            clip.add(Shape::convex_polygon(
                corners,
                halo_bg,
                Stroke::new(0.8, col.linear_multiply(0.45)),
            ));
            let label_pos = center_lbl - u * (0.5 * gsz.x) - normal * (0.5 * gsz.y);
            let mut tshape = egui::epaint::TextShape::new(label_pos, galley, col);
            tshape.angle = angle;
            occupied_rects.push(tshape.visual_bounding_rect().expand(5.0));
            clip.add(Shape::Text(tshape));
        }
    }

    // 5. Reserve non-overlapping tag rects for wells & forecast probes FIRST so contour
    // labels steer clear, then paint markers & opaque callouts AFTER contours so no
    // contour line or streamline ever bleeds through text or detaches a leader line.
    let mut deferred_well_labels: Vec<(Pos2, WellRole, &str, Rect)> =
        Vec::with_capacity(project.wells.len());
    for w in &project.wells {
        let p = to_screen(w.x_m, w.y_m);
        let w_lbl = if is_compact {
            w.name.split(" (").next().unwrap_or(w.name.as_str())
        } else {
            w.name.as_str()
        };
        let tag_r = compute_map_callout_rect(&clip, theme, inner, p, w_lbl, &occupied_rects);
        occupied_rects.push(tag_r.expand(5.0));
        occupied_rects.push(Rect::from_center_size(p, Vec2::splat(22.0)));
        deferred_well_labels.push((p, w.role, w_lbl, tag_r));
    }

    let mut deferred_probe_labels: Vec<(Pos2, &str, Rect)> =
        Vec::with_capacity(opts.forecast_targets.len());
    for (name, tx, ty) in &opts.forecast_targets {
        let p = to_screen(*tx, *ty);
        let tag_r = compute_map_callout_rect(&clip, theme, inner, p, name, &occupied_rects);
        occupied_rects.push(tag_r.expand(4.0));
        occupied_rects.push(Rect::from_center_size(p, Vec2::splat(18.0)));
        deferred_probe_labels.push((p, name.as_str(), tag_r));
    }

    // 6. Marching Squares Contours clipped to Active Aquifer Domain + Collision-Free Pills
    if opts.show_contours
        && let Some(g) = grid
        && g.max_s_m > g.min_s_m + 1e-6
    {
        let mut levels = Vec::new();
        let mut cur_d = nice_step_disp;
        while cur_d < project.units.drawdown.from_si(g.max_s_m) && levels.len() < 16 {
            let si = project.units.drawdown.to_si(cur_d);
            if si > g.min_s_m {
                levels.push(si);
            }
            cur_d += nice_step_disp;
        }
        if levels.is_empty() {
            let n_lvl = opts.contour_levels.clamp(2, 12);
            for i in 1..=n_lvl {
                levels.push(g.min_s_m + (i as f64 / ((n_lvl + 1) as f64)) * (g.max_s_m - g.min_s_m));
            }
        }

        let segs = extract_contour_segments(g, &levels);
        let contour_stroke = Stroke::new(1.15, theme.axis_spine.linear_multiply(0.82));
        for seg in &segs {
            let mx = 0.5 * (seg.x1 + seg.x2);
            let my = 0.5 * (seg.y1 + seg.y2);
            if !is_point_in_active_domain(mx, my, &project.boundaries, schedules) {
                continue;
            }
            clip.line_segment(
                [to_screen(seg.x1, seg.y1), to_screen(seg.x2, seg.y2)],
                contour_stroke,
            );
        }

        // Second pass: place 1 clean non-overlapping boxed label per contour level INSIDE active domain
        let mut labeled_levels = vec![false; levels.len()];
        let safe_inner = inner.shrink(24.0);
        for seg in &segs {
            let mx = 0.5 * (seg.x1 + seg.x2);
            let my = 0.5 * (seg.y1 + seg.y2);
            if !is_point_in_active_domain(mx, my, &project.boundaries, schedules) {
                continue;
            }
            if let Some((li, _)) = levels
                .iter()
                .enumerate()
                .find(|(_, l)| (**l - seg.level).abs() < 1e-9)
                && !labeled_levels[li]
            {
                let p1 = to_screen(seg.x1, seg.y1);
                let p2 = to_screen(seg.x2, seg.y2);
                let mid = Pos2::new(0.5 * (p1.x + p2.x), 0.5 * (p1.y + p2.y));
                let disp = project.units.drawdown.from_si(seg.level);
                let txt = format!(
                    "{} {}",
                    format_contour_val(disp, nice_step_disp),
                    project.units.drawdown
                );
                let cfont = FontId::monospace(8.8);
                let bw = clip
                    .layout_no_wrap(txt.clone(), cfont.clone(), theme.text_primary)
                    .size()
                    .x
                    + 9.0;
                let pill = Rect::from_center_size(mid, Vec2::new(bw, 14.0));
                let near_fault = project.boundaries.iter().any(|b| {
                    if b.kind != LinearBoundaryKind::BarrierNoFlow {
                        return false;
                    }
                    let bp1 = to_screen(b.x1_m, b.y1_m);
                    let bp2 = to_screen(b.x2_m, b.y2_m);
                    let bv = bp2 - bp1;
                    let blen2 = bv.length_sq().max(1.0);
                    let t = ((mid - bp1).dot(bv) / blen2).clamp(0.0, 1.0);
                    let proj = bp1 + bv * t;
                    (mid - proj).length() < 28.0
                });
                if !near_fault
                    && safe_inner.contains_rect(pill)
                    && !occupied_rects.iter().any(|r| r.intersects(pill.expand(3.0)))
                {
                    labeled_levels[li] = true;
                    occupied_rects.push(pill.expand(6.0));
                    clip.rect_filled(pill, 2.0, theme.bg_card);
                    clip.rect_stroke(pill, 2.0, Stroke::new(0.8, theme.border), StrokeKind::Inside);
                    clip.text(
                        mid,
                        Align2::CENTER_CENTER,
                        txt,
                        cfont,
                        theme.text_primary,
                    );
                }
            }
        }
    }

    // 6b. Paint well markers, forecast diamonds & opaque leader-linked callout pills ABOVE contours
    for (p, role, label, tag_r) in deferred_well_labels {
        paint_map_callout_tag(&clip, theme, p, label, tag_r, theme.axis_spine.linear_multiply(0.7));
        match role {
            WellRole::Pumping => {
                clip.circle_filled(p, 7.0, theme.bg_card);
                clip.circle_stroke(p, 7.0, Stroke::new(1.6, theme.axis_spine));
                clip.circle_filled(p, 3.8, theme.accent);
                clip.line_segment(
                    [p - Vec2::new(9.5, 0.0), p + Vec2::new(9.5, 0.0)],
                    Stroke::new(1.0, theme.axis_spine),
                );
                clip.line_segment(
                    [p - Vec2::new(0.0, 9.5), p + Vec2::new(0.0, 9.5)],
                    Stroke::new(1.0, theme.axis_spine),
                );
            }
            WellRole::Observation | WellRole::Piezometer => {
                clip.circle_filled(p, 5.2, theme.bg_card);
                clip.circle_stroke(p, 5.2, Stroke::new(1.4, theme.axis_spine));
                clip.circle_filled(p, 2.2, theme.axis_spine);
                clip.line_segment(
                    [p - Vec2::new(7.5, 0.0), p + Vec2::new(7.5, 0.0)],
                    Stroke::new(0.9, theme.axis_spine),
                );
                clip.line_segment(
                    [p - Vec2::new(0.0, 7.5), p + Vec2::new(0.0, 7.5)],
                    Stroke::new(0.9, theme.axis_spine),
                );
            }
            _ => {
                clip.rect_filled(Rect::from_center_size(p, Vec2::splat(7.5)), 1.5, theme.warning);
            }
        }
    }
    for (p, label, tag_r) in deferred_probe_labels {
        paint_map_callout_tag(&clip, theme, p, label, tag_r, theme.warning);
        let r = 5.5;
        let diamond = vec![
            Pos2::new(p.x, p.y - r),
            Pos2::new(p.x + r, p.y),
            Pos2::new(p.x, p.y + r),
            Pos2::new(p.x - r, p.y),
        ];
        clip.add(Shape::convex_polygon(
            diamond,
            theme.warning,
            Stroke::new(1.2, theme.axis_spine),
        ));
    }

    // 7. Interactive Distance Ruler
    const PROBE_HIT_R: f32 = 11.0;
    if opts.ruler_mode {
        if response.drag_started()
            && let Some(pos) = response.interact_pointer_pos()
            && inner.contains(pos)
        {
            let w = to_world(pos);
            opts.ruler_start = Some(w);
            opts.ruler_end = Some(w);
        }
        if response.dragged()
            && let Some(pos) = response.interact_pointer_pos()
        {
            opts.ruler_end = Some(to_world(pos));
        }
    }

    // 7b. Forecast probe drag-to-move (ruler mode off): press near a diamond and drag;
    // the live position previews in `forecast_targets` until release sets `moved_target`.
    if !opts.ruler_mode {
        if response.drag_started()
            && let Some(pos) = response.interact_pointer_pos()
            && inner.contains(pos)
        {
            let screen_targets: Vec<(f32, f32)> = opts
                .forecast_targets
                .iter()
                .map(|(_, tx, ty)| {
                    let sp = to_screen(*tx, *ty);
                    (sp.x, sp.y)
                })
                .collect();
            opts.drag_target = nearest_probe_within(&screen_targets, pos, PROBE_HIT_R);
        }
        if response.dragged()
            && let Some(di) = opts.drag_target
            && let Some(pos) = response.interact_pointer_pos()
        {
            let (wx, wy) = to_world(pos);
            if let Some(t) = opts.forecast_targets.get_mut(di) {
                t.1 = wx;
                t.2 = wy;
            }
        }
        if response.drag_stopped()
            && let Some(di) = opts.drag_target.take()
            && let Some(t) = opts.forecast_targets.get(di)
        {
            opts.moved_target = Some((di, t.1, t.2));
        }
    }
    if let (Some(a), Some(b)) = (opts.ruler_start, opts.ruler_end) {
        let pa = to_screen(a.0, a.1);
        let pb = to_screen(b.0, b.1);
        let r_col = theme.danger;
        clip.line_segment([pa, pb], Stroke::new(1.8, r_col));
        clip.circle_filled(pa, 3.2, r_col);
        clip.circle_filled(pb, 3.2, r_col);
        let dist_m = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let dist_disp = project.units.dimensions.from_si(dist_m);
        let mid = Pos2::new(0.5 * (pa.x + pb.x), 0.5 * (pa.y + pb.y));
        let _ = draw_map_callout_tag(
            &clip,
            theme,
            inner,
            mid,
            &format!("d = {:.1} {}", dist_disp, project.units.dimensions),
            &[],
        );
    }

    // Closed 4-sided CAD map border
    painter.rect_stroke(
        inner,
        0.0,
        Stroke::new(1.2, theme.axis_spine),
        StrokeKind::Inside,
    );

    // 8. North Arrow & Clean White-Backed Graphic Scale Bar
    if inner.height() >= 155.0 {
        draw_north_arrow(&painter, theme, Pos2::new(inner.left() + 20.0, inner.top() + 26.0));
    }

    let scale_world_m = ((xmax - xmin) * 0.22).max(10.0);
    let nice_scale_m = {
        let mag = 10.0_f64.powf(scale_world_m.log10().floor());
        let f = scale_world_m / mag;
        (if f < 1.5 { 1.0 } else if f < 3.5 { 2.0 } else if f < 7.5 { 5.0 } else { 10.0 }) * mag
    };
    let bar_px = (nice_scale_m * scale) as f32;
    if inner.height() >= 155.0 && (24.0..=180.0).contains(&bar_px) {
        let bx0 = inner.left() + 12.0;
        let by0 = inner.bottom() - 10.0;
        let sb_plate = Rect::from_min_max(
            Pos2::new(bx0 - 6.0, by0 - 20.0),
            Pos2::new(bx0 + bar_px + 20.0, by0 + 4.0),
        );
        painter.rect_filled(
            sb_plate,
            3.0,
            Color32::from_rgba_unmultiplied(
                theme.bg_card.r(),
                theme.bg_card.g(),
                theme.bg_card.b(),
                232,
            ),
        );
        painter.rect_stroke(sb_plate, 3.0, Stroke::new(0.8, theme.border), StrokeKind::Inside);

        let half = 0.5 * bar_px;
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(bx0, by0 - 5.0), Vec2::new(half, 5.0)),
            0.0,
            theme.axis_spine,
        );
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(bx0 + half, by0 - 5.0), Vec2::new(half, 5.0)),
            0.0,
            theme.bg_card,
        );
        painter.rect_stroke(
            Rect::from_min_size(Pos2::new(bx0, by0 - 5.0), Vec2::new(bar_px, 5.0)),
            0.0,
            Stroke::new(1.0, theme.axis_spine),
            StrokeKind::Inside,
        );
        let disp = project.units.dimensions.from_si(nice_scale_m);
        painter.text(
            Pos2::new(bx0, by0 - 7.0),
            Align2::LEFT_BOTTOM,
            "0",
            FontId::monospace(8.8),
            theme.text_primary,
        );
        painter.text(
            Pos2::new(bx0 + bar_px + 12.0, by0 - 7.0),
            Align2::RIGHT_BOTTOM,
            format!("{:.0} {}", disp, project.units.dimensions),
            FontId::monospace(8.8),
            theme.text_primary,
        );
    }

    // 9. Quantitative Vertical Colorbar with Rounded Engineering Ticks & Rotated Title
    if has_colorbar && grid.is_some() {
        let cb_h = (inner.height() * 0.68).clamp(110.0, 290.0);
        let cb_top = inner.center().y - 0.5 * cb_h;
        let cb_rect = Rect::from_min_size(
            Pos2::new(inner.right() + 36.0, cb_top),
            Vec2::new(15.0, cb_h),
        );
        let n_seg = 32;
        for i in 0..n_seg {
            let f0 = (i as f32) / (n_seg as f32);
            let f1 = ((i + 1) as f32) / (n_seg as f32);
            let y0 = cb_rect.bottom() - f1 * cb_h;
            let y1 = cb_rect.bottom() - f0 * cb_h;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(cb_rect.left(), y0), Pos2::new(cb_rect.right(), y1)),
                0.0,
                hydro_heatmap_color(0.5 * (f0 + f1)),
            );
        }
        painter.rect_stroke(cb_rect, 0.0, Stroke::new(1.0, theme.axis_spine), StrokeKind::Inside);
        for k in 0..=4 {
            let fk = (k as f32) / 4.0;
            let y = cb_rect.bottom() - fk * cb_h;
            let disp = (fk as f64) * max_disp_ceil;
            painter.line_segment(
                [Pos2::new(cb_rect.right(), y), Pos2::new(cb_rect.right() + 3.0, y)],
                Stroke::new(1.0, theme.axis_spine),
            );
            painter.text(
                Pos2::new(cb_rect.right() + 5.0, y),
                Align2::LEFT_CENTER,
                if k == 4 && grid.is_some_and(|g| g.max_s_m > project.units.drawdown.to_si(max_disp_ceil) * 1.001) {
                    format!("≥{}", format_contour_val(disp, nice_step_disp))
                } else {
                    format_contour_val(disp, nice_step_disp)
                },
                FontId::monospace(9.0),
                theme.text_primary,
            );
        }
        let cb_title = format!(
            "{} ({})",
            tr(lang, "Drawdown s", "降深 s"),
            project.units.drawdown
        );
        let cb_galley = painter.layout_no_wrap(cb_title, FontId::proportional(9.5), theme.text_primary);
        let cb_rot_pos = Pos2::new(
            cb_rect.right() + 34.0,
            cb_rect.center().y + 0.5 * cb_galley.size().x,
        );
        let mut cb_ts = egui::epaint::TextShape::new(cb_rot_pos, cb_galley, theme.text_primary);
        cb_ts.angle = -std::f32::consts::FRAC_PI_2;
        painter.add(Shape::Text(cb_ts));
    }

    // Hover crosshair & coordinate readout
    if let Some(pos) = response.hover_pos()
        && inner.contains(pos)
    {
        let (wx, wy) = to_world(pos);
        let s_str = grid
            .and_then(|g| g.sample_bilinear(wx, wy))
            .map(|s| {
                format!(
                    " | s = {:.2} {}",
                    project.units.drawdown.from_si(s),
                    project.units.drawdown
                )
            })
            .unwrap_or_default();
        let hud_text = format!(
            "X={:+.1} {}  Y={:+.1} {}{}",
            project.units.dimensions.from_si(wx),
            project.units.dimensions,
            project.units.dimensions.from_si(wy),
            project.units.dimensions,
            s_str
        );
        let hfont = FontId::monospace(9.6);
        let hud_w = painter
            .layout_no_wrap(hud_text.clone(), hfont.clone(), theme.text_primary)
            .size()
            .x
            + 14.0;
        let hud_rect = Rect::from_min_size(
            Pos2::new(inner.right() - hud_w - 8.0, inner.top() + 8.0),
            Vec2::new(hud_w, 19.0),
        );
        painter.rect_filled(hud_rect, 2.5, theme.bg_card);
        painter.rect_stroke(
            hud_rect,
            2.5,
            Stroke::new(1.0, theme.border),
            StrokeKind::Inside,
        );
        painter.text(
            hud_rect.center(),
            Align2::CENTER_CENTER,
            hud_text,
            hfont,
            theme.text_primary,
        );
        let _ = format_eng(0.0);
        if !opts.ruler_mode && response.clicked() && opts.drag_target.is_none() {
            // A plain click on an existing probe diamond selects/suppresses adding a new one.
            let screen_targets: Vec<(f32, f32)> = opts
                .forecast_targets
                .iter()
                .map(|(_, tx, ty)| {
                    let sp = to_screen(*tx, *ty);
                    (sp.x, sp.y)
                })
                .collect();
            let near_probe = nearest_probe_within(&screen_targets, pos, PROBE_HIT_R).is_some();
            if !near_probe {
                return Some((wx, wy));
            }
        }
    }
    None
}

fn clip_poly_halfplane(poly: &[(f64, f64)], a: f64, b: f64, c: f64) -> Vec<(f64, f64)> {
    if poly.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let p1 = poly[i];
        let p2 = poly[(i + 1) % poly.len()];
        let d1 = a * p1.0 + b * p1.1 - c;
        let d2 = a * p2.0 + b * p2.1 - c;
        let in1 = d1 <= 1e-9;
        let in2 = d2 <= 1e-9;
        if in1 && in2 {
            out.push(p2);
        } else if in1 && !in2 {
            let t = d1 / (d1 - d2);
            out.push((p1.0 + t * (p2.0 - p1.0), p1.1 + t * (p2.1 - p1.1)));
        } else if !in1 && in2 {
            let t = d1 / (d1 - d2);
            out.push((p1.0 + t * (p2.0 - p1.0), p1.1 + t * (p2.1 - p1.1)));
            out.push(p2);
        }
    }
    out
}

fn compute_map_callout_rect(
    painter: &egui::Painter,
    theme: &ThemeTokens,
    inner: Rect,
    pin: Pos2,
    label: &str,
    occupied: &[Rect],
) -> Rect {
    let font = FontId::monospace(9.2);
    let w = painter
        .layout_no_wrap(label.to_owned(), font, theme.text_primary)
        .size()
        .x
        + 10.0;
    let h = 16.0;
    let candidates = [
        Pos2::new(pin.x + 12.0, pin.y - 22.0),
        Pos2::new(pin.x - 12.0 - w, pin.y - 22.0),
        Pos2::new(pin.x + 12.0, pin.y + 8.0),
        Pos2::new(pin.x - 12.0 - w, pin.y + 8.0),
        Pos2::new(pin.x - 0.5 * w, pin.y - 28.0),
        Pos2::new(pin.x - 0.5 * w, pin.y + 14.0),
        Pos2::new(pin.x + 16.0, pin.y - 0.5 * h),
        Pos2::new(pin.x - 16.0 - w, pin.y - 0.5 * h),
        Pos2::new(pin.x + 20.0, pin.y - 38.0),
        Pos2::new(pin.x - 20.0 - w, pin.y - 38.0),
        Pos2::new(pin.x + 20.0, pin.y + 24.0),
        Pos2::new(pin.x - 20.0 - w, pin.y + 24.0),
    ];
    let min_x = inner.left() + 4.0;
    let max_x = (inner.right() - w - 4.0).max(min_x);
    let min_y = inner.top() + 4.0;
    let max_y = (inner.bottom() - h - 4.0).max(min_y);
    let mut best_r = Rect::from_min_size(
        Pos2::new(
            candidates[0].x.clamp(min_x, max_x),
            candidates[0].y.clamp(min_y, max_y),
        ),
        Vec2::new(w, h),
    );
    for c in candidates {
        let cr = Rect::from_min_size(
            Pos2::new(c.x.clamp(min_x, max_x), c.y.clamp(min_y, max_y)),
            Vec2::new(w, h),
        );
        if !occupied.iter().any(|o| o.intersects(cr.expand(4.0))) {
            best_r = cr;
            break;
        }
    }
    best_r
}

fn paint_map_callout_tag(
    painter: &egui::Painter,
    theme: &ThemeTokens,
    pin: Pos2,
    label: &str,
    best_r: Rect,
    leader_color: Color32,
) {
    let font = FontId::monospace(9.2);
    let anchor = Pos2::new(
        pin.x.clamp(best_r.left(), best_r.right()),
        pin.y.clamp(best_r.top(), best_r.bottom()),
    );
    if anchor.distance(pin) > 9.0 {
        painter.line_segment([pin, anchor], Stroke::new(1.15, leader_color));
    }
    painter.rect_filled(
        best_r,
        2.5,
        Color32::from_rgba_unmultiplied(theme.bg_card.r(), theme.bg_card.g(), theme.bg_card.b(), 252),
    );
    painter.rect_stroke(best_r, 2.5, Stroke::new(0.95, theme.border), StrokeKind::Inside);
    painter.text(
        best_r.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        theme.text_primary,
    );
}

fn draw_map_callout_tag(
    painter: &egui::Painter,
    theme: &ThemeTokens,
    inner: Rect,
    pin: Pos2,
    label: &str,
    occupied: &[Rect],
) -> Rect {
    let best_r = compute_map_callout_rect(painter, theme, inner, pin, label, occupied);
    paint_map_callout_tag(
        painter,
        theme,
        pin,
        label,
        best_r,
        theme.text_muted.linear_multiply(0.8),
    );
    best_r
}

fn draw_north_arrow(painter: &egui::Painter, theme: &ThemeTokens, center: Pos2) {
    let top = Pos2::new(center.x, center.y - 10.0);
    let left = Pos2::new(center.x - 5.0, center.y + 7.0);
    let mid = Pos2::new(center.x, center.y + 3.5);
    let right = Pos2::new(center.x + 5.0, center.y + 7.0);
    painter.add(Shape::convex_polygon(
        vec![top, mid, left],
        theme.axis_spine,
        Stroke::new(0.9, theme.axis_spine),
    ));
    painter.add(Shape::convex_polygon(
        vec![top, right, mid],
        theme.bg_card,
        Stroke::new(0.9, theme.axis_spine),
    ));
    painter.text(
        Pos2::new(center.x, top.y - 2.0),
        Align2::CENTER_BOTTOM,
        "N",
        FontId::proportional(9.5),
        theme.text_primary,
    );
}

fn draw_hatched_fault_line(painter: &egui::Painter, a: Pos2, b: Pos2, col: Color32) {
    let dir = b - a;
    let len = dir.length();
    if !len.is_finite() || len < 1.0 {
        return;
    }
    let u = dir / len;
    let n = Vec2::new(-u.y, u.x);
    let step = 9.0_f32.max(len / 400.0);
    let mut t = 0.0;
    let mut cnt = 0usize;
    while t < len && cnt < 400 {
        let t1 = (t + 5.5_f32.min(step)).min(len);
        painter.line_segment([a + u * t, a + u * t1], Stroke::new(2.0, col));
        let p = a + u * t;
        painter.line_segment(
            [p, p + (n + u * 0.7) * 5.5],
            Stroke::new(1.0, col.linear_multiply(0.8)),
        );
        t += step;
        cnt += 1;
    }
}

fn draw_gis_coordinate_ticks(
    painter: &egui::Painter,
    clip: &egui::Painter,
    theme: &ThemeTokens,
    inner: Rect,
    bounds: (f64, f64, f64, f64),
    units: &aquifer_units::UnitConfig,
    lang: Lang,
    to_screen: &dyn Fn(f64, f64) -> Pos2,
) {
    let (xmin, xmax, ymin, ymax) = bounds;
    let span_x = (xmax - xmin).max(1.0);
    let target_ticks = if inner.width() < 160.0 {
        2.0
    } else if inner.width() < 340.0 {
        3.0
    } else {
        5.0
    };
    let raw = span_x / target_ticks;
    let mag = 10.0_f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let mut step = if norm < 1.5 {
        1.0
    } else if norm < 3.5 {
        2.0
    } else if norm < 7.5 {
        5.0
    } else {
        10.0
    } * mag;
    if !step.is_finite() || step <= 0.0 {
        return;
    }
    if span_x / step > 64.0 {
        step = span_x / 64.0;
    }

    let step_disp = units.dimensions.from_si(step);
    let grid_stroke = Stroke::new(0.75, theme.axis_spine.linear_multiply(0.16));
    let tick_stroke = Stroke::new(1.0, theme.axis_spine);

    let ix0 = (xmin / step).ceil() as i64;
    let ix1 = (xmax / step).floor() as i64;
    let mut x_cnt = 0usize;
    for i in ix0..=ix1 {
        if x_cnt >= 64 {
            break;
        }
        x_cnt += 1;
        let wx = (i as f64) * step;
        let sx = to_screen(wx, ymin).x;
        if sx >= inner.left() - 0.5 && sx <= inner.right() + 0.5 {
            clip.line_segment(
                [Pos2::new(sx, inner.top()), Pos2::new(sx, inner.bottom())],
                grid_stroke,
            );
            painter.line_segment([Pos2::new(sx, inner.top() - 4.0), Pos2::new(sx, inner.top())], tick_stroke);
            painter.line_segment([Pos2::new(sx, inner.bottom()), Pos2::new(sx, inner.bottom() + 4.0)], tick_stroke);
            let lbl = format_map_coord(units.dimensions.from_si(wx), step_disp);
            painter.text(
                Pos2::new(sx, inner.top() - 5.0),
                Align2::CENTER_BOTTOM,
                &lbl,
                FontId::monospace(9.0),
                theme.text_muted,
            );
            painter.text(
                Pos2::new(sx, inner.bottom() + 5.0),
                Align2::CENTER_TOP,
                &lbl,
                FontId::monospace(9.0),
                theme.text_muted,
            );
        }
    }

    let span_y = (ymax - ymin).max(1.0);
    let y_target_ticks = if inner.height() < 120.0 {
        2.0
    } else if inner.height() < 260.0 {
        3.0
    } else {
        target_ticks
    };
    let raw_y = span_y / y_target_ticks;
    let mag_y = 10.0_f64.powf(raw_y.log10().floor());
    let norm_y = raw_y / mag_y;
    let mut y_step = if norm_y < 1.5 {
        1.0
    } else if norm_y < 3.5 {
        2.0
    } else if norm_y < 7.5 {
        5.0
    } else {
        10.0
    } * mag_y;
    if !y_step.is_finite() || y_step <= 0.0 {
        return;
    }
    if span_y / y_step > 64.0 {
        y_step = span_y / 64.0;
    }
    let y_step_disp = units.dimensions.from_si(y_step);
    let iy0 = (ymin / y_step).ceil() as i64;
    let iy1 = (ymax / y_step).floor() as i64;
    let mut y_cnt = 0usize;
    for i in iy0..=iy1 {
        if y_cnt >= 64 {
            break;
        }
        y_cnt += 1;
        let wy = (i as f64) * y_step;
        let sy = to_screen(xmin, wy).y;
        if sy >= inner.top() - 0.5 && sy <= inner.bottom() + 0.5 {
            clip.line_segment(
                [Pos2::new(inner.left(), sy), Pos2::new(inner.right(), sy)],
                grid_stroke,
            );
            painter.line_segment([Pos2::new(inner.left() - 4.0, sy), Pos2::new(inner.left(), sy)], tick_stroke);
            painter.line_segment([Pos2::new(inner.right(), sy), Pos2::new(inner.right() + 4.0, sy)], tick_stroke);
            let lbl = format_map_coord(units.dimensions.from_si(wy), y_step_disp);
            painter.text(
                Pos2::new(inner.left() - 6.0, sy),
                Align2::RIGHT_CENTER,
                &lbl,
                FontId::monospace(9.0),
                theme.text_muted,
            );
            painter.text(
                Pos2::new(inner.right() + 6.0, sy),
                Align2::LEFT_CENTER,
                &lbl,
                FontId::monospace(9.0),
                theme.text_muted,
            );
        }
    }

    let x_title = format!(
        "{} ({})",
        tr(lang, "Easting X", "东向坐标 X"),
        units.dimensions
    );
    if inner.height() >= 155.0 {
        painter.text(
            Pos2::new(inner.center().x, inner.top() - 18.0),
            Align2::CENTER_BOTTOM,
            &x_title,
            FontId::proportional(9.8),
            theme.text_primary,
        );
    }
    painter.text(
        Pos2::new(inner.center().x, inner.bottom() + 18.0),
        Align2::CENTER_TOP,
        &x_title,
        FontId::proportional(9.8),
        theme.text_primary,
    );

    // Left rotated -90° Northing Y title
    let y_title = format!(
        "{} ({})",
        tr(lang, "Northing Y", "北向坐标 Y"),
        units.dimensions
    );
    let galley = painter.layout_no_wrap(y_title, FontId::proportional(9.8), theme.text_primary);
    let rot_pos = Pos2::new(
        inner.left() - 46.0,
        inner.center().y + 0.5 * galley.size().x,
    );
    let mut tshape = egui::epaint::TextShape::new(rot_pos, galley, theme.text_primary);
    tshape.angle = -std::f32::consts::FRAC_PI_2;
    painter.add(Shape::Text(tshape));
}

fn hydro_heatmap_color(t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let (r, g, b) = if t < 0.33 {
        let u = t / 0.33;
        (
            82.0 + (116.0 - 82.0) * u,
            205.0 + (214.0 - 205.0) * u,
            238.0 + (182.0 - 238.0) * u,
        )
    } else if t < 0.68 {
        let u = (t - 0.33) / 0.35;
        (
            116.0 + (246.0 - 116.0) * u,
            214.0 + (196.0 - 214.0) * u,
            182.0 + (98.0 - 182.0) * u,
        )
    } else {
        let u = (t - 0.68) / 0.32;
        (
            246.0 + (236.0 - 246.0) * u,
            196.0 + (96.0 - 196.0) * u,
            98.0 + (88.0 - 98.0) * u,
        )
    };
    Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, 138)
}
