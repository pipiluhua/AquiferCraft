#![forbid(unsafe_code)]

use aquifer_io::{
    dxf_lines_to_boundaries, parse_ascii_dxf, parse_discharge_steps_delimited,
    parse_lugeon_stages_delimited, parse_time_series_delimited, parse_wells_delimited,
    read_xlsx_tables,
};
use aquifer_math::pumping::LinearBoundaryKind;
use aquifer_units::{FlowUnit, LengthUnit, TimeUnit};
use std::io::{Cursor, Write};
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join(name)
}

#[test]
fn fixtures_parse_wells_discharge_levels_lugeon_and_dxf() {
    let wells_txt = std::fs::read_to_string(fixture_path("wells_field.csv")).unwrap();
    let wells = parse_wells_delimited(&wells_txt, LengthUnit::Meter).unwrap();
    assert_eq!(wells.len(), 4);
    assert_eq!(wells[0].name, "PW-Field");
    assert!((wells[1].x_m - 25.0).abs() < 1e-9);
    assert!((wells[3].screen_bottom_depth_m - 35.0).abs() < 1e-9);

    let disc_txt = std::fs::read_to_string(fixture_path("discharge_steps.csv")).unwrap();
    let steps = parse_discharge_steps_delimited(&disc_txt, TimeUnit::Minute, FlowUnit::CubicMeterPerDay)
        .unwrap();
    assert_eq!(steps.len(), 4);
    assert!((steps[0].rate_m3s - 400.0 / 86_400.0).abs() < 1e-9);
    assert!((steps[3].start_time_s - 180.0 * 60.0).abs() < 1e-9);

    let depth_txt = std::fs::read_to_string(fixture_path("water_levels_depth.csv")).unwrap();
    let depth_rows =
        parse_time_series_delimited(&depth_txt, TimeUnit::Minute, LengthUnit::Meter).unwrap();
    assert_eq!(depth_rows.len(), 12);
    assert!((depth_rows[0].time_s - (-3600.0)).abs() < 1e-6);
    assert!((depth_rows[11].value_m - 8.280).abs() < 1e-6);

    let dd_txt = std::fs::read_to_string(fixture_path("water_levels_drawdown.csv")).unwrap();
    let dd_rows =
        parse_time_series_delimited(&dd_txt, TimeUnit::Minute, LengthUnit::Meter).unwrap();
    assert_eq!(dd_rows.len(), 13);

    let slug_txt = std::fs::read_to_string(fixture_path("slug_falling_head.csv")).unwrap();
    let slug_rows =
        parse_time_series_delimited(&slug_txt, TimeUnit::Second, LengthUnit::Meter).unwrap();
    assert_eq!(slug_rows.len(), 10);
    assert!((slug_rows[0].value_m - 0.850).abs() < 1e-6);

    let lug_txt = std::fs::read_to_string(fixture_path("lugeon_5stage.csv")).unwrap();
    let stages = parse_lugeon_stages_delimited(&lug_txt).unwrap();
    assert_eq!(stages.len(), 5);
    assert!((stages[2].gauge_pressure_pa - 1.0e6).abs() < 1.0);
    assert!((stages[2].flow_rate_m3s - 58.0 / 60_000.0).abs() < 1e-9);

    let dxf_txt = std::fs::read_to_string(fixture_path("site_survey.dxf")).unwrap();
    let dxf = parse_ascii_dxf(&dxf_txt, LengthUnit::Meter);
    assert_eq!(dxf.points.len(), 2);
    assert_eq!(dxf.polylines.len(), 1);
    let bounds = dxf_lines_to_boundaries(&dxf.polylines, LinearBoundaryKind::BarrierNoFlow);
    assert_eq!(bounds.len(), 1);
    assert!((bounds[0].x1_m - (-120.0)).abs() < 1e-9);
}

