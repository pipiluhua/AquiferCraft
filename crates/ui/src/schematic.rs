#![forbid(unsafe_code)]

use crate::i18n::{Lang, tr};
use crate::theme::{ThemeMode, ThemeTokens, accent_checkbox, hairline_h, pill_tab};
use aquifer_core::project::{AquiferKind, AquiferProject, ResidualPointRow, Well, WellRole};
use aquifer_math::lithology_catalog;
use aquifer_math::pumping::superpose_drawdown;
use aquifer_units::{UnitConfig, format_eng};
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Grid, Layout, Margin, Painter,
    Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};

#[derive(Debug, Clone)]
pub struct CrossSectionModalState {
    pub open: bool,
    pub true_distance_scale: bool,
    pub show_annulus: bool,
    pub show_dynamic_wl: bool,
}

impl Default for CrossSectionModalState {
    fn default() -> Self {
        Self {
            open: false,
            true_distance_scale: false,
            show_annulus: true,
            show_dynamic_wl: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolIcon {
    NewDoc,
    OpenFolder,
    SaveDisk,
    SampleGrid,
    ImportTable,
    Undo,
    Redo,
    AutoFitWand,
    MatchDragNodes,
    DerivativeSlope,
    FitWindowBrackets,
    LockClosed,
    LockOpen,
    WellPump,
    WellObs,
    CurveModel,
    WavePulse,
    StepBars,
    OscPulse,
    PackerRings,
    SlugDrop,
    ContourMap,
    ReportDoc,
    Sun,
    Moon,
    ExportArrow,
    Plus,
    BoundaryLine,
    SectionExpand,
    ResetLoop,
    LayersStack,
    RulerMeasure,
    CrosshairPin,
    CopyDoc,
    SettingsSliders,
    ImageFrame,
    SidebarToggle,
    ChevronUp,
    ChevronDown,
    BaroGauge,
    TrendLine,
}

/// Crisp 1.4px monochrome vector engineering icon renderer (zero external bitmap dependencies).
pub fn draw_tool_icon(painter: &Painter, r: Rect, icon: ToolIcon, color: Color32) {
    let s = Stroke::new(1.35, color);
    let c = r.center();
    let w = r.width();
    let h = r.height();

    match icon {
        ToolIcon::NewDoc => {
            let b = r.shrink2(Vec2::new(w * 0.14, h * 0.08));
            let fold = w * 0.24;
            let pts = vec![
                b.left_top(),
                Pos2::new(b.right() - fold, b.top()),
                Pos2::new(b.right(), b.top() + fold),
                b.right_bottom(),
                b.left_bottom(),
                b.left_top(),
            ];
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment(
                [
                    Pos2::new(b.right() - fold, b.top()),
                    Pos2::new(b.right() - fold, b.top() + fold),
                ],
                s,
            );
            painter.line_segment(
                [
                    Pos2::new(b.right() - fold, b.top() + fold),
                    Pos2::new(b.right(), b.top() + fold),
                ],
                s,
            );
        }
        ToolIcon::OpenFolder => {
            let b = r.shrink2(Vec2::new(w * 0.08, h * 0.16));
            let pts = vec![
                Pos2::new(b.left(), b.top() + 2.0),
                Pos2::new(b.left() + b.width() * 0.36, b.top() + 2.0),
                Pos2::new(b.left() + b.width() * 0.48, b.top() + 4.2),
                Pos2::new(b.right(), b.top() + 4.2),
                b.right_bottom(),
                b.left_bottom(),
                Pos2::new(b.left(), b.top() + 2.0),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        ToolIcon::SaveDisk => {
            let b = r.shrink(w * 0.12);
            painter.rect_stroke(b, 2.0, s, StrokeKind::Inside);
            let top_slot = Rect::from_min_max(
                Pos2::new(b.left() + 2.5, b.top() + 1.0),
                Pos2::new(b.right() - 2.5, b.top() + b.height() * 0.38),
            );
            painter.rect_stroke(top_slot, 1.0, s, StrokeKind::Inside);
            painter.circle_stroke(Pos2::new(c.x, b.bottom() - b.height() * 0.28), 2.0, s);
        }
        ToolIcon::ImportTable => {
            let b = r.shrink(w * 0.12);
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            painter.line_segment(
                [Pos2::new(b.left(), c.y), Pos2::new(b.right(), c.y)],
                s,
            );
            painter.line_segment(
                [Pos2::new(c.x, b.top()), Pos2::new(c.x, b.bottom())],
                s,
            );
        }
        ToolIcon::Undo => {
            let y = c.y + 1.5;
            painter.line_segment([Pos2::new(r.left() + 2.5, y - 2.0), Pos2::new(r.right() - 3.0, y - 2.0)], s);
            painter.line_segment([Pos2::new(r.right() - 3.0, y - 2.0), Pos2::new(r.right() - 3.0, y + 3.0)], s);
            painter.line_segment([Pos2::new(r.left() + 2.5, y - 2.0), Pos2::new(r.left() + 5.5, y - 4.8)], s);
            painter.line_segment([Pos2::new(r.left() + 2.5, y - 2.0), Pos2::new(r.left() + 5.5, y + 0.8)], s);
        }
        ToolIcon::Redo => {
            let y = c.y + 1.5;
            painter.line_segment([Pos2::new(r.left() + 3.0, y - 2.0), Pos2::new(r.right() - 2.5, y - 2.0)], s);
            painter.line_segment([Pos2::new(r.left() + 3.0, y - 2.0), Pos2::new(r.left() + 3.0, y + 3.0)], s);
            painter.line_segment([Pos2::new(r.right() - 2.5, y - 2.0), Pos2::new(r.right() - 5.5, y - 4.8)], s);
            painter.line_segment([Pos2::new(r.right() - 2.5, y - 2.0), Pos2::new(r.right() - 5.5, y + 0.8)], s);
        }
        ToolIcon::AutoFitWand => {
            let b = r.shrink(w * 0.12);
            painter.line_segment([b.left_bottom(), Pos2::new(b.right() - 2.5, b.top() + 2.5)], Stroke::new(1.6, color));
            let sp = Pos2::new(b.right() - 2.0, b.top() + 2.0);
            painter.line_segment([sp + Vec2::new(-2.5, 0.0), sp + Vec2::new(2.5, 0.0)], s);
            painter.line_segment([sp + Vec2::new(0.0, -2.5), sp + Vec2::new(0.0, 2.5)], s);
            let s2 = Pos2::new(b.left() + 3.0, b.top() + 3.0);
            painter.circle_filled(s2, 1.1, color);
        }
        ToolIcon::MatchDragNodes => {
            let b = r.shrink(w * 0.16);
            let p1 = b.left_bottom();
            let p2 = Pos2::new(c.x - 1.0, c.y - 1.5);
            let p3 = b.right_top();
            painter.line_segment([p1, p2], s);
            painter.line_segment([p2, p3], s);
            painter.circle_filled(p1, 1.8, color);
            painter.circle_filled(p2, 1.8, color);
            painter.circle_filled(p3, 1.8, color);
        }
        ToolIcon::DerivativeSlope => {
            let b = r.shrink(w * 0.12);
            painter.line_segment([b.left_top(), b.left_bottom()], s);
            painter.line_segment([b.left_bottom(), b.right_bottom()], s);
            let pts = vec![
                Pos2::new(b.left() + 1.5, b.bottom() - 2.0),
                Pos2::new(c.x - 0.5, b.top() + 3.0),
                Pos2::new(b.right() - 1.0, c.y + 0.5),
            ];
            painter.add(egui::Shape::line(pts, s));
        }
        ToolIcon::FitWindowBrackets => {
            let b = r.shrink(w * 0.14);
            // Left bracket [
            painter.line_segment([Pos2::new(b.left() + 2.5, b.top()), b.left_top()], s);
            painter.line_segment([b.left_top(), b.left_bottom()], s);
            painter.line_segment([b.left_bottom(), Pos2::new(b.left() + 2.5, b.bottom())], s);
            // Right bracket ]
            painter.line_segment([Pos2::new(b.right() - 2.5, b.top()), b.right_top()], s);
            painter.line_segment([b.right_top(), b.right_bottom()], s);
            painter.line_segment([b.right_bottom(), Pos2::new(b.right() - 2.5, b.bottom())], s);
            painter.line_segment([Pos2::new(b.left() + 3.0, c.y), Pos2::new(b.right() - 3.0, c.y)], Stroke::new(1.0, color));
        }
        ToolIcon::LockClosed => {
            let body = Rect::from_min_max(
                Pos2::new(c.x - 4.2, c.y - 0.2),
                Pos2::new(c.x + 4.2, c.y + 5.4),
            );
            painter.rect_filled(body, 1.5, color);
            // Smooth 5-point arch shackle above body
            let mut arch = Vec::with_capacity(7);
            for k in 0..=6 {
                let a = std::f32::consts::PI * (k as f32 / 6.0);
                arch.push(Pos2::new(
                    c.x - 2.6 * a.cos(),
                    (c.y - 1.8) - 2.6 * a.sin(),
                ));
            }
            painter.line_segment([Pos2::new(c.x - 2.6, c.y - 0.2), arch[0]], Stroke::new(1.4, color));
            painter.add(egui::Shape::line(arch.clone(), Stroke::new(1.4, color)));
            painter.line_segment([arch[6], Pos2::new(c.x + 2.6, c.y - 0.2)], Stroke::new(1.4, color));
            painter.circle_filled(Pos2::new(c.x, c.y + 2.5), 1.0, Color32::WHITE);
        }
        ToolIcon::LockOpen => {
            let body = Rect::from_min_max(
                Pos2::new(c.x - 4.2, c.y - 0.2),
                Pos2::new(c.x + 4.2, c.y + 5.4),
            );
            painter.rect_stroke(body, 1.5, Stroke::new(1.25, color), StrokeKind::Inside);
            let mut arch = Vec::with_capacity(6);
            for k in 0..=5 {
                let a = std::f32::consts::PI * (k as f32 / 6.0);
                arch.push(Pos2::new(
                    c.x - 2.6 * a.cos(),
                    (c.y - 2.2) - 2.5 * a.sin(),
                ));
            }
            painter.line_segment([Pos2::new(c.x - 2.6, c.y - 0.2), arch[0]], Stroke::new(1.25, color));
            painter.add(egui::Shape::line(arch, Stroke::new(1.25, color)));
        }
        ToolIcon::WellPump => {
            painter.circle_stroke(c, w * 0.34, s);
            painter.circle_filled(c, w * 0.14, color);
            painter.line_segment([Pos2::new(c.x, r.top() + 1.0), Pos2::new(c.x, r.bottom() - 1.0)], Stroke::new(1.0, color));
            painter.line_segment([Pos2::new(r.left() + 1.0, c.y), Pos2::new(r.right() - 1.0, c.y)], Stroke::new(1.0, color));
        }
        ToolIcon::WellObs => {
            painter.circle_stroke(c, w * 0.30, s);
            painter.circle_filled(c, 1.5, color);
        }
        ToolIcon::CurveModel => {
            let b = r.shrink(w * 0.12);
            painter.line_segment([b.left_top(), b.left_bottom()], Stroke::new(1.0, color.linear_multiply(0.7)));
            painter.line_segment([b.left_bottom(), b.right_bottom()], Stroke::new(1.0, color.linear_multiply(0.7)));
            let mut curve = Vec::with_capacity(8);
            for k in 0..=7 {
                let f = k as f32 / 7.0;
                let x = b.left() + 1.0 + f * (b.width() - 1.5);
                let y = b.bottom() - 1.0 - (1.0 - (-2.6 * f).exp()) * (b.height() - 2.5);
                curve.push(Pos2::new(x, y));
            }
            painter.add(egui::Shape::line(curve, Stroke::new(1.4, color)));
        }
        ToolIcon::WavePulse => {
            // Classic Neuman delayed-yield S-curve
            let b = r.shrink(w * 0.12);
            painter.line_segment([b.left_top(), b.left_bottom()], Stroke::new(0.9, color.linear_multiply(0.6)));
            painter.line_segment([b.left_bottom(), b.right_bottom()], Stroke::new(0.9, color.linear_multiply(0.6)));
            let pts = vec![
                Pos2::new(b.left() + 1.0, b.bottom() - 1.5),
                Pos2::new(b.left() + b.width() * 0.25, b.center().y + 0.6),
                Pos2::new(b.left() + b.width() * 0.55, b.center().y + 0.2),
                Pos2::new(b.left() + b.width() * 0.78, b.top() + 2.8),
                Pos2::new(b.right() - 0.8, b.top() + 1.4),
            ];
            painter.add(egui::Shape::line(pts, Stroke::new(1.4, color)));
        }
        ToolIcon::StepBars => {
            // 4-step ascending discharge schedule bars
            let b = r.shrink(w * 0.12);
            let step_w = (b.width() - 3.0) / 4.0;
            for (k, frac) in [0.28_f32, 0.50, 0.74, 0.96].iter().enumerate() {
                let x = b.left() + (k as f32) * (step_w + 1.0);
                let bh = b.height() * frac;
                let bar = Rect::from_min_max(
                    Pos2::new(x, b.bottom() - bh),
                    Pos2::new(x + step_w, b.bottom()),
                );
                painter.rect_filled(bar, 0.8, color.linear_multiply(0.85));
            }
        }
        ToolIcon::OscPulse => {
            // Damped oscillation slug response
            let b = r.shrink(w * 0.12);
            let mid_y = b.center().y;
            painter.line_segment([Pos2::new(b.left(), mid_y), Pos2::new(b.right(), mid_y)], Stroke::new(0.8, color.linear_multiply(0.45)));
            let mut pts = Vec::with_capacity(17);
            for k in 0..=16 {
                let f = k as f32 / 16.0;
                let x = b.left() + f * b.width();
                let amp = (-2.1 * f).exp() * (b.height() * 0.46);
                let y = mid_y - amp * (f * 3.0 * std::f32::consts::PI).cos();
                pts.push(Pos2::new(x, y));
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.35, color)));
        }
        ToolIcon::PackerRings => {
            // Borehole with upper/lower inflated packer rings & injection arrows
            let b = r.shrink2(Vec2::new(w * 0.22, h * 0.08));
            painter.line_segment([Pos2::new(b.left(), b.top()), Pos2::new(b.left(), b.bottom())], s);
            painter.line_segment([Pos2::new(b.right(), b.top()), Pos2::new(b.right(), b.bottom())], s);
            let p_top = Rect::from_min_max(Pos2::new(b.left() - 1.5, b.top() + 2.0), Pos2::new(b.right() + 1.5, b.top() + 4.4));
            let p_bot = Rect::from_min_max(Pos2::new(b.left() - 1.5, b.bottom() - 4.4), Pos2::new(b.right() + 1.5, b.bottom() - 2.0));
            painter.rect_filled(p_top, 1.0, color);
            painter.rect_filled(p_bot, 1.0, color);
            painter.line_segment([Pos2::new(b.left() - 2.8, c.y), Pos2::new(b.right() + 2.8, c.y)], Stroke::new(1.1, color));
        }
        ToolIcon::SlugDrop => {
            let top = Pos2::new(c.x, r.top() + 2.0);
            painter.line_segment([top, Pos2::new(c.x - 3.5, c.y + 1.5)], s);
            painter.line_segment([top, Pos2::new(c.x + 3.5, c.y + 1.5)], s);
            painter.circle_stroke(Pos2::new(c.x, c.y + 1.8), 3.3, s);
        }
        ToolIcon::ContourMap => {
            let b = r.shrink(w * 0.12);
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            painter.circle_stroke(c, w * 0.18, Stroke::new(1.1, color));
        }
        ToolIcon::ReportDoc => {
            let b = r.shrink2(Vec2::new(w * 0.16, h * 0.10));
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            painter.line_segment([Pos2::new(b.left() + 2.5, c.y - 2.0), Pos2::new(b.right() - 2.5, c.y - 2.0)], s);
            painter.line_segment([Pos2::new(b.left() + 2.5, c.y + 1.5), Pos2::new(b.right() - 4.0, c.y + 1.5)], s);
        }
        ToolIcon::Sun => {
            painter.circle_stroke(c, 2.8, s);
            for k in 0..8 {
                let a = (k as f32) * std::f32::consts::FRAC_PI_4;
                let d = Vec2::new(a.cos(), a.sin());
                painter.line_segment([c + d * 4.3, c + d * 5.8], Stroke::new(1.2, color));
            }
        }
        ToolIcon::SampleGrid => {
            let gap = w * 0.08;
            let sz = (w * 0.34).max(3.5);
            let x0 = c.x - sz - gap * 0.5;
            let y0 = c.y - sz - gap * 0.5;
            for (ix, iy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let sq = Rect::from_min_size(
                    Pos2::new(x0 + ix * (sz + gap), y0 + iy * (sz + gap)),
                    Vec2::splat(sz),
                );
                painter.rect_stroke(sq, 1.0, s, StrokeKind::Inside);
            }
        }
        ToolIcon::Moon => {
            // Crisp thin outline crescent moon (wide opening, no pinched upper-right nub)
            let ro = 5.4_f32;
            let ri = 4.6_f32;
            let offset = Vec2::new(3.0, -2.2);
            let d = offset.length();
            let u = offset / d;
            let perp = Vec2::new(-u.y, u.x);
            let ic = c + offset;
            let a_dist = (ro * ro - ri * ri + d * d) / (2.0 * d);
            let h_dist = (ro * ro - a_dist * a_dist).max(0.0).sqrt();
            let p1 = c + u * a_dist + perp * h_dist;
            let p2 = c + u * a_dist - perp * h_dist;

            let oa1 = (p1.y - c.y).atan2(p1.x - c.x);
            let oa2 = (p2.y - c.y).atan2(p2.x - c.x);
            let mut d_outer = (oa2 - oa1).rem_euclid(std::f32::consts::TAU);
            let mid_oa = oa1 + 0.5 * d_outer;
            if Vec2::new(mid_oa.cos(), mid_oa.sin()).dot(u) > 0.0 {
                d_outer -= std::f32::consts::TAU;
            }

            let ia2 = (p2.y - ic.y).atan2(p2.x - ic.x);
            let ia1 = (p1.y - ic.y).atan2(p1.x - ic.x);
            let mut d_inner = (ia1 - ia2).rem_euclid(std::f32::consts::TAU);
            if d_inner > std::f32::consts::PI {
                d_inner -= std::f32::consts::TAU;
            }

            let mut pts = Vec::with_capacity(30);
            for i in 0..=16 {
                let a = oa1 + (i as f32 / 16.0) * d_outer;
                pts.push(c + Vec2::new(a.cos() * ro, a.sin() * ro));
            }
            for i in 1..12 {
                let a = ia2 + (i as f32 / 12.0) * d_inner;
                pts.push(ic + Vec2::new(a.cos() * ri, a.sin() * ri));
            }
            painter.add(egui::Shape::closed_line(pts, Stroke::new(1.15, color)));
        }
        ToolIcon::ExportArrow => {
            let y_bot = r.bottom() - h * 0.16;
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(r.left() + w * 0.16, y_bot - h * 0.22),
                    Pos2::new(r.left() + w * 0.16, y_bot),
                    Pos2::new(r.right() - w * 0.16, y_bot),
                    Pos2::new(r.right() - w * 0.16, y_bot - h * 0.22),
                ],
                s,
            ));
            let y_top = r.top() + h * 0.14;
            painter.line_segment([Pos2::new(c.x, y_bot - h * 0.18), Pos2::new(c.x, y_top)], s);
            painter.line_segment([Pos2::new(c.x - w * 0.22, y_top + h * 0.22), Pos2::new(c.x, y_top)], s);
            painter.line_segment([Pos2::new(c.x + w * 0.22, y_top + h * 0.22), Pos2::new(c.x, y_top)], s);
        }
        ToolIcon::Plus => {
            let d = w.min(h) * 0.30;
            painter.line_segment([Pos2::new(c.x - d, c.y), Pos2::new(c.x + d, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - d), Pos2::new(c.x, c.y + d)], s);
        }
        ToolIcon::BoundaryLine => {
            // Dashed fault/boundary line + mirrored well circle
            let xs = r.left() + w * 0.42;
            let mut y = r.top() + h * 0.14;
            while y < r.bottom() - h * 0.18 {
                painter.line_segment([Pos2::new(xs, y), Pos2::new(xs, (y + h * 0.16).min(r.bottom() - h * 0.14))], s);
                y += h * 0.26;
            }
            painter.circle_filled(Pos2::new(r.left() + w * 0.18, c.y), (w * 0.10).max(1.4), color);
            painter.circle_stroke(Pos2::new(r.right() - w * 0.22, c.y), (w * 0.12).max(1.6), s);
        }
        ToolIcon::SectionExpand => {
            let b = r.shrink2(Vec2::new(w * 0.12, h * 0.18));
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            painter.line_segment([Pos2::new(b.left(), b.center().y), Pos2::new(b.right(), b.center().y)], s);
            painter.line_segment([Pos2::new(b.left() + b.width() * 0.36, b.top()), Pos2::new(b.left() + b.width() * 0.36, b.bottom())], s);
            painter.line_segment([Pos2::new(b.right() - 4.0, b.top() + 1.5), Pos2::new(b.right() - 1.5, b.top() + 1.5)], s);
            painter.line_segment([Pos2::new(b.right() - 1.5, b.top() + 1.5), Pos2::new(b.right() - 1.5, b.top() + 4.0)], s);
        }
        ToolIcon::ResetLoop => {
            let rad = w.min(h) * 0.31;
            let mut pts = Vec::with_capacity(18);
            for i in 0..=14 {
                let a = -0.3 + (i as f32 / 14.0) * (std::f32::consts::TAU * 0.78);
                pts.push(c + Vec2::new(a.cos() * rad, a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, s));
            let tip = c + Vec2::new((-0.3_f32).cos() * rad, (-0.3_f32).sin() * rad);
            painter.line_segment([tip, tip + Vec2::new(-3.8, -0.5)], s);
            painter.line_segment([tip, tip + Vec2::new(0.2, -3.8)], s);
        }
        ToolIcon::LayersStack => {
            let dx = w * 0.34;
            let dy = h * 0.14;
            let top_c = Pos2::new(c.x, c.y - h * 0.14);
            painter.add(egui::Shape::closed_line(
                vec![
                    Pos2::new(top_c.x, top_c.y - dy),
                    Pos2::new(top_c.x + dx, top_c.y),
                    Pos2::new(top_c.x, top_c.y + dy),
                    Pos2::new(top_c.x - dx, top_c.y),
                ],
                s,
            ));
            for off in [h * 0.16, h * 0.30] {
                painter.add(egui::Shape::line(
                    vec![
                        Pos2::new(top_c.x - dx, top_c.y + off),
                        Pos2::new(top_c.x, top_c.y + dy + off),
                        Pos2::new(top_c.x + dx, top_c.y + off),
                    ],
                    s,
                ));
            }
        }
        ToolIcon::RulerMeasure => {
            let b = r.shrink2(Vec2::new(w * 0.10, h * 0.28));
            painter.rect_stroke(b, 1.0, s, StrokeKind::Inside);
            for i in 1..4 {
                let tx = b.left() + b.width() * (i as f32 / 4.0);
                let th = if i == 2 { b.height() * 0.58 } else { b.height() * 0.38 };
                painter.line_segment([Pos2::new(tx, b.top()), Pos2::new(tx, b.top() + th)], s);
            }
        }
        ToolIcon::CrosshairPin => {
            let rad = w.min(h) * 0.27;
            painter.circle_stroke(c, rad, s);
            painter.circle_filled(c, 1.3, color);
            let out = w.min(h) * 0.40;
            painter.line_segment([Pos2::new(c.x - out, c.y), Pos2::new(c.x - rad + 0.8, c.y)], s);
            painter.line_segment([Pos2::new(c.x + rad - 0.8, c.y), Pos2::new(c.x + out, c.y)], s);
            painter.line_segment([Pos2::new(c.x, c.y - out), Pos2::new(c.x, c.y - rad + 0.8)], s);
            painter.line_segment([Pos2::new(c.x, c.y + rad - 0.8), Pos2::new(c.x, c.y + out)], s);
        }
        ToolIcon::CopyDoc => {
            let back = Rect::from_min_max(
                Pos2::new(r.left() + w * 0.14, r.top() + h * 0.12),
                Pos2::new(r.right() - w * 0.30, r.bottom() - h * 0.26),
            );
            let front = Rect::from_min_max(
                Pos2::new(r.left() + w * 0.30, r.top() + h * 0.26),
                Pos2::new(r.right() - w * 0.14, r.bottom() - h * 0.12),
            );
            painter.add(egui::Shape::line(
                vec![back.left_bottom(), back.left_top(), back.right_top()],
                s,
            ));
            painter.rect_stroke(front, 1.0, s, StrokeKind::Inside);
        }
        ToolIcon::SettingsSliders => {
            let y1 = c.y - h * 0.19;
            let y2 = c.y + h * 0.19;
            let xl = r.left() + w * 0.14;
            let xr = r.right() - w * 0.14;
            painter.line_segment([Pos2::new(xl, y1), Pos2::new(xr, y1)], s);
            painter.line_segment([Pos2::new(xl, y2), Pos2::new(xr, y2)], s);
            painter.circle_filled(Pos2::new(xl + (xr - xl) * 0.32, y1), 2.1, color);
            painter.circle_filled(Pos2::new(xl + (xr - xl) * 0.68, y2), 2.1, color);
        }
        ToolIcon::ImageFrame => {
            let b = r.shrink2(Vec2::new(w * 0.12, h * 0.18));
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            painter.circle_filled(Pos2::new(b.left() + b.width() * 0.30, b.top() + b.height() * 0.34), 1.3, color);
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(b.left() + 1.5, b.bottom() - 1.5),
                    Pos2::new(b.left() + b.width() * 0.44, b.top() + b.height() * 0.56),
                    Pos2::new(b.left() + b.width() * 0.66, b.bottom() - 3.0),
                    Pos2::new(b.right() - b.width() * 0.18, b.top() + b.height() * 0.46),
                    Pos2::new(b.right() - 1.5, b.bottom() - 1.5),
                ],
                s,
            ));
        }
        ToolIcon::SidebarToggle => {
            let b = r.shrink2(Vec2::new(w * 0.12, h * 0.18));
            painter.rect_stroke(b, 1.5, s, StrokeKind::Inside);
            let sx = b.left() + b.width() * 0.34;
            painter.line_segment([Pos2::new(sx, b.top()), Pos2::new(sx, b.bottom())], s);
        }
        ToolIcon::ChevronUp => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - w * 0.28, c.y + h * 0.14),
                    Pos2::new(c.x, c.y - h * 0.14),
                    Pos2::new(c.x + w * 0.28, c.y + h * 0.14),
                ],
                s,
            ));
        }
        ToolIcon::ChevronDown => {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(c.x - w * 0.28, c.y - h * 0.14),
                    Pos2::new(c.x, c.y + h * 0.14),
                    Pos2::new(c.x + w * 0.28, c.y - h * 0.14),
                ],
                s,
            ));
        }
        ToolIcon::BaroGauge => {
            let rad = w.min(h) * 0.36;
            let mut pts = Vec::with_capacity(14);
            for i in 0..=12 {
                let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                pts.push(Pos2::new(c.x, c.y + h * 0.14) + Vec2::new(a.cos() * rad, a.sin() * rad));
            }
            painter.add(egui::Shape::line(pts, s));
            painter.line_segment(
                [Pos2::new(c.x, c.y + h * 0.14), Pos2::new(c.x + rad * 0.56, c.y - h * 0.14)],
                s,
            );
            painter.line_segment([Pos2::new(c.x - rad, c.y + h * 0.14), Pos2::new(c.x + rad, c.y + h * 0.14)], s);
        }
        ToolIcon::TrendLine => {
            let b = r.shrink2(Vec2::new(w * 0.14, h * 0.16));
            painter.add(egui::Shape::line(vec![b.left_top(), b.left_bottom(), b.right_bottom()], s));
            painter.line_segment(
                [
                    Pos2::new(b.left() + b.width() * 0.12, b.bottom() - b.height() * 0.24),
                    Pos2::new(b.right() - b.width() * 0.08, b.top() + b.height() * 0.22),
                ],
                s,
            );
        }
    }
}

