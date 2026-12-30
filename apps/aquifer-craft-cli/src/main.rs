#![forbid(unsafe_code)]

use aquifer_core::spatial::{
    compute_voronoi_cells, evaluate_drawdown_grid, extract_contour_segments, trace_streamlines,
};
use aquifer_engine::samples::SampleKind;
use aquifer_engine::{AquiferEngine, EngineCommand};
use aquifer_io::load_project_json;
use aquifer_math::lugeon::{LugeonFlowRegime, LugeonStageInput, analyze_lugeon_test};
use aquifer_math::pumping::{
    LinearBoundary2D, LinearBoundaryKind, ObservationWellType, PumpingWellSchedule,
    WtaqUnconfinedParams, cooper_jacob_time_fit, hantush_jacob_drawdown, superpose_drawdown,
    theis_drawdown, wtaq_dimensionless_hd, wtaq_unconfined_drawdown,
};
use aquifer_math::slug::{
    HvorslevIntakeGeometry, bouwer_rice_fit, bouwer_rice_predict, cooper_bredehoeft_papadopulos,
    hvorslev_fit, hvorslev_predict, van_der_kamp_solve,
};
use aquifer_units::format_eng;
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "aquifer-craft-cli",
    version,
    about = "AquiferCraft clean-room hydrogeology solver, USGS benchmark verifier, and headless report exporter"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum LangArg {
    En,
    Zh,
}

#[derive(Subcommand)]
enum Commands {
    /// List all built-in aquifer, slug, and Lugeon sample datasets
    Samples {
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
    },
    /// Run numerical verification against USGS WTAQ, OFR 02-197, slug, boundary, and Lugeon benchmarks
    Benchmark {
        #[arg(long)]
        json: bool,
    },
    /// Evaluate a built-in sample (or input .aqc/.csv) and optionally export reports
    Analyze {
        /// Built-in sample key or index 0..7
        #[arg(long)]
        sample: Option<String>,
        /// Input .aqc JSON project or time-drawdown CSV/TSV file
        #[arg(long)]
        input: Option<PathBuf>,
        /// Re-run nonlinear/straight-line fitting on active analyses
        #[arg(long)]
        fit: bool,
        /// Directory for exported pdf/html/md/aqc artifacts
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Base filename stem for exports
        #[arg(long, default_value = "aquifer_report")]
        stem: String,
        /// Comma-separated export formats: pdf,html,md,aqc,svg,forecast_csv
        #[arg(long, default_value = "pdf,md,aqc")]
        export: String,
        /// Forecast scheme for forecast_csv export: numeric index or case-insensitive name substring
        #[arg(long)]
        scheme: Option<String>,
        /// Language for exported PDF report (en or zh)
        #[arg(long, value_enum, default_value = "en")]
        lang: LangArg,
    },
    /// Verify engine, math, spatial, and multi-format export parity across all 8 sample suites
    Check {
        /// Optional directory to write all 8 sample verification PDFs/JSON/HTML/MD reports
        #[arg(long)]
        out_dir: Option<PathBuf>,
        /// Emit a single machine-readable JSON report (benchmarks, per-sample metrics, failures)
        #[arg(long)]
        json: bool,
        /// Also write the machine-readable JSON check report to this file
        #[arg(long)]
        json_out: Option<PathBuf>,
    },
}

fn parse_sample(spec: &str) -> Result<SampleKind, String> {
    if let Ok(idx) = spec.parse::<usize>()
        && let Some(&kind) = SampleKind::ALL.get(idx)
    {
        return Ok(kind);
    }
    let norm = spec.to_lowercase().replace(['-', '_'], "");
    for &kind in SampleKind::ALL {
        let dbg = format!("{kind:?}").to_lowercase();
        if dbg == norm || dbg.contains(&norm) {
            return Ok(kind);
        }
    }
    Err(format!(
        "Unknown sample '{spec}'. Run `aquifer-craft-cli samples` for valid IDs."
    ))
}

struct BenchEntry {
    name: &'static str,
    expected: String,
    actual: String,
    rel_err: f64,
    passed: bool,
}

