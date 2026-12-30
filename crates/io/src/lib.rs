#![forbid(unsafe_code)]

use aquifer_core::preprocess::TimeLevelSample;
use aquifer_core::project::{AquiferProject, DischargeStep, Well, WellRole};
use aquifer_math::lugeon::LugeonStageInput;
use aquifer_math::pumping::{LinearBoundary2D, LinearBoundaryKind};
use aquifer_units::{FlowUnit, LengthUnit, TimeUnit};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum IoError {
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("XML error: {0}")]
    Xml(#[from] roxmltree::Error),
    #[error("I/O error: {0}")]
    StdIo(#[from] std::io::Error),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Serialize, Deserialize)]
struct ProjectEnvelope {
    format: String,
    schema_version: u32,
    project: AquiferProject,
}

pub fn save_project_json(project: &AquiferProject) -> Result<String, IoError> {
    let env = ProjectEnvelope {
        format: "aquifer-craft".to_owned(),
        schema_version: 1,
        project: project.clone(),
    };
    Ok(serde_json::to_string_pretty(&env)?)
}

pub fn load_project_json(text: &str) -> Result<AquiferProject, IoError> {
    let clean = text.trim_start_matches('\u{feff}');
    if let Ok(env) = serde_json::from_str::<ProjectEnvelope>(clean) {
        return Ok(env.project);
    }
    Ok(serde_json::from_str::<AquiferProject>(clean)?)
}

/// Parse timestamp strings: numeric elapsed time, `HH:MM:SS`, or ISO/common DateTime.
fn parse_time_token(token: &str, time_unit: TimeUnit) -> Option<TimeStampOrElapsed> {
    let s = token.trim().trim_matches('"');
    if s.is_empty() {
        return None;
    }
    if let Ok(val) = s.parse::<f64>()
        && val.is_finite()
    {
        return Some(TimeStampOrElapsed::ElapsedSeconds(time_unit.to_si(val)));
    }
    let dt_formats = [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S",
        "%Y/%m/%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y/%m/%d %H:%M",
        "%m/%d/%Y %H:%M:%S",
        "%d/%m/%Y %H:%M:%S",
    ];
    for fmt in dt_formats {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(TimeStampOrElapsed::EpochSeconds(
                dt.and_utc().timestamp() as f64,
            ));
        }
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d")
        && let Some(dt) = d.and_hms_opt(0, 0, 0)
    {
        return Some(TimeStampOrElapsed::EpochSeconds(
            dt.and_utc().timestamp() as f64,
        ));
    }
    for tfmt in ["%H:%M:%S%.f", "%H:%M:%S", "%H:%M"] {
        if let Ok(t) = NaiveTime::parse_from_str(s, tfmt) {
            let secs = t.num_seconds_from_midnight() as f64;
            return Some(TimeStampOrElapsed::EpochSeconds(secs));
        }
    }
    None
}

enum TimeStampOrElapsed {
    ElapsedSeconds(f64),
    EpochSeconds(f64),
}

use chrono::Timelike;

/// Parse delimited text (CSV/TSV/semicolon/whitespace logger ASCII) into `TimeLevelSample` in SI meters & seconds.
pub fn parse_time_series_delimited(
    content: &str,
    time_unit: TimeUnit,
    level_unit: LengthUnit,
) -> Result<Vec<TimeLevelSample>, IoError> {
    let mut rows: Vec<(TimeStampOrElapsed, f64)> = Vec::new();
    for line in content.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let parts = split_delimited_row(trimmed);
        if parts.len() < 2 {
            continue;
        }
        let Some(t_tok) = parse_time_token(&parts[0], time_unit) else {
            continue;
        };
        let Ok(val) = parts[1].trim().parse::<f64>() else {
            continue;
        };
        if val.is_finite() {
            rows.push((t_tok, level_unit.to_si(val)));
        }
    }

    if rows.is_empty() {
        return Err(IoError::Parse(
            "No valid (time, value) rows found in delimited text".to_owned(),
        ));
    }

    let first_epoch = rows.iter().find_map(|(t, _)| match t {
        TimeStampOrElapsed::EpochSeconds(e) => Some(*e),
        TimeStampOrElapsed::ElapsedSeconds(_) => None,
    });

    let mut out = Vec::with_capacity(rows.len());
    for (t, v) in rows {
        let t_s = match (t, first_epoch) {
            (TimeStampOrElapsed::ElapsedSeconds(sec), _) => sec,
            (TimeStampOrElapsed::EpochSeconds(ep), Some(e0)) => ep - e0,
            (TimeStampOrElapsed::EpochSeconds(ep), None) => ep,
        };
        out.push(TimeLevelSample {
            time_s: t_s,
            value_m: v,
        });
    }
    // Logger exports are frequently newest-first; sort chronologically for derivative & curve plots.
    out.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    Ok(out)
}

/// Preview up to `max_rows` non-empty delimited rows (preserving header rows for column-mapping UI).
pub fn preview_delimited_rows(content: &str, max_rows: usize) -> Vec<Vec<String>> {
    content
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(max_rows)
        .map(split_delimited_row)
        .collect()
}

/// Parse multi-column logger CSV/TSV/ASCII (Solinst Levelogger, Diver, HOBO, Excel) using explicit
/// header skipping and column indices, optionally combining separate Date + Clock columns.
pub fn parse_time_series_mapped(
    content: &str,
    skip_rows: usize,
    time_col: usize,
    clock_col: Option<usize>,
    value_col: usize,
    time_unit: TimeUnit,
    level_unit: LengthUnit,
) -> Result<Vec<TimeLevelSample>, IoError> {
    let mut rows: Vec<(TimeStampOrElapsed, f64)> = Vec::new();
    let mut non_empty_idx = 0usize;
    for line in content.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if non_empty_idx < skip_rows {
            non_empty_idx += 1;
            continue;
        }
        non_empty_idx += 1;
        if trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let parts = split_delimited_row(trimmed);
        let max_req = time_col
            .max(value_col)
            .max(clock_col.unwrap_or(0));
        if parts.len() <= max_req {
            continue;
        }
        let t_buf;
        let t_raw = match clock_col {
            Some(cc) if cc != time_col => {
                t_buf = format!("{} {}", parts[time_col].trim().trim_matches('"'), parts[cc].trim().trim_matches('"'));
                t_buf.as_str()
            }
            _ => parts[time_col].as_str(),
        };
        let Some(t_tok) = parse_time_token(t_raw, time_unit) else {
            continue;
        };
        let Ok(val) = parts[value_col].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        if val.is_finite() {
            rows.push((t_tok, level_unit.to_si(val)));
        }
    }

    if rows.is_empty() {
        return Err(IoError::Parse(
            "No valid mapped rows found with selected columns".to_owned(),
        ));
    }

    let first_epoch = rows.iter().find_map(|(t, _)| match t {
        TimeStampOrElapsed::EpochSeconds(e) => Some(*e),
        TimeStampOrElapsed::ElapsedSeconds(_) => None,
    });
    let mut out = Vec::with_capacity(rows.len());
    for (t, v) in rows {
        let t_s = match (t, first_epoch) {
            (TimeStampOrElapsed::ElapsedSeconds(sec), _) => sec,
            (TimeStampOrElapsed::EpochSeconds(ep), Some(e0)) => ep - e0,
            (TimeStampOrElapsed::EpochSeconds(ep), None) => ep,
        };
        out.push(TimeLevelSample {
            time_s: t_s,
            value_m: v,
        });
    }
    out.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct SpreadsheetTable {
    pub sheet_name: String,
    pub rows: Vec<Vec<String>>,
}

/// Pure-Rust `.xlsx` reader using `zip` + `roxmltree` (works on desktop and WASM).
pub fn read_xlsx_tables(bytes: &[u8]) -> Result<Vec<SpreadsheetTable>, IoError> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor)?;

    // Read sharedStrings if present
    let mut shared_strings = Vec::new();
    if let Ok(mut file) = archive.by_name("xl/sharedStrings.xml") {
        let mut xml = String::new();
        file.read_to_string(&mut xml)?;
        let doc = roxmltree::Document::parse(&xml)?;
        for si in doc.descendants().filter(|n| n.has_tag_name("si")) {
            let mut txt = String::new();
            for t in si.descendants().filter(|n| n.has_tag_name("t")) {
                if let Some(s) = t.text() {
                    txt.push_str(s);
                }
            }
            shared_strings.push(txt);
        }
    }

    // Read sheet names from workbook.xml
    let mut sheet_names = Vec::new();
    if let Ok(mut file) = archive.by_name("xl/workbook.xml") {
        let mut xml = String::new();
        file.read_to_string(&mut xml)?;
        let doc = roxmltree::Document::parse(&xml)?;
        for sh in doc.descendants().filter(|n| n.has_tag_name("sheet")) {
            let name = sh.attribute("name").unwrap_or("Sheet").to_owned();
            sheet_names.push(name);
        }
    }

    let mut worksheet_paths: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i)?;
        let name = f.name().to_owned();
        if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
            worksheet_paths.push(name);
        }
    }
    worksheet_paths.sort();

    let mut tables = Vec::new();
    for (idx, path) in worksheet_paths.iter().enumerate() {
        let mut file = archive.by_name(path)?;
        let mut xml = String::new();
        file.read_to_string(&mut xml)?;
        let doc = roxmltree::Document::parse(&xml)?;
        let mut rows = Vec::new();
        for row_node in doc.descendants().filter(|n| n.has_tag_name("row")) {
            let mut row_cells = Vec::new();
            for c_node in row_node.children().filter(|n| n.has_tag_name("c")) {
                let col_idx = c_node
                    .attribute("r")
                    .and_then(col_ref_to_index)
                    .unwrap_or(row_cells.len());
                while row_cells.len() < col_idx {
                    row_cells.push(String::new());
                }
                let cell_type = c_node.attribute("t").unwrap_or("");
                let val_str = if cell_type == "inlineStr" {
                    c_node
                        .descendants()
                        .filter(|n| n.has_tag_name("t"))
                        .filter_map(|n| n.text())
                        .collect::<String>()
                } else {
                    let raw_v = c_node
                        .children()
                        .find(|n| n.has_tag_name("v"))
                        .and_then(|n| n.text())
                        .unwrap_or("");
                    if cell_type == "s" {
                        raw_v
                            .parse::<usize>()
                            .ok()
                            .and_then(|si| shared_strings.get(si).cloned())
                            .unwrap_or_default()
                    } else {
                        raw_v.to_owned()
                    }
                };
                row_cells.push(val_str);
            }
            if !row_cells.is_empty() {
                rows.push(row_cells);
            }
        }
        let sheet_name = sheet_names
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("Sheet{}", idx + 1));
        tables.push(SpreadsheetTable { sheet_name, rows });
    }
    Ok(tables)
}

