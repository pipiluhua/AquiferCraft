# AquiferCraft — Clean-Room Study Specification (AquiferTest Replication)

> **Methodology**: Craft Anything (`storytold/craft-anything`) 4-stage evidence-backed loop: **Study → Build → Check → Refine**.  
> **Mode**: Clean-room reconstruction (`session.clean_room = true`). No proprietary source code, binaries, assets, or trademarked product branding are copied. All UI terms, math engines, and workflows are independently implemented in pure Rust (`#![forbid(unsafe_code)]`) from public hydrogeology literature, Waterloo Hydrogeologic public AquiferTest documentation, and USGS Open-File Report 02-197 / WTAQ public domain references.

---

## 1. Product Identity & Cross-Platform Goals

- **Working Name**: **AquiferCraft** (`aquifer-craft`)
- **Target Platforms**: Windows (x64/ARM64), macOS (Universal), Linux (x64/ARM64), WebAssembly (`wasm32-unknown-unknown` browser app), plus headless CLI (`aquifer-craft-cli`).
- **UI Stack**: Pure Rust `egui` / `eframe` (no JS/TS/Electron/Tauri), strictly following Craft-suite principles:
  - Engine/UI separation (`aquifer-core`, `aquifer-io`, `aquifer-report`, `aquifer-engine`, `aquifer-ui`, `aquifer-cli`, `aquifer-app`).
  - All user actions route through deterministic engine commands so CLI/tests and GUI share 100% behavioral parity.
  - Full keyboard accessibility, theme tokens (Light/Dark scientific palette), and multilingual i18n (English + Simplified Chinese).

---

## 2. Target UI & Workflow Parity Matrix (Clean-Room Observation)

### 2.1 Top-Level Navigation Structure
Standard aquifer test analysis workstations organize work from left to right around sequential workspace tabs paired with a persistent left **Project Navigator** tree:

1. **Menu Bar & Ribbon / Toolbar**:
   - **File**: New Project, Open (`.aqc`), Save / Save As, Import (CSV / Excel `.xlsx`/`.xls` / Data Logger ASCII / Well Coordinates / DXF), Export Report (PDF / HTML / Markdown / CSV / SVG), Sample Projects (Theis Confined, Hantush Leaky, Neuman/WTAQ Unconfined, Step-Drawdown, Bouwer-Rice Slug, Oscillatory Slug, Lugeon Packer, Multi-Well Interference).
   - **Edit / Units**: Global Unit System Switcher (Metric / Imperial / Custom) with **"Convert Existing Values"** vs **"Change Labels Only"**.
   - **Analysis**: Add Pumping Test / Slug Test / Lugeon Test / Prediction Scenario; Auto-Fit (Levenberg-Marquardt / Nelder-Mead); Manual Match Mode; Derivative Diagnostics (`L`-spacing).
   - **Tools**: Barometric Compensation, Baseline Trend Correction, Lithology $K / S_y$ Sanity Checker (USGS OFR 02-197 Tables 1–3).
   - **View**: Light/Dark theme, Language (`中文` / `English`), Reset Layout.
2. **Left Project Navigator (Tree View)**:
   - Project Metadata (Name, Client, Location, Date, Hydrogeologist, Coordinate System)
   - Global Units & Lithology Material Reference
   - Wells Inventory (Pumping Wells, Observation Wells / Piezometers, coordinates $(X, Y)$, elevation, casing radius $r_c$, borehole radius $r_w$, screen top/bottom, aquifer thickness $b$)
   - Aquifer Boundaries (Barrier / No-Flow lines, Recharge / Constant-Head lines)
   - Tests (`Pumping Tests`, `Slug Tests`, `Lugeon Tests`, `Forward Predictions`)
     - Each Test expands to its child Analyses (e.g., *Theis*, *Cooper-Jacob*, *Bourdet Derivative*, *Hantush-Jacob*, *Neuman/WTAQ*, *Theis Recovery*).
