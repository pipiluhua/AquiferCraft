#![forbid(unsafe_code)]

use aquifer_math::pumping::{LinearBoundary2D, PumpingWellSchedule, superpose_drawdown};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrawdownGrid {
    pub x_min_m: f64,
    pub x_max_m: f64,
    pub y_min_m: f64,
    pub y_max_m: f64,
    pub nx: usize,
    pub ny: usize,
    /// Row-major `ny * nx` values of drawdown s (m).
    pub drawdowns_m: Vec<f64>,
    pub min_s_m: f64,
    pub max_s_m: f64,
}

impl DrawdownGrid {
    pub fn dx(&self) -> f64 {
        if self.nx <= 1 { 1.0 } else { (self.x_max_m - self.x_min_m) / ((self.nx - 1) as f64) }
    }

    pub fn dy(&self) -> f64 {
        if self.ny <= 1 { 1.0 } else { (self.y_max_m - self.y_min_m) / ((self.ny - 1) as f64) }
    }

    pub fn value_at(&self, ix: usize, iy: usize) -> f64 {
        self.drawdowns_m[iy * self.nx + ix]
    }

    pub fn sample_bilinear(&self, x_m: f64, y_m: f64) -> Option<f64> {
        if self.nx < 2 || self.ny < 2 {
            return None;
        }
        let fx = (x_m - self.x_min_m) / self.dx();
        let fy = (y_m - self.y_min_m) / self.dy();
        if fx < 0.0 || fy < 0.0 || fx > (self.nx - 1) as f64 || fy > (self.ny - 1) as f64 {
            return None;
        }
        let ix0 = (fx.floor() as usize).min(self.nx - 2);
        let iy0 = (fy.floor() as usize).min(self.ny - 2);
        let tx = fx - (ix0 as f64);
        let ty = fy - (iy0 as f64);
        let v00 = self.value_at(ix0, iy0);
        let v10 = self.value_at(ix0 + 1, iy0);
        let v01 = self.value_at(ix0, iy0 + 1);
        let v11 = self.value_at(ix0 + 1, iy0 + 1);
        let a = v00 + tx * (v10 - v00);
        let b = v01 + tx * (v11 - v01);
        Some(a + ty * (b - a))
    }

    /// Approximate gradient of drawdown (ds/dx, ds/dy) -> head gradient dh/dx = -ds/dx, so flow direction is (-dh/dx, -dh/dy) = (ds/dx, ds/dy)!
    pub fn drawdown_gradient(&self, x_m: f64, y_m: f64) -> Option<(f64, f64)> {
        let eps = 0.25 * self.dx().min(self.dy()).max(1e-3);
        let sx1 = self.sample_bilinear(x_m + eps, y_m)?;
        let sx0 = self.sample_bilinear(x_m - eps, y_m)?;
        let sy1 = self.sample_bilinear(x_m, y_m + eps)?;
        let sy0 = self.sample_bilinear(x_m, y_m - eps)?;
        Some(((sx1 - sx0) / (2.0 * eps), (sy1 - sy0) / (2.0 * eps)))
    }
}