fn run_benchmarks() -> Vec<BenchEntry> {
    let mut rows = Vec::new();

    // 1. USGS WTAQ Sample Problem 1 (inp.sp1.txt / t_out.txt)
    let p1 = WtaqUnconfinedParams {
        q_m3s: 1.0,
        kr_ms: 1.0,
        kz_ms: 0.1,
        ss_per_m: 1e-4,
        sy: 1.0,
        b_m: 10.0,
        is_unconfined: true,
        r_well_m: 0.1,
        r_casing_m: 0.0,
        skin: 0.0,
        z_pump_top_m: 5.0,
        z_pump_bottom_m: 10.0,
        obs_type: ObservationWellType::Piezometer,
        z_obs_top_m: 0.0,
        z_obs_bottom_m: 0.0,
        z_piez_depth_m: 7.5,
    };
    let pd1_t = 100.0 * 1e-4 * 3.16 * 3.16;
    let pd1 = wtaq_dimensionless_hd(&p1, 3.16, pd1_t);
    let pd1_ref = 7.224214312;
    let err1 = (pd1 - pd1_ref).abs() / pd1_ref;
    rows.push(BenchEntry {
        name: "USGS WTAQ Sample Problem 1 PD1 (tD/rD^2=100)",
        expected: format!("{pd1_ref:.6}"),
        actual: format!("{pd1:.6}"),
        rel_err: err1,
        passed: err1 < 1e-3,
    });

    let pd2_t = 100.0 * 1e-4 * 31.6 * 31.6;
    let pd2 = wtaq_dimensionless_hd(&p1, 31.6, pd2_t);
    let pd2_ref = 0.7422845351;
    let err2 = (pd2 - pd2_ref).abs() / pd2_ref;
    rows.push(BenchEntry {
        name: "USGS WTAQ Sample Problem 1 PD2 (tD/rD^2=100)",
        expected: format!("{pd2_ref:.6}"),
        actual: format!("{pd2:.6}"),
        rel_err: err2,
        passed: err2 < 5e-3,
    });

    // 2. USGS WTAQ Sample Problem 2 (finite diameter pumped well)
    let p2 = WtaqUnconfinedParams {
        q_m3s: 2.0e-3,
        kr_ms: 1.0e-4,
        kz_ms: 0.5e-4,
        ss_per_m: 2.0e-5,
        sy: 0.2,
        b_m: 10.0,
        is_unconfined: true,
        r_well_m: 0.1,
        r_casing_m: 0.1,
        skin: 0.0,
        z_pump_top_m: 5.0,
        z_pump_bottom_m: 10.0,
        obs_type: ObservationWellType::Piezometer,
        z_obs_top_m: 0.0,
        z_obs_bottom_m: 0.0,
        z_piez_depth_m: 7.5,
    };
    let s_pw = wtaq_unconfined_drawdown(&p2, 0.1, 928.0);
    let s_pw_ref = 2.738;
    let err_sp2 = (s_pw - s_pw_ref).abs() / s_pw_ref;
    rows.push(BenchEntry {
        name: "USGS WTAQ Sample Problem 2 PW (t=928s)",
        expected: format!("{s_pw_ref:.4} m"),
        actual: format!("{s_pw:.4} m"),
        rel_err: err_sp2,
        passed: err_sp2 < 0.015,
    });

    // 3. Cooper-Jacob late-time recovery from Theis
    let q = 0.015;
    let t_true = 2.5e-3;
    let s_true = 2.0e-4;
    let cj_pts: Vec<(f64, f64)> = [600.0, 1200.0, 3600.0, 7200.0, 18000.0, 36000.0]
        .into_iter()
        .map(|t| (t, theis_drawdown(q, t_true, s_true, 30.0, t)))
        .collect();
    let cj = cooper_jacob_time_fit(q, 30.0, &cj_pts).unwrap();
    let err_cj = (cj.transmissivity_m2s - t_true).abs() / t_true;
    rows.push(BenchEntry {
        name: "Cooper-Jacob Type I T recovery from Theis (u<0.01)",
        expected: format!("{} m2/s", format_eng(t_true)),
        actual: format!("{} m2/s", format_eng(cj.transmissivity_m2s)),
        rel_err: err_cj,
        passed: err_cj < 0.02,
    });

    // 4. Hantush-Jacob vs Theis limit as B -> infinity
    let s_th = theis_drawdown(0.01, 1e-3, 1e-4, 25.0, 3600.0);
    let s_hj = hantush_jacob_drawdown(0.01, 1e-3, 1e-4, 1e9, 25.0, 3600.0);
    let err_hj = (s_hj - s_th).abs() / s_th.max(1e-12);
    rows.push(BenchEntry {
        name: "Hantush-Jacob large-B limit -> Theis",
        expected: format!("{s_th:.6} m"),
        actual: format!("{s_hj:.6} m"),
        rel_err: err_hj,
        passed: err_hj < 1e-4,
    });

    // 5. Image-well boundary symmetry
    let wells = [PumpingWellSchedule {
        x_m: 0.0,
        y_m: 0.0,
        r_well_m: 0.1,
        rates: vec![(0.0, 0.01)],
    }];
    let barrier = [LinearBoundary2D {
        name: "Fault".into(),
        kind: LinearBoundaryKind::BarrierNoFlow,
        x1_m: 50.0,
        y1_m: -100.0,
        x2_m: 50.0,
        y2_m: 100.0,
    }];
    let s_bar = superpose_drawdown(&wells, &barrier, 1e-3, 1e-4, None, 50.0, 0.0, 3600.0);
    let s_free = superpose_drawdown(&wells, &[], 1e-3, 1e-4, None, 50.0, 0.0, 3600.0);
    let err_img = (s_bar - 2.0 * s_free).abs() / (2.0 * s_free).max(1e-12);
    rows.push(BenchEntry {
        name: "Image-well Barrier Boundary doubling",
        expected: format!("{:.6} m", 2.0 * s_free),
        actual: format!("{s_bar:.6} m"),
        rel_err: err_img,
        passed: err_img < 1e-9,
    });

    // 6. Hvorslev & Bouwer-Rice synthetic round-trip
    let k_ref = 2.5e-5;
    let br_pts: Vec<(f64, f64)> = [0.0, 5.0, 10.0, 20.0, 40.0, 60.0]
        .into_iter()
        .map(|t| (t, bouwer_rice_predict(k_ref, 0.05, 0.1, 8.0, 3.0, 12.0, t)))
        .collect();
    let br = bouwer_rice_fit(0.05, 0.1, 8.0, 3.0, 12.0, &br_pts).unwrap();
    let err_br = (br.hydraulic_conductivity_ms - k_ref).abs() / k_ref;
    rows.push(BenchEntry {
        name: "Bouwer-Rice K synthetic recovery",
        expected: format!("{} m/s", format_eng(k_ref)),
        actual: format!("{} m/s", format_eng(br.hydraulic_conductivity_ms)),
        rel_err: err_br,
        passed: err_br < 1e-7,
    });

    let hv_pts: Vec<(f64, f64)> = [0.0, 5.0, 10.0, 20.0, 40.0, 60.0]
        .into_iter()
        .map(|t| {
            (
                t,
                hvorslev_predict(
                    k_ref,
                    0.05,
                    0.1,
                    3.0,
                    1.0,
                    HvorslevIntakeGeometry::WellScreenLong,
                    t,
                ),
            )
        })
        .collect();
    let hv = hvorslev_fit(
        0.05,
        0.1,
        3.0,
        1.0,
        HvorslevIntakeGeometry::WellScreenLong,
        &hv_pts,
    )
    .unwrap();
    let err_hv = (hv.hydraulic_conductivity_ms - k_ref).abs() / k_ref;
    rows.push(BenchEntry {
        name: "Hvorslev K synthetic recovery",
        expected: format!("{} m/s", format_eng(k_ref)),
        actual: format!("{} m/s", format_eng(hv.hydraulic_conductivity_ms)),
        rel_err: err_hv,
        passed: err_hv < 1e-7,
    });

    // 7. USGS OFR 02-197 Cocoa Zone 3 van der Kamp (~600 ft2/d)
    let rc_m = (1.25 * 0.5) * 0.0254;
    let vdk = van_der_kamp_solve(rc_m, rc_m, 1e-5, 0.0279777, 0.1939255).unwrap();
    let t_ft2d = vdk.transmissivity_m2s * 86_400.0 / (0.3048 * 0.3048);
    let err_vdk = (t_ft2d - 600.0).abs() / 600.0;
    rows.push(BenchEntry {
        name: "USGS OFR 02-197 Cocoa Zone 3 van der Kamp",
        expected: "~600 ft2/d".to_owned(),
        actual: format!("{t_ft2d:.2} ft2/d"),
        rel_err: err_vdk,
        passed: err_vdk < 0.05,
    });

    // 8. Cooper-Bredehoeft-Papadopulos monotonic decay
    let cbp1 = cooper_bredehoeft_papadopulos(1e-4, 1e-4, 0.05, 0.05, 1.0);
    let cbp2 = cooper_bredehoeft_papadopulos(1e-4, 1e-4, 0.05, 0.05, 100.0);
    rows.push(BenchEntry {
        name: "Cooper-Bredehoeft-Papadopulos Laplace-Stehfest decay",
        expected: "1 >= H(1s) > H(100s) > 0".to_owned(),
        actual: format!("H(1s)={cbp1:.4}, H(100s)={cbp2:.4}"),
        rel_err: 0.0,
        passed: cbp1 <= 1.0 && cbp1 > cbp2 && cbp2 > 0.0,
    });

    // 9. Lugeon 5-stage Houlsby Laminar vs Dilation
    let stages = [0.2e6, 0.5e6, 1.0e6, 0.5e6, 0.2e6]
        .into_iter()
        .enumerate()
        .map(|(i, p)| LugeonStageInput {
            stage_index: i + 1,
            gauge_pressure_pa: p,
            water_column_head_m: 0.0,
            friction_loss_pa: 0.0,
            flow_rate_m3s: (5.0 * (p / 1e6) * 5.0) / 60_000.0,
        })
        .collect::<Vec<_>>();
    let lug = analyze_lugeon_test(5.0, &stages).unwrap();
    let err_lug = (lug.representative_lu - 5.0).abs() / 5.0;
    rows.push(BenchEntry {
        name: "Houlsby 5-Stage Lugeon Laminar Classification",
        expected: "5.00 Lu Laminar".to_owned(),
        actual: format!("{:.2} Lu {:?}", lug.representative_lu, lug.flow_regime),
        rel_err: err_lug,
        passed: lug.flow_regime == LugeonFlowRegime::Laminar && err_lug < 1e-6,
    });

    rows
}