3. **Sequential Workspace Tabs**:
   - **Tab 1 — Test & Aquifer Setup**: Project properties, Aquifer model type (Confined / Unconfined / Leaky / Fractured), Saturated thickness $b$, Anisotropy $K_z/K_r$, Well geometry & screen intervals, Lithology sanity reference.
   - **Tab 2 — Discharge / Rates / Stages**: Constant rate $Q$, Variable multi-step discharge schedule $(t_i, Q_i)$ with Gantt/step plot, or Lugeon 5-stage pressure & injection table.
   - **Tab 3 — Water Levels & Preprocessing**: Tabular editor + live hydrograph for each well; CSV/XLSX import; Depth-to-Water (DTW) $\leftrightarrow$ Elevation $\leftrightarrow$ Drawdown conversion; **Barometric Compensation** workbench ($BE$ estimator + corrected series preview); **Baseline Trend Correction** (pre-test linear regression + $R^2$ + $t$-stat).
   - **Tab 4 — Analysis & Diagnostics**:
     - Interactive scientific chart canvas supporting **Log-Log**, **Semi-Log** ($s$ vs $\log t$, $s$ vs $\log r$, $s$ vs $\log(t/r^2)$, $s'$ vs $\log(t/t')$), and **Linear** plots.
     - Simultaneous **Bourdet Derivative** overlay ($\Delta s / \Delta \ln t$ with live $L$-spacing slider `0.0..1.0`) and **Flow-Regime Diagnostic Hints**.
     - **Analytical Solution Library** selector + Parameter Inspector ($T, K, S, S_y, c, B, r/B, K_z/K_r, \text{Skin}, C, n, \alpha, \dots$) with interactive **Sliders**, **Lock/Free checkboxes**, **Bounds**, **Visual Drag/Match-Point**, and **One-Click Auto-Fit** (Levenberg-Marquardt).
     - Goodness-of-fit diagnostics: RMSE, MAE, $R^2$, Residual plot, Parameter Uncertainty (95% CI), Correlation matrix, and **USGS Hydrogeology Plausibility Warnings**.
   - **Tab 5 — Site Plan & Contours**:
     - 2D spatial map of pumping wells, observation wells, and boundary lines (Barrier / Recharge).
     - Interactive well placement & distance ruler.
     - Analytical spatial drawdown grid evaluated at time $t_{eval}$ with **Color Ramp**, **Marching-Squares Contour Isolines**, **Groundwater Flow Streamlines** (gradient vector field), and **Voronoi Influence Polygons**.
   - **Tab 6 — Prediction & Well Design**:
     - Forward multi-well & boundary superposition simulator: predict drawdown vs. time at any target coordinate or planned well, check transducer depth margin, interference between pumping wells, and pump lift estimates.
   - **Tab 7 — Reports & Export**:
     - Live report preview (Executive Summary, Project & Well Construction Table, Preprocessing Summary, Analytical Results & Diagnostics, Vector Charts, Site Plan Map) with one-click **PDF Export**, **HTML/Markdown Export**, and **CSV Data Export**.

---

## 3. Analytical & Numerical Specification (Verified Against Public Sources)

### 3.1 Pumping Test Methods
1. **Theis (1935)** — Confined, homogeneous, isotropic, infinite, fully penetrating line-source:
   - $s(r, t) = \frac{Q}{4\pi T} W(u)$, $u = \frac{r^2 S}{4 T t}$, $W(u) = \int_u^\infty \frac{e^{-y}}{y} dy$.
   - Exact $E_1(u)$ implemented to $<10^{-14}$ relative error across $u \in [10^{-300}, 100]$.
2. **Theis with Jacob Correction (1944)** — Unconfined drawdown correction:
   - $s_{eq} = s - \frac{s^2}{2b}$ (with inverse $s = b - \sqrt{b^2 - 2 b s_{eq}}$ for forward display).
3. **Cooper-Jacob (1946)** Straight-Line Approximations ($u < 0.05$ indicator):
   - **Type I (Time-Drawdown)**: $s = \frac{2.302585\, Q}{4\pi T} \log_{10}\left(\frac{2.25 T t}{r^2 S}\right)$; OLS regression over user-selectable active time window $[t_{min}, t_{max}]$.
   - **Type II (Distance-Drawdown)**: $s$ vs $\log_{10} r$ across wells at snapshot $t$; $T = \frac{2.302585\, Q}{2\pi \Delta s}$, $S = \frac{2.25 T t}{r_0^2}$ (and Dupuit unconfined $h^2$ mode).
   - **Type III (Composite Time-Distance)**: $s$ vs $\log_{10}(t/r^2)$ across all observation wells simultaneously.