fn fmt_compact(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 {
        "0".to_owned()
    } else if (a - a.round()).abs() < 1e-3 && a < 1e5 {
        format!("{:.0}", v)
    } else if (1.0..1e4).contains(&a) {
        format!("{:.1}", v)
    } else {
        format_eng(v)
    }
}

/// Live data-driven 2D Well & Aquifer Cross-Section Schematic (bottom-left of Explorer).
/// Reflects true well screen depths, static water levels, aquifer type/thickness, lithology,
/// and live pumping drawdown. Returns `true` when clicked to enlarge in the full CAD viewer modal.
#[allow(clippy::too_many_arguments)]
pub fn render_well_aquifer_schematic(
    ui: &mut Ui,
    theme: &ThemeTokens,
    project: &AquiferProject,
    active_test_idx: usize,
    active_analysis_idx: usize,
    lang: Lang,
    height: f32,
) -> bool {
    let w = ui.available_width().max(150.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height.max(155.0)), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }

    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, theme.bg_card);
    p.rect_stroke(
        rect,
        3.0,
        Stroke::new(
            if resp.hovered() { 1.3 } else { 1.0 },
            if resp.hovered() {
                theme.accent
            } else {
                theme.border
            },
        ),
        StrokeKind::Inside,
    );

    if project.wells.is_empty() {
        let ir = rect.shrink(6.0);
        p.rect_filled(ir, 2.0, theme.bg_row_alt);
        let c = ir.center();
        let box_r = Rect::from_center_size(c - Vec2::new(0.0, 12.0), Vec2::new(28.0, 22.0));
        p.rect_stroke(box_r, 2.0, Stroke::new(1.2, theme.border), StrokeKind::Inside);
        p.line_segment(
            [Pos2::new(box_r.left(), box_r.center().y), Pos2::new(box_r.right(), box_r.center().y)],
            Stroke::new(1.0, theme.border),
        );
        p.text(
            c + Vec2::new(0.0, 12.0),
            Align2::CENTER_CENTER,
            tr(lang, "Add wells or load sample", "待添加井位或加载示例"),
            FontId::proportional(10.5),
            theme.text_muted,
        );
        return resp.clicked();
    }

    let pt = project.pumping_tests.get(active_test_idx);
    let an = pt.and_then(|t| t.analyses.get(active_analysis_idx));
    let aq_kind = if let Some(t) = pt {
        t.aquifer_kind
    } else if project
        .slug_tests
        .first()
        .and_then(|s| s.analyses.first())
        .is_some_and(|a| a.method == aquifer_core::project::SlugMethod::BouwerRice)
    {
        AquiferKind::Unconfined
    } else {
        AquiferKind::Confined
    };
    let b_m = pt
        .map(|t| t.aquifer_thickness_m)
        .or_else(|| project.wells.first().map(|w| w.aquifer_thickness_m))
        .unwrap_or(20.0)
        .max(1.0);

    let pw = pt
        .and_then(|t| project.wells.iter().find(|w| w.id == t.pumping_well_id))
        .or_else(|| project.wells.iter().find(|w| w.role == WellRole::Pumping))
        .or_else(|| project.wells.first());

    let mut obs_sorted: Vec<&Well> = project
        .wells
        .iter()
        .filter(|w| pw.map(|p_w| p_w.id != w.id).unwrap_or(true))
        .collect();
    obs_sorted.sort_by(|a, b| {
        let da = pw.map(|p_w| a.radial_distance_to(p_w)).unwrap_or(0.0);
        let db = pw.map(|p_w| b.radial_distance_to(p_w)).unwrap_or(0.0);
        da.total_cmp(&db)
    });
    let ow = obs_sorted.first().copied();
    let ow2 = if obs_sorted.len() >= 2 {
        obs_sorted.last().copied()
    } else {
        None
    };

    let r_dist_m = match (pw, ow) {
        (Some(a), Some(b)) => a.radial_distance_to(b),
        _ => 30.0,
    };

    let is_slug_mode = pt.is_none() && !project.slug_tests.is_empty();
    let is_lugeon_mode = pt.is_none() && project.slug_tests.is_empty() && !project.lugeon_tests.is_empty();
    let pad_x = 8.0;
    let x_left = rect.left() + pad_x;
    let x_right = rect.right() - pad_x;
    let y_ground = rect.top() + 48.0;
    let aq_top_m = pw
        .map(|w| w.aquifer_top_depth_m)
        .unwrap_or(if aq_kind == AquiferKind::Unconfined { 3.0 } else { 10.0 })
        .max(0.5);
    let max_scr_bot = [pw, ow]
        .into_iter()
        .flatten()
        .map(|w| w.screen_bottom_depth_m)
        .fold(aq_top_m + b_m, f64::max);
    let max_depth_m = max_scr_bot.max(aq_top_m + b_m).max(5.0) * 1.08;
    let y_bedrock = rect.bottom() - 6.0;
    let y_aq_bot_max = (y_bedrock - 12.0).max(y_ground + 64.0);
    let depth_to_y = |d_m: f64| -> f32 {
        let f = (d_m / max_depth_m).clamp(0.0, 1.0) as f32;
        y_ground + f * (y_aq_bot_max - y_ground)
    };
    let y_aq_top = depth_to_y(aq_top_m).clamp(y_ground + 18.0, y_aq_bot_max - 42.0);
    let y_aq_bot = depth_to_y(aq_top_m + b_m).clamp(y_aq_top + 38.0, y_aq_bot_max);

    let is_dark = theme.mode == ThemeMode::Dark;
    let clay_fill = if is_dark {
        Color32::from_rgb(35, 44, 58)
    } else {
        Color32::from_rgb(230, 235, 242)
    };
    let aq_fill = if is_dark {
        Color32::from_rgb(22, 46, 74)
    } else {
        Color32::from_rgb(224, 238, 253)
    };
    let base_fill = if is_dark {
        Color32::from_rgb(28, 36, 48)
    } else {
        Color32::from_rgb(214, 222, 233)
    };

    p.rect_filled(
        Rect::from_min_max(Pos2::new(x_left, y_ground), Pos2::new(x_right, y_aq_top)),
        0.0,
        clay_fill,
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(x_left, y_aq_top), Pos2::new(x_right, y_aq_bot)),
        0.0,
        aq_fill,
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(x_left, y_aq_bot), Pos2::new(x_right, y_bedrock)),
        0.0,
        base_fill,
    );

    let line_col = theme.axis_spine.linear_multiply(0.65);
    for &y_line in &[y_ground, y_aq_top, y_aq_bot, y_bedrock] {
        p.line_segment(
            [Pos2::new(x_left, y_line), Pos2::new(x_right, y_line)],
            Stroke::new(1.0, line_col),
        );
    }
    let mut hx = x_left + 4.0;
    let mut h_n = 0usize;
    let h_step = 9.5_f32.max((x_right - x_left) / 256.0);
    while hx < x_right - 4.0 && h_n < 256 {
        p.line_segment(
            [Pos2::new(hx, y_ground), Pos2::new(hx - 4.0, y_ground + 4.5)],
            Stroke::new(0.85, theme.text_muted.linear_multiply(0.45)),
        );
        p.line_segment(
            [Pos2::new(hx, y_aq_bot), Pos2::new(hx - 6.0, y_bedrock)],
            Stroke::new(0.9, theme.text_muted.linear_multiply(0.55)),
        );
        hx += h_step;
        h_n += 1;
    }

    let x_pw = if is_slug_mode || is_lugeon_mode || ow.is_none() {
        x_left + (x_right - x_left) * 0.56
    } else if ow2.is_some() {
        x_left + (x_right - x_left) * 0.42
    } else {
        x_left + (x_right - x_left) * 0.48
    };
    let x_ow = if ow2.is_some() {
        x_left + (x_right - x_left) * 0.66
    } else {
        x_left + (x_right - x_left) * 0.79
    };
    let x_ow2 = x_left + (x_right - x_left) * 0.88;

    // Real static water depth from PW / OW
    let static_d_m = pw
        .map(|w| w.static_water_depth_m)
        .unwrap_or(5.0)
        .clamp(0.5, max_depth_m * 0.85);
    let y_static = depth_to_y(static_d_m).clamp(y_ground + 6.0, y_aq_bot - 14.0);

    // Live drawdown cone normalized from active pumping analysis (if present)
    if is_slug_mode {
        let slug_y0 = project
            .slug_tests
            .first()
            .map(|s| s.initial_displacement_y0_m)
            .unwrap_or(0.8)
            .max(0.05);
        draw_dashed_polyline(
            &p,
            &[Pos2::new(x_left, y_static), Pos2::new(x_right, y_static)],
            Stroke::new(1.2, theme.accent),
        );
        let mound_px = ((slug_y0 / 1.5) * 18.0).clamp(10.0, 26.0) as f32;
        let slug_top = (y_static - mound_px).max(y_ground - 4.0);
        p.rect_filled(
            Rect::from_min_max(Pos2::new(x_pw - 3.2, slug_top), Pos2::new(x_pw + 3.2, y_static)),
            0.0,
            theme.accent.linear_multiply(0.75),
        );
        p.line_segment(
            [Pos2::new(x_pw - 3.5, slug_top), Pos2::new(x_pw + 3.5, slug_top)],
            Stroke::new(1.5, theme.accent),
        );
        let ax = x_pw + 12.0;
        p.line_segment(
            [Pos2::new(ax, slug_top), Pos2::new(ax, y_static - 1.5)],
            Stroke::new(1.4, theme.accent),
        );
        p.line_segment(
            [Pos2::new(ax - 2.8, y_static - 5.2), Pos2::new(ax, y_static - 1.2)],
            Stroke::new(1.4, theme.accent),
        );
        p.line_segment(
            [Pos2::new(ax + 2.8, y_static - 5.2), Pos2::new(ax, y_static - 1.2)],
            Stroke::new(1.4, theme.accent),
        );
        p.text(
            Pos2::new(ax + 4.5, slug_top + 2.0),
            Align2::LEFT_CENTER,
            format!("H₀={}", fmt_compact(project.units.drawdown.from_si(slug_y0))),
            FontId::monospace(8.4),
            theme.accent,
        );
    } else if is_lugeon_mode {
        // Dedicated Lugeon packer-isolated pressurized injection interval
        draw_dashed_polyline(
            &p,
            &[Pos2::new(x_left, y_static), Pos2::new(x_right, y_static)],
            Stroke::new(1.1, theme.accent.linear_multiply(0.75)),
        );
        if let Some(lt) = project.lugeon_tests.first() {
            let yp1 = depth_to_y(lt.interval_top_m).clamp(y_ground + 16.0, y_aq_bot_max - 28.0);
            let yp2 = depth_to_y(lt.interval_bottom_m).clamp(yp1 + 18.0, y_aq_bot_max - 4.0);
            // Rubber packers (top & bottom)
            for py in [yp1, yp2] {
                p.rect_filled(
                    Rect::from_center_size(Pos2::new(x_pw, py), Vec2::new(16.0, 6.5)),
                    1.0,
                    theme.axis_spine,
                );
            }
            // Outward pressurized water injection arrows
            let mid_p = 0.5 * (yp1 + yp2);
            for dir in [-1.0_f32, 1.0_f32] {
                let x0 = x_pw + dir * 7.5;
                let x1 = x_pw + dir * 24.0;
                p.line_segment([Pos2::new(x0, mid_p), Pos2::new(x1, mid_p)], Stroke::new(1.5, theme.accent));
                p.line_segment([Pos2::new(x1 - dir * 4.5, mid_p - 3.2), Pos2::new(x1, mid_p)], Stroke::new(1.4, theme.accent));
                p.line_segment([Pos2::new(x1 - dir * 4.5, mid_p + 3.2), Pos2::new(x1, mid_p)], Stroke::new(1.4, theme.accent));
            }
            p.text(
                Pos2::new(x_pw + 27.0, mid_p),
                Align2::LEFT_CENTER,
                "P",
                FontId::monospace(9.0),
                theme.accent,
            );
        }
    } else {
        let mut s_pw_m = 0.0_f64;
        if let (Some(t), Some(a), Some(p_w)) = (pt, an, pw) {
            let schedules = t.pumping_schedules(&project.wells);
            let b_leak = if t.aquifer_kind == AquiferKind::LeakyConfined {
                Some(a.params.leakage_b_m)
            } else {
                None
            };
            s_pw_m = superpose_drawdown(
                &schedules,
                &project.boundaries,
                a.params.transmissivity_m2s,
                a.params.storativity,
                b_leak,
                p_w.x_m + p_w.borehole_radius_m.max(0.1),
                p_w.y_m,
                t.pumping_duration_s.max(60.0),
            )
            .max(0.0);
        }
        let cone_depth_px = if s_pw_m > 1e-4 {
            let physical_px = (s_pw_m / max_depth_m) as f32 * (y_aq_bot_max - y_ground);
            physical_px.clamp(12.0, (y_aq_bot - y_static - 6.0).max(16.0))
        } else {
            16.0
        };
        let mut cone_pts_l = Vec::new();
        for i in 0..=16 {
            let f = (i as f32) / 16.0;
            let x = x_left + f * (x_pw - x_left);
            cone_pts_l.push(Pos2::new(x, y_static + cone_depth_px * f.powf(2.6)));
        }
        let mut cone_pts_r = Vec::new();
        for i in 0..=16 {
            let f = (i as f32) / 16.0;
            let x = x_pw + f * (x_right - x_pw);
            cone_pts_r.push(Pos2::new(x, y_static + cone_depth_px * (1.0 - f).powf(2.3)));
        }
        draw_dashed_polyline(&p, &cone_pts_l, Stroke::new(1.25, theme.accent));
        draw_dashed_polyline(&p, &cone_pts_r, Stroke::new(1.25, theme.accent));
    }

    // Water table symbol ▽ on far right
    let wt_x = x_right - 9.0;
    let tri_pts = vec![
        Pos2::new(wt_x - 3.5, y_static - 4.5),
        Pos2::new(wt_x + 3.5, y_static - 4.5),
        Pos2::new(wt_x, y_static),
        Pos2::new(wt_x - 3.5, y_static - 4.5),
    ];
    p.add(egui::Shape::line(tri_pts, Stroke::new(1.0, theme.accent)));

    let short_code = |raw: &str| -> String {
        raw.split(" (").next().unwrap_or(raw).chars().take(12).collect()
    };

    let draw_well_casing_at = |wx: f32, label: &str, w_opt: Option<&Well>, is_pump: bool, y_off: f32| {
        let half_w = if is_pump { 3.8 } else { 2.7 };
        let y_top = y_ground - 6.0;
        let (st_m, sb_m) = w_opt
            .map(|wl| (wl.screen_top_depth_m, wl.screen_bottom_depth_m))
            .unwrap_or((aq_top_m + b_m * 0.15, aq_top_m + b_m * 0.90));
        let y_scr_top = depth_to_y(st_m).clamp(y_ground + 4.0, y_aq_bot_max - 6.0);
        let y_bot = depth_to_y(sb_m).clamp(y_scr_top + 6.0, y_aq_bot_max);
        // Subtle gravel-pack annulus (r_w)
        let ann_w = half_w + 1.8;
        p.rect_filled(
            Rect::from_min_max(Pos2::new(wx - ann_w, y_scr_top - 2.0), Pos2::new(wx + ann_w, y_bot)),
            0.0,
            if is_dark {
                Color32::from_rgba_unmultiplied(148, 163, 184, 55)
            } else {
                Color32::from_rgba_unmultiplied(100, 116, 139, 45)
            },
        );
        let well_rect = Rect::from_min_max(Pos2::new(wx - half_w, y_top), Pos2::new(wx + half_w, y_bot));
        p.rect_filled(well_rect, 0.0, theme.bg_card);
        p.rect_stroke(
            well_rect,
            0.0,
            Stroke::new(1.15, theme.axis_spine),
            StrokeKind::Inside,
        );
        let mut sy = y_scr_top + 2.5;
        let mut s_n = 0usize;
        let s_step = 3.5_f32.max((y_bot - y_scr_top) / 256.0);
        while sy < y_bot - 2.0 && s_n < 256 {
            p.line_segment(
                [Pos2::new(wx - half_w + 0.5, sy), Pos2::new(wx + half_w - 0.5, sy)],
                Stroke::new(1.0, theme.accent),
            );
            sy += s_step;
            s_n += 1;
        }
        let lbl_font = FontId::monospace(if ow2.is_some() { 7.4 } else { 8.4 });
        let disp_lbl: String = if ow2.is_some() {
            label.chars().take(9).collect()
        } else {
            label.to_owned()
        };
        let lw = p.layout_no_wrap(disp_lbl.clone(), lbl_font.clone(), theme.text_primary).size().x;
        let lx = wx.clamp(x_left + lw * 0.5 + 1.0, (x_right - lw * 0.5 - 1.0).max(x_left + lw * 0.5 + 1.0));
        if y_off > 1.0 {
            p.line_segment([Pos2::new(wx, y_top), Pos2::new(wx, y_top - y_off + 1.0)], Stroke::new(0.7, theme.text_muted.linear_multiply(0.5)));
        }
        p.text(
            Pos2::new(lx, y_top - 2.0 - y_off),
            Align2::CENTER_BOTTOM,
            disp_lbl,
            lbl_font,
            theme.text_primary,
        );
    };

    let pw_code = pw.map(|w| short_code(&w.name)).unwrap_or_else(|| "PW-1".to_owned());
    draw_well_casing_at(x_pw, &pw_code, pw, true, 0.0);

    if !is_slug_mode && !is_lugeon_mode && let Some(ow_w) = ow {
        let ow_code = short_code(&ow_w.name);
        let mid_lift = if ow2.is_some() { 9.0 } else { 0.0 };
        draw_well_casing_at(x_ow, &ow_code, Some(ow_w), false, mid_lift);
        if let Some(ow2_w) = ow2 {
            let ow2_code = short_code(&ow2_w.name);
            draw_well_casing_at(x_ow2, &ow2_code, Some(ow2_w), false, 0.0);
        }

        let yd = rect.top() + 12.5;
        let dim_r_end = x_ow.min(rect.right() - 28.0);
        p.line_segment([Pos2::new(x_pw, yd), Pos2::new(x_ow, yd)], Stroke::new(1.0, theme.text_muted));
        p.line_segment([Pos2::new(x_pw, yd - 2.5), Pos2::new(x_pw, yd + 2.5)], Stroke::new(1.0, theme.text_muted));
        p.line_segment([Pos2::new(x_ow, yd - 2.5), Pos2::new(x_ow, yd + 2.5)], Stroke::new(1.0, theme.text_muted));
        let r_disp = project.units.dimensions.from_si(r_dist_m);
        p.text(
            Pos2::new((0.5 * (x_pw + x_ow)).min(dim_r_end), yd - 1.5),
            Align2::CENTER_BOTTOM,
            format!("r={}{}", fmt_compact(r_disp), project.units.dimensions),
            FontId::monospace(8.4),
            theme.text_muted,
        );
    }

    let top_lbl = if is_lugeon_mode {
        tr(lang, "Fractured Rock", "裂隙基岩")
    } else {
        match aq_kind {
            AquiferKind::Confined => tr(lang, "Confining Clay", "隔水顶板"),
            AquiferKind::LeakyConfined => tr(lang, "Leaky Aquitard", "弱透水越流层"),
            AquiferKind::Unconfined => tr(lang, "Vadose Zone", "包气带"),
            AquiferKind::FracturedDualPorosity => tr(lang, "Caprock", "致密盖层"),
        }
    };
    let aq_lbl = if is_lugeon_mode {
        tr(lang, "Test Zone", "压水段")
    } else {
        match aq_kind {
            AquiferKind::Confined => tr(lang, "Confined", "承压"),
            AquiferKind::Unconfined => tr(lang, "Unconfined", "潜水"),
            AquiferKind::LeakyConfined => tr(lang, "Leaky", "越流"),
            AquiferKind::FracturedDualPorosity => tr(lang, "Fractured", "裂隙"),
        }
    };
    let b_disp = project.units.dimensions.from_si(b_m);
    let max_lbl_w = (x_pw - x_left - 12.0).max(48.0);
    let draw_backed_left = |y: f32, text: String, font: FontId, col: Color32, bg: Color32| {
        let mut t = text;
        let mut g = p.layout_no_wrap(t.clone(), font.clone(), col);
        while g.size().x > max_lbl_w && t.chars().count() > 2 {
            t.pop();
            let trimmed = format!("{}…", t.trim_end());
            g = p.layout_no_wrap(trimmed, font.clone(), col);
            if g.size().x <= max_lbl_w {
                break;
            }
        }
        let pill = Rect::from_min_size(
            Pos2::new(x_left + 3.0, y - 0.5 * g.size().y - 1.0),
            Vec2::new(g.size().x + 4.0, g.size().y + 2.0),
        );
        p.rect_filled(pill, 1.5, bg);
        p.galley(Pos2::new(x_left + 5.0, y - 0.5 * g.size().y), g, col);
    };
    let clay_label_y = if y_static > y_ground + 20.0 {
        y_ground + 10.0
    } else {
        (y_aq_top - 9.0).max(y_ground + 9.0)
    };
    draw_backed_left(
        clay_label_y,
        top_lbl.to_owned(),
        FontId::proportional(9.2),
        if is_dark { Color32::from_rgb(190, 204, 222) } else { theme.text_muted },
        Color32::from_rgba_unmultiplied(clay_fill.r(), clay_fill.g(), clay_fill.b(), 248),
    );
    draw_backed_left(
        y_aq_top + 12.0,
        aq_lbl.to_owned(),
        FontId::proportional(9.4),
        theme.text_primary,
        aq_fill.linear_multiply(0.92),
    );
    draw_backed_left(
        y_aq_top + 25.0,
        format!("b = {} {}", fmt_compact(b_disp), project.units.dimensions),
        FontId::monospace(9.4),
        if is_dark { Color32::from_rgb(120, 169, 255) } else { Color32::from_rgb(0, 67, 206) },
        aq_fill.linear_multiply(0.92),
    );

    // Subtle expand glyph in top-right corner
    let ex_r = Rect::from_min_size(Pos2::new(rect.right() - 19.0, rect.top() + 3.0), Vec2::splat(16.0));
    let ex_col = if resp.hovered() {
        theme.accent
    } else {
        theme.text_muted.linear_multiply(0.55)
    };
    let e_st = Stroke::new(1.2, ex_col);
    p.line_segment([Pos2::new(ex_r.right() - 2.0, ex_r.top() + 2.0), Pos2::new(ex_r.right() - 6.5, ex_r.top() + 2.0)], e_st);
    p.line_segment([Pos2::new(ex_r.right() - 2.0, ex_r.top() + 2.0), Pos2::new(ex_r.right() - 2.0, ex_r.top() + 6.5)], e_st);
    p.line_segment([Pos2::new(ex_r.right() - 2.0, ex_r.top() + 2.0), Pos2::new(ex_r.center().x + 0.5, ex_r.center().y - 0.5)], e_st);
    p.line_segment([Pos2::new(ex_r.left() + 2.0, ex_r.bottom() - 2.0), Pos2::new(ex_r.left() + 6.5, ex_r.bottom() - 2.0)], e_st);
    p.line_segment([Pos2::new(ex_r.left() + 2.0, ex_r.bottom() - 2.0), Pos2::new(ex_r.left() + 2.0, ex_r.bottom() - 6.5)], e_st);
    p.line_segment([Pos2::new(ex_r.left() + 2.0, ex_r.bottom() - 2.0), Pos2::new(ex_r.center().x - 0.5, ex_r.center().y + 0.5)], e_st);

    resp.on_hover_text(tr(
        lang,
        "Click to enlarge full CAD borehole cross-section viewer",
        "点击放大查看完整工程钻孔与含水层剖面详图",
    ))
    .clicked()
}

