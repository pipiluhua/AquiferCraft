# AquiferCraft — Cross-Platform Rust Architecture

Following Craft-suite architectural conventions (clean-room separation, `unsafe_code = "forbid"`, deterministic engine commands, headless CLI/GUI parity, and WASM-ready core crates):

## Workspace Crates (`crates/` & `apps/`)

```text
AquiferTest/
├── Cargo.toml
├── docs/
│   ├── STUDY.md              # Clean-room AquiferTest functional & mathematical spec
│   ├── ARCHITECTURE.md       # Workspace layering & parity map
│   └── CHECK_REPORT.md       # Craft Anything Check & Refine verification log
├── crates/
│   ├── aquifer-units/        # L0: Dimensional unit system, conversions, formatting
│   ├── aquifer-math/         # L0: Pure Rust hydrogeology kernels (Bessel, Stehfest,
│   │                         #     Theis, Cooper-Jacob, Hantush, Neuman/WTAQ, Moench,
│   │                         #     Papadopulos-Cooper, Step, Slug, Lugeon, Bourdet, LM fit)
│   ├── aquifer-core/         # L1: Project domain model, wells, boundaries, preprocessing
│   │                         #     (barometric/trend), spatial grids, contouring, streamlines
│   ├── aquifer-io/           # L2: JSON (.aqc), CSV/TSV, Excel (.xlsx via pure-Rust zip+roxmltree), ASCII DXF
│   │                         #     logger parsers, SVG/CSV export
│   ├── aquifer-report/       # L2: Pure Rust PDF 1.4 vector/table report writer + HTML/MD
│   ├── aquifer-engine/       # L3: Stateful controller, Command/Action dispatcher,
│   │                         #     built-in sample datasets, undo/redo, parity engine
│   └── aquifer-ui/           # L4: Cross-platform egui/eframe workstation UI (theme tokens,
│                             #     i18n EN/ZH, interactive log-log/semi-log plot widget,
│                             #     Site Plan contour/streamline canvas, keyboard nav)
└── apps/
    ├── aquifer-craft-cli/    # Headless CLI & JSON automation runner (check/bench/batch)
    └── aquifer-craft/        # Cross-platform desktop + WASM entry point
```

## Design Invariants

1. **Zero `unsafe` code** across the entire workspace (`unsafe_code = "forbid"`).
2. **Pure Rust math & PDF**: No Fortran DLLs, Python runtimes, or native C dependencies that break cross-platform or `wasm32` compilation.
3. **Deterministic Command Parity**: Every UI mutation (`CreateTest`, `SetUnits`, `RunBarometricCorrection`, `FitModel`, `ExportPdf`, etc.) invokes `EngineCommand` in `aquifer-engine`, so `aquifer-craft-cli` and automated integration tests exercise the exact same code paths as the GUI.
4. **Verified Benchmarks**: `aquifer-math` tests verify numerical accuracy against USGS WTAQ (`out.sp1`, `out.sp2`, `t_out.txt`), USGS OFR 02-197 analytical formulas, and conservation/superposition identities.
