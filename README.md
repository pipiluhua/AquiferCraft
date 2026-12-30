# AquiferCraft

Cross-platform, pure-Rust (`#![forbid(unsafe_code)]`) hydrogeological pumping test, slug test, and Lugeon packer test workbench built via the **Craft Anything** clean-room engineering methodology (**Study -> Build -> Check -> Refine**).

## Key Capabilities

- **Pumping Test Analysis (`crates/math`, `crates/core`)**:
  - Confined: Theis (1935), Cooper-Jacob Type I/II/III (Time, Distance, Composite), Theis Recovery, Agarwal Equivalent Time, Thiem Steady-State, Papadopulos-Cooper Wellbore Storage, Jacob-Lohman Flowing Well.
  - Unconfined: Theis + Jacob Dewatering Correction, Neuman (1975) / USGS WTAQ (Barlow & Moench, 1999) Laplace-Stehfest delayed-yield + partial penetration + finite wellbore storage & skin.
  - Leaky & Fractured: Hantush-Jacob (1955), Hantush Modified Leaky with aquitard storage, Moench (1984) / Warren-Root (1963) dual-porosity slab/sphere fracture models.
  - Well Performance & Superposition: Hantush-Bierschenk / Rorabaugh Step-Drawdown, multi-well variable-rate schedules, linear Barrier (no-flow) & Recharge (constant-head) image-well boundaries, Bourdet et al. (1989) derivative diagnostics, and log-space Levenberg-Marquardt auto-fit with 95% confidence intervals and correlation matrix.
- **Slug & Lugeon Packer Tests**:
  - Hvorslev (1951), Bouwer & Rice (1976), Cooper-Bredehoeft-Papadopulos (1967), KGS Partial Penetration (Hyder et al., 1994), van der Kamp (1976) oscillatory underdamped slug test, plus 20% theoretical vs observed displacement quality check.
  - Multi-stage Lugeon packer tests with automated Houlsby (1976) flow-regime classification (`Laminar`, `Turbulent`, `Dilation`, `WashOut`, `VoidFilling`).
- **Data Preprocessing, Spatial Prediction & Pure-Rust Reporting**:
  - `.aqc` JSON projects, CSV/TSV/datetime logger import/export, pure-Rust `.xlsx` (`zip` + `roxmltree`), ASCII DXF import, Barometric Efficiency regression compensation, and OLS baseline trend removal.
  - Live global unit switching (`MetricHydroDay`, `MetricSi`, `UsCustomary` + per-quantity units, convert vs relabel).
  - 2D Site Plan drawdown heatmap, Marching Squares contours with labels, groundwater streamlines, Voronoi influence cells, interactive Distance Ruler, click-to-place / drag-to-move interference forecast probes managed in named forecast schemes (create/switch/rename/delete, inline probe rename & delete, persisted in the project; inactive schemes keep independent snapshots for wellfield/rate comparison; Markdown/HTML tables plus one PDF forecast hydrograph page per scheme and an SVG forecast hydrograph card embedded in HTML reports), and a color-coded Well Design & Dewatering Check (predicted horizon water level vs screen interval, headroom margin, suggested transducer depth, plus suggested pump setting depth, Hazen-Williams riser friction loss, riser velocity with `0.3–3.0 m/s` advisory and estimated lift head for pumping wells; riser diameter and C editable per scheme) shown on the Site Plan and in all report formats; export the per-scheme forecast and design-check table as CSV from the Site Plan scheme row or headless via `aquifer-craft-cli analyze --export forecast_csv` (`--scheme <index|name>` selects one scheme); `aquifer-craft-cli check --json` / `--json-out <file>` emit a machine-readable CI report.
  - Pure-Rust `%PDF-1.4` multi-page vector reports (Pumping, Contours, Slug, and Lugeon vector plots), standalone SVG, SVG-embedded HTML, and bilingual English/Simplified Chinese (`中文` / `EN`) UI & Markdown reports.

## Workspace Layout