fn col_ref_to_index(r: &str) -> Option<usize> {
    let mut col = 0usize;
    let mut any = false;
    for b in r.bytes() {
        if b.is_ascii_alphabetic() {
            any = true;
            col = col * 26 + ((b.to_ascii_uppercase() - b'A') as usize + 1);
        } else {
            break;
        }
    }
    if any { Some(col - 1) } else { None }
}

/// Extract (time, level) samples from an XLSX sheet table (columns `time_col`, `val_col`).
pub fn extract_series_from_table(
    table: &SpreadsheetTable,
    time_col: usize,
    val_col: usize,
    time_unit: TimeUnit,
    level_unit: LengthUnit,
) -> Result<Vec<TimeLevelSample>, IoError> {
    let mut csv_buf = String::new();
    for row in &table.rows {
        if let (Some(t), Some(v)) = (row.get(time_col), row.get(val_col)) {
            csv_buf.push_str(t);
            csv_buf.push(',');
            csv_buf.push_str(v);
            csv_buf.push('\n');
        }
    }
    parse_time_series_delimited(&csv_buf, time_unit, level_unit)
}

#[derive(Debug, Clone)]
pub struct DxfSiteFeatures {
    pub points: Vec<(f64, f64)>,
    pub polylines: Vec<Vec<(f64, f64)>>,
}