/// Interactive full-scale CAD Cross-Section Modal Viewer showing ALL project wells, depth ruler,
/// gravel-pack annulus (`r_w`), casing (`r_c`), exact screen depths, static & dynamic water levels.
#[allow(clippy::too_many_arguments)]
pub fn render_cross_section_modal(
    ctx: &egui::Context,
    theme: &ThemeTokens,
    project: &AquiferProject,
    active_test_idx: usize,
    active_analysis_idx: usize,
    state: &mut CrossSectionModalState,
    lang: Lang,
) {
    if !state.open {
        return;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.open = false;
        return;
    }

    let mut is_open = state.open;
    // Semi-opaque full-viewport scrim behind the modal so underlying widgets never bleed through
    let scrim_rect = ctx.content_rect();
    egui::Area::new(ctx.viewport_id().0.with("cross_section_scrim"))
        .order(egui::Order::Middle)
        .fade_in(false)
        .fixed_pos(scrim_rect.min)
        .show(ctx, |ui| {
            let (sr, _) = ui.allocate_exact_size(scrim_rect.size(), Sense::click());
            ui.painter().rect_filled(
                sr,
                0.0,
                Color32::from_black_alpha(if theme.mode == ThemeMode::Dark { 165 } else { 96 }),
            );
        });

    egui::Window::new(tr(
        lang,
        "Borehole & Aquifer Cross-Section Viewer",
        "钻孔结构与含水层水文地质剖面详图",
    ))
    .id(ctx.viewport_id().0.with("cross_section_modal_win"))
    .order(egui::Order::Foreground)
    .fade_in(false)
    .open(&mut is_open)
    .collapsible(false)
    .resizable(true)
    .default_size([960.0, 600.0])
    .min_size([720.0, 440.0])
    .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
    .frame(
        Frame::new()
            .fill(theme.bg_card)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(14, 12))
            .shadow(egui::Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: Color32::from_black_alpha(if theme.mode == ThemeMode::Dark { 140 } else { 52 }),
            }),
    )
    .show(ctx, |ui| {
        let pt = project.pumping_tests.get(active_test_idx);
        let an = pt.and_then(|t| t.analyses.get(active_analysis_idx));
        let u = &project.units;
        let aq_kind = pt.map(|t| t.aquifer_kind).unwrap_or(AquiferKind::Confined);
        let aq_lbl = match aq_kind {
            AquiferKind::Confined => tr(lang, "Confined", "承压含水层"),
            AquiferKind::Unconfined => tr(lang, "Unconfined", "潜水含水层"),
            AquiferKind::LeakyConfined => tr(lang, "Leaky Confined", "越流承压含水层"),
            AquiferKind::FracturedDualPorosity => tr(lang, "Fractured Dual-P", "双重介质裂隙"),
        };
        let lith_disp = lithology_catalog()
            .iter()
            .find(|l| l.name_en == project.metadata.lithology)
            .map(|l| if lang == Lang::Zh { l.name_zh } else { l.name_en })
            .unwrap_or_else(|| project.metadata.lithology.as_str());

        // Toolbar
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if pill_tab(
                ui,
                theme,
                !state.true_distance_scale,
                tr(lang, "Schematic Spacing", "等距工程示意"),
            )
            .clicked()
            {
                state.true_distance_scale = false;
            }
            if pill_tab(
                ui,
                theme,
                state.true_distance_scale,
                tr(lang, "True Distance Scale", "按真实距离比例"),
            )
            .clicked()
            {
                state.true_distance_scale = true;
            }
            accent_checkbox(
                ui,
                theme,
                &mut state.show_annulus,
                tr(lang, "Gravel Pack (rw)", "砾料层 (rw)"),
            );
            accent_checkbox(
                ui,
                theme,
                &mut state.show_dynamic_wl,
                tr(lang, "Dynamic Drawdown Curve", "动态降深水位线"),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let b_m = pt
                    .map(|t| t.aquifer_thickness_m)
                    .or_else(|| project.wells.first().map(|w| w.aquifer_thickness_m))
                    .unwrap_or(20.0);
                if crate::theme::secondary_button(
                    ui,
                    theme,
                    tr(lang, "Copy Schedule", "复制剖面台账"),
                )
                .clicked()
                {
                    let mut out = format!(
                        "{} · {} · b = {} {}\nWell,Role,X({}),Y({}),Elev({}),rc({}),rw({}),ScrTop({}),ScrBot({}),SWL({})\n",
                        aq_lbl,
                        lith_disp,
                        fmt_compact(u.dimensions.from_si(b_m)),
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                        u.dimensions,
                    );
                    for wl in &project.wells {
                        out.push_str(&format!(
                            "{},{:?},{:.2},{:.2},{:.2},{:.3},{:.3},{:.2},{:.2},{:.2}\n",
                            wl.name,
                            wl.role,
                            u.dimensions.from_si(wl.x_m),
                            u.dimensions.from_si(wl.y_m),
                            u.dimensions.from_si(wl.ground_elevation_m),
                            u.dimensions.from_si(wl.casing_radius_m),
                            u.dimensions.from_si(wl.borehole_radius_m),
                            u.dimensions.from_si(wl.screen_top_depth_m),
                            u.dimensions.from_si(wl.screen_bottom_depth_m),
                            u.dimensions.from_si(wl.static_water_depth_m),
                        ));
                    }
                    ui.ctx().copy_text(out);
                }
                ui.label(
                    RichText::new(format!(
                        "{aq_lbl} · {lith_disp} · b = {} {} · {}",
                        fmt_compact(u.dimensions.from_si(b_m)),
                        u.dimensions,
                        if lang == Lang::Zh {
                            format!("共 {} 口井", project.wells.len())
                        } else {
                            format!("{} Wells", project.wells.len())
                        }
                    ))
                    .monospace()
                    .size(11.0)
                    .color(theme.accent),
                );
            });
        });
        ui.add_space(6.0);
        hairline_h(ui, theme.border);
        ui.add_space(6.0);

        // Build ordered well list (sorted by radial distance from pumping well, or x coordinate)
        let pw_opt = pt
            .and_then(|t| project.wells.iter().find(|w| w.id == t.pumping_well_id))
            .or_else(|| project.wells.iter().find(|w| w.role == WellRole::Pumping))
            .or_else(|| project.wells.first());
        let mut ordered: Vec<(f64, &Well)> = project
            .wells
            .iter()
            .map(|wl| {
                let r = pw_opt
                    .map(|pw| wl.radial_distance_to(pw))
                    .unwrap_or(wl.x_m.abs());
                (r, wl)
            })
            .collect();
        ordered.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Canvas
        let tbl_h = (ordered.len() as f32 * 26.0 + 46.0).clamp(118.0, 184.0);
        let canvas_h = (ui.available_height() - tbl_h - 14.0).clamp(240.0, 390.0);
        let canvas_w = ui.available_width().max(400.0);
        let (rect, cresp) = ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), Sense::hover());
        let p = ui.painter_at(rect);
        let is_dark = theme.mode == ThemeMode::Dark;
        p.rect_filled(rect, 2.0, theme.bg_panel);
        p.rect_stroke(rect, 2.0, Stroke::new(1.0, theme.border), StrokeKind::Inside);

        let pad_l = 64.0_f32;
        let pad_r = 28.0_f32;
        let pad_t = 48.0_f32;
        let pad_b = 26.0_f32;
        let plot = Rect::from_min_max(
            Pos2::new(rect.left() + pad_l, rect.top() + pad_t),
            Pos2::new(rect.right() - pad_r, rect.bottom() - pad_b),
        );

        let b_m = pt
            .map(|t| t.aquifer_thickness_m)
            .or_else(|| project.wells.first().map(|w| w.aquifer_thickness_m))
            .unwrap_or(20.0)
            .max(1.0);
        let aq_top_m = pw_opt
            .map(|w| w.aquifer_top_depth_m)
            .unwrap_or(if aq_kind == AquiferKind::Unconfined { 3.0 } else { 10.0 })
            .max(0.5);
        let aq_bot_m = aq_top_m + b_m;
        let max_scr_bot = ordered
            .iter()
            .map(|(_, wl)| wl.screen_bottom_depth_m)
            .fold(aq_bot_m, f64::max);
        let max_depth_m = (max_scr_bot.max(aq_bot_m) * 1.15).max(8.0);
        let depth_to_y = |d_m: f64| -> f32 {
            plot.top() + ((d_m / max_depth_m).clamp(0.0, 1.0) as f32) * plot.height()
        };

        let y_aq_top = depth_to_y(aq_top_m);
        let y_aq_bot = depth_to_y(aq_bot_m);
        let clay_fill = if is_dark {
            Color32::from_rgb(35, 44, 58)
        } else {
            Color32::from_rgb(230, 235, 242)
        };
        let aq_fill = if is_dark {
            Color32::from_rgb(22, 46, 74)
        } else {
            Color32::from_rgb(222, 237, 252)
        };
        let base_fill = if is_dark {
            Color32::from_rgb(28, 36, 48)
        } else {
            Color32::from_rgb(212, 220, 232)
        };

        p.rect_filled(Rect::from_min_max(Pos2::new(plot.left(), plot.top()), Pos2::new(plot.right(), y_aq_top)), 0.0, clay_fill);
        p.rect_filled(Rect::from_min_max(Pos2::new(plot.left(), y_aq_top), Pos2::new(plot.right(), y_aq_bot)), 0.0, aq_fill);
        p.rect_filled(Rect::from_min_max(Pos2::new(plot.left(), y_aq_bot), Pos2::new(plot.right(), plot.bottom())), 0.0, base_fill);

        // Bedrock diagonal hatch
        let mut hx = plot.left() + 6.0;
        let mut h_n = 0usize;
        let h_step = 13.0_f32.max(plot.width() / 256.0);
        while hx < plot.right() - 4.0 && h_n < 256 {
            p.line_segment(
                [Pos2::new(hx, y_aq_bot), Pos2::new(hx - 10.0, (y_aq_bot + 16.0).min(plot.bottom()))],
                Stroke::new(0.9, theme.text_muted.linear_multiply(0.45)),
            );
            hx += h_step;
            h_n += 1;
        }
        // Ground & stratum lines
        for &yl in &[plot.top(), y_aq_top, y_aq_bot] {
            p.line_segment(
                [Pos2::new(plot.left(), yl), Pos2::new(plot.right(), yl)],
                Stroke::new(1.0, theme.axis_spine.linear_multiply(0.7)),
            );
        }

        // Left depth ruler axis
        let n_ticks = 5;
        let d_step = {
            let raw = max_depth_m / (n_ticks as f64);
            let mag = 10.0_f64.powf(raw.log10().floor());
            let f = raw / mag;
            (if f < 1.5 { 1.0 } else if f < 3.5 { 2.0 } else if f < 7.5 { 5.0 } else { 10.0 }) * mag
        };
        let mut dk = 0.0_f64;
        let mut tick_count = 0usize;
        if d_step.is_finite() && d_step > 1e-9 && max_depth_m.is_finite() {
            while dk <= max_depth_m + 1e-6 && tick_count < 64 {
                let sy = depth_to_y(dk);
                p.line_segment(
                    [Pos2::new(plot.left(), sy), Pos2::new(plot.right(), sy)],
                    Stroke::new(0.6, theme.grid_major.linear_multiply(0.6)),
                );
                p.line_segment(
                    [Pos2::new(plot.left() - 5.0, sy), Pos2::new(plot.left(), sy)],
                    Stroke::new(1.0, theme.axis_spine),
                );
                p.text(
                    Pos2::new(plot.left() - 8.0, sy),
                    Align2::RIGHT_CENTER,
                    format!("{} {}", fmt_compact(u.dimensions.from_si(dk)), u.dimensions),
                    FontId::monospace(9.5),
                    theme.text_muted,
                );
                dk += d_step;
                tick_count += 1;
            }
        }
        p.rect_stroke(plot, 0.0, Stroke::new(1.1, theme.axis_spine), StrokeKind::Inside);

        // Compute horizontal well X coordinates
        let max_r = ordered.last().map(|(r, _)| *r).unwrap_or(100.0).max(10.0);
        let well_xs: Vec<f32> = ordered
            .iter()
            .enumerate()
            .map(|(i, (r, _))| {
                if state.true_distance_scale {
                    let fx = (*r / (max_r * 1.18)).clamp(0.0, 1.0) as f32;
                    plot.left() + 68.0 + fx * (plot.width() - 110.0).max(80.0)
                } else {
                    let n = ordered.len().max(1);
                    let fx = if n == 1 { 0.5 } else { (i as f32) / ((n - 1) as f32) };
                    plot.left() + 100.0 + fx * (plot.width() - 180.0).max(80.0)
                }
            })
            .collect();

        // Static water table line
        let static_d_m = pw_opt.map(|w| w.static_water_depth_m).unwrap_or(5.0);
        let y_static = depth_to_y(static_d_m);
        draw_dashed_polyline(
            &p,
            &[Pos2::new(plot.left(), y_static), Pos2::new(plot.right(), y_static)],
            Stroke::new(1.2, theme.accent.linear_multiply(0.65)),
        );
        p.text(
            Pos2::new(plot.left() + 6.0, y_static - 3.0),
            Align2::LEFT_BOTTOM,
            format!("SWL {} {}", fmt_compact(u.dimensions.from_si(static_d_m)), u.dimensions),
            FontId::monospace(9.2),
            theme.accent,
        );

        // Compute dynamic drawdowns per well & optional curve
        let schedules = pt.map(|t| t.pumping_schedules(&project.wells)).unwrap_or_default();
        let b_leak = if pt.is_some_and(|t| t.aquifer_kind == AquiferKind::LeakyConfined) {
            an.map(|a| a.params.leakage_b_m)
        } else {
            None
        };
        let well_drawdowns: Vec<f64> = ordered
            .iter()
            .map(|(_, wl)| {
                if let (Some(t), Some(a)) = (pt, an) {
                    let dx = if Some(wl.id.as_str()) == pw_opt.map(|p| p.id.as_str()) {
                        wl.borehole_radius_m.max(0.1)
                    } else {
                        0.0
                    };
                    superpose_drawdown(
                        &schedules,
                        &project.boundaries,
                        a.params.transmissivity_m2s,
                        a.params.storativity,
                        b_leak,
                        wl.x_m + dx,
                        wl.y_m,
                        t.pumping_duration_s.max(60.0),
                    )
                    .max(0.0)
                } else {
                    0.0
                }
            })
            .collect();

        if state.show_dynamic_wl && well_drawdowns.iter().any(|&s| s > 1e-4) && !well_xs.is_empty() {
            let mut dpts = Vec::new();
            let pw_x = well_xs[0];
            let max_vis_d = (max_depth_m - static_d_m - 1.0).max(2.0);
            let px_span = if state.true_distance_scale {
                (plot.width() - 110.0).max(80.0)
            } else {
                (well_xs.last().copied().unwrap_or(pw_x + 100.0) - pw_x).max(60.0)
            };
            for i in 0..=80 {
                let fx = (i as f32) / 80.0;
                let sx = plot.left() + fx * plot.width();
                // Anchor radial drawdown origin r=0 directly at pumping well PW-1 screen X (true SWL + s)!
                let dx_px = (sx - pw_x).abs();
                let r_samp = (dx_px / px_span) as f64 * if state.true_distance_scale { max_r * 1.18 } else { max_r };
                let s_val = if let (Some(t), Some(a), Some(pw)) = (pt, an, pw_opt) {
                    let r_eff = r_samp.max(pw.borehole_radius_m.max(0.1));
                    superpose_drawdown(
                        &schedules,
                        &project.boundaries,
                        a.params.transmissivity_m2s,
                        a.params.storativity,
                        b_leak,
                        pw.x_m + r_eff,
                        pw.y_m,
                        t.pumping_duration_s.max(60.0),
                    )
                    .max(0.0)
                } else {
                    0.0
                };
                let yd = depth_to_y((static_d_m + s_val.min(max_vis_d)).clamp(0.0, max_depth_m));
                dpts.push(Pos2::new(sx, yd));
            }
            p.add(egui::Shape::line(dpts, Stroke::new(1.9, theme.accent)));
        }

        // Layer labels on left (strictly inside halo pills left of PW-1, zero casing collision!)
        let top_lbl = match aq_kind {
            AquiferKind::Confined => tr(lang, "Confining Clay", "隔水顶板"),
            AquiferKind::LeakyConfined => tr(lang, "Leaky Aquitard", "弱透水越流层"),
            AquiferKind::Unconfined => tr(lang, "Vadose Zone", "包气带"),
            AquiferKind::FracturedDualPorosity => tr(lang, "Caprock", "致密盖层"),
        };
        let draw_modal_tag = |pos: Pos2, align: Align2, txt: String, font: FontId, fg: Color32, bg: Color32| {
            let g = p.layout_no_wrap(txt, font, fg);
            let r = align.anchor_size(pos, g.size()).expand2(Vec2::new(4.0, 1.5));
            p.rect_filled(r, 2.0, bg);
            p.galley(align.anchor_size(pos, g.size()).min, g, fg);
        };
        draw_modal_tag(
            Pos2::new(plot.left() + 14.0, (y_aq_top - 7.0).max(plot.top() + 14.0)),
            Align2::LEFT_BOTTOM,
            top_lbl.to_owned(),
            FontId::proportional(10.0),
            theme.text_muted,
            clay_fill,
        );
        draw_modal_tag(
            Pos2::new(plot.left() + 14.0, 0.5 * (y_aq_top + y_aq_bot)),
            Align2::LEFT_CENTER,
            format!("{aq_lbl}\n({lith_disp})"),
            FontId::proportional(10.0),
            theme.text_primary,
            aq_fill,
        );
        draw_modal_tag(
            Pos2::new(plot.left() + 8.0, y_aq_bot + 12.0),
            Align2::LEFT_CENTER,
            tr(lang, "Impermeable Bedrock", "不透水基岩").to_owned(),
            FontId::proportional(9.5),
            theme.text_muted,
            base_fill,
        );

        // Draw every well with gravel-pack annulus, solid casing, exact-depth screen slots & hover tooltip
        let hover_pos = cresp.hover_pos();
        let mut hovered_well: Option<(f64, &Well, f64)> = None;
        for ((r_m, wl), (&wx, &sd_m)) in ordered.iter().zip(well_xs.iter().zip(well_drawdowns.iter())) {
            let is_pw = wl.role == WellRole::Pumping;
            let half_w = if is_pw { 8.5 } else { 5.8 };
            let ann_w = half_w + 4.5;
            let y_top = plot.top() - 12.0;
            let y_scr_t = depth_to_y(wl.screen_top_depth_m);
            let y_scr_b = depth_to_y(wl.screen_bottom_depth_m).max(y_scr_t + 8.0);

            if state.show_annulus {
                let ann_r = Rect::from_min_max(Pos2::new(wx - ann_w, plot.top()), Pos2::new(wx + ann_w, y_scr_b));
                p.rect_filled(
                    ann_r,
                    0.0,
                    if is_dark {
                        Color32::from_rgba_unmultiplied(148, 163, 184, 88)
                    } else {
                        Color32::from_rgba_unmultiplied(100, 116, 139, 78)
                    },
                );
                let dot_col = if is_dark {
                    Color32::from_rgba_unmultiplied(226, 232, 240, 110)
                } else {
                    Color32::from_rgba_unmultiplied(71, 85, 105, 115)
                };
                let mut gy = plot.top() + 4.0;
                let mut row_i = 0u32;
                let g_step = 6.0_f32.max((y_scr_b - plot.top()) / 512.0);
                while gy < y_scr_b - 2.0 && row_i < 512 {
                    let dx = if row_i % 2 == 0 { 1.8 } else { 3.0 };
                    p.circle_filled(Pos2::new(wx - half_w - dx, gy), 0.9, dot_col);
                    p.circle_filled(Pos2::new(wx + half_w + dx, gy), 0.9, dot_col);
                    gy += g_step;
                    row_i += 1;
                }
            }
            let wrect = Rect::from_min_max(Pos2::new(wx - half_w, y_top), Pos2::new(wx + half_w, y_scr_b));
            p.rect_filled(wrect, 0.0, theme.bg_card);
            let is_hov = hover_pos.is_some_and(|hp| wrect.expand(8.0).contains(hp));
            if is_hov {
                hovered_well = Some((*r_m, wl, sd_m));
            }
            p.rect_stroke(
                wrect,
                0.0,
                Stroke::new(
                    if is_hov { 1.8 } else { 1.3 },
                    if is_hov { theme.accent } else { theme.axis_spine },
                ),
                StrokeKind::Inside,
            );
            // Screen slots
            let mut sy = y_scr_t + 3.0;
            let mut s_n = 0usize;
            let s_step = 4.5_f32.max((y_scr_b - y_scr_t) / 512.0);
            while sy < y_scr_b - 2.0 && s_n < 512 {
                p.line_segment(
                    [Pos2::new(wx - half_w + 1.0, sy), Pos2::new(wx + half_w - 1.0, sy)],
                    Stroke::new(1.2, theme.accent),
                );
                sy += s_step;
                s_n += 1;
            }
            // Well label & distance above ground
            let short = wl.name.split(" (").next().unwrap_or(&wl.name);
            p.text(
                Pos2::new(wx, y_top - 4.0),
                Align2::CENTER_BOTTOM,
                short,
                FontId::monospace(10.0),
                if is_pw || is_hov { theme.accent } else { theme.text_primary },
            );
            p.text(
                Pos2::new(wx, y_top - 16.0),
                Align2::CENTER_BOTTOM,
                if is_pw {
                    tr(lang, "PW (r=0)", "抽水井").to_owned()
                } else {
                    format!(
                        "{} · r={:.1} {}",
                        tr(lang, "Obs.", "观测井"),
                        u.dimensions.from_si(*r_m),
                        u.dimensions
                    )
                },
                FontId::monospace(8.8),
                theme.text_muted,
            );
            if state.show_dynamic_wl && sd_m > 1e-4 {
                let stxt = format!("s={:.2} {}", u.drawdown.from_si(sd_m), u.drawdown);
                let sg = p.layout_no_wrap(stxt, FontId::monospace(8.8), theme.accent);
                let srect = Rect::from_center_size(Pos2::new(wx, y_scr_b + 12.0), sg.size() + Vec2::new(8.0, 3.0));
                p.rect_filled(srect, 2.5, theme.bg_card);
                p.rect_stroke(srect, 2.5, Stroke::new(0.8, theme.border), StrokeKind::Inside);
                p.galley(Pos2::new(srect.center().x - 0.5 * sg.size().x, srect.center().y - 0.5 * sg.size().y), sg, theme.accent);
            }
        }

        if let Some((rm, wl, sd)) = hovered_well {
            let role_s = match wl.role {
                WellRole::Pumping => tr(lang, "Pumping", "抽水井"),
                WellRole::Observation => tr(lang, "Observation", "观测井"),
                WellRole::Piezometer => tr(lang, "Piezometer", "测压管"),
                WellRole::SlugWell => tr(lang, "Slug Well", "微水井"),
                WellRole::PackerBorehole => tr(lang, "Packer Borehole", "压水钻孔"),
            };
            let tip = format!(
                "{} ({role_s})\nr = {} {}  |  ({:.1}, {:.1}) {}\nElev = {} {}  |  rc={} / rw={} {}\nScreen: {}–{} {}\nSWL = {} {}  |  Dynamic s = {} {}",
                wl.name,
                fmt_compact(u.dimensions.from_si(rm)), u.dimensions,
                u.dimensions.from_si(wl.x_m), u.dimensions.from_si(wl.y_m), u.dimensions,
                fmt_compact(u.dimensions.from_si(wl.ground_elevation_m)), u.dimensions,
                fmt_compact(u.dimensions.from_si(wl.casing_radius_m)),
                fmt_compact(u.dimensions.from_si(wl.borehole_radius_m)), u.dimensions,
                fmt_compact(u.dimensions.from_si(wl.screen_top_depth_m)),
                fmt_compact(u.dimensions.from_si(wl.screen_bottom_depth_m)), u.dimensions,
                fmt_compact(u.dimensions.from_si(wl.static_water_depth_m)), u.dimensions,
                fmt_compact(u.drawdown.from_si(sd)), u.drawdown,
            );
            cresp.on_hover_text(tip);
        }

        ui.add_space(6.0);
        // Bottom Well Borehole Schedule table (8px right margin so s(m) never kisses edge)
        ScrollArea::vertical()
            .id_salt("cross_sec_modal_tbl")
            .scroll_bar_visibility(if ordered.len() > 4 {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            } else {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            })
            .max_height(tbl_h)
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin {
                        left: 6,
                        right: 16,
                        top: 2,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                let cw = ((ui.available_width() - 48.0) / 8.0).max(52.0);
                Grid::new("cross_sec_wells_grid")
                    .striped(true)
                    .num_columns(8)
                    .min_col_width(cw)
                    .spacing([6.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            tr(lang, "Well", "井号").to_owned(),
                            tr(lang, "Role", "类型").to_owned(),
                            format!("r ({})", u.dimensions),
                            format!("{} ({})", tr(lang, "Elev", "标高"), u.dimensions),
                            format!("rc / rw ({})", u.dimensions),
                            format!("{} ({})", tr(lang, "Screen", "滤水管段"), u.dimensions),
                            format!("{} ({})", tr(lang, "SWL", "静水位"), u.dimensions),
                            format!("s ({})", u.drawdown),
                        ] {
                            ui.label(RichText::new(h).size(10.6).strong());
                        }
                        ui.end_row();
                        for ((r_m, wl), &sd_m) in ordered.iter().zip(well_drawdowns.iter()) {
                            let role_s = match wl.role {
                                WellRole::Pumping => tr(lang, "Pumping", "抽水井"),
                                WellRole::Observation => tr(lang, "Observation", "观测井"),
                                WellRole::Piezometer => tr(lang, "Piezometer", "测压管"),
                                WellRole::SlugWell => tr(lang, "Slug Well", "微水井"),
                                WellRole::PackerBorehole => tr(lang, "Borehole", "压水孔"),
                            };
                            ui.label(RichText::new(&wl.name).size(10.8).strong());
                            ui.label(RichText::new(role_s).size(10.8));
                            for val in [
                                format!("{:.1}", u.dimensions.from_si(*r_m)),
                                format!("{:.1}", u.dimensions.from_si(wl.ground_elevation_m)),
                                format!(
                                    "{:.3} / {:.3}",
                                    u.dimensions.from_si(wl.casing_radius_m),
                                    u.dimensions.from_si(wl.borehole_radius_m)
                                ),
                                format!(
                                    "{:.1}–{:.1}",
                                    u.dimensions.from_si(wl.screen_top_depth_m),
                                    u.dimensions.from_si(wl.screen_bottom_depth_m)
                                ),
                                format!("{:.1}", u.dimensions.from_si(wl.static_water_depth_m)),
                                if sd_m > 1e-4 {
                                    format!("{:.2}", u.drawdown.from_si(sd_m))
                                } else {
                                    "—".to_owned()
                                },
                            ] {
                                ui.label(RichText::new(val).monospace().size(10.6));
                            }
                            ui.end_row();
                        }
                    });
                    });
            });
    });

    state.open = is_open;
}