4. **Theis Recovery (1935) & Agarwal Equivalent Time (1980)**:
   - Residual drawdown $s'(t') = \frac{Q}{4\pi T}[W(u) - W(u')]$, $u = \frac{r^2 S}{4 T t}$, $u' = \frac{r^2 S}{4 T t'}$.
   - Straight-line vs $\log_{10}(t/t')$, plus Agarwal equivalent time $t_e = \frac{t_p t'}{t_p + t'}$ enabling direct Theis/type-curve/derivative analysis of recovery!
5. **Thiem (1906)** Steady-State (Confined & Unconfined):
   - $T = \frac{Q \ln(r_2/r_1)}{2\pi(s_1 - s_2)}$; $K = \frac{Q \ln(r_2/r_1)}{\pi(h_2^2 - h_1^2)}$.
6. **Hantush-Jacob (1955)** Leaky Confined (no aquitard storage):
   - $s = \frac{Q}{4\pi T} W(u, r/B)$, $B = \sqrt{T c} = \sqrt{T b'/K'_z}$, $W(u, \beta) = \int_u^\infty \frac{1}{y} \exp\left(-y - \frac{\beta^2}{4y}\right) dy$.
7. **Hantush (1960)** Modified Leaky (with aquitard storage $\beta = \frac{r}{4B}\sqrt{\frac{S'}{S}}$):
   - Stehfest Laplace-transform solution for leaky confined aquifer with storage in upper/lower confining beds (benchmarked against USGS `WLeakyMoench` / `AQtest_DP_laq.for`).
8. **Neuman (1975) & Moench (1997 / WTAQ)** Unconfined Delayed Yield + Finite Wellbore Storage & Skin:
   - Full Laplace-Stehfest radial-axisymmetric model (`LTST2` confined finite-diameter partial-penetration + `LTST3` water-table unconfined with $S_s, S_y, K_z/K_r, r_w, C_{wd}, S_{skin}$, partial penetration $Z_{pd}, Z_{pl}, Z_{o1}, Z_{o2}$).
   - Validated directly against USGS WTAQ Sample Problem 1 (`t_out.txt` / `out.sp1`) and Sample Problem 2 (`out.sp2`).
9. **Papadopulos-Cooper (1967)** Large-Diameter Pumping Well:
   - Wellbore storage $\alpha = r_w^2 S / r_c^2$, Laplace-Stehfest inversion $\bar{s}_D(p) = \frac{K_0(\sqrt{p})}{p[\sqrt{p}K_1(\sqrt{p}) + \alpha p K_0(\sqrt{p})]}$.
10. **Moench (1984) / Warren-Root (1963)** Fractured Dual-Porosity Aquifer:
    - Fracture-matrix transfer ($\sigma, \lambda$, slab/sphere blocks, fracture skin) via Laplace-Stehfest inversion.
11. **Step-Drawdown & Well Performance**:
    - **Hantush-Bierschenk / Jacob**: $s_w(Q) = B Q + C Q^2$, plotting $s_w/Q$ vs $Q$ to compute linear aquifer loss $B$, turbulent well loss $C$, well efficiency $E = \frac{BQ}{BQ + CQ^2}$, plus **Rorabaugh** variable exponent $s_w = BQ + CQ^n$ and **USGS Multi-Step Superposition** for $T$ and $K_{annular} / \text{Skin}$.
12. **Jacob-Lohman (1952)** Flowing Well (Constant Drawdown, Variable Discharge):
    - $Q(t) = 2\pi T s_w G(\alpha)$, $\alpha = \frac{T t}{S r_w^2}$, straight-line $s_w / Q$ vs $\log_{10} t$.
13. **Superposition & Image-Well Boundaries**:
    - Variable pumping rates (piecewise step rates $\Delta Q_i$), multiple simultaneous pumping wells, and straight **Barrier (No-Flow)** and **Recharge (Constant-Head)** boundaries via image wells.

### 3.2 Diagnostic Derivative (Bourdet et al., 1989)
- Logarithmic derivative $\Delta s' = \frac{ds}{d(\ln t)} = t \frac{ds}{dt}$ using 3-point spacing with smoothing window $L \in [0, 1]$:
  $$s'_i = \frac{\frac{s_i - s_1}{\ln(t_i/t_1)} \ln(t_2/t_i) + \frac{s_2 - s_i}{\ln(t_2/t_i)} \ln(t_i/t_1)}{\ln(t_2/t_1)}$$
  where $t_1$ is the nearest left point with $\ln(t_i/t_1) \ge L$ and $t_2$ is the nearest right point with $\ln(t_2/t_i) \ge L$.
- Automatic diagnostic classification of radial flow plateau ($T = \frac{Q}{4\pi s'_{plateau}}$), wellbore storage (slope $\approx +1$), barrier doubling, recharge drop-off, and leaky/dual-porosity trough.

### 3.3 Slug Test Methods
1. **Hvorslev (1951)**: Semi-log $\ln(H(t)/H_0)$ vs $t$, $t_{37}$ intercept, $K = \frac{r_c^2 \ln(L_e/R)}{2 L_e t_{37}}$ (for $L_e/R > 8$, plus exact shape factors for general $L_e/R$ and anisotropic $\sqrt{K_h/K_v}$).
2. **Bouwer-Rice (1976)**: Unconfined/confined partial or full penetration with exact empirical $A, B, C$ functions of $L_e / r_w$ to compute $\ln(R_e / r_w)$ and $K = \frac{r_c^2 \ln(R_e/r_w)}{2 L_e} \frac{1}{t} \ln\left(\frac{y_0}{y_t}\right)$.
3. **Cooper-Bredehoeft-Papadopulos (1967)**: Type curves $H(t)/H_0 = F(\beta, \alpha)$ via Laplace-Stehfest inversion, yielding $T$ and $S$.
4. **KGS Model (Hyder et al., 1994)** & **van der Kamp (1976) Oscillatory Underdamped**:
   - Damped harmonic envelope $\gamma$, angular frequency $\omega$, $T = b + 2.302585 a \log_{10} T$ iterative fixed-point solver, and full time-series damped cosine fit $y(t) = y_0 e^{-\gamma t} (\cos\omega t + \frac{\gamma}{\omega}\sin\omega t)$.
5. **Slug Quality Check**: Compare observed $y_0$ vs theoretical $y_E = V_{slug}/(\pi r_c^2)$, effective casing radius $r_{EC} = r_c \sqrt{y_E / y_0}$.

### 3.4 Lugeon (Packer) Test Analysis
- 5-stage pressure protocol ($P_1 \to P_2 \to P_3 \to P_4 \to P_5$), calculating effective pressure $P_{eff} = P_{gauge} + \gamma_w h_{gauge\_to\_wl} - \Delta P_{loss}$.
- Lugeon value per stage: $LU_i = \frac{10 \, q_i}{L_{interval} \cdot P_{eff, i}}$ (with $q_i$ in $\text{L/min}$, $L$ in $\text{m}$, $P_{eff}$ in $\text{MPa}$; equivalent to $LU = \frac{q_i}{L \cdot P_{bar}} \times 10$).
- Automated **Houlsby (1976) Flow Regime Classification**: Laminar, Turbulent, Dilation, Wash-out, Void-filling, selecting representative Lugeon value & equivalent $K \approx LU \times 1.3 \times 10^{-7}\text{ m/s}$.

### 3.5 Nonlinear Automatic Fitting & Uncertainty
- Multi-well / single-well **Levenberg-Marquardt** optimizer in $\log$-parameter space ($\theta_k = \ln p_k$) for strictly positive hydraulic parameters, with fallback **Nelder-Mead** simplex polish and parameter bounds/locks.
- Post-fit Jacobian $J$, covariance matrix $(J^T J)^{-1} \hat{\sigma}^2$, 95% confidence intervals, correlation matrix, RMSE, $R^2$, and residuals.