/// Lightweight ASCII DXF parser extracting `POINT` and `LINE` entities for Site Plan overlays.
pub fn parse_ascii_dxf(content: &str, length_unit: LengthUnit) -> DxfSiteFeatures {
    let lines: Vec<&str> = content
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .collect();
    let mut points = Vec::new();
    let mut polylines = Vec::new();

    let mut i = 0;
    while i + 1 < lines.len() {
        if lines[i] == "0" && lines[i + 1] == "POINT" {
            let (mut x, mut y) = (None, None);
            i += 2;
            while i + 1 < lines.len() && lines[i] != "0" {
                match lines[i] {
                    "10" => x = lines[i + 1].parse::<f64>().ok(),
                    "20" => y = lines[i + 1].parse::<f64>().ok(),
                    _ => {}
                }
                i += 2;
            }
            if let (Some(xv), Some(yv)) = (x, y) {
                points.push((length_unit.to_si(xv), length_unit.to_si(yv)));
            }
            continue;
        }
        if lines[i] == "0" && lines[i + 1] == "LINE" {
            let (mut x1, mut y1, mut x2, mut y2) = (None, None, None, None);
            i += 2;
            while i + 1 < lines.len() && lines[i] != "0" {
                match lines[i] {
                    "10" => x1 = lines[i + 1].parse::<f64>().ok(),
                    "20" => y1 = lines[i + 1].parse::<f64>().ok(),
                    "11" => x2 = lines[i + 1].parse::<f64>().ok(),
                    "21" => y2 = lines[i + 1].parse::<f64>().ok(),
                    _ => {}
                }
                i += 2;
            }
            if let (Some(a), Some(b), Some(c), Some(d)) = (x1, y1, x2, y2) {
                polylines.push(vec![
                    (length_unit.to_si(a), length_unit.to_si(b)),
                    (length_unit.to_si(c), length_unit.to_si(d)),
                ]);
            }
            continue;
        }
        i += 2;
    }

    DxfSiteFeatures { points, polylines }
}