fn draw_dashed_polyline(painter: &Painter, pts: &[Pos2], stroke: Stroke) {
    for seg in pts.windows(2) {
        let dir = seg[1] - seg[0];
        let len = dir.length();
        if !len.is_finite() || len < 0.5 {
            continue;
        }
        let u = dir / len;
        let step = 8.0_f32.max(len / 400.0);
        let mut t = 0.0;
        let mut n = 0usize;
        while t < len && n < 400 {
            let t1 = (t + 4.5_f32.min(step)).min(len);
            painter.line_segment([seg[0] + u * t, seg[0] + u * t1], stroke);
            t += step;
            n += 1;
        }
    }
}

/// Multi-well color-coded Residual Stem Plot (`Residuals Δs vs log t`) with 4-sided frame & log-time X ticks.
pub fn render_residual_stem_plot(
    ui: &mut Ui,
    theme: &ThemeTokens,
    rows: &[ResidualPointRow],
    units: &UnitConfig,
    lang: Lang,
    height: f32,
) {
    let w = ui.available_width().max(140.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(120.0)), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, theme.bg_card);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, theme.border), StrokeKind::Inside);

    p.text(
        Pos2::new(rect.left() + 58.0, rect.top() + 5.0),
        Align2::LEFT_TOP,
        format!(
            "{} Δs ({}) vs log₁₀ t ({})",
            tr(lang, "Residuals", "残差杆状图"),
            units.drawdown,
            units.time
        ),
        FontId::proportional(11.0),
        theme.text_primary,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 58.0, rect.top() + 20.0),
        Pos2::new(rect.right() - 12.0, rect.bottom() - 28.0),
    );
    if plot.width() < 24.0 || plot.height() < 24.0 {
        return;
    }

    p.rect_filled(plot, 0.0, theme.bg_row_alt);
    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0, theme.axis_spine.linear_multiply(0.8)),
        StrokeKind::Inside,
    );
    let y_zero = plot.center().y;
    p.line_segment(
        [Pos2::new(plot.left(), y_zero), Pos2::new(plot.right(), y_zero)],
        Stroke::new(1.0, theme.axis_spine.linear_multiply(0.65)),
    );

    if rows.is_empty() {
        return;
    }

    let mut raw_max = 1e-6_f64;
    let mut lt_min = f64::INFINITY;
    let mut lt_max = f64::NEG_INFINITY;
    let mut unique_wells: Vec<&str> = Vec::new();
    for r in rows {
        if !unique_wells.contains(&r.well_id.as_str()) {
            unique_wells.push(&r.well_id);
        }
        let rd = units.drawdown.from_si(r.residual_m).abs();
        if r.is_active && rd > raw_max {
            raw_max = rd;
        }
        let lt = units.time.from_si(r.time_s).max(1e-9).log10();
        lt_min = lt_min.min(lt);
        lt_max = lt_max.max(lt);
    }
    // Round symmetric Y limit up to a clean nice engineering bound (e.g. 0.01 instead of 9.08e-3)
    let target = raw_max * 1.12;
    let mag = 10.0_f64.powf(target.log10().floor());
    let norm = target / mag;
    let nice_mult = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    let max_abs = nice_mult * mag;
    lt_min = lt_min.floor();
    lt_max = lt_max.ceil().max(lt_min + 1.0);

    let fmt_res_tick = |val: f64| -> String {
        if max_abs >= 0.099 {
            format!("{val:.2}")
        } else if max_abs >= 0.0099 {
            format!("{val:.3}")
        } else if max_abs >= 0.00099 {
            format!("{val:.4}")
        } else {
            format!("{val:.1e}")
        }
    };

    for (val, y) in [
        (max_abs, plot.top() + 7.0),
        (0.0, y_zero),
        (-max_abs, plot.bottom() - 9.0),
    ] {
        p.text(
            Pos2::new(plot.left() - 5.0, y),
            Align2::RIGHT_CENTER,
            fmt_res_tick(val),
            FontId::monospace(9.0),
            theme.text_muted,
        );
    }

    // X-axis integer decade ticks with crisp raised superscripts
    let k0 = lt_min as i32;
    let k1 = lt_max as i32;
    for k in k0..=k1 {
        let fx = (((k as f64) - lt_min) / (lt_max - lt_min)).clamp(0.0, 1.0) as f32;
        let sx = plot.left() + fx * plot.width();
        p.line_segment(
            [Pos2::new(sx, plot.top()), Pos2::new(sx, plot.bottom())],
            Stroke::new(0.75, theme.grid_major),
        );
        p.line_segment(
            [Pos2::new(sx, plot.bottom()), Pos2::new(sx, plot.bottom() - 3.5)],
            Stroke::new(1.0, theme.axis_spine),
        );
        let bg = p.layout_no_wrap("10".to_owned(), FontId::monospace(8.8), theme.text_muted);
        let eg = p.layout_no_wrap(k.to_string(), FontId::monospace(7.0), theme.text_muted);
        let tw = bg.size().x + eg.size().x + 0.5;
        let x0 = sx - 0.5 * tw;
        let y0 = plot.bottom() + 6.0;
        p.galley(Pos2::new(x0, y0), bg.clone(), theme.text_muted);
        p.galley(Pos2::new(x0 + bg.size().x + 0.5, y0 - 3.0), eg, theme.text_muted);
    }

    // Inline color legend for multi-well residuals at top-right of plot header
    let mut lx_leg = rect.right() - 12.0;
    for (wi, w_id) in unique_wells.iter().enumerate().take(4).rev() {
        let short_w = rows
            .iter()
            .find(|r| r.well_id == *w_id)
            .map(|r| r.well_name.split(" (").next().unwrap_or(&r.well_name))
            .unwrap_or(*w_id);
        let lfont = FontId::proportional(9.2);
        let tw = p
            .layout_no_wrap(short_w.to_owned(), lfont.clone(), theme.text_muted)
            .size()
            .x;
        lx_leg -= tw;
        p.text(
            Pos2::new(lx_leg, rect.top() + 11.5),
            Align2::LEFT_CENTER,
            short_w,
            lfont,
            theme.text_muted,
        );
        lx_leg -= 6.5;
        let dot_c = theme.series_palette[wi % theme.series_palette.len()];
        p.circle_filled(Pos2::new(lx_leg, rect.top() + 11.5), 2.8, dot_c);
        lx_leg -= 9.0;
    }

    // Well-colored stems + slight horizontal offset per well so coincident timestamps never form a ladder
    let n_w = unique_wells.len().max(1);
    for r in rows {
        let w_idx = unique_wells
            .iter()
            .position(|w| *w == r.well_id)
            .unwrap_or(0);
        let lt = units.time.from_si(r.time_s).max(1e-9).log10();
        let fx = ((lt - lt_min) / (lt_max - lt_min)).clamp(0.0, 1.0) as f32;
        let jitter = if n_w > 1 {
            ((w_idx as f32) - 0.5 * ((n_w - 1) as f32)) * 2.4
        } else {
            0.0
        };
        let x = (plot.left() + 6.0 + fx * (plot.width() - 12.0) + jitter)
            .clamp(plot.left() + 3.0, plot.right() - 3.0);
        let rd = units.drawdown.from_si(r.residual_m);
        let fy = (rd / max_abs).clamp(-1.0, 1.0) as f32;
        let y = y_zero - fy * (plot.height() * 0.43);

        let base_col = theme.series_palette[w_idx % theme.series_palette.len()];
        let col = if !r.is_active || !r.in_window {
            theme.text_muted.linear_multiply(0.35)
        } else {
            base_col
        };
        p.line_segment(
            [Pos2::new(x, y_zero), Pos2::new(x, y)],
            Stroke::new(1.15, col.linear_multiply(0.8)),
        );
        p.circle_filled(Pos2::new(x, y), 2.5, col);
    }
}