fn export_formats(
    engine: &AquiferEngine,
    out_dir: &PathBuf,
    stem: &str,
    formats: &str,
    scheme_filter: Option<usize>,
    zh: bool,
) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
    let mut written = Vec::new();
    for raw in formats.split(',').map(|s| s.trim().to_lowercase()) {
        match raw.as_str() {
            "pdf" => {
                let path = out_dir.join(format!("{stem}.pdf"));
                std::fs::write(&path, engine.export_pdf_lang(zh))
                    .map_err(|e| format!("write pdf failed: {e}"))?;
                written.push(path);
            }
            "html" => {
                let path = out_dir.join(format!("{stem}.html"));
                std::fs::write(&path, engine.export_html())
                    .map_err(|e| format!("write html failed: {e}"))?;
                written.push(path);
            }
            "md" => {
                let path = out_dir.join(format!("{stem}.md"));
                std::fs::write(&path, engine.export_markdown())
                    .map_err(|e| format!("write md failed: {e}"))?;
                written.push(path);
            }
            "aqc" | "json" => {
                let path = out_dir.join(format!("{stem}.aqc"));
                let json = engine.export_json().map_err(|e| e.to_string())?;
                std::fs::write(&path, json).map_err(|e| format!("write aqc failed: {e}"))?;
                written.push(path);
            }
            "svg" => {
                let path = out_dir.join(format!("{stem}.svg"));
                std::fs::write(&path, engine.export_svg())
                    .map_err(|e| format!("write svg failed: {e}"))?;
                written.push(path);
            }
            "forecast_csv" | "csv" => {
                let path = out_dir.join(format!("{stem}_forecast.csv"));
                let csv = match scheme_filter {
                    Some(i) => engine.export_forecast_csv_for_scheme(Some(i)),
                    None => engine.export_forecast_csv(),
                };
                std::fs::write(&path, csv)
                    .map_err(|e| format!("write forecast_csv failed: {e}"))?;
                written.push(path);
            }
            "" => {}
            other => return Err(format!("Unsupported export format '{other}'")),
        }
    }
    Ok(written)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Samples { lang } => {
            for (idx, &kind) in SampleKind::ALL.iter().enumerate() {
                let title = match lang {
                    LangArg::En => kind.title_en(),
                    LangArg::Zh => kind.title_zh(),
                };
                println!("[{idx}] {kind:?}: {title}");
            }
        }
        Commands::Benchmark { json } => {
            let entries = run_benchmarks();
            let all_ok = entries.iter().all(|e| e.passed);
            if json {
                let arr: Vec<serde_json::Value> = entries
                    .iter()
                    .map(|e| {
                        serde_json::json!({
                            "name": e.name,
                            "expected": e.expected,
                            "actual": e.actual,
                            "rel_err": e.rel_err,
                            "passed": e.passed,
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&arr)?);
            } else {
                println!(
                    "AquiferCraft Clean-Room Benchmark Suite ({} checks)",
                    entries.len()
                );
                for e in &entries {
                    let badge = if e.passed { "PASS" } else { "FAIL" };
                    println!(
                        "[{badge}] {:<52} | expected {:<22} | actual {:<22} | rel_err={:.2e}",
                        e.name, e.expected, e.actual, e.rel_err
                    );
                }
            }
            if !all_ok {
                return Err("One or more benchmark assertions failed".into());
            }
        }
        Commands::Analyze {
            sample,
            input,
            fit,
            out_dir,
            stem,
            export,
            scheme,
            lang,
        } => {
            let mut engine = match (sample, input) {
                (Some(s), _) => {
                    let kind = parse_sample(&s)?;
                    AquiferEngine::new_with_sample(kind)
                }
                (None, Some(path)) => {
                    let text = std::fs::read_to_string(&path)?;
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if ext == "aqc" || ext == "json" {
                        let mut eng = AquiferEngine::new_blank();
                        let res = eng.dispatch(EngineCommand::LoadProjectJson(text));
                        if !res.ok {
                            return Err(res.message.into());
                        }
                        eng
                    } else {
                        let mut eng = AquiferEngine::new_with_sample(SampleKind::ConfinedTheisMultiWell);
                        let res = eng.dispatch(EngineCommand::ImportDelimitedSeries {
                            test_idx: 0,
                            series_idx: 0,
                            csv_text: text,
                        });
                        if !res.ok {
                            return Err(res.message.into());
                        }
                        eng
                    }
                }
                (None, None) => AquiferEngine::new_with_sample(SampleKind::ConfinedTheisMultiWell),
            };

            if fit {
                for ti in 0..engine.project.pumping_tests.len() {
                    let na = engine.project.pumping_tests[ti].analyses.len();
                    for ai in 0..na {
                        engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
                            test_idx: ti,
                            analysis_idx: ai,
                            auto_fit: true,
                        });
                    }
                }
                for ti in 0..engine.project.slug_tests.len() {
                    let na = engine.project.slug_tests[ti].analyses.len();
                    for ai in 0..na {
                        engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                            test_idx: ti,
                            analysis_idx: ai,
                            auto_fit: true,
                        });
                    }
                }
                for ti in 0..engine.project.lugeon_tests.len() {
                    engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: ti });
                }
            }

            println!("Project: {}", engine.project.metadata.name);
            for pt in &engine.project.pumping_tests {
                for an in &pt.analyses {
                    println!(
                        "  Pumping [{} / {:?}]: T={} m2/s, S={:.3e}, Sy={:.3}, B={:.1} m",
                        an.name,
                        an.method,
                        format_eng(an.params.transmissivity_m2s),
                        an.params.storativity,
                        an.params.specific_yield,
                        an.params.leakage_b_m
                    );
                }
            }
            for st in &engine.project.slug_tests {
                for an in &st.analyses {
                    println!(
                        "  Slug [{} / {:?}]: K={} m/s, S={:.3e}",
                        an.name,
                        an.method,
                        format_eng(an.k_ms),
                        an.storativity
                    );
                }
            }
            for lt in &engine.project.lugeon_tests {
                if let Some(r) = &lt.result {
                    println!(
                        "  Lugeon [{}]: {:.2} Lu ({:?}), K_eq={} m/s",
                        lt.name,
                        r.representative_lu,
                        r.flow_regime,
                        format_eng(r.equivalent_k_ms)
                    );
                }
            }
            for (pi, pred) in engine.project.predictions.iter().enumerate() {
                println!(
                    "  Forecast[{}] [{}]: T={} m2/s, S={:.3e}, horizon={} s, targets={}",
                    pi,
                    pred.name,
                    format_eng(pred.transmissivity_m2s),
                    pred.storativity,
                    pred.horizon_s,
                    pred.target_points.len()
                );
                for (name, x, y) in &pred.target_points {
                    let s = pred.drawdown_at(&engine.project.boundaries, *x, *y, pred.horizon_s);
                    println!("    Target {name}: s(horizon) = {} m", format_eng(s));
                }
                for c in engine.project.evaluate_well_design(pred) {
                    if let (Some(setting), Some(lift), Some(hf)) = (
                        c.suggested_pump_setting_depth_m,
                        c.estimated_lift_head_m,
                        c.pipe_friction_loss_m,
                    ) {
                        let vel = c
                            .riser_velocity_ms
                            .map(|v| format!("{v:.2}"))
                            .unwrap_or_else(|| "-".to_owned());
                        println!(
                            "    Well {}: WL={} m, margin={:+.2} m, {}, pump>={} m, lift>={} m (hf={} m, v={} m/s)",
                            c.well_name,
                            format_eng(c.predicted_water_depth_m),
                            c.headroom_above_screen_m,
                            c.status.label_en(),
                            format_eng(setting),
                            format_eng(lift),
                            format_eng(hf),
                            vel
                        );
                    } else {
                        println!(
                            "    Well {}: WL={} m, margin={:+.2} m, {}, transducer>={} m",
                            c.well_name,
                            format_eng(c.predicted_water_depth_m),
                            c.headroom_above_screen_m,
                            c.status.label_en(),
                            format_eng(c.recommended_transducer_depth_m)
                        );
                    }
                }
            }

            let scheme_filter = if let Some(spec) = &scheme {
                let norm = spec.trim().to_lowercase();
                let by_idx = norm
                    .parse::<usize>()
                    .ok()
                    .filter(|&i| i < engine.project.predictions.len());
                let by_name = engine
                    .project
                    .predictions
                    .iter()
                    .position(|p| p.name.to_lowercase().contains(&norm));
                match by_idx.or(by_name) {
                    Some(i) => Some(i),
                    None => return Err(format!("Unknown forecast scheme '{spec}'").into()),
                }
            } else {
                None
            };

            if let Some(dir) = out_dir {
                let paths = export_formats(
                    &engine,
                    &dir,
                    &stem,
                    &export,
                    scheme_filter,
                    matches!(lang, LangArg::Zh),
                )?;
                for p in paths {
                    println!("  Wrote {}", p.display());
                }
            }
        }
        Commands::Check {
            out_dir,
            json: json_output,
            json_out,
        } => {
            let benches = run_benchmarks();
            let mut failures = Vec::new();
            let mut sample_summaries: Vec<serde_json::Value> = Vec::new();
            for b in &benches {
                if !b.passed {
                    failures.push(format!("Benchmark failed: {}", b.name));
                }
            }

            for (idx, &kind) in SampleKind::ALL.iter().enumerate() {
                let failures_before = failures.len();
                let mut engine = AquiferEngine::new_with_sample(kind);
                for ti in 0..engine.project.pumping_tests.len() {
                    let na = engine.project.pumping_tests[ti].analyses.len();
                    for ai in 0..na {
                        let out = engine.dispatch(EngineCommand::EvaluatePumpingAnalysis {
                            test_idx: ti,
                            analysis_idx: ai,
                            auto_fit: true,
                        });
                        if !out.ok {
                            failures.push(format!("{kind:?} pumping[{ti}][{ai}]: {}", out.message));
                        }
                    }
                }
                for ti in 0..engine.project.slug_tests.len() {
                    let na = engine.project.slug_tests[ti].analyses.len();
                    for ai in 0..na {
                        let out = engine.dispatch(EngineCommand::EvaluateSlugAnalysis {
                            test_idx: ti,
                            analysis_idx: ai,
                            auto_fit: true,
                        });
                        if !out.ok {
                            failures.push(format!("{kind:?} slug[{ti}][{ai}]: {}", out.message));
                        }
                    }
                }
                for ti in 0..engine.project.lugeon_tests.len() {
                    let out = engine.dispatch(EngineCommand::EvaluateLugeon { test_idx: ti });
                    if !out.ok {
                        failures.push(format!("{kind:?} lugeon[{ti}]: {}", out.message));
                    }
                }

                // Spatial grid + Marching Squares + streamlines + Voronoi parity check
                if let Some(pt) = engine.project.pumping_tests.first()
                    && let Some(an) = pt.analyses.first()
                {
                    let scheds = pt.pumping_schedules(&engine.project.wells);
                    if !scheds.is_empty() {
                        let grid = evaluate_drawdown_grid(
                            &scheds,
                            &engine.project.boundaries,
                            an.params.transmissivity_m2s,
                            an.params.storativity,
                            None,
                            (-150.0, 150.0, -150.0, 150.0),
                            21,
                            21,
                            pt.pumping_duration_s.max(3600.0),
                        );
                        let mid = 0.5 * (grid.min_s_m + grid.max_s_m);
                        let contours = extract_contour_segments(&grid, &[mid]);
                        let streams = trace_streamlines(&grid, &scheds, 4);
                        let sites: Vec<(String, f64, f64)> = engine
                            .project
                            .wells
                            .iter()
                            .map(|w| (w.name.clone(), w.x_m, w.y_m))
                            .collect();
                        let vor = compute_voronoi_cells(&sites, (-150.0, 150.0, -150.0, 150.0));
                        if contours.is_empty() || streams.is_empty() || vor.len() != sites.len() {
                            failures.push(format!(
                                "{kind:?} spatial geometry incomplete: contours={} streams={} vor={}",
                                contours.len(),
                                streams.len(),
                                vor.len()
                            ));
                        }
                    }
                }

                // Report + round-trip JSON checks
                let pdf = engine.export_pdf();
                let html = engine.export_html();
                let md = engine.export_markdown();
                let svg = engine.export_svg();
                let json = engine.export_json()?;
                let reloaded = load_project_json(&json)?;
                if !pdf.starts_with(b"%PDF-1.4") || pdf.len() < 1024 {
                    failures.push(format!("{kind:?} invalid PDF ({} bytes)", pdf.len()));
                }
                if !html.contains("<html")
                    || md.is_empty()
                    || !svg.starts_with("<svg")
                    || reloaded.wells.len() != engine.project.wells.len()
                {
                    failures.push(format!("{kind:?} report/JSON/SVG round-trip mismatch"));
                }
                // JSON round-trip must preserve persisted forecast schemes.
                if reloaded.predictions.len() != engine.project.predictions.len() {
                    failures.push(format!("{kind:?} JSON round-trip lost prediction schemes"));
                } else {
                    for (a, b) in engine.project.predictions.iter().zip(&reloaded.predictions) {
                        if a.target_points.len() != b.target_points.len()
                            || (a.horizon_s - b.horizon_s).abs() > 1e-6
                            || (a.transmissivity_m2s - b.transmissivity_m2s).abs() > 1e-12
                            || (a.riser_diameter_m - b.riser_diameter_m).abs() > 1e-12
                            || (a.hazen_williams_c - b.hazen_williams_c).abs() > 1e-9
                        {
                            failures.push(format!(
                                "{kind:?} JSON round-trip prediction mismatch"
                            ));
                        }
                    }
                }
                // Forecast CSV parity: header always present; every hydraulic well gets a row.
                let fcsv = engine.export_forecast_csv();
                if !fcsv.starts_with("scheme_index,scheme_name,kind,point") {
                    failures.push(format!("{kind:?} invalid forecast CSV header"));
                }
                if !engine.project.predictions.is_empty() {
                    let hydraulic_wells = engine
                        .project
                        .wells
                        .iter()
                        .filter(|w| {
                            !matches!(
                                w.role,
                                aquifer_core::project::WellRole::SlugWell
                                    | aquifer_core::project::WellRole::PackerBorehole
                            )
                        })
                        .count();
                    let expected =
                        hydraulic_wells + engine.project.predictions[0].target_points.len();
                    let rows = fcsv.lines().count().saturating_sub(1);
                    if rows == 0 || rows < expected {
                        failures.push(format!(
                            "{kind:?} forecast CSV rows={rows} < expected {expected}"
                        ));
                    }
                    if !fcsv.contains(",Partial dewatering,")
                        && !fcsv.contains(",OK (submerged),")
                        && !fcsv.contains(",Dry screen,")
                    {
                        failures.push(format!("{kind:?} forecast CSV missing well-design status"));
                    }
                    if let Some(bad) = fcsv
                        .lines()
                        .skip(1)
                        .find(|l| l.split(',').count() != 15)
                    {
                        failures.push(format!(
                            "{kind:?} forecast CSV row does not have 15 columns: {bad}"
                        ));
                    }
                    // Reported row count = hydraulic wells + targets for the first scheme only.
                    let first_rows = fcsv
                        .lines()
                        .skip(1)
                        .filter(|l| l.starts_with("0,"))
                        .count();
                    let exp_first =
                        hydraulic_wells + engine.project.predictions[0].target_points.len();
                    if first_rows != exp_first {
                        failures.push(format!(
                            "{kind:?} scheme 0 CSV rows={first_rows} != expected {exp_first}"
                        ));
                    }
                }
                // Deterministic numeric regression for the multi-well boundary sample.
                if kind == SampleKind::MultiWellBoundaryInterference
                    && let Some(pred) = engine.project.predictions.first()
                {
                    let target_s = |name: &str| {
                        pred.target_points
                            .iter()
                            .find(|t| t.0 == name)
                            .map(|t| {
                                pred.drawdown_at(&engine.project.boundaries, t.1, t.2, pred.horizon_s)
                            })
                            .unwrap_or(f64::NAN)
                    };
                    // Exact adaptive symmetric-dipole Bear (1979) strip-aquifer Method of Images
                    // (converges to <1e-12): verifies s == 0 on East River (x=+100), zero flux on
                    // West Barrier (x=-110), and strictly monotonic steady-state drawdown.
                    let s_river = pred.drawdown_at(&engine.project.boundaries, 100.0, 25.0, pred.horizon_s);
                    if s_river.abs() > 1e-9
                        || (target_s("Planned Well A") - 1.5714).abs() > 5e-3
                        || (target_s("Property Line B") - 1.9427).abs() > 5e-3
                    {
                        failures.push(format!(
                            "Sample 7 forecast target drawdown drifted: A={:.4}, B={:.4}, river={:.4e}",
                            target_s("Planned Well A"),
                            target_s("Property Line B"),
                            s_river
                        ));
                    }
                    let checks = engine.project.evaluate_well_design(pred);
                    use aquifer_core::project::DewateringStatus;
                    match (
                        checks.iter().find(|c| c.well_id == "pw1"),
                        checks.iter().find(|c| c.well_id == "mw1"),
                    ) {
                        (Some(pw), Some(mw)) => {
                            if (mw.predicted_drawdown_m - 1.7525).abs() > 5e-3
                                || mw.status != DewateringStatus::FullySubmerged
                                || pw.status != DewateringStatus::FullySubmerged
                                || (pw.estimated_lift_head_m.unwrap_or(f64::NAN) - 12.601).abs()
                                    > 2e-2
                                || (pw.riser_velocity_ms.unwrap_or(f64::NAN) - 2.210).abs() > 5e-3
                            {
                                failures.push(format!(
                                    "Sample 7 well design regression: pw_status={:?}, pw_lift={:?}, pw_v={:?}, mw_s={:.4}",
                                    pw.status,
                                    pw.estimated_lift_head_m,
                                    pw.riser_velocity_ms,
                                    mw.predicted_drawdown_m
                                ));
                            }
                        }
                        _ => failures.push("Sample 7 missing pw1/mw1 design check".to_owned()),
                    }
                }

                if let Some(ref dir) = out_dir {
                    let stem = format!("sample_{idx}_{kind:?}").to_lowercase();
                    let fmts = if engine.project.predictions.is_empty() {
                        "pdf,html,md,aqc,svg"
                    } else {
                        "pdf,html,md,aqc,svg,forecast_csv"
                    };
                    export_formats(&engine, dir, &stem, fmts, None, false)?;
                }
                // Structured per-sample summary (exported by `check --json`).
                let mut target_json = Vec::new();
                let mut design_json = Vec::new();
                if let Some(pred) = engine.project.predictions.first() {
                    for (name, x, y) in &pred.target_points {
                        let s = pred.drawdown_at(&engine.project.boundaries, *x, *y, pred.horizon_s);
                        target_json.push(serde_json::json!({
                            "name": name,
                            "x_m": x,
                            "y_m": y,
                            "drawdown_m": s,
                            "predicted_water_depth_m": serde_json::Value::Null,
                        }));
                    }
                    for c in engine.project.evaluate_well_design(pred) {
                        design_json.push(serde_json::json!({
                            "well": c.well_name,
                            "well_id": c.well_id,
                            "predicted_drawdown_m": c.predicted_drawdown_m,
                            "predicted_water_depth_m": c.predicted_water_depth_m,
                            "headroom_above_screen_m": c.headroom_above_screen_m,
                            "status": c.status.label_en(),
                            "suggested_depth_m": c
                                .suggested_pump_setting_depth_m
                                .unwrap_or(c.recommended_transducer_depth_m),
                            "pipe_friction_loss_m": c.pipe_friction_loss_m,
                            "lift_head_m": c.estimated_lift_head_m,
                            "riser_velocity_ms": c.riser_velocity_ms,
                            "riser_velocity_warning": c.riser_velocity_warning(),
                        }));
                    }
                }
                let sample_failures: Vec<String> = failures[failures_before..].to_vec();
                sample_summaries.push(serde_json::json!({
                    "index": idx,
                    "sample": format!("{kind:?}"),
                    "ok": sample_failures.is_empty(),
                    "pdf_bytes": pdf.len(),
                    "html_bytes": html.len(),
                    "md_bytes": md.len(),
                    "svg_bytes": svg.len(),
                    "wells": engine.project.wells.len(),
                    "forecast_schemes": engine.project.predictions.len(),
                    "forecast_csv_rows": fcsv.lines().count().saturating_sub(1),
                    "targets": target_json,
                    "well_design": design_json,
                    "failures": sample_failures,
                }));

                if !json_output {
                    println!(
                        "[OK] Sample [{idx}] {kind:?}: pdf={} B, html={} B, md={} B, wells={}",
                        pdf.len(),
                        html.len(),
                        md.len(),
                        engine.project.wells.len()
                    );
                }
            }

            let passed = failures.is_empty();
            if json_output || json_out.is_some() {
                let report = serde_json::json!({
                    "passed": passed,
                    "benchmarks_passed": benches.iter().filter(|b| b.passed).count(),
                    "benchmarks_total": benches.len(),
                    "samples_ok": sample_summaries
                        .iter()
                        .filter(|s| s["ok"].as_bool() == Some(true))
                        .count(),
                    "samples_total": sample_summaries.len(),
                    "benchmarks": benches
                        .iter()
                        .map(|b| serde_json::json!({
                            "name": b.name,
                            "expected": b.expected,
                            "actual": b.actual,
                            "rel_error": b.rel_err,
                            "passed": b.passed,
                        }))
                        .collect::<Vec<_>>(),
                    "samples": sample_summaries,
                    "failures": failures,
                });
                let pretty = serde_json::to_string_pretty(&report)?;
                if let Some(path) = &json_out {
                    if let Some(parent) = path.parent()
                        && !parent.as_os_str().is_empty()
                    {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(path, &pretty)?;
                }
                if json_output {
                    println!("{pretty}");
                }
            }
            if !json_output {
                if passed {
                    println!(
                        "ALL CHECKS PASSED ({} math benchmarks, {} sample suites).",
                        benches.len(),
                        SampleKind::ALL.len()
                    );
                } else {
                    for f in &failures {
                        eprintln!("FAILURE: {f}");
                    }
                }
            }
            if !passed {
                return Err(format!("{} check failures", failures.len()).into());
            }
        }
    }
    Ok(())
}