pub fn dxf_lines_to_boundaries(
    polylines: &[Vec<(f64, f64)>],
    kind: LinearBoundaryKind,
) -> Vec<LinearBoundary2D> {
    let mut out = Vec::new();
    for (idx, line) in polylines.iter().enumerate() {
        if line.len() >= 2 {
            out.push(LinearBoundary2D {
                name: format!("DXF Boundary {}", idx + 1),
                kind,
                x1_m: line[0].0,
                y1_m: line[0].1,
                x2_m: line[1].0,
                y2_m: line[1].1,
            });
        }
    }
    out
}

pub fn export_series_csv(header_x: &str, header_y: &str, pts: &[(f64, f64)]) -> String {
    let mut out = format!("{header_x},{header_y}\n");
    for (x, y) in pts {
        out.push_str(&format!("{x:.6},{y:.6}\n"));
    }
    out
}

/// Quote-aware RFC-4180 row splitter supporting comma, tab, semicolon, and whitespace delimiters.
fn split_delimited_row(trimmed: &str) -> Vec<String> {
    let sep = if trimmed.contains(',') {
        Some(',')
    } else if trimmed.contains('\t') {
        Some('\t')
    } else if trimmed.contains(';') {
        Some(';')
    } else {
        None
    };
    let Some(delim) = sep else {
        return trimmed
            .split_whitespace()
            .map(|s| s.trim_matches('"').to_owned())
            .collect();
    };
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                let _ = chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if ch == delim && !in_quotes {
            fields.push(cur.trim().to_owned());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur.trim().to_owned());
    fields
}

fn parse_well_role_token(tok: &str) -> Option<WellRole> {
    let s = tok.trim().trim_matches('"').to_lowercase();
    if s.contains("pump") || s.contains("pw") || s.contains("抽水") {
        Some(WellRole::Pumping)
    } else if s.contains("obs") || s.contains("mw") || s.contains("观测") {
        Some(WellRole::Observation)
    } else if s.contains("piez") || s.contains("测压") {
        Some(WellRole::Piezometer)
    } else if s.contains("slug") || s.contains("微水") {
        Some(WellRole::SlugWell)
    } else if s.contains("pack") || s.contains("lugeon") || s.contains("bh") || s.contains("压水") {
        Some(WellRole::PackerBorehole)
    } else {
        None
    }
}