/// Renders the classic Houlsby (1976) 5-stage Lugeon (LU) vertical bar diagnostic chart
/// with pressure-phase color coding and representative LU dashed baseline.
pub fn render_lugeon_lu_bar_chart(
    ui: &mut Ui,
    theme: &ThemeTokens,
    res: &aquifer_math::lugeon::LugeonAnalysisResult,
    lang: Lang,
    height: f32,
) {
    let w = ui.available_width().max(180.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(180.0)), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, theme.bg_card);
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, theme.border), StrokeKind::Inside);

    p.text(
        Pos2::new(rect.left() + 44.0, rect.top() + 7.0),
        Align2::LEFT_TOP,
        tr(
            lang,
            "Houlsby 5-Stage LU Profile",
            "Houlsby 五阶段吕荣值柱状诊断图",
        ),
        FontId::proportional(11.8),
        theme.text_primary,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 44.0, rect.top() + 28.0),
        Pos2::new(rect.right() - 14.0, rect.bottom() - 34.0),
    );
    if plot.width() < 40.0 || plot.height() < 40.0 || res.stages.is_empty() {
        return;
    }

    let raw_max = res
        .stages
        .iter()
        .map(|s| s.lugeon_lu)
        .fold(res.representative_lu, f64::max)
        .max(1.0);
    let target = raw_max * 1.24;
    let mag = 10.0_f64.powf(target.log10().floor());
    let norm = target / mag;
    let nice_max = (if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 3.0 {
        3.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    }) * mag;

    // Horizontal grid + Y ticks (0, mid, max)
    for frac in [0.0_f64, 0.5, 1.0] {
        let y = plot.bottom() - (frac as f32) * plot.height();
        if frac > 0.0 && frac < 1.0 {
            p.line_segment(
                [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                Stroke::new(0.75, theme.grid_major),
            );
        }
        let v = nice_max * frac;
        let lbl = if nice_max >= 20.0 {
            format!("{v:.0}")
        } else {
            format!("{v:.1}")
        };
        p.text(
            Pos2::new(plot.left() - 5.0, y),
            Align2::RIGHT_CENTER,
            lbl,
            FontId::monospace(9.4),
            theme.text_muted,
        );
    }

    p.rect_stroke(
        plot,
        0.0,
        Stroke::new(1.0, theme.axis_spine),
        StrokeKind::Inside,
    );

    let peak_idx = res
        .stages
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.effective_pressure_mpa.total_cmp(&b.1.effective_pressure_mpa))
        .map(|(i, _)| i)
        .unwrap_or(0);

    // Representative LU dashed horizontal baseline (drawn BEHIND bar value pills)
    let rep_f = (res.representative_lu / nice_max).clamp(0.0, 1.0) as f32;
    let rep_y = plot.bottom() - rep_f * plot.height();
    let dash_col = Stroke::new(1.2, theme.danger.linear_multiply(0.85));
    let mut x = plot.left() + 2.0;
    while x < plot.right() - 4.0 {
        let x2 = (x + 5.0).min(plot.right());
        p.line_segment([Pos2::new(x, rep_y), Pos2::new(x2, rep_y)], dash_col);
        x += 9.0;
    }

    let n = res.stages.len().max(1);
    let slot_w = plot.width() / (n as f32);
    let bar_w = (slot_w * 0.56).clamp(14.0, 48.0);
    for (i, sr) in res.stages.iter().enumerate() {
        let cx = plot.left() + (i as f32 + 0.5) * slot_w;
        let frac = (sr.lugeon_lu / nice_max).clamp(0.0, 1.0) as f32;
        let bh = frac * plot.height();
        let bar_r = Rect::from_min_max(
            Pos2::new(cx - 0.5 * bar_w, plot.bottom() - bh),
            Pos2::new(cx + 0.5 * bar_w, plot.bottom()),
        );
        let fill = if i == peak_idx && n >= 3 {
            theme.warning
        } else if i > peak_idx && n >= 3 {
            theme.success
        } else {
            theme.series_palette[0]
        };
        p.rect_filled(bar_r, CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, fill.linear_multiply(0.88));
        let vg = p.layout_no_wrap(format!("{:.1}", sr.lugeon_lu), FontId::monospace(9.4), theme.text_primary);
        let v_center = Pos2::new(cx, (bar_r.top() - 3.0 - 0.5 * vg.size().y).max(plot.top() + 8.0));
        let v_pill = Rect::from_center_size(v_center, vg.size() + Vec2::new(5.0, 1.5));
        p.rect_filled(v_pill, 2.0, Color32::from_rgba_unmultiplied(theme.bg_card.r(), theme.bg_card.g(), theme.bg_card.b(), 238));
        p.galley(v_center - 0.5 * vg.size(), vg, theme.text_primary);
        p.text(
            Pos2::new(cx, plot.bottom() + 4.0),
            Align2::CENTER_TOP,
            format!("S{}", sr.stage_index),
            FontId::proportional(9.8),
            theme.text_primary,
        );
        p.text(
            Pos2::new(cx, plot.bottom() + 17.0),
            Align2::CENTER_TOP,
            format!("{:.2}MPa", sr.effective_pressure_mpa),
            FontId::monospace(8.4),
            theme.text_muted,
        );
    }

    // Place Rep badge cleanly in chart header row (zero overlap with S1..S5 labels!)
    let rep_lbl = format!("-- Rep = {:.2} LU", res.representative_lu);
    let rg = p.layout_no_wrap(rep_lbl, FontId::monospace(8.8), theme.danger);
    let badge_r = Rect::from_min_size(
        Pos2::new(rect.right() - rg.size().x - 18.0, rect.top() + 5.5),
        rg.size() + Vec2::new(8.0, 3.0),
    );
    p.rect_filled(badge_r, 2.0, Color32::from_rgba_unmultiplied(theme.bg_card.r(), theme.bg_card.g(), theme.bg_card.b(), 242));
    p.rect_stroke(badge_r, 2.0, Stroke::new(0.7, theme.danger.linear_multiply(0.45)), StrokeKind::Inside);
    p.galley(Pos2::new(badge_r.left() + 4.0, badge_r.top() + 1.5), rg, theme.danger);
}