- `crates/aquifer-units` — SI conversions and engineering formatting
- `crates/math` — Analytical, Bessel, Laplace-Stehfest, Bourdet, and LM solvers
- `crates/core` — Domain model, preprocessing, contours, streamlines, Voronoi
- `crates/io` — `.aqc`, CSV/TSV, pure-Rust `.xlsx`, ASCII DXF
- `crates/report` — Pure-Rust vector PDF 1.4, Vector SVG, HTML, Markdown
- `crates/engine` — Deterministic `EngineCommand` dispatcher with Undo/Redo and 8 sample projects
- `crates/ui` — Cross-platform `egui` scientific workstation UI (Light/Dark, EN/ZH)
- `apps/aquifer-craft-cli` — Headless CLI (`samples`, `benchmark`, `analyze`, `check`)
- `apps/aquifer-craft` — Desktop (`eframe` + `glow`) and WASM entry point

## Build & Verify (Windows GNU / Cross-Platform)

```powershell
# Run full unit, integration, and headless UI parity test suite
cargo +stable-x86_64-pc-windows-gnu test --workspace --offline

# Build release GUI and CLI binaries
cargo +stable-x86_64-pc-windows-gnu build --release --offline -p aquifer-craft-cli -p aquifer-craft

# Run USGS WTAQ / OFR 02-197 numerical benchmarks & 8-sample export parity check (add --json for CI)
.\target\release\aquifer-craft-cli.exe benchmark
.\target\release\aquifer-craft-cli.exe check --out-dir .\out
.\target\release\aquifer-craft-cli.exe check --json

# Launch desktop GUI (optionally pass a .aqc project file directly)
.\target\release\aquifer-craft.exe
.\target\release\aquifer-craft.exe path\to\project.aqc

# CLI localized Chinese report analysis
.\target\release\aquifer-craft-cli.exe analyze --sample confined-theis --lang zh --export md

# Build portable Windows release archive (dist\AquiferCraft-v0.2.0-windows-x86_64.zip + .sha256)
powershell -ExecutionPolicy Bypass -File .\scripts\package_windows_portable.ps1

# Build portable ZIP + Windows Inno Setup installer (when ISCC.exe is installed; supports optional Authenticode signing)
powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_installer.ps1

# Register double-click .aqc file association without admin rights (HKCU)
powershell -ExecutionPolicy Bypass -File .\scripts\register_aqc_association.ps1 -CreateStartMenuShortcut
```

## Keyboard Shortcuts, Templates & Batch Import

Press **`F1`** (or click **`?`** in the top-right header) inside the desktop app for the Help, Shortcuts & About dialog:

- `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` — New / Open / Save / Save As `.aqc`
- `Ctrl+Z` / `Ctrl+Y` — Undo / Redo
- `Ctrl+F` — Auto-fit active pumping model
- `Ctrl+1..7` — Switch workspace tabs
- **Drag & Drop**: Drop `.aqc` projects, `.xlsx`/`.dxf`/`.csv` files, or **multiple well CSVs at once** (`MW-1.csv`, `MW-2.csv`, ...) to auto-match by well name and batch-import with a single Undo step; right-click **Save** for **Save As** and **Open .aqc** for **Recent Projects**.
- **Custom Report Templates**: Open **Reports → Template & Sign-Off ▾** (`模板与签审 ▾`) to set Organization header, PNG Logo (embedded in `.aqc`, PDF `/XObject`, HTML, and GUI A4 preview), Prepared/Checked/Approved sign-off names, and custom page footer.
- One-click **Copy** buttons on Pumping Analysis, Slug, Lugeon, and Reports (`Copy Markdown`) copy structured summaries straight to the clipboard.
- Crash logs are written to `%APPDATA%\AquiferCraft\crash.log` (Windows).

## Documentation

- [docs/USER_MANUAL.md](docs/USER_MANUAL.md) — Step-by-step Chinese user manual & tutorial
- [CHANGELOG.md](CHANGELOG.md) — Release notes & milestone history
- [docs/STUDY.md](docs/STUDY.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), and [docs/CHECK_REPORT.md](docs/CHECK_REPORT.md) — Engineering methodology and benchmark verification
- Licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
