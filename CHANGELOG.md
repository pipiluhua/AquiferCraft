# Changelog

All notable changes to **AquiferCraft** are documented in this file.

## [0.2.0] - 2026-12-22

### Added
- **Custom Engineering Report Templates (`crates/core`, `crates/report`, `crates/ui`)**:
  - Added backward-compatible `ProjectMetadata` fields: `organization` (编制单位), `checked_by` (复核), `approved_by` (审定), `report_footer` (自定义页脚), and embedded `logo_png_base64` (单位 PNG Logo, self-contained inside `.aqc` files).
  - Pure-Rust PDF 1.4 writer (`crates/report/src/pdf.rs`) now embeds real Flate-compressed `/Type /XObject /Subtype /Image` RGB PNG logos alongside organization header, populated 4-column sign-off block, and custom footer — synchronized 1:1 across **PDF**, **HTML**, **Markdown**, and the **GUI A4 Preview** (configurable via **Reports → 模板与签审 ▾** or dropping a `.png` onto Tab 7).
- **Batch Multi-Well CSV Auto-Match Import (`crates/engine`, `crates/ui`)**:
  - New `EngineCommand::BatchImportWellCsvs` + smart `match_well_id_from_filename` (exact, normalized alphanumeric, and longest-token matching, distinguishing `MW-10` vs `MW-1`), automatically creating missing `WellTimeSeries`, splitting recovery if present, and re-fitting once with single-step Undo.
  - Added async multi-file OS picker (`pick_files_async`) via **Import ▾ → 批量导入多井水位 CSV (按井号匹配)...** and automatic batch dispatch when dragging & dropping 2+ `.csv`/`.tsv`/`.txt` files onto the window.
- **Windows Installer & `.aqc` File Association (`installer/`, `scripts/`)**:
  - Production Inno Setup 6 script (`installer/AquiferCraft.iss`, Simplified Chinese + English wizard, HKCU `.aqc` association, Start Menu/Desktop shortcuts, optional CLI PATH).
  - Zero-admin `.aqc` file association helper (`scripts/register_aqc_association.ps1`, bundled in portable ZIP) and unified installer/signing builder (`scripts/build_windows_installer.ps1`).

## [0.1.0] - 2026-12-22

### Added
- **Pure-Rust analytical solvers (`crates/math`, `crates/core`)**: 16 pumping test methods (Theis, Cooper-Jacob Time/Distance/Composite, Theis Recovery, Agarwal, Thiem, Hantush-Jacob, Hantush Modified Leaky, Neuman/WTAQ delayed yield, Papadopulos-Cooper wellbore storage, Moench/Warren-Root dual porosity, Step-Drawdown, Jacob-Lohman, Multi-well boundary superposition), 5 slug test methods (Hvorslev, Bouwer-Rice, CBP, KGS, van der Kamp), and 5-stage Lugeon packer test with Houlsby flow-regime classification.
- **Native reporting & data I/O (`crates/report`, `crates/io`)**: Pure-Rust `%PDF-1.4` multi-page vector PDF engine (zero external browser dependency), SVG, HTML, Markdown, `.aqc` JSON, CSV/TSV, pure-Rust `.xlsx`, and ASCII DXF import.
- **Hydrogeologist desktop workbench (`crates/ui`, `apps/aquifer-craft`)**: 7-tab frameless CAE interface with Light/Dark themes, bilingual Simplified Chinese / English UI, live global unit conversion, CAD borehole cross-section modal, 2D Site Plan contours/streamlines/Voronoi/forecast probes, and `docs/USER_MANUAL.md`.
- **Headless CLI (`apps/aquifer-craft-cli`)**: `samples`, `benchmark`, `analyze` (with `--lang zh` and `--export forecast_csv`), and `check` (with `--json` CI output).
- **Product polish (v30–v31)**:
  - Bilingual status-bar localization (`localize_status_message`) with semantic severity color coding (`Info` / `Warning` / `Error`), Lugeon status readout, and Explorer sidebar Chinese parity.
  - Native file **Drag-and-Drop** (`.aqc` / `.csv` / `.tsv` / `.xlsx` / `.dxf`) with translucent drop overlay, **OS window close guard** (`Alt+F4` / taskbar Close unsaved-changes confirmation), right-click **Save As** and **Recent Projects** quick menu.
  - In-app **Help, Shortcuts & About** modal (`?` button in header / `F1` shortcut) with version, shortcut reference, workflow guide, crash log path, and one-click diagnostics copy.
  - One-click clipboard **Copy** buttons for Pumping KPIs (`T/K/S/RMSE/R²`), Slug KPIs, Lugeon KPIs, and full Markdown report.
  - Visual polish: unified readout-strip pill height, edge-to-edge cross-section modal striped table, left-aligned Lugeon computed columns, inline deletable analysis rows, and uniform `ln(Re/rw)` notation.
  - Portable Windows release packager (`scripts/package_windows_portable.ps1`), MIT/Apache-2.0 license files, and cross-platform GitHub Actions CI (`.github/workflows/ci.yml`).

### Fixed & Hardened
- **Stability (v29)**: Non-blocking background-thread OS file dialogs with active WinForms owner window, deferred Slug deletion & safe index clamping across Undo/Redo/deletions, atomic `SetAllPumpingPointsActive`, FNV-1a cached drawdown contour grid, bounded leaky dipole & plot tick loops, and panic crash logger (`%APPDATA%\AquiferCraft\crash.log`).
- **Workflow parity (v27–v28)**: Strict slug seconds parsing, blank import safety, SWL/depth inheritance, `RemoveWell` reference cleanup, editable pumping duration, recovery CSV paste/import/export, dynamic CSV unit headers, and GUI direct `.aqc` launch.