/// Parse well inventory CSV/TSV (`name,role,x,y[,elev,swl,rc,rw,scr_top,scr_bot]` or `name,x,y[,elev,swl]`).
pub fn parse_wells_delimited(content: &str, dim_unit: LengthUnit) -> Result<Vec<Well>, IoError> {
    let mut wells = Vec::new();
    for line in content.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let parts = split_delimited_row(trimmed);
        if parts.len() < 3 {
            continue;
        }
        let name = parts[0].trim();
        if name.is_empty() {
            continue;
        }
        let col1_num = parts[1].trim().parse::<f64>().ok();
        let (role, x_idx) = if col1_num.is_some() {
            let inferred = parse_well_role_token(name).unwrap_or(WellRole::Observation);
            (inferred, 1usize)
        } else if let Some(r) = parse_well_role_token(&parts[1]) {
            (r, 2usize)
        } else {
            continue;
        };
        if parts.len() <= x_idx + 1 {
            continue;
        }
        let Ok(x_val) = parts[x_idx].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        let Ok(y_val) = parts[x_idx + 1].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        if !x_val.is_finite() || !y_val.is_finite() {
            continue;
        }
        let opt_f = |offset: usize, default_si: f64| -> f64 {
            parts
                .get(x_idx + offset)
                .and_then(|s| s.trim().trim_matches('"').parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .map(|v| dim_unit.to_si(v))
                .unwrap_or(default_si)
        };
        let default_rc = if role == WellRole::Pumping { 0.15 } else { 0.05 };
        let default_rw = if role == WellRole::Pumping { 0.20 } else { 0.08 };
        let elev = opt_f(2, 100.0);
        let swl = opt_f(3, 5.0).max(0.0);
        let rc = opt_f(4, default_rc).clamp(0.005, 5.0);
        let rw = opt_f(5, default_rw).max(rc).clamp(0.005, 5.0);
        let scr_top = opt_f(6, 10.0).max(0.0);
        let scr_bot = opt_f(7, scr_top + 20.0).max(scr_top + 0.5);
        let idx = wells.len() + 1;
        wells.push(Well {
            id: format!("imp_w_{idx}"),
            name: name.to_owned(),
            role,
            x_m: dim_unit.to_si(x_val),
            y_m: dim_unit.to_si(y_val),
            ground_elevation_m: elev,
            casing_radius_m: rc,
            borehole_radius_m: rw,
            screen_top_depth_m: scr_top,
            screen_bottom_depth_m: scr_bot,
            static_water_depth_m: swl,
            aquifer_top_depth_m: scr_top,
            aquifer_thickness_m: (scr_bot - scr_top).max(1.0),
        });
    }
    if wells.is_empty() {
        return Err(IoError::Parse(
            "No valid well rows found (expected: name,[role,]x,y[,elev,swl,rc,rw,scr_top,scr_bot])"
                .to_owned(),
        ));
    }
    Ok(wells)
}

/// Parse discharge schedule CSV/TSV (`start_time, rate`) into SI `DischargeStep`s.
pub fn parse_discharge_steps_delimited(
    content: &str,
    time_unit: TimeUnit,
    flow_unit: FlowUnit,
) -> Result<Vec<DischargeStep>, IoError> {
    let mut steps = Vec::new();
    for line in content.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let parts = split_delimited_row(trimmed);
        if parts.len() < 2 {
            continue;
        }
        let Ok(t_val) = parts[0].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        let Ok(q_val) = parts[1].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        if t_val.is_finite() && q_val.is_finite() && t_val >= 0.0 && q_val >= 0.0 {
            steps.push(DischargeStep {
                start_time_s: time_unit.to_si(t_val),
                rate_m3s: flow_unit.to_si(q_val),
            });
        }
    }
    if steps.is_empty() {
        return Err(IoError::Parse(
            "No valid (start_time, discharge_rate) rows found".to_owned(),
        ));
    }
    steps.sort_by(|a, b| a.start_time_s.total_cmp(&b.start_time_s));
    Ok(steps)
}

