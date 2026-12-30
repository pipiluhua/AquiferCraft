#![forbid(unsafe_code)]

use std::process::Command;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_aquifer-craft-cli")
}

#[test]
fn cli_samples_lists_all_eight_datasets_in_en_and_zh() {
    for lang in ["en", "zh"] {
        let out = Command::new(cli_bin())
            .args(["samples", "--lang", lang])
            .output()
            .expect("spawn cli samples");
        assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
        let text = String::from_utf8_lossy(&out.stdout);
        for i in 0..8 {
            assert!(text.contains(&format!("[{i}]")), "missing index {i} in {text}");
        }
    }
}

#[test]
fn cli_benchmark_json_passes_all_usgs_checks() {
    let out = Command::new(cli_bin())
        .args(["benchmark", "--json"])
        .output()
        .expect("spawn cli benchmark");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let val: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid benchmark json");
    let arr = val.as_array().expect("json array");
    assert!(arr.len() >= 9);
    for entry in arr {
        assert_eq!(entry["passed"].as_bool(), Some(true), "failed entry: {entry}");
    }
}

#[test]
fn cli_analyze_and_check_export_reports_cleanly() {
    let tmp = std::env::temp_dir().join("aquifer_craft_cli_test");
    let _ = std::fs::remove_dir_all(&tmp);

    let out = Command::new(cli_bin())
        .args([
            "analyze",
            "--sample",
            "ConfinedTheisMultiWell",
            "--fit",
            "--out-dir",
            tmp.to_str().unwrap(),
            "--stem",
            "theis_check",
            "--export",
            "pdf,html,md,aqc,svg",
        ])
        .output()
        .expect("spawn cli analyze");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));

    let pdf = std::fs::read(tmp.join("theis_check.pdf")).expect("pdf exists");
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.len() > 2048);
    let html = std::fs::read_to_string(tmp.join("theis_check.html")).expect("html exists");
    assert!(html.contains("<html") && html.contains("<svg"));
    let md = std::fs::read_to_string(tmp.join("theis_check.md")).expect("md exists");
    assert!(!md.is_empty());
    let svg = std::fs::read_to_string(tmp.join("theis_check.svg")).expect("svg exists");
    assert!(svg.starts_with("<svg") && svg.contains("</svg>"));
    let aqc = std::fs::read_to_string(tmp.join("theis_check.aqc")).expect("aqc exists");
    assert!(aqc.contains("aquifer-craft"));

    // Forecast CSV export + stdout forecast summary (sample 7 ships a persisted scenario).
    let out_f = Command::new(cli_bin())
        .args([
            "analyze",
            "--sample",
            "MultiWellBoundaryInterference",
            "--out-dir",
            tmp.to_str().unwrap(),
            "--stem",
            "forecast_check",
            "--export",
            "forecast_csv",
            "--scheme",
            "0",
        ])
        .output()
        .expect("spawn cli analyze forecast");
    assert!(out_f.status.success(), "stderr: {}", String::from_utf8_lossy(&out_f.stderr));
    let f_out = String::from_utf8_lossy(&out_f.stdout);
    assert!(f_out.contains("Forecast[0]"), "{f_out}");
    let fcsv = std::fs::read_to_string(tmp.join("forecast_check_forecast.csv"))
        .expect("forecast csv exists");
    assert!(fcsv.starts_with("scheme_index,scheme_name,kind,point"));
    assert!(fcsv.contains(",target,Planned Well A,"));
    assert!(fcsv.contains(",target,Property Line B,"));
    assert!(fcsv.contains(",well,MW-Center,"));
    assert!(fcsv.lines().count() >= 6, "{fcsv}");

    // Unknown scheme selector is rejected with a non-zero exit status.
    let bad_scheme = Command::new(cli_bin())
        .args([
            "analyze",
            "--sample",
            "MultiWellBoundaryInterference",
            "--scheme",
            "NoSuchScheme",
            "--export",
            "forecast_csv",
            "--out-dir",
            tmp.to_str().unwrap(),
            "--stem",
            "unused",
        ])
        .output()
        .expect("spawn cli analyze bad scheme");
    assert!(!bad_scheme.status.success(), "unknown scheme must fail");

    // check --json-out writes the machine-readable report to disk and keeps human stdout.
    let disk_json = tmp.join("check_report.json");
    let chk_out_file = Command::new(cli_bin())
        .args(["check", "--json-out", disk_json.to_str().unwrap()])
        .output()
        .expect("spawn cli check --json-out");
    assert!(
        chk_out_file.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&chk_out_file.stderr)
    );
    assert!(String::from_utf8_lossy(&chk_out_file.stdout).contains("ALL CHECKS PASSED"));
    let disk_report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&disk_json).expect("check json file"))
            .expect("valid JSON report on disk");
    assert_eq!(disk_report["passed"].as_bool(), Some(true));
    assert_eq!(disk_report["samples"].as_array().unwrap().len(), 8);

    let chk = Command::new(cli_bin())
        .args(["check"])
        .output()
        .expect("spawn cli check");
    assert!(chk.status.success(), "stderr: {}", String::from_utf8_lossy(&chk.stderr));
    let chk_out = String::from_utf8_lossy(&chk.stdout);
    assert!(chk_out.contains("ALL CHECKS PASSED"), "{chk_out}");

    // Machine-readable check report for CI: benchmarks, per-sample metrics, Sample 7 numbers.
    let chk_json = Command::new(cli_bin())
        .args(["check", "--json"])
        .output()
        .expect("spawn cli check --json");
    assert!(chk_json.status.success(), "stderr: {}", String::from_utf8_lossy(&chk_json.stderr));
    let report: serde_json::Value =
        serde_json::from_slice(&chk_json.stdout).expect("check --json must be valid JSON");
    assert_eq!(report["passed"].as_bool(), Some(true));
    assert_eq!(report["benchmarks_total"].as_u64(), Some(11));
    assert_eq!(report["samples_total"].as_u64(), Some(8));
    assert_eq!(report["samples_ok"].as_u64(), Some(8));
    let s7 = &report["samples"][7];
    assert_eq!(s7["sample"].as_str(), Some("MultiWellBoundaryInterference"));
    assert_eq!(s7["ok"].as_bool(), Some(true));
    assert_eq!(s7["forecast_schemes"].as_u64(), Some(1));
    assert_eq!(s7["forecast_csv_rows"].as_u64(), Some(5));
    let s_a = s7["targets"][0]["drawdown_m"].as_f64().expect("target A drawdown");
    assert!((s_a - 1.5714).abs() < 5e-3, "Planned Well A drawdown {s_a}");
    let pw_status = s7["well_design"][0]["status"].as_str().expect("pw1 status");
    assert_eq!(pw_status, "OK (submerged)");
    let pw_lift = s7["well_design"][0]["lift_head_m"].as_f64().expect("pw1 lift");
    assert!((pw_lift - 12.601).abs() < 2e-2, "PW-North lift {pw_lift}");
    let pw_v = s7["well_design"][0]["riser_velocity_ms"].as_f64().expect("pw1 velocity");
    assert!((pw_v - 2.210).abs() < 5e-3, "PW-North velocity {pw_v}");
    let mw_status = s7["well_design"][2]["status"].as_str().expect("mw1 status");
    assert_eq!(mw_status, "OK (submerged)");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn cli_analyze_input_aqc_with_lang_zh_exports_valid_outputs() {
    let tmp = std::env::temp_dir().join("aquifer_craft_cli_zh_manual");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create tmp dir");

    let seed_out = Command::new(cli_bin())
        .args([
            "analyze",
            "--sample",
            "MultiWellBoundaryInterference",
            "--fit",
            "--out-dir",
            tmp.to_str().unwrap(),
            "--stem",
            "seed_proj",
            "--export",
            "aqc",
        ])
        .output()
        .expect("spawn seed analyze");
    assert!(
        seed_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&seed_out.stderr)
    );
    let seed_aqc = tmp.join("seed_proj.aqc");
    assert!(seed_aqc.exists(), "seed .aqc missing");

    let out = Command::new(cli_bin())
        .args([
            "analyze",
            "--input",
            seed_aqc.to_str().unwrap(),
            "--fit",
            "--lang",
            "zh",
            "--out-dir",
            tmp.to_str().unwrap(),
            "--stem",
            "manual_zh",
            "--export",
            "pdf,html,md,aqc,forecast_csv",
        ])
        .output()
        .expect("spawn zh analyze");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));

    let pdf = std::fs::read(tmp.join("manual_zh.pdf")).expect("manual_zh.pdf exists");
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.len() > 20_000, "pdf len={}", pdf.len());
    let html = std::fs::read_to_string(tmp.join("manual_zh.html")).expect("html exists");
    assert!(html.contains("<html") && html.contains("<svg"));
    let md = std::fs::read_to_string(tmp.join("manual_zh.md")).expect("md exists");
    assert!(!md.is_empty());
    assert!(tmp.join("manual_zh.aqc").exists());
    let fcsv = std::fs::read_to_string(tmp.join("manual_zh_forecast.csv")).expect("csv exists");
    assert!(fcsv.starts_with("scheme_index,scheme_name,kind,point"));

    let _ = std::fs::remove_dir_all(&tmp);
}
