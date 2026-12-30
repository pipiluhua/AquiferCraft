#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
use aquifer_craft::AquiferCraftEframeApp;
#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

#[cfg(not(target_arch = "wasm32"))]
fn build_app_icon() -> egui::IconData {
    let size = 64_u32;
    let mut rgba = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square mask (radius 14)
            let dx = (fx - 32.0).abs() - 18.0;
            let dy = (fy - 32.0).abs() - 18.0;
            let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - 12.0;
            if dist <= 0.8 {
                let alpha = (0.8 - dist).clamp(0.0, 1.0);
                // Technical cobalt gradient
                let t = fy / 64.0;
                let mut r = 12.0 * (1.0 - t) + 15.0 * t;
                let mut g = 74.0 * (1.0 - t) + 98.0 * t;
                let mut b = 210.0 * (1.0 - t) + 254.0 * t;

                // Dual white aquifer sine waves
                let w1 = 27.0 + 4.5 * ((fx - 10.0) * 0.16).sin();
                let w2 = 38.0 + 4.5 * ((fx - 10.0) * 0.16 + 0.6).sin();
                if (11.0..=53.0).contains(&fx) {
                    let d_wave = (fy - w1).abs().min((fy - w2).abs());
                    if d_wave < 2.4 {
                        let wa = (2.4 - d_wave).clamp(0.0, 1.0);
                        r = r * (1.0 - wa) + 255.0 * wa;
                        g = g * (1.0 - wa) + 255.0 * wa;
                        b = b * (1.0 - wa) + 255.0 * wa;
                    }
                }
                let idx = ((y * size + x) * 4) as usize;
                rgba[idx] = r as u8;
                rgba[idx + 1] = g as u8;
                rgba[idx + 2] = b as u8;
                rgba[idx + 3] = (alpha * 255.0) as u8;
            }
        }
    }
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn install_crash_logger() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_owned());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_owned()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "non-string panic payload".to_owned()
        };
        let line = format!("[AquiferCraft PANIC] at {loc}: {msg}\n");
        let log_path = std::env::var_os("APPDATA")
            .map(|p| std::path::PathBuf::from(p).join("AquiferCraft").join("crash.log"))
            .or_else(|| {
                std::env::var_os("HOME").map(|p| {
                    std::path::PathBuf::from(p)
                        .join(".config")
                        .join("aquifercraft")
                        .join("crash.log")
                })
            });
        if let Some(path) = log_path {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = f.write_all(line.as_bytes());
            }
        }
        eprint!("{line}");
    }));
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    install_crash_logger();
    let mut dump_dir: Option<std::path::PathBuf> = None;
    let mut open_file: Option<std::path::PathBuf> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--dump-screenshots" && i + 1 < args.len() {
            dump_dir = Some(std::path::PathBuf::from(&args[i + 1]));
            i += 2;
        } else if !args[i].starts_with("--") && open_file.is_none() {
            open_file = Some(std::path::PathBuf::from(&args[i]));
            i += 1;
        } else {
            i += 1;
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AquiferCraft")
            .with_decorations(false)
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 680.0])
            .with_icon(build_app_icon()),
        ..Default::default()
    };

    eframe::run_native(
        "AquiferCraft",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(AquiferCraftEframeApp::with_startup_options(
                dump_dir, open_file,
            )))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {}
