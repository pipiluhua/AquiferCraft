#![forbid(unsafe_code)]

use aquifer_engine::samples::SampleKind;
use aquifer_ui::i18n::Lang;
use aquifer_ui::theme::ThemeMode;
use aquifer_ui::{AquiferCraftApp, WorkspaceTab};
use eframe::egui;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
struct ScreenshotHarness {
    out_dir: PathBuf,
    step: usize,
    sub_frame: u32,
    waiting: bool,
    saved_flag: Arc<AtomicBool>,
}

/// Native/Web shell binding `aquifer_ui::AquiferCraftApp` to `eframe::App`.
pub struct AquiferCraftEframeApp {
    pub inner: AquiferCraftApp,
    #[cfg(not(target_arch = "wasm32"))]
    harness: Option<ScreenshotHarness>,
}

impl Default for AquiferCraftEframeApp {
    fn default() -> Self {
        Self::new()
    }
}

impl AquiferCraftEframeApp {
    pub fn new() -> Self {
        Self {
            inner: AquiferCraftApp::new(),
            #[cfg(not(target_arch = "wasm32"))]
            harness: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_screenshot_dir(dir: Option<PathBuf>) -> Self {
        Self::with_startup_options(dir, None)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_startup_options(dump_dir: Option<PathBuf>, open_file: Option<PathBuf>) -> Self {
        let harness = dump_dir.as_ref().map(|out_dir| {
            let _ = std::fs::create_dir_all(out_dir);
            ScreenshotHarness {
                out_dir: out_dir.clone(),
                step: 0,
                sub_frame: 0,
                waiting: false,
                saved_flag: Arc::new(AtomicBool::new(false)),
            }
        });
        let mut app = Self {
            inner: AquiferCraftApp::new(),
            harness,
        };
        if dump_dir.is_none()
            && let Some(path) = open_file
        {
            app.inner.open_project_from_path(&path);
        }
        app
    }
}

impl eframe::App for AquiferCraftEframeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref mut h) = self.harness {
            let scenes: &[(WorkspaceTab, Option<SampleKind>, Lang, ThemeMode, bool, &str)] = &[
                (
                    WorkspaceTab::Setup,
                    None,
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "00_blank_new_project_zh.png",
                ),
                (
                    WorkspaceTab::Analysis,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "04_analysis_zh.png",
                ),
                (
                    WorkspaceTab::Analysis,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::En,
                    ThemeMode::Light,
                    false,
                    "04_analysis_en.png",
                ),
                (
                    WorkspaceTab::Analysis,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::En,
                    ThemeMode::Dark,
                    false,
                    "04_analysis_dark_en.png",
                ),
                (
                    WorkspaceTab::Setup,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "01_setup_zh.png",
                ),
                (
                    WorkspaceTab::Discharge,
                    Some(SampleKind::StepDrawdown),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "02_discharge_zh.png",
                ),
                (
                    WorkspaceTab::WaterLevels,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "03_levels_zh.png",
                ),
                (
                    WorkspaceTab::SlugLugeon,
                    Some(SampleKind::SlugBouwerRiceHvorslev),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "05_slug_zh.png",
                ),
                (
                    WorkspaceTab::SitePlan,
                    Some(SampleKind::MultiWellBoundaryInterference),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "06_site_plan_zh.png",
                ),
                (
                    WorkspaceTab::Reports,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "07_reports_zh.png",
                ),
                (
                    WorkspaceTab::Analysis,
                    Some(SampleKind::ConfinedTheisMultiWell),
                    Lang::Zh,
                    ThemeMode::Light,
                    true,
                    "08_cross_section_modal_zh.png",
                ),
                (
                    WorkspaceTab::SlugLugeon,
                    Some(SampleKind::LugeonPacker5Stage),
                    Lang::Zh,
                    ThemeMode::Light,
                    false,
                    "09_lugeon_zh.png",
                ),
            ];

            let ctx = ui.ctx().clone();
            if h.waiting && h.saved_flag.load(Ordering::SeqCst) {
                h.waiting = false;
                h.saved_flag.store(false, Ordering::SeqCst);
                h.step += 1;
                h.sub_frame = 0;
            }

            if h.step >= scenes.len() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.inner.update_ui(ui);
                return;
            }

            let (tab, sample_opt, lang, mode, modal_open, filename) = scenes[h.step];
            if h.sub_frame == 0 && !h.waiting {
                let lang_changed = self.inner.lang != lang;
                self.inner.lang = lang;
                self.inner.theme_mode = mode;
                match sample_opt {
                    None => {
                        self.inner.reset_to_new_project();
                        self.inner.has_open_project = false;
                        self.inner.state.status_banner.clear();
                    }
                    Some(sample) => {
                        if lang_changed || self.inner.engine.active_sample != Some(sample) {
                            self.inner.execute_load_sample(sample);
                            self.inner.state.status_banner.clear();
                        }
                    }
                }
                self.inner.active_tab = tab;
                self.inner.cross_section_modal.open = modal_open;
                self.inner.engine.mark_saved();
            }

            self.inner.update_ui(ui);

            if !h.waiting {
                h.sub_frame += 1;
                if h.sub_frame >= 3 {
                    h.waiting = true;
                    let path = h.out_dir.join(filename);
                    let flag = Arc::clone(&h.saved_flag);
                    ctx.request_screenshot(move |img| {
                        let _ = write_rgb_png(&path, &img);
                        flag.store(true, Ordering::SeqCst);
                    });
                }
            }
            ctx.request_repaint();
            return;
        }

        self.inner.update_ui(ui);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_rgb_png(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let w = img.width() as u32;
    let h = img.height() as u32;
    let mut raw = Vec::with_capacity(((w * 3 + 1) * h) as usize);
    for y in 0..(h as usize) {
        raw.push(0_u8); // filter type None
        let row = &img.pixels[y * (w as usize)..(y + 1) * (w as usize)];
        for px in row {
            raw.push(px.r());
            raw.push(px.g());
            raw.push(px.b());
        }
    }

    // Zlib stream with stored (uncompressed) deflate blocks
    let mut z = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 2) * 5 + 6);
    z.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (idx, chunk) in chunks.iter().enumerate() {
        let is_last = idx + 1 == chunks.len();
        z.push(u8::from(is_last));
        let len = chunk.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(chunk);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut out = Vec::with_capacity(z.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &z);
    write_png_chunk(&mut out, b"IEND", &[]);

    std::fs::write(path, out)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

#[cfg(not(target_arch = "wasm32"))]
fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

#[cfg(not(target_arch = "wasm32"))]
fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

#[cfg(target_arch = "wasm32")]
pub async fn start_web(
    canvas: eframe::web_sys::HtmlCanvasElement,
) -> Result<(), eframe::wasm_bindgen::JsValue> {
    let runner = eframe::WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|_cc| Ok(Box::new(AquiferCraftEframeApp::new()))),
        )
        .await
}