#[test]
fn corrupted_csv_returns_honest_parse_errors() {
    let bad = std::fs::read_to_string(fixture_path("corrupted_input.csv")).unwrap();
    assert!(parse_wells_delimited(&bad, LengthUnit::Meter).is_err());
    assert!(parse_discharge_steps_delimited(&bad, TimeUnit::Minute, FlowUnit::CubicMeterPerDay).is_err());
    assert!(parse_time_series_delimited(&bad, TimeUnit::Minute, LengthUnit::Meter).is_err());
    assert!(parse_lugeon_stages_delimited(&bad).is_err());
}

#[test]
fn synthetic_ooxml_xlsx_roundtrip_parses_shared_strings_and_numbers() {
    let mut buf = Vec::new();
    {
        let mut zw = zip::ZipWriter::new(Cursor::new(&mut buf));
        let opts = SimpleFileOptions::default();

        zw.start_file("xl/sharedStrings.xml", opts).unwrap();
        zw.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <si><t>time_min</t></si>
  <si><t>drawdown_m</t></si>
</sst>"#,
        )
        .unwrap();

        zw.start_file("xl/worksheets/sheet1.xml", opts).unwrap();
        zw.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="s"><v>0</v></c>
      <c r="B1" t="s"><v>1</v></c>
    </row>
    <row r="2">
      <c r="A2"><v>1</v></c>
      <c r="B2"><v>0.388</v></c>
    </row>
    <row r="3">
      <c r="A3"><v>10</v></c>
      <c r="B3"><v>0.965</v></c>
    </row>
    <row r="4">
      <c r="A4"><v>60</v></c>
      <c r="B4"><v>1.437</v></c>
    </row>
  </sheetData>
</worksheet>"#,
        )
        .unwrap();
        zw.finish().unwrap();
    }

    let tables = read_xlsx_tables(&buf).unwrap();
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rows.len(), 4);
    assert_eq!(tables[0].rows[0], vec!["time_min", "drawdown_m"]);
    assert_eq!(tables[0].rows[3], vec!["60", "1.437"]);
}

#[test]
fn excel_utf8_bom_quoted_commas_chinese_roles_and_reversed_timestamps() {
    let wells_bom = "\u{feff}# name,role,x,y\r\n\"PW-1, North\",抽水井,0,0\r\nMW-南,观测井,25,10\r\nPZ-1\t测压管\t50\t0\r\n";
    let wells = parse_wells_delimited(wells_bom, LengthUnit::Meter).unwrap();
    assert_eq!(wells.len(), 3);
    assert_eq!(wells[0].name, "PW-1, North");
    assert_eq!(wells[1].name, "MW-南");
    assert_eq!(wells[0].role, aquifer_core::project::WellRole::Pumping);
    assert_eq!(wells[1].role, aquifer_core::project::WellRole::Observation);
    assert_eq!(wells[2].role, aquifer_core::project::WellRole::Piezometer);

    // Reversed newest-first logger CSV with UTF-8 BOM + CRLF
    let rev_ts = "\u{feff}60, 1.44\r\n10, 0.96\r\n1, 0.39\r\n";
    let rows = parse_time_series_delimited(rev_ts, TimeUnit::Minute, LengthUnit::Meter).unwrap();
    assert_eq!(rows.len(), 3);
    assert!((rows[0].time_s - 60.0).abs() < 1e-6);
    assert!((rows[1].time_s - 600.0).abs() < 1e-6);
    assert!((rows[2].time_s - 3600.0).abs() < 1e-6);

    // Semicolon-separated discharge schedule with BOM
    let disc_semi = "\u{feff}0;300\r\n60;600\r\n";
    let steps =
        parse_discharge_steps_delimited(disc_semi, TimeUnit::Minute, FlowUnit::CubicMeterPerDay)
            .unwrap();
    assert_eq!(steps.len(), 2);
    assert!((steps[0].rate_m3s - 300.0 / 86_400.0).abs() < 1e-9);

    // Semicolon-separated Lugeon stages with BOM
    let lug_bom = "\u{feff}0.3;10\r\n0.6;22\r\n";
    let stages = parse_lugeon_stages_delimited(lug_bom).unwrap();
    assert_eq!(stages.len(), 2);
    assert!((stages[0].gauge_pressure_pa - 0.3e6).abs() < 1.0);
}