/// Parse Lugeon packer stages CSV/TSV (`gauge_pressure_mpa, flow_l_min [, water_col_m, friction_loss_mpa]`).
pub fn parse_lugeon_stages_delimited(content: &str) -> Result<Vec<LugeonStageInput>, IoError> {
    let mut stages = Vec::new();
    for line in content.trim_start_matches('\u{feff}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let parts = split_delimited_row(trimmed);
        if parts.len() < 2 {
            continue;
        }
        let Ok(c0) = parts[0].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        let Ok(c1) = parts[1].trim().trim_matches('"').parse::<f64>() else {
            continue;
        };
        let (p_mpa, q_lmin, head_m, loss_mpa) = if parts.len() >= 3
            && (c0 - (stages.len() as f64 + 1.0)).abs() < 1e-6
            && let Ok(c2) = parts[2].trim().trim_matches('"').parse::<f64>()
        {
            let h = parts
                .get(3)
                .and_then(|s| s.trim().trim_matches('"').parse::<f64>().ok())
                .unwrap_or(3.0);
            let l = parts
                .get(4)
                .and_then(|s| s.trim().trim_matches('"').parse::<f64>().ok())
                .unwrap_or(0.005);
            (c1, c2, h, l)
        } else {
            let h = parts
                .get(2)
                .and_then(|s| s.trim().trim_matches('"').parse::<f64>().ok())
                .unwrap_or(3.0);
            let l = parts
                .get(3)
                .and_then(|s| s.trim().trim_matches('"').parse::<f64>().ok())
                .unwrap_or(0.005);
            (c0, c1, h, l)
        };
        if p_mpa.is_finite() && q_lmin.is_finite() && p_mpa > 0.0 && q_lmin >= 0.0 {
            stages.push(LugeonStageInput {
                stage_index: stages.len() + 1,
                gauge_pressure_pa: p_mpa * 1e6,
                water_column_head_m: head_m.max(0.0),
                friction_loss_pa: (loss_mpa.max(0.0)) * 1e6,
                flow_rate_m3s: q_lmin / 60_000.0,
            });
        }
    }
    if stages.is_empty() {
        return Err(IoError::Parse(
            "No valid Lugeon stage rows found (expected: P_gauge_MPa, Q_L_min[, head_m, loss_MPa])"
                .to_owned(),
        ));
    }
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csv_and_datetime_logger_formats() {
        let csv = "# elapsed_min, drawdown_m\n1.0, 0.25\n2.0, 0.42\n5.0, 0.71\n";
        let pts = parse_time_series_delimited(csv, TimeUnit::Minute, LengthUnit::Meter).unwrap();
        assert_eq!(pts.len(), 3);
        assert!((pts[0].time_s - 60.0).abs() < 1e-9);
        assert!((pts[2].value_m - 0.71).abs() < 1e-9);

        let dt_csv = "2026-12-21 08:00:00, 10.00\n2026-12-21 08:01:00, 10.35\n";
        let dt_pts =
            parse_time_series_delimited(dt_csv, TimeUnit::Second, LengthUnit::Meter).unwrap();
        assert!((dt_pts[0].time_s - 0.0).abs() < 1e-9);
        assert!((dt_pts[1].time_s - 60.0).abs() < 1e-9);
    }

    #[test]
    fn project_json_roundtrip_works() {
        let proj = AquiferProject::default();
        let json = save_project_json(&proj).unwrap();
        let loaded = load_project_json(&json).unwrap();
        assert_eq!(loaded.metadata.project_number, proj.metadata.project_number);
    }

    #[test]
    fn parses_solinst_multicolumn_logger_with_split_datetime_and_feet() {
        let solinst = "\
Serial_number: 2048811\n\
Project ID: North Valley\n\
Date,Time,ms,LEVEL,TEMPERATURE\n\
2026/12/21,08:00:00,0,10.00,15.2\n\
2026/12/21,08:01:30,0,12.00,15.2\n\
2026/12/21,08:05:00,0,15.00,15.1\n";
        let preview = preview_delimited_rows(solinst, 5);
        assert_eq!(preview.len(), 5);
        assert_eq!(preview[2][3], "LEVEL");

        let pts = parse_time_series_mapped(
            solinst,
            3,
            0,
            Some(1),
            3,
            TimeUnit::Second,
            LengthUnit::Foot,
        )
        .expect("solinst mapped parse");
        assert_eq!(pts.len(), 3);
        assert!((pts[0].time_s - 0.0).abs() < 1e-9);
        assert!((pts[1].time_s - 90.0).abs() < 1e-9);
        assert!((pts[2].time_s - 300.0).abs() < 1e-9);
        assert!((pts[0].value_m - 3.048).abs() < 1e-4);
        assert!((pts[2].value_m - 4.572).abs() < 1e-4);
    }
}