/// Evaluate a 2D spatial drawdown grid at elapsed time `t_eval_s`.
pub fn evaluate_drawdown_grid(
    wells: &[PumpingWellSchedule],
    boundaries: &[LinearBoundary2D],
    t_m2s: f64,
    s_stor: f64,
    b_leak_m: Option<f64>,
    bounds: (f64, f64, f64, f64),
    nx: usize,
    ny: usize,
    t_eval_s: f64,
) -> DrawdownGrid {
    let (x_min_m, x_max_m, y_min_m, y_max_m) = bounds;
    let nx = nx.max(4);
    let ny = ny.max(4);
    let dx = (x_max_m - x_min_m) / ((nx - 1) as f64);
    let dy = (y_max_m - y_min_m) / ((ny - 1) as f64);

    let mut drawdowns_m = Vec::with_capacity(nx * ny);
    let mut min_s_m = f64::INFINITY;
    let mut max_s_m = f64::NEG_INFINITY;

    for iy in 0..ny {
        let y = y_min_m + (iy as f64) * dy;
        for ix in 0..nx {
            let x = x_min_m + (ix as f64) * dx;
            let s = superpose_drawdown(wells, boundaries, t_m2s, s_stor, b_leak_m, x, y, t_eval_s);
            let s_clean = if s.is_finite() { s.max(0.0) } else { 0.0 };
            min_s_m = min_s_m.min(s_clean);
            max_s_m = max_s_m.max(s_clean);
            drawdowns_m.push(s_clean);
        }
    }
    if !min_s_m.is_finite() {
        min_s_m = 0.0;
        max_s_m = 0.0;
    }

    DrawdownGrid {
        x_min_m,
        x_max_m,
        y_min_m,
        y_max_m,
        nx,
        ny,
        drawdowns_m,
        min_s_m,
        max_s_m,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContourSegment {
    pub level: f64,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// Extract Marching Squares isoline segments for the specified `levels`.
pub fn extract_contour_segments(grid: &DrawdownGrid, levels: &[f64]) -> Vec<ContourSegment> {
    let mut segments = Vec::new();
    if grid.nx < 2 || grid.ny < 2 {
        return segments;
    }
    let dx = grid.dx();
    let dy = grid.dy();

    let interp = |p1: (f64, f64), p2: (f64, f64), v1: f64, v2: f64, lvl: f64| -> (f64, f64) {
        let dv = v2 - v1;
        let t = if dv.abs() < 1e-18 { 0.5 } else { ((lvl - v1) / dv).clamp(0.0, 1.0) };
        (p1.0 + t * (p2.0 - p1.0), p1.1 + t * (p2.1 - p1.1))
    };

    for &lvl in levels {
        for iy in 0..(grid.ny - 1) {
            let y0 = grid.y_min_m + (iy as f64) * dy;
            let y1 = y0 + dy;
            for ix in 0..(grid.nx - 1) {
                let x0 = grid.x_min_m + (ix as f64) * dx;
                let x1 = x0 + dx;
                let v_bl = grid.value_at(ix, iy);
                let v_br = grid.value_at(ix + 1, iy);
                let v_tr = grid.value_at(ix + 1, iy + 1);
                let v_tl = grid.value_at(ix, iy + 1);

                let mask = ((v_bl >= lvl) as u8)
                    | (((v_br >= lvl) as u8) << 1)
                    | (((v_tr >= lvl) as u8) << 2)
                    | (((v_tl >= lvl) as u8) << 3);
                if mask == 0 || mask == 15 {
                    continue;
                }

                // Edges: 0=bottom(bl-br), 1=right(br-tr), 2=top(tl-tr), 3=left(bl-tl)
                let edge_pt = |e: u8| -> (f64, f64) {
                    match e {
                        0 => interp((x0, y0), (x1, y0), v_bl, v_br, lvl),
                        1 => interp((x1, y0), (x1, y1), v_br, v_tr, lvl),
                        2 => interp((x0, y1), (x1, y1), v_tl, v_tr, lvl),
                        _ => interp((x0, y0), (x0, y1), v_bl, v_tl, lvl),
                    }
                };

                let pairs: &[(u8, u8)] = match mask {
                    1 | 14 => &[(3, 0)],
                    2 | 13 => &[(0, 1)],
                    3 | 12 => &[(3, 1)],
                    4 | 11 => &[(1, 2)],
                    5 => &[(3, 2), (0, 1)],
                    6 | 9 => &[(0, 2)],
                    7 | 8 => &[(3, 2)],
                    10 => &[(3, 0), (1, 2)],
                    _ => &[],
                };

                for &(ea, eb) in pairs {
                    let (ax, ay) = edge_pt(ea);
                    let (bx, by) = edge_pt(eb);
                    segments.push(ContourSegment {
                        level: lvl,
                        x1: ax,
                        y1: ay,
                        x2: bx,
                        y2: by,
                    });
                }
            }
        }
    }
    segments
}

/// Returns the signed side value of `(px, py)` relative to directed boundary line `b`.
fn boundary_side(b: &LinearBoundary2D, px: f64, py: f64) -> f64 {
    (b.x2_m - b.x1_m) * (py - b.y1_m) - (b.y2_m - b.y1_m) * (px - b.x1_m)
}

/// For a no-flow barrier boundary, returns the active sign (`+1.0` or `-1.0`) containing the pumping wells.
pub fn active_barrier_side(b: &LinearBoundary2D, wells: &[PumpingWellSchedule]) -> Option<f64> {
    if b.kind != aquifer_math::pumping::LinearBoundaryKind::BarrierNoFlow {
        return None;
    }
    let dx = b.x2_m - b.x1_m;
    let dy = b.y2_m - b.y1_m;
    if dx * dx + dy * dy <= 1e-12 {
        return None;
    }
    let mut sum = 0.0;
    for w in wells {
        sum += boundary_side(b, w.x_m, w.y_m);
    }
    if sum.abs() <= 1e-9 {
        None
    } else {
        Some(sum.signum())
    }
}

/// True when `(px, py)` lies on the active (aquifer) side of every no-flow barrier boundary.
pub fn is_point_in_active_domain(
    px: f64,
    py: f64,
    boundaries: &[LinearBoundary2D],
    wells: &[PumpingWellSchedule],
) -> bool {
    for b in boundaries {
        if let Some(sign) = active_barrier_side(b, wells) {
            if boundary_side(b, px, py) * sign < -1e-6 {
                return false;
            }
        }
    }
    true
}

/// Trace streamlines converging toward pumping wells along +grad(s) (= -grad(h)).
pub fn trace_streamlines(
    grid: &DrawdownGrid,
    wells: &[PumpingWellSchedule],
    rays_per_well: usize,
) -> Vec<Vec<(f64, f64)>> {
    trace_streamlines_bounded(grid, wells, &[], rays_per_well)
}

/// Trace clean, non-cluttered streamlines bounded by no-flow barrier boundaries.
pub fn trace_streamlines_bounded(
    grid: &DrawdownGrid,
    wells: &[PumpingWellSchedule],
    boundaries: &[LinearBoundary2D],
    rays_per_well: usize,
) -> Vec<Vec<(f64, f64)>> {
    let mut lines = Vec::new();
    let step_len = 0.55 * grid.dx().min(grid.dy()).max(0.5);
    let max_steps = 130;

    let mut seeds = Vec::new();
    let span_x = (grid.x_max_m - grid.x_min_m).max(1.0);
    let span_y = (grid.y_max_m - grid.y_min_m).max(1.0);
    let n_edge = rays_per_well.clamp(3, 6);
    for i in 0..n_edge {
        let f = (i as f64 + 0.5) / (n_edge as f64);
        let edge_pts = [
            (grid.x_min_m + f * span_x, grid.y_min_m + 0.03 * span_y),
            (grid.x_min_m + f * span_x, grid.y_max_m - 0.03 * span_y),
            (grid.x_min_m + 0.03 * span_x, grid.y_min_m + f * span_y),
            (grid.x_max_m - 0.03 * span_x, grid.y_min_m + f * span_y),
        ];
        for (sx, sy) in edge_pts {
            if is_point_in_active_domain(sx, sy, boundaries, wells) {
                seeds.push((sx, sy));
            }
        }
    }
    let ring_r = 0.30 * span_x.min(span_y);
    let n_ring = rays_per_well.clamp(4, 6);
    for w in wells {
        for i in 0..n_ring {
            let ang = 2.0 * std::f64::consts::PI * ((i as f64) + 0.25) / (n_ring as f64);
            let sx = w.x_m + ring_r * ang.cos();
            let sy = w.y_m + ring_r * ang.sin();
            if sx > grid.x_min_m
                && sx < grid.x_max_m
                && sy > grid.y_min_m
                && sy < grid.y_max_m
                && is_point_in_active_domain(sx, sy, boundaries, wells)
            {
                let far_from_existing = seeds
                    .iter()
                    .all(|&(ex, ey)| (ex - sx).hypot(ey - sy) > 0.14 * span_x.min(span_y));
                if far_from_existing {
                    seeds.push((sx, sy));
                }
            }
        }
    }

    for (sx, sy) in seeds {
        let mut pts = vec![(sx, sy)];
        let (mut x, mut y) = (sx, sy);
        for _ in 0..max_steps {
            let Some((gx, gy)) = grid.drawdown_gradient(x, y) else {
                break;
            };
            let mag = (gx * gx + gy * gy).sqrt();
            if mag < 1e-12 {
                break;
            }
            let nx = x + step_len * (gx / mag);
            let ny = y + step_len * (gy / mag);
            if !is_point_in_active_domain(nx, ny, boundaries, wells) {
                break;
            }
            pts.push((nx, ny));
            x = nx;
            y = ny;
            let hit_well = wells.iter().any(|w| {
                ((x - w.x_m).powi(2) + (y - w.y_m).powi(2)).sqrt() < step_len * 1.15
            });
            if hit_well {
                break;
            }
        }
        if pts.len() >= 4 {
            lines.push(pts);
        }
    }
    lines
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoronoiCell {
    pub label: String,
    pub polygon: Vec<(f64, f64)>,
}

/// Sutherland-Hodgman half-plane clip of convex polygon against a·x + b·y <= c.
fn clip_half_plane(poly: &[(f64, f64)], a: f64, b: f64, c: f64) -> Vec<(f64, f64)> {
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

/// Compute clipped Voronoi polygons for wells within bounding box `(x_min, x_max, y_min, y_max)`.
pub fn compute_voronoi_cells(
    sites: &[(String, f64, f64)],
    bounds: (f64, f64, f64, f64),
) -> Vec<VoronoiCell> {
    let (xmin, xmax, ymin, ymax) = bounds;
    let base = vec![(xmin, ymin), (xmax, ymin), (xmax, ymax), (xmin, ymax)];
    let mut cells = Vec::with_capacity(sites.len());
    for (i, (name, xi, yi)) in sites.iter().enumerate() {
        let mut poly = base.clone();
        for (j, (_, xj, yj)) in sites.iter().enumerate() {
            if i == j {
                continue;
            }
            // Points closer to (xi, yi) than (xj, yj):
            // (xj - xi) x + (yj - yi) y <= 0.5 * (xj^2 + yj^2 - xi^2 - yi^2)
            let a = xj - xi;
            let b = yj - yi;
            let c = 0.5 * (xj * xj + yj * yj - xi * xi - yi * yi);
            poly = clip_half_plane(&poly, a, b, c);
            if poly.is_empty() {
                break;
            }
        }
        cells.push(VoronoiCell {
            label: name.clone(),
            polygon: poly,
        });
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marching_squares_and_voronoi_produce_valid_geometry() {
        let wells = [PumpingWellSchedule {
            x_m: 0.0,
            y_m: 0.0,
            r_well_m: 0.1,
            rates: vec![(0.0, 0.01)],
        }];
        let grid = evaluate_drawdown_grid(&wells, &[], 1e-3, 1e-4, None, (-100.0, 100.0, -100.0, 100.0), 25, 25, 3600.0);
        assert!(grid.max_s_m > grid.min_s_m);
        let mid = 0.5 * (grid.min_s_m + grid.max_s_m);
        let segs = extract_contour_segments(&grid, &[mid]);
        assert!(!segs.is_empty());

        let cells = compute_voronoi_cells(
            &[("W1".into(), -20.0, 0.0), ("W2".into(), 20.0, 0.0)],
            (-100.0, 100.0, -100.0, 100.0),
        );
        assert_eq!(cells.len(), 2);
        assert!(cells[0].polygon.len() >= 4);
    }
}
