#![forbid(unsafe_code)]

pub mod samples;

use aquifer_core::preprocess::{LevelMeasurementMode, TimeLevelSample};
use aquifer_core::project::{
    AquiferKind, AquiferProject, DischargeStep, LugeonTestData, ProjectMetadata, PumpingAnalysis,
    PumpingMethod, PumpingParameters, PumpingTestData, SlugAnalysis, SlugMethod, SlugTestData,
    Well, WellRole, WellTimeSeries,
};
use aquifer_io::{
    load_project_json, parse_discharge_steps_delimited, parse_lugeon_stages_delimited,
    parse_time_series_delimited, parse_wells_delimited, save_project_json,
};
use aquifer_math::lugeon::LugeonStageInput;
use aquifer_math::pumping::LinearBoundary2D;
use aquifer_math::slug::HvorslevIntakeGeometry;
use aquifer_report::{
    generate_project_html, generate_project_markdown, generate_project_pdf, generate_project_svg,
};
use aquifer_units::{LengthUnit, TimeUnit, UnitConfig};
use samples::{SampleKind, build_sample_project};
use serde::{Deserialize, Serialize};

/// Pumping-test templates offered by "New Pumping Test ▾" (each seeds aquifer type,
/// discharge schedule, synthetic demo readings and the matching default analysis method).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PumpingTestPreset {
    ConstantRateConfined,
    ConstantRateUnconfined,
    LeakyConfined,
    StepDrawdown,
    Recovery,
    FracturedDualPorosity,
}

impl PumpingTestPreset {
    pub const ALL: &'static [Self] = &[
        Self::ConstantRateConfined,
        Self::ConstantRateUnconfined,
        Self::LeakyConfined,
        Self::StepDrawdown,
        Self::Recovery,
        Self::FracturedDualPorosity,
    ];

    pub fn label_en(self) -> &'static str {
        match self {
            Self::ConstantRateConfined => "Constant-Rate Test (Confined)",
            Self::ConstantRateUnconfined => "Constant-Rate Test (Unconfined)",
            Self::LeakyConfined => "Constant-Rate Test (Leaky Confined)",
            Self::StepDrawdown => "Step-Drawdown Test (Well Loss)",
            Self::Recovery => "Recovery Test (After Pump Shut-Off)",
            Self::FracturedDualPorosity => "Fractured Dual-Porosity Test (Moench)",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::ConstantRateConfined => "恒定流量抽水试验（承压含水层）",
            Self::ConstantRateUnconfined => "恒定流量抽水试验（潜水延迟给水）",
            Self::LeakyConfined => "恒定流量抽水试验（越流承压）",
            Self::StepDrawdown => "阶梯流量抽水试验（井损 B·Q + C·Q²）",
            Self::Recovery => "停泵水位恢复试验（Horner t/t'）",
            Self::FracturedDualPorosity => "双重介质裂隙抽水试验（Moench）",
        }
    }

    fn test_name_en(self) -> &'static str {
        match self {
            Self::ConstantRateConfined => "Constant-Rate Pumping Test",
            Self::ConstantRateUnconfined => "Unconfined Pumping Test",
            Self::LeakyConfined => "Leaky Aquifer Pumping Test",
            Self::StepDrawdown => "Step-Drawdown Pumping Test",
            Self::Recovery => "Recovery Test",
            Self::FracturedDualPorosity => "Fractured Aquifer Pumping Test",
        }
    }

    fn default_method(self) -> PumpingMethod {
        match self {
            Self::ConstantRateConfined => PumpingMethod::Theis,
            Self::ConstantRateUnconfined => PumpingMethod::NeumanWtaqUnconfined,
            Self::LeakyConfined => PumpingMethod::HantushJacobLeaky,
            Self::StepDrawdown => PumpingMethod::StepDrawdown,
            Self::Recovery => PumpingMethod::TheisRecovery,
            Self::FracturedDualPorosity => PumpingMethod::MoenchFractured,
        }
    }

    fn analysis_name(self) -> &'static str {
        match self {
            Self::ConstantRateConfined => "Theis Curve Match",
            Self::ConstantRateUnconfined => "Neuman Delayed Yield",
            Self::LeakyConfined => "Hantush-Jacob Leaky Fit",
            Self::StepDrawdown => "Hantush-Bierschenk Step Loss",
            Self::Recovery => "Theis Recovery",
            Self::FracturedDualPorosity => "Moench Fractured Fit",
        }
    }

    fn aquifer_kind(self) -> AquiferKind {
        match self {
            Self::ConstantRateUnconfined => AquiferKind::Unconfined,
            Self::LeakyConfined => AquiferKind::LeakyConfined,
            Self::FracturedDualPorosity => AquiferKind::FracturedDualPorosity,
            _ => AquiferKind::Confined,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineCommand {
    NewProject,
    LoadSample(SampleKind),
    LoadProjectJson(String),
    SetMetadata(ProjectMetadata),
    SetUnits {
        units: UnitConfig,
        convert_existing: bool,
    },
    AddWell(Well),
    UpdateWell {
        index: usize,
        well: Well,
    },
    RemoveWell(usize),
    AddBoundary(LinearBoundary2D),
    RemoveBoundary(usize),
    SetPumpingParameters {
        test_idx: usize,
        analysis_idx: usize,
        params: PumpingParameters,
        method: PumpingMethod,
    },
    AddPumpingAnalysis {
        test_idx: usize,
        name: String,
        method: PumpingMethod,
    },
    RemovePumpingAnalysis {
        test_idx: usize,
        analysis_idx: usize,
    },
    SetPumpingTargetWells {
        test_idx: usize,
        analysis_idx: usize,
        well_ids: Vec<String>,
    },
    SetSeriesMode {
        test_idx: usize,
        series_idx: usize,
        mode: LevelMeasurementMode,
        static_level_m: f64,
    },
    EvaluatePumpingAnalysis {
        test_idx: usize,
        analysis_idx: usize,
        auto_fit: bool,
    },
    EstimateBarometric {
        test_idx: usize,
        series_idx: usize,
        pre_test_end_s: f64,
    },
    ToggleBarometric {
        test_idx: usize,
        series_idx: usize,
        enabled: bool,
        efficiency: f64,
    },
    EstimateTrend {
        test_idx: usize,
        series_idx: usize,
        pre_test_end_s: f64,
    },
    ToggleTrend {
        test_idx: usize,
        series_idx: usize,
        enabled: bool,
        slope_m_per_s: f64,
    },
    ImportDelimitedSeries {
        test_idx: usize,
        series_idx: usize,
        csv_text: String,
    },
    ImportMappedSeries {
        test_idx: usize,
        series_idx: usize,
        recovery: bool,
        samples: Vec<aquifer_core::preprocess::TimeLevelSample>,
    },
    /// Batch-import multiple water-level CSV/TSV files, auto-matching each filename stem to a project well.
    BatchImportWellCsvs {
        test_idx: usize,
        files: Vec<(String, String)>,
    },
    EvaluateSlugAnalysis {
        test_idx: usize,
        analysis_idx: usize,
        auto_fit: bool,
    },
    ToggleSlugPointExclusion {
        test_idx: usize,
        analysis_idx: usize,
        point_idx: usize,
    },
    SetAllSlugPointsActive {
        test_idx: usize,
        analysis_idx: usize,
        active: bool,
    },
    AddSlugAnalysis {
        test_idx: usize,
        name: String,
        method: SlugMethod,
    },
    EvaluateLugeon {
        test_idx: usize,
    },
    AddPumpingTest {
        name: String,
        pumping_well_id: String,
        aquifer_kind: AquiferKind,
        aquifer_thickness_m: f64,
    },
    /// Create a blank pumping test with zero synthetic readings (ready for real field entry/import).
    AddBlankPumpingTest {
        name: String,
        pumping_well_id: Option<String>,
        aquifer_kind: AquiferKind,
        aquifer_thickness_m: f64,
    },
    /// Create a pumping test from a template (type-specific schedule, data and method).
    AddPumpingTestPreset {
        preset: PumpingTestPreset,
        pumping_well_id: Option<String>,
    },
    RemovePumpingTest(usize),
    RenamePumpingTest {
        index: usize,
        name: String,
    },
    RemoveSlugTest(usize),
    RemoveSlugAnalysis {
        test_idx: usize,
        analysis_idx: usize,
    },
    RemoveLugeonTest(usize),
    ImportWellsCsv {
        csv_text: String,
    },
    ImportDischargeCsv {
        test_idx: usize,
        csv_text: String,
    },
    ImportLugeonCsv {
        test_idx: usize,
        csv_text: String,
    },
    ImportSeriesSamples {
        test_idx: usize,
        series_idx: usize,
        samples: Vec<TimeLevelSample>,
    },
    ImportRecoveryCsv {
        test_idx: usize,
        series_idx: usize,
        csv_text: String,
    },
    AddWellSeries {
        test_idx: usize,
        well_id: String,
    },
    AddSlugTest {
        name: String,
        well_id: String,
        method: SlugMethod,
    },
    ImportSlugCsv {
        test_idx: usize,
        csv_text: String,
    },
    AddLugeonTest {
        name: String,
        borehole_id: String,
    },
    TogglePumpingPointActive {
        test_idx: usize,
        analysis_idx: usize,
        well_id: String,
        point_idx: usize,
    },
    SetAllPumpingPointsActive {
        test_idx: usize,
        analysis_idx: usize,
        active: bool,
    },
    AutoDetectFitWindow {
        test_idx: usize,
        analysis_idx: usize,
    },
    AddPredictionTarget {
        name: String,
        x_m: f64,
        y_m: f64,
    },
    RemovePredictionTarget {
        index: usize,
    },
    RenamePredictionTarget {
        index: usize,
        name: String,
    },
    MovePredictionTarget {
        index: usize,
        x_m: f64,
        y_m: f64,
    },
    ClearPredictionTargets,
    SetPredictionHorizon {
        horizon_s: f64,
    },
    SetPredictionPipeConfig {
        riser_diameter_m: f64,
        hazen_williams_c: f64,
    },
    AddPredictionScenario {
        name: String,
    },
    RemovePredictionScenario {
        index: usize,
    },
    SetActivePredictionScenario {
        index: usize,
    },
    RenamePredictionScenario {
        index: usize,
        name: String,
    },
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
pub struct CommandOutcome {
    pub ok: bool,
    pub message: String,
}

pub struct AquiferEngine {
    pub project: AquiferProject,
    pub undo_stack: Vec<AquiferProject>,
    pub redo_stack: Vec<AquiferProject>,
    pub active_pumping_test: usize,
    pub active_pumping_analysis: usize,
    pub active_slug_test: usize,
    pub active_slug_analysis: usize,
    pub active_lugeon_test: usize,
    pub active_prediction: usize,
    pub active_sample: Option<SampleKind>,
    pub is_dirty: bool,
    last_cmd_was_param_tweak: bool,
    pub last_status: String,
}

impl Default for AquiferEngine {
    fn default() -> Self {
        Self::new_with_sample(SampleKind::ConfinedTheisMultiWell)
    }
}

impl AquiferEngine {
    /// Starts with a truly blank project (0 wells, 0 tests, no sample data) — ideal for desktop launch.
    pub fn new_blank() -> Self {
        Self {
            project: AquiferProject::blank(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_pumping_test: 0,
            active_pumping_analysis: 0,
            active_slug_test: 0,
            active_slug_analysis: 0,
            active_lugeon_test: 0,
            active_prediction: 0,
            active_sample: None,
            is_dirty: false,
            last_cmd_was_param_tweak: false,
            last_status: String::new(),
        }
    }

    pub fn new_with_sample(kind: SampleKind) -> Self {
        Self {
            project: build_sample_project(kind),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_pumping_test: 0,
            active_pumping_analysis: 0,
            active_slug_test: 0,
            active_slug_analysis: 0,
            active_lugeon_test: 0,
            active_prediction: 0,
            active_sample: Some(kind),
            is_dirty: false,
            last_cmd_was_param_tweak: false,
            last_status: format!("Loaded sample: {}", kind.title_en()),
        }
    }

    /// Index of the currently selected forecast scenario (clamped to the valid range;
    /// returns 0 when the project has no persisted scenario yet).
    pub fn active_prediction_index(&self) -> usize {
        if self.project.predictions.is_empty() {
            0
        } else {
            self.active_prediction.min(self.project.predictions.len() - 1)
        }
    }

    /// Currently selected persisted forecast scenario, if any.
    pub fn active_prediction(&self) -> Option<&aquifer_core::project::PredictionScenario> {
        self.project.predictions.get(self.active_prediction_index())
    }

    fn clamp_active_prediction(&mut self) {
        if self.project.predictions.is_empty() {
            self.active_prediction = 0;
        } else if self.active_prediction >= self.project.predictions.len() {
            self.active_prediction = self.project.predictions.len() - 1;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn mark_saved(&mut self) {
        self.is_dirty = false;
    }

    pub fn clamp_active_indices(&mut self) {
        self.active_pumping_test = self
            .active_pumping_test
            .min(self.project.pumping_tests.len().saturating_sub(1));
        self.active_pumping_analysis = self
            .project
            .pumping_tests
            .get(self.active_pumping_test)
            .map(|p| p.analyses.len().saturating_sub(1))
            .map(|max_i| self.active_pumping_analysis.min(max_i))
            .unwrap_or(0);
        self.active_slug_test = self
            .active_slug_test
            .min(self.project.slug_tests.len().saturating_sub(1));
        self.active_slug_analysis = self
            .project
            .slug_tests
            .get(self.active_slug_test)
            .map(|s| s.analyses.len().saturating_sub(1))
            .map(|max_i| self.active_slug_analysis.min(max_i))
            .unwrap_or(0);
        self.active_lugeon_test = self
            .active_lugeon_test
            .min(self.project.lugeon_tests.len().saturating_sub(1));
        self.clamp_active_prediction();
    }

    /// Marks the project dirty after direct in-place table/field edits and refreshes
    /// active analytical models & forecast scenarios so every view stays synchronized.
    pub fn mark_dirty_and_recompute(&mut self) {
        self.clamp_active_indices();
        self.is_dirty = true;
        let ti = self.active_pumping_test;
        let ai = self.active_pumping_analysis;
        if let Some(pt) = self.project.pumping_tests.get_mut(ti)
            && ai < pt.analyses.len()
        {
            pt.evaluate_analysis(
                ai,
                &self.project.wells,
                &self.project.boundaries,
                &self.project.metadata.lithology,
                false,
            );
        }
        let sti = self.active_slug_test;
        let sai = self.active_slug_analysis;
        if let Some(st) = self.project.slug_tests.get_mut(sti)
            && sai < st.analyses.len()
        {
            st.evaluate_analysis(
                sai,
                &self.project.wells,
                &self.project.metadata.lithology,
                false,
            );
        }
        if let Some(lt) = self.project.lugeon_tests.get_mut(self.active_lugeon_test) {
            lt.evaluate();
        }
        self.sync_prediction_from_active();
    }

    /// Ensures a blank pumping test (with ZERO synthetic readings) exists when a user imports
    /// discharge or water-level files directly into a blank project.
    fn ensure_blank_pumping_test_for_import(&mut self, ensure_series_at: Option<usize>) {
        if self.project.wells.is_empty() {
            self.project.wells.push(Well {
                id: "pw1".to_owned(),
                name: "PW-1".to_owned(),
                role: WellRole::Pumping,
                x_m: 0.0,
                y_m: 0.0,
                ground_elevation_m: 100.0,
                casing_radius_m: 0.15,
                borehole_radius_m: 0.20,
                screen_top_depth_m: 10.0,
                screen_bottom_depth_m: 30.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 10.0,
                aquifer_thickness_m: 20.0,
            });
            self.project.wells.push(Well {
                id: "mw1".to_owned(),
                name: "MW-1".to_owned(),
                role: WellRole::Observation,
                x_m: 25.0,
                y_m: 0.0,
                ground_elevation_m: 100.0,
                casing_radius_m: 0.05,
                borehole_radius_m: 0.08,
                screen_top_depth_m: 10.0,
                screen_bottom_depth_m: 30.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 10.0,
                aquifer_thickness_m: 20.0,
            });
        }
        if self.project.pumping_tests.is_empty() {
            let _ = self.dispatch_inner(EngineCommand::AddBlankPumpingTest {
                name: "Pumping Test 1".to_owned(),
                pumping_well_id: None,
                aquifer_kind: AquiferKind::Confined,
                aquifer_thickness_m: 20.0,
            });
        }
        if let Some(req_ti) = ensure_series_at {
            let ti = req_ti.min(self.project.pumping_tests.len().saturating_sub(1));
            if let Some(pt) = self.project.pumping_tests.get_mut(ti)
                && pt.series.is_empty()
                && let Some(w) = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id != pt.pumping_well_id)
                    .or_else(|| self.project.wells.first())
            {
                let wid = w.id.clone();
                pt.series.push(WellTimeSeries {
                    well_id: wid.clone(),
                    mode: LevelMeasurementMode::Drawdown,
                    static_level_m: w.static_water_depth_m,
                    raw_samples: Vec::new(),
                    barometric_samples: Vec::new(),
                    apply_barometric: false,
                    barometric_efficiency: 0.0,
                    apply_trend: false,
                    trend_slope_m_per_s: 0.0,
                    drawdown_series: Vec::new(),
                    recovery_series: Vec::new(),
                });
                if let Some(an) = pt.analyses.first_mut()
                    && !an.target_well_ids.contains(&wid)
                {
                    an.target_well_ids.push(wid);
                }
            }
        }
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 40 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.project.clone());
        self.redo_stack.clear();
        self.is_dirty = true;
        self.last_cmd_was_param_tweak = false;
    }

    pub fn dispatch(&mut self, cmd: EngineCommand) -> CommandOutcome {
        // Only commands that alter the hydraulic model refresh the *active* scenario;
        // scheme switching / loading / undo leave stored scenario snapshots untouched.
        let sync_needed = matches!(
            &cmd,
            EngineCommand::SetPumpingParameters { .. }
                | EngineCommand::EvaluatePumpingAnalysis { .. }
                | EngineCommand::AddWell(_)
                | EngineCommand::UpdateWell { .. }
                | EngineCommand::RemoveWell(_)
                | EngineCommand::AddPumpingAnalysis { .. }
                | EngineCommand::RemovePumpingAnalysis { .. }
                | EngineCommand::SetUnits { .. }
        );
        let out = self.dispatch_inner(cmd);
        self.clamp_active_prediction();
        if out.ok && sync_needed {
            self.sync_prediction_from_active();
        }
        out
    }

    /// Refresh the active forecast scenario from the active pumping analysis so Site Plan
    /// forecasts and reports reflect the latest wells, discharge schedule, and fitted
    /// parameters. Targets and horizon are preserved; inactive scenarios keep their snapshots.
    pub fn sync_prediction_from_active(&mut self) {
        let pi = self.active_prediction_index();
        let ti = self.active_pumping_test;
        let ai = self.active_pumping_analysis;
        self.project
            .sync_prediction_from_analysis(pi, ti, ai);
    }

    fn dispatch_inner(&mut self, cmd: EngineCommand) -> CommandOutcome {
        if !matches!(
            cmd,
            EngineCommand::SetPumpingParameters { .. }
                | EngineCommand::SetPredictionHorizon { .. }
                | EngineCommand::SetPredictionPipeConfig { .. }
        ) {
            self.last_cmd_was_param_tweak = false;
        }
        match cmd {
            EngineCommand::AddPredictionTarget { name, x_m, y_m } => {
                if !x_m.is_finite() || !y_m.is_finite() {
                    return CommandOutcome {
                        ok: false,
                        message: "Forecast target coordinates must be finite".to_owned(),
                    };
                }
                self.push_undo();
                let pi = self.active_prediction_index();
                let ti = self.active_pumping_test;
                let ai = self.active_pumping_analysis;
                let sc = self.project.ensure_prediction_scenario(pi, ti, ai);
                sc.target_points.push((name.clone(), x_m, y_m));
                self.last_status = format!("Added forecast target {name}");
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::RemovePredictionTarget { index } => {
                let pi = self.active_prediction_index();
                let exists = self
                    .project
                    .predictions
                    .get(pi)
                    .is_some_and(|p| index < p.target_points.len());
                if exists {
                    self.push_undo();
                    let removed = self.project.predictions[pi].target_points.remove(index);
                    self.last_status = format!("Removed forecast target {}", removed.0);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast target index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RenamePredictionTarget { index, name } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return CommandOutcome {
                        ok: false,
                        message: "Forecast target name cannot be empty".to_owned(),
                    };
                }
                let pi = self.active_prediction_index();
                let exists = self
                    .project
                    .predictions
                    .get(pi)
                    .is_some_and(|p| index < p.target_points.len());
                if exists {
                    self.push_undo();
                    let target = &mut self.project.predictions[pi].target_points[index];
                    target.0 = trimmed.to_owned();
                    self.last_status = format!("Renamed forecast target to {trimmed}");
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast target index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::MovePredictionTarget { index, x_m, y_m } => {
                if !x_m.is_finite() || !y_m.is_finite() {
                    return CommandOutcome {
                        ok: false,
                        message: "Forecast target coordinates must be finite".to_owned(),
                    };
                }
                let pi = self.active_prediction_index();
                let exists = self
                    .project
                    .predictions
                    .get(pi)
                    .is_some_and(|p| index < p.target_points.len());
                if exists {
                    self.push_undo();
                    let target = &mut self.project.predictions[pi].target_points[index];
                    target.1 = x_m;
                    target.2 = y_m;
                    self.last_status = format!("Moved forecast target {}", target.0);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast target index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::ClearPredictionTargets => {
                let pi = self.active_prediction_index();
                let had_targets = self
                    .project
                    .predictions
                    .get(pi)
                    .is_some_and(|p| !p.target_points.is_empty());
                if had_targets {
                    self.push_undo();
                    self.project.predictions[pi].target_points.clear();
                }
                self.last_status = "Cleared forecast targets".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::SetPredictionHorizon { horizon_s } => {
                if !horizon_s.is_finite() || horizon_s <= 0.0 {
                    return CommandOutcome {
                        ok: false,
                        message: "Forecast horizon must be a positive duration".to_owned(),
                    };
                }
                if !self.last_cmd_was_param_tweak {
                    self.push_undo();
                    self.last_cmd_was_param_tweak = true;
                } else {
                    self.is_dirty = true;
                }
                let clamped = horizon_s.clamp(3_600.0, 365.0 * 86_400.0);
                let pi = self.active_prediction_index();
                let ti = self.active_pumping_test;
                let ai = self.active_pumping_analysis;
                let sc = self.project.ensure_prediction_scenario(pi, ti, ai);
                sc.horizon_s = clamped;
                self.last_status = "Updated forecast horizon".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::SetPredictionPipeConfig {
                riser_diameter_m,
                hazen_williams_c,
            } => {
                if !riser_diameter_m.is_finite()
                    || !(0.01..=2.0).contains(&riser_diameter_m)
                {
                    return CommandOutcome {
                        ok: false,
                        message: "Riser diameter must be between 0.01 m and 2.0 m".to_owned(),
                    };
                }
                if !hazen_williams_c.is_finite() || !(50.0..=200.0).contains(&hazen_williams_c) {
                    return CommandOutcome {
                        ok: false,
                        message: "Hazen-Williams C must be between 50 and 200".to_owned(),
                    };
                }
                if !self.last_cmd_was_param_tweak {
                    self.push_undo();
                    self.last_cmd_was_param_tweak = true;
                } else {
                    self.is_dirty = true;
                }
                let pi = self.active_prediction_index();
                let ti = self.active_pumping_test;
                let ai = self.active_pumping_analysis;
                let sc = self.project.ensure_prediction_scenario(pi, ti, ai);
                sc.riser_diameter_m = riser_diameter_m;
                sc.hazen_williams_c = hazen_williams_c;
                self.last_status = "Updated forecast riser pipe configuration".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::AddPredictionScenario { name } => {
                self.push_undo();
                let ti = self.active_pumping_test;
                let ai = self.active_pumping_analysis;
                let mut sc = self.project.default_prediction_scenario(ti, ai);
                sc.id = format!("pred{}", self.project.predictions.len() + 1);
                let trimmed = name.trim();
                sc.name = if trimmed.is_empty() {
                    format!("Scheme {}", self.project.predictions.len() + 1)
                } else {
                    trimmed.to_owned()
                };
                let label = sc.name.clone();
                self.project.predictions.push(sc);
                self.active_prediction = self.project.predictions.len() - 1;
                self.last_status = format!("Added forecast scheme {label}");
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::RemovePredictionScenario { index } => {
                if index < self.project.predictions.len() {
                    self.push_undo();
                    let removed = self.project.predictions.remove(index);
                    self.clamp_active_indices();
                    self.last_status = format!("Removed forecast scheme {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast scenario index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::SetActivePredictionScenario { index } => {
                if index < self.project.predictions.len() {
                    self.active_prediction = index;
                    self.last_status =
                        format!("Selected forecast scheme {}", self.project.predictions[index].name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast scenario index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RenamePredictionScenario { index, name } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return CommandOutcome {
                        ok: false,
                        message: "Forecast scheme name cannot be empty".to_owned(),
                    };
                }
                if index < self.project.predictions.len() {
                    self.push_undo();
                    self.project.predictions[index].name = trimmed.to_owned();
                    self.last_status = format!("Renamed forecast scheme to {trimmed}");
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Forecast scenario index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::Undo => {
                if let Some(prev) = self.undo_stack.pop() {
                    self.redo_stack.push(self.project.clone());
                    self.project = prev;
                    self.clamp_active_indices();
                    self.last_status = "Undid last change".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Nothing to undo".to_owned(),
                    }
                }
            }
            EngineCommand::Redo => {
                if let Some(next) = self.redo_stack.pop() {
                    self.undo_stack.push(self.project.clone());
                    self.project = next;
                    self.clamp_active_indices();
                    self.last_status = "Redid change".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Nothing to redo".to_owned(),
                    }
                }
            }
            EngineCommand::NewProject => {
                self.push_undo();
                self.project = AquiferProject::blank();
                self.active_pumping_test = 0;
                self.active_pumping_analysis = 0;
                self.active_slug_test = 0;
                self.active_slug_analysis = 0;
                self.active_lugeon_test = 0;
                self.active_prediction = 0;
                self.active_sample = None;
                self.is_dirty = false;
                self.last_status = "Created blank project".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::LoadSample(kind) => {
                self.push_undo();
                self.project = build_sample_project(kind);
                self.active_pumping_test = 0;
                self.active_pumping_analysis = 0;
                self.active_slug_test = 0;
                self.active_slug_analysis = 0;
                self.active_lugeon_test = 0;
                self.active_prediction = 0;
                self.active_sample = Some(kind);
                self.is_dirty = false;
                self.last_status = format!("Loaded sample: {}", kind.title_en());
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::LoadProjectJson(json) => match load_project_json(&json) {
                Ok(proj) => {
                    self.push_undo();
                    self.project = proj;
                    self.active_pumping_test = 0;
                    self.active_pumping_analysis = 0;
                    self.active_slug_test = 0;
                    self.active_slug_analysis = 0;
                    self.active_lugeon_test = 0;
                    self.active_prediction = 0;
                    self.active_sample = None;
                    self.is_dirty = false;
                    self.clamp_active_indices();
                    self.last_status = "Loaded project from JSON".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                }
                Err(e) => CommandOutcome {
                    ok: false,
                    message: format!("Failed to load JSON: {e}"),
                },
            },
            EngineCommand::SetMetadata(meta) => {
                self.push_undo();
                self.project.metadata = meta;
                self.last_status = "Updated project metadata".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::SetUnits {
                units,
                convert_existing,
            } => {
                self.push_undo();
                self.project.set_units(units, convert_existing);
                self.last_status = "Updated unit configuration".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::AddWell(well) => {
                self.push_undo();
                let name = well.name.clone();
                self.project.wells.push(well);
                self.last_status = format!("Added well {name}");
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::UpdateWell { index, well } => {
                if index < self.project.wells.len() {
                    self.push_undo();
                    self.project.wells[index] = well;
                    self.last_status = "Updated well".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Well index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RemoveWell(index) => {
                if index < self.project.wells.len() {
                    self.push_undo();
                    let w = self.project.wells.remove(index);
                    let fallback_pw = self
                        .project
                        .wells
                        .iter()
                        .find(|rw| rw.role == WellRole::Pumping)
                        .or_else(|| self.project.wells.first())
                        .map(|rw| rw.id.clone())
                        .unwrap_or_default();
                    for pt in &mut self.project.pumping_tests {
                        pt.series.retain(|s| s.well_id != w.id);
                        pt.extra_pumping_wells.retain(|(wid, _)| wid != &w.id);
                        if pt.pumping_well_id == w.id {
                            pt.pumping_well_id = fallback_pw.clone();
                        }
                        for an in &mut pt.analyses {
                            an.target_well_ids.retain(|id| id != &w.id);
                        }
                    }
                    self.mark_dirty_and_recompute();
                    self.last_status = format!("Removed well {}", w.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Well index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::AddBoundary(boundary) => {
                self.push_undo();
                let name = boundary.name.clone();
                self.project.boundaries.push(boundary);
                self.last_status = format!("Added boundary {name}");
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::RemoveBoundary(index) => {
                if index < self.project.boundaries.len() {
                    self.push_undo();
                    self.project.boundaries.remove(index);
                    self.last_status = "Removed boundary".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Boundary index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::SetPumpingParameters {
                test_idx,
                analysis_idx,
                params,
                method,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    if !self.last_cmd_was_param_tweak {
                        self.push_undo();
                        self.last_cmd_was_param_tweak = true;
                    } else {
                        self.is_dirty = true;
                    }
                    let pt = &mut self.project.pumping_tests[test_idx];
                    pt.analyses[analysis_idx].params = params;
                    pt.analyses[analysis_idx].method = method;
                    pt.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        false,
                    );
                    self.last_status = "Updated model parameters".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
            EngineCommand::AddPumpingAnalysis {
                test_idx,
                name,
                method,
            } => {
                if test_idx < self.project.pumping_tests.len() {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    let target_well_ids: Vec<String> =
                        pt.series.iter().map(|s| s.well_id.clone()).collect();
                    let new_idx = pt.analyses.len();
                    pt.analyses.push(PumpingAnalysis {
                        id: format!("an_{}", new_idx + 1),
                        name,
                        method,
                        target_well_ids,
                        params: PumpingParameters::default(),
                        last_fit: None,
                        last_cooper_jacob: None,
                        last_distance_fit: None,
                        last_recovery_fit: None,
                        last_step_result: None,
                        last_diagnostics: Vec::new(),
                        warnings: Vec::new(),
                    });
                    pt.evaluate_analysis(
                        new_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        true,
                    );
                    self.active_pumping_analysis = new_idx;
                    self.last_status = "Added & fitted pumping analysis".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Pumping test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RemovePumpingAnalysis {
                test_idx,
                analysis_idx,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && self.project.pumping_tests[test_idx].analyses.len() > 1
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    let removed = pt.analyses.remove(analysis_idx);
                    self.clamp_active_indices();
                    self.last_status = format!("Removed analysis {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Cannot remove the only remaining analysis".to_owned(),
                    }
                }
            }
            EngineCommand::SetPumpingTargetWells {
                test_idx,
                analysis_idx,
                well_ids,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    pt.analyses[analysis_idx].target_well_ids = well_ids;
                    pt.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        false,
                    );
                    self.last_status = "Updated target observation wells".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
            EngineCommand::SetSeriesMode {
                test_idx,
                series_idx,
                mode,
                static_level_m,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && series_idx < self.project.pumping_tests[test_idx].series.len()
                {
                    self.push_undo();
                    let ts = &mut self.project.pumping_tests[test_idx].series[series_idx];
                    ts.mode = mode;
                    ts.static_level_m = static_level_m;
                    ts.recompute_processed(0.0);
                    self.last_status = "Updated measurement mode & static water level".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Series index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::EvaluatePumpingAnalysis {
                test_idx,
                analysis_idx,
                auto_fit,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    if auto_fit {
                        self.push_undo();
                    }
                    self.project.pumping_tests[test_idx].evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        auto_fit,
                    );
                    self.last_status = if auto_fit {
                        "Auto-fit completed".to_owned()
                    } else {
                        "Evaluated model".to_owned()
                    };
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
            EngineCommand::EstimateBarometric {
                test_idx,
                series_idx,
                pre_test_end_s,
            } => {
                if let Some(pt) = self.project.pumping_tests.get_mut(test_idx)
                    && let Some(ts) = pt.series.get_mut(series_idx)
                    && let Some(be) = ts.estimate_baro(pre_test_end_s)
                {
                    ts.apply_barometric = true;
                    ts.recompute_processed(0.0);
                    self.last_status = format!("Estimated BE = {be:.3}");
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Barometric estimation requires synchronous pressure records".to_owned(),
                    }
                }
            }
            EngineCommand::ToggleBarometric {
                test_idx,
                series_idx,
                enabled,
                efficiency,
            } => {
                if let Some(pt) = self.project.pumping_tests.get_mut(test_idx)
                    && let Some(ts) = pt.series.get_mut(series_idx)
                {
                    ts.apply_barometric = enabled;
                    ts.barometric_efficiency = efficiency.clamp(0.0, 1.0);
                    ts.recompute_processed(0.0);
                    self.last_status = "Updated barometric compensation".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Series index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::EstimateTrend {
                test_idx,
                series_idx,
                pre_test_end_s,
            } => {
                if let Some(pt) = self.project.pumping_tests.get_mut(test_idx)
                    && let Some(ts) = pt.series.get_mut(series_idx)
                    && let Some(tr) = ts.estimate_trend(pre_test_end_s)
                {
                    ts.apply_trend = true;
                    ts.recompute_processed(0.0);
                    self.last_status = format!(
                        "Baseline trend slope = {:.3e} m/s (R² = {:.3})",
                        tr.slope_m_per_s, tr.r_squared
                    );
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Insufficient baseline points for trend regression".to_owned(),
                    }
                }
            }
            EngineCommand::ToggleTrend {
                test_idx,
                series_idx,
                enabled,
                slope_m_per_s,
            } => {
                if let Some(pt) = self.project.pumping_tests.get_mut(test_idx)
                    && let Some(ts) = pt.series.get_mut(series_idx)
                {
                    ts.apply_trend = enabled;
                    ts.trend_slope_m_per_s = slope_m_per_s;
                    ts.recompute_processed(0.0);
                    self.last_status = "Updated baseline trend correction".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Series index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::ImportDelimitedSeries {
                test_idx,
                series_idx,
                csv_text,
            } => {
                match parse_time_series_delimited(
                    &csv_text,
                    self.project.units.time,
                    self.project.units.drawdown,
                ) {
                    Ok(samples) => {
                        self.ensure_blank_pumping_test_for_import(Some(test_idx));
                        let ti = test_idx.min(self.project.pumping_tests.len().saturating_sub(1));
                        let si = series_idx.min(
                            self.project.pumping_tests[ti]
                                .series
                                .len()
                                .saturating_sub(1),
                        );
                        if ti < self.project.pumping_tests.len()
                            && si < self.project.pumping_tests[ti].series.len()
                        {
                            self.push_undo();
                            let t_pump = self.project.pumping_tests[ti].pumping_duration_s;
                            let ts = &mut self.project.pumping_tests[ti].series[si];
                            ts.raw_samples = samples;
                            ts.recompute_processed(0.0);
                            if t_pump > 0.0
                                && ts.drawdown_series.iter().any(|(t, _)| *t > t_pump + 1e-3)
                            {
                                let rec: Vec<(f64, f64)> = ts
                                    .drawdown_series
                                    .iter()
                                    .filter(|(t, _)| *t > t_pump + 1e-3)
                                    .map(|&(t, s)| (t - t_pump, s))
                                    .collect();
                                ts.drawdown_series.retain(|(t, _)| *t <= t_pump + 1e-3);
                                ts.recovery_series = rec;
                            }
                            let n = ts.raw_samples.len();
                            let ai = self.active_pumping_analysis.min(
                                self.project.pumping_tests[ti]
                                    .analyses
                                    .len()
                                    .saturating_sub(1),
                            );
                            if ai < self.project.pumping_tests[ti].analyses.len() {
                                self.project.pumping_tests[ti].evaluate_analysis(
                                    ai,
                                    &self.project.wells,
                                    &self.project.boundaries,
                                    &self.project.metadata.lithology,
                                    true,
                                );
                            }
                            self.sync_prediction_from_active();
                            self.last_status =
                                format!("Imported {n} water-level readings & re-fitted");
                            CommandOutcome {
                                ok: true,
                                message: self.last_status.clone(),
                            }
                        } else {
                            CommandOutcome {
                                ok: false,
                                message: "Series index out of range".to_owned(),
                            }
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import failed: {e}"),
                    },
                }
            }
            EngineCommand::ImportMappedSeries {
                test_idx,
                series_idx,
                recovery,
                samples,
            } => {
                if samples.is_empty() {
                    return CommandOutcome {
                        ok: false,
                        message: "No logger samples to import".to_owned(),
                    };
                }
                self.ensure_blank_pumping_test_for_import(Some(test_idx));
                let ti = test_idx.min(self.project.pumping_tests.len().saturating_sub(1));
                let si = series_idx.min(
                    self.project.pumping_tests[ti]
                        .series
                        .len()
                        .saturating_sub(1),
                );
                if ti < self.project.pumping_tests.len()
                    && si < self.project.pumping_tests[ti].series.len()
                {
                    self.push_undo();
                    let n = samples.len();
                    if recovery {
                        let rec: Vec<(f64, f64)> = samples
                            .into_iter()
                            .filter(|s| s.time_s > 0.0 && s.value_m.is_finite())
                            .map(|s| (s.time_s, s.value_m))
                            .collect();
                        self.project.pumping_tests[ti].series[si].recovery_series = rec;
                        self.last_status = format!("Imported {n} recovery logger points");
                    } else {
                        let t_pump = self.project.pumping_tests[ti].pumping_duration_s;
                        let ts = &mut self.project.pumping_tests[ti].series[si];
                        ts.raw_samples = samples;
                        ts.recompute_processed(0.0);
                        if t_pump > 0.0
                            && ts.drawdown_series.iter().any(|(t, _)| *t > t_pump + 1e-3)
                        {
                            let rec: Vec<(f64, f64)> = ts
                                .drawdown_series
                                .iter()
                                .filter(|(t, _)| *t > t_pump + 1e-3)
                                .map(|&(t, s)| (t - t_pump, s))
                                .collect();
                            ts.drawdown_series.retain(|(t, _)| *t <= t_pump + 1e-3);
                            ts.recovery_series = rec;
                        }
                        self.last_status = format!("Imported {n} logger points & re-fitted");
                    }
                    let ai = self.active_pumping_analysis.min(
                        self.project.pumping_tests[ti]
                            .analyses
                            .len()
                            .saturating_sub(1),
                    );
                    if ai < self.project.pumping_tests[ti].analyses.len() {
                        self.project.pumping_tests[ti].evaluate_analysis(
                            ai,
                            &self.project.wells,
                            &self.project.boundaries,
                            &self.project.metadata.lithology,
                            true,
                        );
                    }
                    self.sync_prediction_from_active();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Series index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::BatchImportWellCsvs { test_idx, files } => {
                if files.is_empty() {
                    return CommandOutcome {
                        ok: false,
                        message: "Batch import failed: no files provided".to_owned(),
                    };
                }
                if self.project.wells.is_empty() {
                    return CommandOutcome {
                        ok: false,
                        message: "Batch import failed: add wells before batch CSV import".to_owned(),
                    };
                }
                self.ensure_blank_pumping_test_for_import(Some(test_idx));
                let ti = test_idx.min(self.project.pumping_tests.len().saturating_sub(1));
                self.push_undo();

                let time_u = self.project.units.time;
                let dd_u = self.project.units.drawdown;
                let t_pump = self.project.pumping_tests[ti].pumping_duration_s;

                let mut imported_wells: Vec<String> = Vec::new();
                let mut total_rows = 0usize;
                let mut unmatched: Vec<String> = Vec::new();
                let mut failed: Vec<String> = Vec::new();

                for (fname, csv_text) in &files {
                    let Some(well_id) = match_well_id_from_filename(fname, &self.project.wells)
                    else {
                        unmatched.push(fname.clone());
                        continue;
                    };
                    let samples = match parse_time_series_delimited(csv_text, time_u, dd_u) {
                        Ok(s) if !s.is_empty() => s,
                        _ => {
                            failed.push(fname.clone());
                            continue;
                        }
                    };
                    let well_meta = self
                        .project
                        .wells
                        .iter()
                        .find(|w| w.id == well_id)
                        .map(|w| (w.name.clone(), w.static_water_depth_m));
                    let (well_name, swl) =
                        well_meta.unwrap_or_else(|| (well_id.clone(), 0.0));

                    let pt = &mut self.project.pumping_tests[ti];
                    let si = if let Some(idx) = pt.series.iter().position(|s| s.well_id == well_id) {
                        idx
                    } else {
                        pt.series.push(WellTimeSeries {
                            well_id: well_id.clone(),
                            mode: LevelMeasurementMode::Drawdown,
                            static_level_m: swl,
                            raw_samples: Vec::new(),
                            barometric_samples: Vec::new(),
                            apply_barometric: false,
                            barometric_efficiency: 0.0,
                            apply_trend: false,
                            trend_slope_m_per_s: 0.0,
                            drawdown_series: Vec::new(),
                            recovery_series: Vec::new(),
                        });
                        for an in &mut pt.analyses {
                            if !an.target_well_ids.contains(&well_id) {
                                an.target_well_ids.push(well_id.clone());
                            }
                        }
                        pt.series.len() - 1
                    };

                    let ts = &mut pt.series[si];
                    total_rows += samples.len();
                    ts.raw_samples = samples;
                    ts.recompute_processed(0.0);
                    if t_pump > 0.0 && ts.drawdown_series.iter().any(|(t, _)| *t > t_pump + 1e-3) {
                        let rec: Vec<(f64, f64)> = ts
                            .drawdown_series
                            .iter()
                            .filter(|(t, _)| *t > t_pump + 1e-3)
                            .map(|&(t, s)| (t - t_pump, s))
                            .collect();
                        ts.drawdown_series.retain(|(t, _)| *t <= t_pump + 1e-3);
                        ts.recovery_series = rec;
                    }
                    if !imported_wells.contains(&well_name) {
                        imported_wells.push(well_name);
                    }
                }

                if imported_wells.is_empty() {
                    let mut detail = Vec::new();
                    if !unmatched.is_empty() {
                        detail.push(format!("unmatched: {}", unmatched.join(", ")));
                    }
                    if !failed.is_empty() {
                        detail.push(format!("parse error: {}", failed.join(", ")));
                    }
                    return CommandOutcome {
                        ok: false,
                        message: format!("Batch import failed: {}", detail.join("; ")),
                    };
                }

                let ai = self.active_pumping_analysis.min(
                    self.project.pumping_tests[ti]
                        .analyses
                        .len()
                        .saturating_sub(1),
                );
                if ai < self.project.pumping_tests[ti].analyses.len() {
                    self.project.pumping_tests[ti].evaluate_analysis(
                        ai,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        true,
                    );
                }
                self.sync_prediction_from_active();
                let mut msg = format!(
                    "Batch imported {} wells ({}) [{} rows]",
                    imported_wells.len(),
                    imported_wells.join(", "),
                    total_rows
                );
                if !unmatched.is_empty() {
                    msg.push_str(&format!("; unmatched: {}", unmatched.join(", ")));
                }
                if !failed.is_empty() {
                    msg.push_str(&format!("; parse error: {}", failed.join(", ")));
                }
                self.last_status = msg.clone();
                CommandOutcome {
                    ok: true,
                    message: msg,
                }
            }
            EngineCommand::EvaluateSlugAnalysis {
                test_idx,
                analysis_idx,
                auto_fit,
            } => {
                if let Some(st) = self.project.slug_tests.get_mut(test_idx)
                    && analysis_idx < st.analyses.len()
                {
                    st.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.metadata.lithology,
                        auto_fit,
                    );
                    self.last_status = "Evaluated slug analysis".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Slug analysis index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::ToggleSlugPointExclusion {
                test_idx,
                analysis_idx,
                point_idx,
            } => {
                if test_idx < self.project.slug_tests.len()
                    && analysis_idx < self.project.slug_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let st = &mut self.project.slug_tests[test_idx];
                    st.analyses[analysis_idx].toggle_point_exclusion(point_idx);
                    st.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.metadata.lithology,
                        true,
                    );
                    self.last_status = "Toggled slug observation point".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Slug analysis index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::SetAllSlugPointsActive {
                test_idx,
                analysis_idx,
                active,
            } => {
                if test_idx < self.project.slug_tests.len()
                    && analysis_idx < self.project.slug_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let st = &mut self.project.slug_tests[test_idx];
                    if active {
                        st.analyses[analysis_idx].excluded_indices.clear();
                    } else {
                        st.analyses[analysis_idx].excluded_indices =
                            (0..st.measurements.len()).collect();
                    }
                    st.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.metadata.lithology,
                        true,
                    );
                    self.last_status = if active {
                        "Enabled all slug points".to_owned()
                    } else {
                        "Excluded all slug points".to_owned()
                    };
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Slug analysis index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::AddSlugAnalysis {
                test_idx,
                name,
                method,
            } => {
                if test_idx < self.project.slug_tests.len() {
                    self.push_undo();
                    let st = &mut self.project.slug_tests[test_idx];
                    let idx = st.analyses.len();
                    st.analyses.push(SlugAnalysis {
                        id: format!("sa_{}", idx + 1),
                        name,
                        method,
                        hvorslev_geom: aquifer_math::slug::HvorslevIntakeGeometry::WellScreenLong,
                        k_ms: 1e-5,
                        storativity: 1e-4,
                        kz_over_kr: 1.0,
                        skin: 0.0,
                        gamma_per_s: 0.03,
                        omega_rad_s: 0.2,
                        hvorslev_fit: None,
                        bouwer_rice_fit: None,
                        vdk_result: None,
                        quality_report: None,
                        fit_summary: None,
                        warnings: Vec::new(),
                        window_t_min_s: None,
                        window_t_max_s: None,
                        excluded_indices: Vec::new(),
                    });
                    st.evaluate_analysis(
                        idx,
                        &self.project.wells,
                        &self.project.metadata.lithology,
                        true,
                    );
                    self.active_slug_analysis = idx;
                    self.last_status = "Added slug analysis".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Slug test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::EvaluateLugeon { test_idx } => {
                if let Some(lt) = self.project.lugeon_tests.get_mut(test_idx) {
                    lt.evaluate();
                    self.last_status = "Evaluated Lugeon packer test".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Lugeon test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::AddPumpingTest {
                name,
                mut pumping_well_id,
                aquifer_kind,
                aquifer_thickness_m,
            } => {
                self.push_undo();
                let b = aquifer_thickness_m.max(0.5);
                if self.project.wells.is_empty() {
                    self.project.wells.push(Well {
                        id: "pw1".into(),
                        name: "PW-1".into(),
                        role: WellRole::Pumping,
                        x_m: 0.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.1,
                        borehole_radius_m: 0.15,
                        screen_top_depth_m: 10.0,
                        screen_bottom_depth_m: 10.0 + b,
                        static_water_depth_m: 5.0,
                        aquifer_top_depth_m: 10.0,
                        aquifer_thickness_m: b,
                    });
                    self.project.wells.push(Well {
                        id: "mw1".into(),
                        name: "MW-1".into(),
                        role: WellRole::Observation,
                        x_m: 25.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.05,
                        borehole_radius_m: 0.08,
                        screen_top_depth_m: 10.0,
                        screen_bottom_depth_m: 10.0 + b,
                        static_water_depth_m: 5.0,
                        aquifer_top_depth_m: 10.0,
                        aquifer_thickness_m: b,
                    });
                    pumping_well_id = "pw1".into();
                } else if !self.project.wells.iter().any(|w| w.id == pumping_well_id) {
                    pumping_well_id = self.project.wells[0].id.clone();
                }
                let q = 0.01;
                let pw_pos = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id == pumping_well_id)
                    .map(|w| (w.x_m, w.y_m))
                    .unwrap_or((0.0, 0.0));
                let mut series = Vec::new();
                for w in &self.project.wells {
                    if w.id != pumping_well_id || self.project.wells.len() == 1 {
                        let r = ((w.x_m - pw_pos.0).powi(2) + (w.y_m - pw_pos.1).powi(2))
                            .sqrt()
                            .max(0.2);
                        let raw: Vec<TimeLevelSample> = [60.0, 180.0, 600.0, 1800.0, 3600.0, 10_800.0, 28_800.0]
                            .into_iter()
                            .map(|t| TimeLevelSample {
                                time_s: t,
                                value_m: aquifer_math::pumping::theis_drawdown(q, 1e-3, 2e-4, r, t),
                            })
                            .collect();
                        let mut ts = WellTimeSeries {
                            well_id: w.id.clone(),
                            mode: LevelMeasurementMode::Drawdown,
                            static_level_m: 0.0,
                            raw_samples: raw,
                            barometric_samples: Vec::new(),
                            apply_barometric: false,
                            barometric_efficiency: 0.0,
                            apply_trend: false,
                            trend_slope_m_per_s: 0.0,
                            drawdown_series: Vec::new(),
                            recovery_series: Vec::new(),
                        };
                        ts.recompute_processed(0.0);
                        series.push(ts);
                    }
                }
                let target_ids: Vec<String> = series.iter().map(|s| s.well_id.clone()).collect();
                let new_idx = self.project.pumping_tests.len();
                let mut pt = PumpingTestData {
                    id: format!("pt_{}", new_idx + 1),
                    name,
                    pumping_well_id,
                    extra_pumping_wells: Vec::new(),
                    aquifer_kind,
                    aquifer_thickness_m: b,
                    pumping_duration_s: 28_800.0,
                    discharge_schedule: vec![DischargeStep {
                        start_time_s: 0.0,
                        rate_m3s: q,
                    }],
                    series,
                    analyses: vec![PumpingAnalysis {
                        id: "an_1".into(),
                        name: "Theis (1935)".into(),
                        method: PumpingMethod::Theis,
                        target_well_ids: target_ids,
                        params: PumpingParameters::default(),
                        last_fit: None,
                        last_cooper_jacob: None,
                        last_distance_fit: None,
                        last_recovery_fit: None,
                        last_step_result: None,
                        last_diagnostics: Vec::new(),
                        warnings: Vec::new(),
                    }],
                };
                pt.evaluate_analysis(
                    0,
                    &self.project.wells,
                    &self.project.boundaries,
                    &self.project.metadata.lithology,
                    true,
                );
                self.project.pumping_tests.push(pt);
                self.active_pumping_test = new_idx;
                self.active_pumping_analysis = 0;
                self.last_status = "Created pumping test".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::AddPumpingTestPreset {
                preset,
                pumping_well_id,
            } => self.add_pumping_test_preset(preset, pumping_well_id),
            EngineCommand::AddBlankPumpingTest {
                name,
                pumping_well_id,
                aquifer_kind,
                aquifer_thickness_m,
            } => {
                self.push_undo();
                let b = aquifer_thickness_m.max(0.5);
                let pw_id = pumping_well_id
                    .filter(|id| self.project.wells.iter().any(|w| &w.id == id))
                    .or_else(|| {
                        self.project
                            .wells
                            .iter()
                            .find(|w| w.role == WellRole::Pumping)
                            .or_else(|| self.project.wells.first())
                            .map(|w| w.id.clone())
                    })
                    .unwrap_or_default();
                let series: Vec<WellTimeSeries> = self
                    .project
                    .wells
                    .iter()
                    .filter(|w| w.id != pw_id || self.project.wells.len() == 1)
                    .map(|w| WellTimeSeries {
                        well_id: w.id.clone(),
                        mode: LevelMeasurementMode::Drawdown,
                        static_level_m: w.static_water_depth_m,
                        raw_samples: Vec::new(),
                        barometric_samples: Vec::new(),
                        apply_barometric: false,
                        barometric_efficiency: 0.0,
                        apply_trend: false,
                        trend_slope_m_per_s: 0.0,
                        drawdown_series: Vec::new(),
                        recovery_series: Vec::new(),
                    })
                    .collect();
                let target_ids: Vec<String> = series.iter().map(|s| s.well_id.clone()).collect();
                let new_idx = self.project.pumping_tests.len();
                let method = match aquifer_kind {
                    AquiferKind::Unconfined => PumpingMethod::NeumanWtaqUnconfined,
                    AquiferKind::LeakyConfined => PumpingMethod::HantushJacobLeaky,
                    AquiferKind::FracturedDualPorosity => PumpingMethod::MoenchFractured,
                    AquiferKind::Confined => PumpingMethod::Theis,
                };
                self.project.pumping_tests.push(PumpingTestData {
                    id: format!("pt_{}", new_idx + 1),
                    name,
                    pumping_well_id: pw_id,
                    extra_pumping_wells: Vec::new(),
                    aquifer_kind,
                    aquifer_thickness_m: b,
                    pumping_duration_s: 86_400.0,
                    discharge_schedule: vec![DischargeStep {
                        start_time_s: 0.0,
                        rate_m3s: 0.0,
                    }],
                    series,
                    analyses: vec![PumpingAnalysis {
                        id: "an_1".into(),
                        name: method.label().to_owned(),
                        method,
                        target_well_ids: target_ids,
                        params: PumpingParameters::default(),
                        last_fit: None,
                        last_cooper_jacob: None,
                        last_distance_fit: None,
                        last_recovery_fit: None,
                        last_step_result: None,
                        last_diagnostics: Vec::new(),
                        warnings: Vec::new(),
                    }],
                });
                self.active_pumping_test = new_idx;
                self.active_pumping_analysis = 0;
                self.active_sample = None;
                self.last_status = "Created blank pumping test (ready for field data)".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::RemovePumpingTest(index) => {
                if index < self.project.pumping_tests.len() {
                    self.push_undo();
                    let removed = self.project.pumping_tests.remove(index);
                    self.active_pumping_analysis = 0;
                    self.clamp_active_indices();
                    self.last_status = format!("Removed pumping test {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Pumping test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RenamePumpingTest { index, name } => {
                let trimmed = name.trim().to_owned();
                if trimmed.is_empty() || index >= self.project.pumping_tests.len() {
                    return CommandOutcome {
                        ok: false,
                        message: "Invalid pumping test name or index".to_owned(),
                    };
                }
                self.push_undo();
                self.project.pumping_tests[index].name = trimmed.clone();
                self.last_status = format!("Renamed pumping test to {trimmed}");
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::RemoveSlugTest(index) => {
                if index < self.project.slug_tests.len() {
                    self.push_undo();
                    let removed = self.project.slug_tests.remove(index);
                    self.active_slug_analysis = 0;
                    self.clamp_active_indices();
                    self.last_status = format!("Removed slug test {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Slug test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::RemoveSlugAnalysis {
                test_idx,
                analysis_idx,
            } => {
                if test_idx < self.project.slug_tests.len()
                    && self.project.slug_tests[test_idx].analyses.len() > 1
                    && analysis_idx < self.project.slug_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let st = &mut self.project.slug_tests[test_idx];
                    let removed = st.analyses.remove(analysis_idx);
                    self.clamp_active_indices();
                    self.last_status = format!("Removed slug analysis {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Cannot remove the only remaining slug analysis".to_owned(),
                    }
                }
            }
            EngineCommand::ImportWellsCsv { csv_text } => {
                match parse_wells_delimited(&csv_text, self.project.units.dimensions) {
                    Ok(mut imported) => {
                        self.push_undo();
                        let n = imported.len();
                        let base = self.project.wells.len();
                        for (i, w) in imported.iter_mut().enumerate() {
                            w.id = format!("w_imp_{}", base + i + 1);
                        }
                        self.project.wells.extend(imported);
                        self.last_status = format!("Imported {n} wells from CSV");
                        CommandOutcome {
                            ok: true,
                            message: self.last_status.clone(),
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import wells CSV failed: {e}"),
                    },
                }
            }
            EngineCommand::ImportDischargeCsv { test_idx, csv_text } => {
                match parse_discharge_steps_delimited(
                    &csv_text,
                    self.project.units.time,
                    self.project.units.discharge,
                ) {
                    Ok(steps) => {
                        self.ensure_blank_pumping_test_for_import(None);
                        let ti = test_idx.min(self.project.pumping_tests.len().saturating_sub(1));
                        self.push_undo();
                        let n = steps.len();
                        if let Some(last) = steps.last()
                            && last.start_time_s
                                >= self.project.pumping_tests[ti].pumping_duration_s
                        {
                            self.project.pumping_tests[ti].pumping_duration_s =
                                last.start_time_s + 3600.0;
                        }
                        self.project.pumping_tests[ti].discharge_schedule = steps;
                        let ai = self.active_pumping_analysis.min(
                            self.project.pumping_tests[ti]
                                .analyses
                                .len()
                                .saturating_sub(1),
                        );
                        if ai < self.project.pumping_tests[ti].analyses.len() {
                            self.project.pumping_tests[ti].evaluate_analysis(
                                ai,
                                &self.project.wells,
                                &self.project.boundaries,
                                &self.project.metadata.lithology,
                                false,
                            );
                        }
                        self.sync_prediction_from_active();
                        self.last_status = format!("Imported {n} discharge steps");
                        CommandOutcome {
                            ok: true,
                            message: self.last_status.clone(),
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import discharge CSV failed: {e}"),
                    },
                }
            }
            EngineCommand::ImportLugeonCsv { test_idx, csv_text } => {
                match parse_lugeon_stages_delimited(&csv_text) {
                    Ok(stages) => {
                        if self.project.lugeon_tests.is_empty() {
                            let wid = self
                                .project
                                .wells
                                .first()
                                .map(|w| w.id.clone())
                                .unwrap_or_else(|| "bh1".to_owned());
                            let _ = self.dispatch_inner(EngineCommand::AddLugeonTest {
                                name: "Lugeon Test 1".to_owned(),
                                borehole_id: wid,
                            });
                        }
                        let ti = test_idx.min(self.project.lugeon_tests.len().saturating_sub(1));
                        self.push_undo();
                        let n = stages.len();
                        self.project.lugeon_tests[ti].stages = stages;
                        self.project.lugeon_tests[ti].evaluate();
                        self.active_lugeon_test = ti;
                        self.last_status = format!("Imported {n} Lugeon pressure stages");
                        CommandOutcome {
                            ok: true,
                            message: self.last_status.clone(),
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import Lugeon CSV failed: {e}"),
                    },
                }
            }
            EngineCommand::ImportSeriesSamples {
                test_idx,
                series_idx,
                samples,
            } => {
                self.ensure_blank_pumping_test_for_import(Some(test_idx));
                let ti = test_idx.min(self.project.pumping_tests.len().saturating_sub(1));
                let si = series_idx.min(
                    self.project.pumping_tests[ti]
                        .series
                        .len()
                        .saturating_sub(1),
                );
                if ti < self.project.pumping_tests.len()
                    && si < self.project.pumping_tests[ti].series.len()
                {
                    self.push_undo();
                    let n = samples.len();
                    let ts = &mut self.project.pumping_tests[ti].series[si];
                    ts.raw_samples = samples;
                    ts.recompute_processed(0.0);
                    let ai = self.active_pumping_analysis.min(
                        self.project.pumping_tests[ti]
                            .analyses
                            .len()
                            .saturating_sub(1),
                    );
                    if ai < self.project.pumping_tests[ti].analyses.len() {
                        self.project.pumping_tests[ti].evaluate_analysis(
                            ai,
                            &self.project.wells,
                            &self.project.boundaries,
                            &self.project.metadata.lithology,
                            true,
                        );
                    }
                    self.sync_prediction_from_active();
                    self.last_status = format!("Imported {n} spreadsheet rows & re-fitted");
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Series index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::ImportRecoveryCsv {
                test_idx,
                series_idx,
                csv_text,
            } => {
                match parse_time_series_delimited(
                    &csv_text,
                    self.project.units.time,
                    self.project.units.drawdown,
                ) {
                    Ok(samples) => {
                        if test_idx < self.project.pumping_tests.len()
                            && series_idx < self.project.pumping_tests[test_idx].series.len()
                        {
                            self.push_undo();
                            let rec: Vec<(f64, f64)> = samples
                                .into_iter()
                                .filter(|s| s.time_s > 0.0)
                                .map(|s| (s.time_s, s.value_m))
                                .collect();
                            let n = rec.len();
                            self.project.pumping_tests[test_idx].series[series_idx]
                                .recovery_series = rec;
                            let ai = self.active_pumping_analysis.min(
                                self.project.pumping_tests[test_idx]
                                    .analyses
                                    .len()
                                    .saturating_sub(1),
                            );
                            if ai < self.project.pumping_tests[test_idx].analyses.len() {
                                self.project.pumping_tests[test_idx].evaluate_analysis(
                                    ai,
                                    &self.project.wells,
                                    &self.project.boundaries,
                                    &self.project.metadata.lithology,
                                    false,
                                );
                            }
                            self.last_status = format!("Imported {n} recovery readings");
                            CommandOutcome {
                                ok: true,
                                message: self.last_status.clone(),
                            }
                        } else {
                            CommandOutcome {
                                ok: false,
                                message: "Series index out of range".to_owned(),
                            }
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import recovery CSV failed: {e}"),
                    },
                }
            }
            EngineCommand::RemoveLugeonTest(index) => {
                if index < self.project.lugeon_tests.len() {
                    self.push_undo();
                    let removed = self.project.lugeon_tests.remove(index);
                    self.clamp_active_indices();
                    self.last_status = format!("Removed Lugeon test {}", removed.name);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Lugeon test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::AddWellSeries { test_idx, well_id } => {
                if test_idx < self.project.pumping_tests.len() {
                    if self.project.pumping_tests[test_idx]
                        .series
                        .iter()
                        .any(|s| s.well_id == well_id)
                    {
                        return CommandOutcome {
                            ok: false,
                            message: "Series already exists for well".to_owned(),
                        };
                    }
                    self.push_undo();
                    let swl = self
                        .project
                        .wells
                        .iter()
                        .find(|w| w.id == well_id)
                        .map(|w| w.static_water_depth_m)
                        .unwrap_or(0.0);
                    let wid_for_target = well_id.clone();
                    let mut ts = WellTimeSeries {
                        well_id,
                        mode: LevelMeasurementMode::Drawdown,
                        static_level_m: swl,
                        raw_samples: Vec::new(),
                        barometric_samples: Vec::new(),
                        apply_barometric: false,
                        barometric_efficiency: 0.0,
                        apply_trend: false,
                        trend_slope_m_per_s: 0.0,
                        drawdown_series: Vec::new(),
                        recovery_series: Vec::new(),
                    };
                    ts.recompute_processed(0.0);
                    let pt = &mut self.project.pumping_tests[test_idx];
                    pt.series.push(ts);
                    for an in &mut pt.analyses {
                        if !an.target_well_ids.contains(&wid_for_target) {
                            an.target_well_ids.push(wid_for_target.clone());
                        }
                    }
                    self.last_status = "Added well time series".to_owned();
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Pumping test index out of range".to_owned(),
                    }
                }
            }
            EngineCommand::AddSlugTest {
                name,
                mut well_id,
                method,
            } => {
                self.push_undo();
                if self.project.wells.is_empty() {
                    self.project.wells.push(Well {
                        id: "sw1".into(),
                        name: "Slug-1".into(),
                        role: WellRole::SlugWell,
                        x_m: 0.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.05,
                        borehole_radius_m: 0.08,
                        screen_top_depth_m: 8.0,
                        screen_bottom_depth_m: 14.0,
                        static_water_depth_m: 4.0,
                        aquifer_top_depth_m: 5.0,
                        aquifer_thickness_m: 12.0,
                    });
                    well_id = "sw1".into();
                } else if !self.project.wells.iter().any(|w| w.id == well_id) {
                    well_id = self.project.wells[0].id.clone();
                }
                let rc = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id == well_id)
                    .map(|w| w.casing_radius_m.max(0.02))
                    .unwrap_or(0.05);
                let rw = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id == well_id)
                    .map(|w| w.borehole_radius_m.max(rc))
                    .unwrap_or(0.08);
                let y0 = 0.8;
                let measurements: Vec<TimeLevelSample> = [0.0, 5.0, 10.0, 20.0, 35.0, 60.0]
                    .into_iter()
                    .map(|t| TimeLevelSample {
                        time_s: t,
                        value_m: y0
                            * aquifer_math::slug::hvorslev_predict(
                                2e-5,
                                rc,
                                rw,
                                6.0,
                                1.0,
                                HvorslevIntakeGeometry::WellScreenLong,
                                t,
                            ),
                    })
                    .collect();
                let (swl, aq_b) = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id == well_id)
                    .map(|w| (w.static_water_depth_m, w.aquifer_thickness_m.max(1.0)))
                    .unwrap_or((4.0, 12.0));
                let idx = self.project.slug_tests.len();
                let mut st = SlugTestData {
                    id: format!("st_{}", idx + 1),
                    name,
                    well_id,
                    slug_volume_m3: std::f64::consts::PI * rc * rc * y0,
                    static_water_depth_m: swl,
                    initial_displacement_y0_m: y0,
                    aquifer_thickness_m: aq_b,
                    measurements,
                    analyses: vec![SlugAnalysis {
                        id: "sa_1".into(),
                        name: format!("{:?}", method),
                        method,
                        hvorslev_geom: HvorslevIntakeGeometry::WellScreenLong,
                        k_ms: 2e-5,
                        storativity: 1e-4,
                        kz_over_kr: 1.0,
                        skin: 0.0,
                        gamma_per_s: 0.03,
                        omega_rad_s: 0.2,
                        hvorslev_fit: None,
                        bouwer_rice_fit: None,
                        vdk_result: None,
                        quality_report: None,
                        fit_summary: None,
                        warnings: Vec::new(),
                        window_t_min_s: None,
                        window_t_max_s: None,
                        excluded_indices: Vec::new(),
                    }],
                };
                st.evaluate_analysis(0, &self.project.wells, &self.project.metadata.lithology, true);
                self.project.slug_tests.push(st);
                self.active_slug_test = idx;
                self.active_slug_analysis = 0;
                self.last_status = "Created slug test".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::ImportSlugCsv { test_idx, csv_text } => {
                // Slug CSV format is explicitly documented in UI as (seconds, meters) and auto-converted.
                match parse_time_series_delimited(
                    &csv_text,
                    TimeUnit::Second,
                    LengthUnit::Meter,
                ) {
                    Ok(samples) => {
                        if self.project.slug_tests.is_empty() {
                            let wid = self
                                .project
                                .wells
                                .first()
                                .map(|w| w.id.clone())
                                .unwrap_or_else(|| "sw1".to_owned());
                            let _ = self.dispatch_inner(EngineCommand::AddSlugTest {
                                name: "Slug Test 1".to_owned(),
                                well_id: wid,
                                method: SlugMethod::BouwerRice,
                            });
                        }
                        let ti = test_idx.min(self.project.slug_tests.len().saturating_sub(1));
                        if ti < self.project.slug_tests.len() {
                            self.push_undo();
                            let n = samples.len();
                            self.project.slug_tests[ti].measurements = samples;
                            if let Some(first) = self.project.slug_tests[ti].measurements.first()
                                && first.value_m.abs() > 1e-6
                            {
                                self.project.slug_tests[ti].initial_displacement_y0_m =
                                    first.value_m.abs();
                            }
                            let na = self.project.slug_tests[ti].analyses.len();
                            for ai in 0..na {
                                self.project.slug_tests[ti].evaluate_analysis(
                                    ai,
                                    &self.project.wells,
                                    &self.project.metadata.lithology,
                                    true,
                                );
                            }
                            self.active_slug_test = ti;
                            self.last_status = format!("Imported {n} slug readings");
                            CommandOutcome {
                                ok: true,
                                message: self.last_status.clone(),
                            }
                        } else {
                            CommandOutcome {
                                ok: false,
                                message: "Slug test index out of range".to_owned(),
                            }
                        }
                    }
                    Err(e) => CommandOutcome {
                        ok: false,
                        message: format!("Import slug CSV failed: {e}"),
                    },
                }
            }
            EngineCommand::AddLugeonTest {
                name,
                mut borehole_id,
            } => {
                self.push_undo();
                if self.project.wells.is_empty() {
                    self.project.wells.push(Well {
                        id: "bh1".into(),
                        name: "BH-1".into(),
                        role: WellRole::PackerBorehole,
                        x_m: 0.0,
                        y_m: 0.0,
                        ground_elevation_m: 100.0,
                        casing_radius_m: 0.038,
                        borehole_radius_m: 0.038,
                        screen_top_depth_m: 10.0,
                        screen_bottom_depth_m: 15.0,
                        static_water_depth_m: 3.0,
                        aquifer_top_depth_m: 10.0,
                        aquifer_thickness_m: 5.0,
                    });
                    borehole_id = "bh1".into();
                } else if !self.project.wells.iter().any(|w| w.id == borehole_id) {
                    borehole_id = self.project.wells[0].id.clone();
                }
                let idx = self.project.lugeon_tests.len();
                let stages = [0.2e6, 0.5e6, 1.0e6, 0.5e6, 0.2e6]
                    .into_iter()
                    .enumerate()
                    .map(|(i, p)| LugeonStageInput {
                        stage_index: i + 1,
                        gauge_pressure_pa: p,
                        water_column_head_m: 3.0,
                        friction_loss_pa: 5_000.0,
                        flow_rate_m3s: (5.0 * (p / 1e6) * 5.0) / 60_000.0,
                    })
                    .collect();
                let (int_top, int_bot) = self
                    .project
                    .wells
                    .iter()
                    .find(|w| w.id == borehole_id)
                    .filter(|w| w.screen_bottom_depth_m > w.screen_top_depth_m + 0.1)
                    .map(|w| (w.screen_top_depth_m, w.screen_bottom_depth_m))
                    .unwrap_or((10.0, 15.0));
                let mut lt = LugeonTestData {
                    id: format!("lt_{}", idx + 1),
                    name,
                    borehole_id,
                    interval_top_m: int_top,
                    interval_bottom_m: int_bot,
                    stages,
                    result: None,
                };
                lt.evaluate();
                self.project.lugeon_tests.push(lt);
                self.active_lugeon_test = idx;
                self.last_status = "Created Lugeon packer test".to_owned();
                CommandOutcome {
                    ok: true,
                    message: self.last_status.clone(),
                }
            }
            EngineCommand::TogglePumpingPointActive {
                test_idx,
                analysis_idx,
                well_id,
                point_idx,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    pt.analyses[analysis_idx]
                        .params
                        .toggle_point_excluded(&well_id, point_idx);
                    pt.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        false,
                    );
                    self.last_status = format!("Toggled sample #{} on {}", point_idx + 1, well_id);
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
            EngineCommand::SetAllPumpingPointsActive {
                test_idx,
                analysis_idx,
                active,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    if active {
                        pt.analyses[analysis_idx].params.excluded_points.clear();
                    } else {
                        let method = pt.analyses[analysis_idx].method;
                        let is_recovery = matches!(
                            method,
                            PumpingMethod::TheisRecovery | PumpingMethod::AgarwalRecovery
                        );
                        let target_ids: Vec<String> = if pt.analyses[analysis_idx]
                            .target_well_ids
                            .is_empty()
                        {
                            pt.series.iter().map(|s| s.well_id.clone()).collect()
                        } else {
                            pt.analyses[analysis_idx].target_well_ids.clone()
                        };
                        let mut excluded = Vec::new();
                        for wid in &target_ids {
                            if let Some(ts) = pt.series.iter().find(|s| s.well_id == *wid) {
                                let len = if is_recovery && !ts.recovery_series.is_empty() {
                                    ts.recovery_series.len()
                                } else {
                                    ts.drawdown_series.len()
                                };
                                for pt_idx in 0..len {
                                    excluded.push((wid.clone(), pt_idx));
                                }
                            }
                        }
                        pt.analyses[analysis_idx].params.excluded_points = excluded;
                    }
                    pt.evaluate_analysis(
                        analysis_idx,
                        &self.project.wells,
                        &self.project.boundaries,
                        &self.project.metadata.lithology,
                        false,
                    );
                    self.last_status = if active {
                        "Activated all samples".to_owned()
                    } else {
                        "Excluded all samples".to_owned()
                    };
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
            EngineCommand::AutoDetectFitWindow {
                test_idx,
                analysis_idx,
            } => {
                if test_idx < self.project.pumping_tests.len()
                    && analysis_idx < self.project.pumping_tests[test_idx].analyses.len()
                {
                    self.push_undo();
                    let pt = &mut self.project.pumping_tests[test_idx];
                    let has_win = pt.analyses[analysis_idx].params.window_t_min_s.is_some()
                        || pt.analyses[analysis_idx].params.window_t_max_s.is_some();
                    if has_win {
                        pt.analyses[analysis_idx].params.window_t_min_s = None;
                        pt.analyses[analysis_idx].params.window_t_max_s = None;
                        pt.evaluate_analysis(
                            analysis_idx,
                            &self.project.wells,
                            &self.project.boundaries,
                            &self.project.metadata.lithology,
                            false,
                        );
                        self.last_status = "Cleared fit time window (using all points)".to_owned();
                    } else {
                        let detected = pt.analyses[analysis_idx]
                            .last_diagnostics
                            .iter()
                            .find_map(|(_, d)| d.radial_plateau_window_s);
                        let (w0, w1) = if let Some((a, b)) = detected {
                            (a, b)
                        } else if let Some(ts) = pt.series.first()
                            && ts.drawdown_series.len() >= 4
                        {
                            let n = ts.drawdown_series.len();
                            (
                                ts.drawdown_series[n / 5].0,
                                ts.drawdown_series[(n * 4) / 5].0,
                            )
                        } else {
                            (10.0, 10_000.0)
                        };
                        pt.analyses[analysis_idx].params.window_t_min_s = Some(w0);
                        pt.analyses[analysis_idx].params.window_t_max_s = Some(w1);
                        pt.evaluate_analysis(
                            analysis_idx,
                            &self.project.wells,
                            &self.project.boundaries,
                            &self.project.metadata.lithology,
                            true,
                        );
                        self.last_status = format!(
                            "Locked IARF fit window [{:.1}s .. {:.1}s] & re-fitted",
                            w0, w1
                        );
                    }
                    CommandOutcome {
                        ok: true,
                        message: self.last_status.clone(),
                    }
                } else {
                    CommandOutcome {
                        ok: false,
                        message: "Invalid test/analysis index".to_owned(),
                    }
                }
            }
        }
    }

    pub fn export_residuals_csv(&self) -> String {
        let Some((pt, an)) = self.active_pumping() else {
            return String::from("index,well,time_disp,obs_s_disp,calc_s_disp,residual_disp,active\n");
        };
        let u = &self.project.units;
        let rows = pt.residual_table(an, &self.project.wells, &self.project.boundaries);
        let mut out = format!(
            "index,well,time ({}),obs_s ({}),calc_s ({}),residual ({}),in_window,active\n",
            u.time, u.drawdown, u.drawdown, u.drawdown
        );
        for (i, r) in rows.iter().enumerate() {
            out.push_str(&format!(
                "{},{},{:.6},{:.6},{:.6},{:.6},{},{}\n",
                i + 1,
                r.well_name,
                u.time.from_si(r.time_s),
                u.drawdown.from_si(r.obs_s_m),
                u.drawdown.from_si(r.calc_s_m),
                u.drawdown.from_si(r.residual_m),
                r.in_window,
                r.is_active
            ));
        }
        out
    }

    pub fn export_json(&self) -> Result<String, aquifer_io::IoError> {
        save_project_json(&self.project)
    }

    pub fn export_pdf(&self) -> Vec<u8> {
        generate_project_pdf(&self.project)
    }

    /// Pure-Rust localized A4 PDF (embedded subsetted CJK TrueType; no browser needed).
    pub fn export_pdf_lang(&self, zh: bool) -> Vec<u8> {
        aquifer_report::generate_project_pdf_lang(&self.project, zh)
    }

    fn add_pumping_test_preset(
        &mut self,
        preset: PumpingTestPreset,
        pumping_well_id: Option<String>,
    ) -> CommandOutcome {
        let pw_id = pumping_well_id
            .filter(|id| self.project.wells.iter().any(|w| &w.id == id))
            .or_else(|| {
                self.project
                    .wells
                    .iter()
                    .find(|w| w.role == WellRole::Pumping)
                    .or_else(|| self.project.wells.first())
                    .map(|w| w.id.clone())
            })
            .unwrap_or_else(|| "pw1".to_owned());
        let same_kind = self
            .project
            .pumping_tests
            .iter()
            .filter(|p| p.name.starts_with(preset.test_name_en()))
            .count();
        let name = format!("{} #{}", preset.test_name_en(), same_kind + 1);
        let base = self.dispatch_inner(EngineCommand::AddPumpingTest {
            name,
            pumping_well_id: pw_id,
            aquifer_kind: preset.aquifer_kind(),
            aquifer_thickness_m: 20.0,
        });
        if !base.ok {
            return base;
        }
        let wells = self.project.wells.clone();
        let boundaries = self.project.boundaries.clone();
        let lith = self.project.metadata.lithology.clone();
        let Some(pt) = self.project.pumping_tests.last_mut() else {
            return base;
        };
        let (t_true, s_true, q) = (1e-3_f64, 2e-4_f64, 0.01_f64);
        let pw_pos = wells
            .iter()
            .find(|w| w.id == pt.pumping_well_id)
            .map(|w| (w.x_m, w.y_m, w.borehole_radius_m.max(0.05)))
            .unwrap_or((0.0, 0.0, 0.1));
        match preset {
            PumpingTestPreset::StepDrawdown => {
                let steps: Vec<DischargeStep> = [0.004, 0.008, 0.012, 0.016]
                    .iter()
                    .enumerate()
                    .map(|(i, &rate)| DischargeStep {
                        start_time_s: i as f64 * 7200.0,
                        rate_m3s: rate,
                    })
                    .collect();
                let (b_loss, c_loss) = (260.0_f64, 18_000.0_f64);
                let mut raw = Vec::new();
                for st in &steps {
                    for frac in [0.1, 0.25, 0.5, 0.75, 1.0] {
                        let t = st.start_time_s + frac * 7200.0;
                        let s_steady = b_loss * st.rate_m3s + c_loss * st.rate_m3s.powi(2);
                        raw.push(TimeLevelSample {
                            time_s: t,
                            value_m: s_steady * (1.0 - 0.12 * (-frac * 4.0).exp()),
                        });
                    }
                }
                let mut ts = WellTimeSeries {
                    well_id: pt.pumping_well_id.clone(),
                    mode: LevelMeasurementMode::Drawdown,
                    static_level_m: 0.0,
                    raw_samples: raw,
                    barometric_samples: Vec::new(),
                    apply_barometric: false,
                    barometric_efficiency: 0.0,
                    apply_trend: false,
                    trend_slope_m_per_s: 0.0,
                    drawdown_series: Vec::new(),
                    recovery_series: Vec::new(),
                };
                ts.recompute_processed(0.0);
                pt.discharge_schedule = steps;
                pt.pumping_duration_s = 28_800.0;
                pt.series = vec![ts];
            }
            PumpingTestPreset::Recovery => {
                let rec_times: Vec<f64> = (0..16)
                    .map(|i| (60.0_f64.ln() + (i as f64 / 15.0) * (28_800.0_f64.ln() - 60.0_f64.ln())).exp())
                    .collect();
                for ts in &mut pt.series {
                    let r = wells
                        .iter()
                        .find(|w| w.id == ts.well_id)
                        .map(|w| ((w.x_m - pw_pos.0).hypot(w.y_m - pw_pos.1)).max(pw_pos.2))
                        .unwrap_or(pw_pos.2);
                    ts.recovery_series = rec_times
                        .iter()
                        .map(|&tp| {
                            (
                                tp,
                                aquifer_math::pumping::theis_recovery_drawdown(
                                    q,
                                    t_true,
                                    s_true,
                                    r,
                                    pt.pumping_duration_s,
                                    tp,
                                ),
                            )
                        })
                        .collect();
                }
            }
            _ => {}
        }
        let target_ids: Vec<String> = pt.series.iter().map(|s| s.well_id.clone()).collect();
        if let Some(an) = pt.analyses.first_mut() {
            an.method = preset.default_method();
            an.name = preset.analysis_name().to_owned();
            an.target_well_ids = target_ids;
            an.last_fit = None;
        }
        pt.evaluate_analysis(0, &wells, &boundaries, &lith, true);
        self.active_pumping_analysis = 0;
        self.last_status = format!("Created {}", preset.label_en());
        CommandOutcome {
            ok: true,
            message: self.last_status.clone(),
        }
    }

    pub fn export_markdown(&self) -> String {
        generate_project_markdown(&self.project)
    }

    pub fn export_html(&self) -> String {
        generate_project_html(&self.project)
    }

    pub fn export_svg(&self) -> String {
        generate_project_svg(&self.project)
    }

    /// Export every persisted forecast scheme as CSV (SI canonical units: m, s).
    /// Well rows include the dewatering check and the suggested transducer / pump depth;
    /// probe-target rows carry predicted drawdown at the scheme horizon.
    pub fn export_forecast_csv(&self) -> String {
        self.export_forecast_csv_for_scheme(None)
    }

    /// Export forecast CSV for all schemes (`scheme_idx = None`) or only the scheme at
    /// `scheme_idx` (the `scheme_index` column is renumbered from 0 for filtered exports).
    pub fn export_forecast_csv_for_scheme(&self, scheme_idx: Option<usize>) -> String {
        fn esc(s: &str) -> String {
            if s.contains(',') || s.contains('"') || s.contains('\n') {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_owned()
            }
        }
        let mut out = String::from(
            "scheme_index,scheme_name,kind,point,x_m,y_m,drawdown_m,horizon_s,predicted_water_depth_m,headroom_above_screen_m,status,suggested_depth_m,pipe_friction_loss_m,lift_head_m,riser_velocity_ms\n",
        );
        for (out_pi, (_, pred)) in self
            .project
            .predictions
            .iter()
            .enumerate()
            .filter(|(pi, _)| scheme_idx.is_none_or(|want| *pi == want))
            .enumerate()
        {
            let pi = out_pi;
            let checks = self.project.evaluate_well_design(pred);
            for w in &self.project.wells {
                let Some(c) = checks.iter().find(|c| c.well_id == w.id) else {
                    continue;
                };
                let suggested = c
                    .suggested_pump_setting_depth_m
                    .unwrap_or(c.recommended_transducer_depth_m);
                let friction_txt = c
                    .pipe_friction_loss_m
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_default();
                let lift_txt = c
                    .estimated_lift_head_m
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_default();
                let vel_txt = c
                    .riser_velocity_ms
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "{pi},{},{},{},{:.3},{:.3},{:.4},{:.1},{:.4},{:.4},{},{:.3},{},{},{}\n",
                    esc(&pred.name),
                    "well",
                    esc(&w.name),
                    w.x_m,
                    w.y_m,
                    c.predicted_drawdown_m,
                    pred.horizon_s,
                    c.predicted_water_depth_m,
                    c.headroom_above_screen_m,
                    esc(c.status.label_en()),
                    suggested,
                    friction_txt,
                    lift_txt,
                    vel_txt
                ));
            }
            for (name, x, y) in &pred.target_points {
                let s = pred.drawdown_at(&self.project.boundaries, *x, *y, pred.horizon_s);
                out.push_str(&format!(
                    "{pi},{},target,{},{:.3},{:.3},{:.4},{:.1},,,,,,,\n",
                    esc(&pred.name),
                    esc(name),
                    x,
                    y,
                    s,
                    pred.horizon_s
                ));
            }
        }
        out
    }

    pub fn active_pumping(&self) -> Option<(&PumpingTestData, &PumpingAnalysis)> {
        let pt = self.project.pumping_tests.get(self.active_pumping_test)?;
        let an = pt.analyses.get(self.active_pumping_analysis)?;
        Some((pt, an))
    }

    pub fn active_slug(&self) -> Option<(&SlugTestData, &SlugAnalysis)> {
        let st = self.project.slug_tests.get(self.active_slug_test)?;
        let an = st.analyses.get(self.active_slug_analysis)?;
        Some((st, an))
    }

    pub fn replace_slug_measurements(
        &mut self,
        test_idx: usize,
        samples: Vec<TimeLevelSample>,
    ) {
        if let Some(st) = self.project.slug_tests.get_mut(test_idx) {
            st.measurements = samples;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aquifer_units::UnitPreset;

    #[test]
    fn all_eight_sample_suites_load_and_export_reports_cleanly() {
        for &kind in SampleKind::ALL {
            let engine = AquiferEngine::new_with_sample(kind);
            let pdf = engine.export_pdf();
            assert!(pdf.starts_with(b"%PDF-1.4"), "{kind:?} invalid pdf");
            let json = engine.export_json().unwrap();
            assert!(json.contains("aquifer-craft"));
            let md = engine.export_markdown();
            assert!(!md.is_empty());
        }
    }

    #[test]
    fn command_dispatch_supports_undo_redo_and_unit_conversion() {
        let mut engine = AquiferEngine::new_with_sample(SampleKind::ConfinedTheisMultiWell);
        let original_t = engine.project.pumping_tests[0].analyses[0]
            .params
            .transmissivity_m2s;
        let out = engine.dispatch(EngineCommand::SetUnits {
            units: UnitConfig::from_preset(UnitPreset::UsCustomary),
            convert_existing: true,
        });
        assert!(out.ok);
        // Physical SI value must remain identical when convert_existing = true
        let after_t = engine.project.pumping_tests[0].analyses[0]
            .params
            .transmissivity_m2s;
        assert!((original_t - after_t).abs() < 1e-12);
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(
            engine.project.units,
            UnitConfig::from_preset(UnitPreset::MetricHydroDay)
        );
    }

    #[test]
    fn prediction_targets_persist_sync_and_export_in_reports() {
        let mut engine = AquiferEngine::new_with_sample(SampleKind::ConfinedTheisMultiWell);
        assert!(engine.project.predictions.is_empty());

        // Adding a probe on the Site Plan lazily materializes a persisted scenario.
        let out = engine.dispatch(EngineCommand::AddPredictionTarget {
            name: "Target-1".to_owned(),
            x_m: 25.0,
            y_m: -15.0,
        });
        assert!(out.ok);
        assert_eq!(engine.project.predictions.len(), 1);
        let pred = engine.project.predictions[0].clone();
        assert_eq!(pred.target_points.len(), 1);
        assert_eq!(pred.target_points[0].0, "Target-1");
        let an_t = engine.project.pumping_tests[0].analyses[0]
            .params
            .transmissivity_m2s;
        assert!((pred.transmissivity_m2s - an_t).abs() < 1e-15);
        assert!(!pred.schedules.is_empty());
        let s_pred = pred.drawdown_at(&engine.project.boundaries, 25.0, -15.0, pred.horizon_s);
        assert!(s_pred > 0.0, "forecast drawdown should be positive");

        // Horizon edit persists and coalesces into one undo step.
        assert!(engine.dispatch(EngineCommand::SetPredictionHorizon {
            horizon_s: 7.0 * 86_400.0
        }).ok);
        assert!((engine.project.predictions[0].horizon_s - 7.0 * 86_400.0).abs() < 1e-6);
        assert!(engine.dispatch(EngineCommand::SetPredictionHorizon {
            horizon_s: 14.0 * 86_400.0
        }).ok);
        assert!((engine.project.predictions[0].horizon_s - 14.0 * 86_400.0).abs() < 1e-6);

        // Markdown & PDF reports include the persisted forecast.
        let md = engine.export_markdown();
        assert!(md.contains("Forward Drawdown Forecast"));
        assert!(md.contains("Target-1"));
        let pdf = engine.export_pdf();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.windows(23).any(|w| w == b"Forward Drawdown & Inte"));
        assert!(pdf
            .windows(29)
            .any(|w| w == b"Forecast Drawdown Hydrographs"));

        // Probe rename (trimmed) and validation of empty names / bad indices.
        assert!(engine
            .dispatch(EngineCommand::RenamePredictionTarget {
                index: 0,
                name: "  Pit-2  ".to_owned(),
            })
            .ok);
        assert_eq!(engine.project.predictions[0].target_points[0].0, "Pit-2");
        assert!(!engine
            .dispatch(EngineCommand::RenamePredictionTarget {
                index: 0,
                name: "   ".to_owned(),
            })
            .ok);
        assert!(!engine
            .dispatch(EngineCommand::RenamePredictionTarget {
                index: 7,
                name: "Ghost".to_owned(),
            })
            .ok);
        let md_renamed = engine.export_markdown();
        assert!(md_renamed.contains("Pit-2"));

        // Probe drag-move command: updates coordinates, validates input, supports Undo/Redo.
        assert!(engine
            .dispatch(EngineCommand::MovePredictionTarget {
                index: 0,
                x_m: -30.0,
                y_m: 12.5,
            })
            .ok);
        assert_eq!(engine.project.predictions[0].target_points[0].1, -30.0);
        assert_eq!(engine.project.predictions[0].target_points[0].2, 12.5);
        assert!(!engine
            .dispatch(EngineCommand::MovePredictionTarget {
                index: 9,
                x_m: 0.0,
                y_m: 0.0,
            })
            .ok);
        assert!(!engine
            .dispatch(EngineCommand::MovePredictionTarget {
                index: 0,
                x_m: f64::NAN,
                y_m: 0.0,
            })
            .ok);
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(engine.project.predictions[0].target_points[0].1, 25.0);
        assert!(engine.dispatch(EngineCommand::Redo).ok);
        assert_eq!(engine.project.predictions[0].target_points[0].1, -30.0);
        // HTML report embeds the SVG forecast hydrograph card.
        let html = engine.export_html();
        assert!(html.contains("Forward Drawdown Forecast Hydrographs"));
        assert!(html.contains("<polyline"));

        // Well design & dewatering check: identity relations, classification, and report export.
        let pred_now = engine.active_prediction().unwrap().clone();
        let checks = engine.project.evaluate_well_design(&pred_now);
        assert_eq!(checks.len(), engine.project.wells.len());
        for c in &checks {
            assert!(
                (c.predicted_water_depth_m - (c.static_water_depth_m + c.predicted_drawdown_m)).abs()
                    < 1e-9
            );
            assert!(
                (c.headroom_above_screen_m - (c.screen_top_depth_m - c.predicted_water_depth_m))
                    .abs()
                    < 1e-9
            );
            assert!((c.recommended_transducer_depth_m - (c.predicted_water_depth_m + 0.5)).abs() < 1e-9);
            match c.role {
                WellRole::Pumping => {
                    let pd = c
                        .suggested_pump_setting_depth_m
                        .expect("pumping well has a suggested pump setting");
                    assert!((pd - (c.predicted_water_depth_m + 1.0)).abs() < 1e-9);
                    let hf = c
                        .pipe_friction_loss_m
                        .expect("pumping well has a pipe friction estimate");
                    assert!(hf > 0.0, "flowing pumping well should have friction > 0");
                    let vel = c
                        .riser_velocity_ms
                        .expect("pumping well has a riser velocity");
                    assert!(vel > 0.0);
                    assert!(c.riser_velocity_warning().is_none(), "100 mm riser at sample 0 flow is within 0.3..3 m/s");
                    assert!(
                        (c.estimated_lift_head_m.unwrap() - (pd + hf)).abs() < 1e-9,
                        "lift = pump setting + friction head"
                    );
                }
                _ => {
                    assert!(c.suggested_pump_setting_depth_m.is_none());
                    assert!(c.pipe_friction_loss_m.is_none());
                    assert!(c.riser_velocity_ms.is_none());
                    assert!(c.estimated_lift_head_m.is_none());
                }
            }
        }
        // Riser pipe configuration: smaller diameter increases friction; invalid values rejected.
        let hf_base = checks
            .iter()
            .find(|c| c.role == WellRole::Pumping)
            .unwrap()
            .pipe_friction_loss_m
            .unwrap();
        assert!(engine
            .dispatch(EngineCommand::SetPredictionPipeConfig {
                riser_diameter_m: 0.05,
                hazen_williams_c: 120.0,
            })
            .ok);
        let pred_pipe = engine.active_prediction().unwrap().clone();
        let pipe_check = engine
            .project
            .evaluate_well_design(&pred_pipe)
            .into_iter()
            .find(|c| c.role == WellRole::Pumping)
            .unwrap();
        let hf_small = pipe_check.pipe_friction_loss_m.unwrap();
        assert!(hf_small > hf_base, "halving diameter must raise friction loss");
        assert!(
            pipe_check.riser_velocity_ms.unwrap() > 3.0
                && pipe_check.riser_velocity_warning().is_some(),
            "50 mm riser gives high-velocity advisory"
        );
        assert!(!engine
            .dispatch(EngineCommand::SetPredictionPipeConfig {
                riser_diameter_m: 0.0,
                hazen_williams_c: 120.0,
            })
            .ok);
        assert!(!engine
            .dispatch(EngineCommand::SetPredictionPipeConfig {
                riser_diameter_m: 0.1,
                hazen_williams_c: 300.0,
            })
            .ok);
        let fcsv = engine.export_forecast_csv();
        let mut fit_lines = fcsv.lines();
        let fheader = fit_lines.next().unwrap();
        assert!(fheader.starts_with("scheme_index,scheme_name,kind,point"));
        assert!(fheader.contains(",pipe_friction_loss_m,lift_head_m,riser_velocity_ms"));
        let fbody: Vec<&str> = fit_lines.collect();
        assert_eq!(fbody.len(), engine.project.wells.len() + 1);
        assert!(fbody.iter().any(|l| l.contains(",target,Pit-2,")));
        assert!(fbody.iter().any(|l| l.contains(",well,")));
        assert!(fbody.iter().all(|l| l.split(',').count() == 15));
        assert!(md.contains("建议泵头安装深度"));
        use aquifer_core::project::DewateringStatus;
        assert_eq!(
            DewateringStatus::classify(10.0, 12.0, 40.0),
            DewateringStatus::FullySubmerged
        );
        assert_eq!(
            DewateringStatus::classify(12.0, 12.0, 40.0),
            DewateringStatus::FullySubmerged
        );
        assert_eq!(
            DewateringStatus::classify(20.0, 12.0, 40.0),
            DewateringStatus::PartialDewater
        );
        assert_eq!(
            DewateringStatus::classify(40.0, 12.0, 40.0),
            DewateringStatus::PartialDewater
        );
        assert_eq!(
            DewateringStatus::classify(45.0, 12.0, 40.0),
            DewateringStatus::DryScreen
        );
        assert!(md.contains("Well Design & Dewatering Check"));
        assert!(pdf.windows(30).any(|w| w == b"Well Design & Dewatering Check"));

        // Refitting / parameter edits refresh the scenario's hydraulic model.
        let mut params = engine.project.pumping_tests[0].analyses[0].params.clone();
        params.transmissivity_m2s *= 2.0;
        let method = engine.project.pumping_tests[0].analyses[0].method;
        assert!(
            engine
                .dispatch(EngineCommand::SetPumpingParameters {
                    test_idx: 0,
                    analysis_idx: 0,
                    params,
                    method,
                })
                .ok
        );
        let synced_t = engine.project.pumping_tests[0].analyses[0]
            .params
            .transmissivity_m2s;
        assert!((engine.project.predictions[0].transmissivity_m2s - synced_t).abs() < 1e-15);

        // Clear + undo keeps probe state consistent.
        assert!(engine.dispatch(EngineCommand::ClearPredictionTargets).ok);
        assert!(engine.project.predictions[0].target_points.is_empty());
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(engine.project.predictions[0].target_points.len(), 1);
        assert!(engine.dispatch(EngineCommand::RemovePredictionTarget { index: 0 }).ok);
        assert!(engine.project.predictions[0].target_points.is_empty());
        assert!(!engine.dispatch(EngineCommand::RemovePredictionTarget { index: 0 }).ok);

        // Sample 7 ships a persisted forecast scenario that exports cleanly.
        let sample7 = AquiferEngine::new_with_sample(SampleKind::MultiWellBoundaryInterference);
        let pred7 = &sample7.project.predictions[0];
        assert_eq!(pred7.target_points.len(), 2);
        let md7 = sample7.export_markdown();
        assert!(md7.contains("Planned Well A"));
        assert!(md7.contains("Property Line B"));
    }

    #[test]
    fn legacy_project_json_without_riser_fields_loads_with_defaults() {
        let engine = AquiferEngine::new_with_sample(SampleKind::MultiWellBoundaryInterference);
        let json = engine.export_json().unwrap();
        let mut val: serde_json::Value = serde_json::from_str(&json).unwrap();
        let preds = val["project"]["predictions"].as_array_mut().unwrap();
        assert!(!preds.is_empty());
        for sc in preds {
            let obj = sc.as_object_mut().unwrap();
            obj.remove("riser_diameter_m");
            obj.remove("hazen_williams_c");
        }
        let legacy = serde_json::to_string(&val).unwrap();
        assert!(!legacy.contains("riser_diameter_m"));
        let proj = load_project_json(&legacy).unwrap();
        let pred = &proj.predictions[0];
        assert_eq!(pred.riser_diameter_m, 0.10);
        assert_eq!(pred.hazen_williams_c, 130.0);
        // Defaults still produce a positive friction & velocity estimate for flowing pumps.
        let checks = proj.evaluate_well_design(pred);
        let pump = checks
            .iter()
            .find(|c| c.role == WellRole::Pumping)
            .expect("pumping well check");
        assert!(pump.pipe_friction_loss_m.unwrap() > 0.0);
        assert!(pump.riser_velocity_ms.unwrap() > 0.0);
    }

    #[test]
    fn multi_scenario_management_snapshots_and_pdf_pages() {
        let mut engine = AquiferEngine::new_with_sample(SampleKind::ConfinedTheisMultiWell);
        assert!(engine
            .dispatch(EngineCommand::AddPredictionTarget {
                name: "A".to_owned(),
                x_m: 20.0,
                y_m: 0.0,
            })
            .ok);
        assert_eq!(engine.project.predictions.len(), 1);

        // New scheme clones the active model snapshot and becomes active.
        assert!(engine
            .dispatch(EngineCommand::AddPredictionScenario {
                name: "Scheme 2".to_owned()
            })
            .ok);
        assert_eq!(engine.project.predictions.len(), 2);
        assert_eq!(engine.active_prediction_index(), 1);
        assert_eq!(engine.project.predictions[1].name, "Scheme 2");
        assert!(engine.project.predictions[1].target_points.is_empty());
        let t_base = engine.project.predictions[1].transmissivity_m2s;
        assert!((t_base - engine.project.predictions[0].transmissivity_m2s).abs() < 1e-15);

        // Targets & horizon are isolated per scheme.
        assert!(engine
            .dispatch(EngineCommand::AddPredictionTarget {
                name: "B".to_owned(),
                x_m: -10.0,
                y_m: 15.0,
            })
            .ok);
        assert!(engine
            .dispatch(EngineCommand::SetPredictionHorizon {
                horizon_s: 10.0 * 86_400.0
            })
            .ok);
        assert_eq!(engine.project.predictions[0].target_points.len(), 1);
        assert_eq!(engine.project.predictions[0].target_points[0].0, "A");
        assert_eq!(engine.project.predictions[1].target_points.len(), 1);
        assert_eq!(engine.project.predictions[1].target_points[0].0, "B");
        assert!((engine.project.predictions[0].horizon_s / 86_400.0 - 30.0).abs() < 1e-9);
        assert!((engine.project.predictions[1].horizon_s / 86_400.0 - 10.0).abs() < 1e-9);

        // Parameter edits refresh only the active scheme; inactive snapshots stay intact.
        let mut params = engine.project.pumping_tests[0].analyses[0].params.clone();
        params.transmissivity_m2s *= 2.0;
        let method = engine.project.pumping_tests[0].analyses[0].method;
        assert!(engine
            .dispatch(EngineCommand::SetPumpingParameters {
                test_idx: 0,
                analysis_idx: 0,
                params,
                method,
            })
            .ok);
        assert!((engine.project.predictions[1].transmissivity_m2s - t_base * 2.0).abs() < 1e-12);
        assert!((engine.project.predictions[0].transmissivity_m2s - t_base).abs() < 1e-15);
        assert!(engine
            .dispatch(EngineCommand::SetActivePredictionScenario { index: 0 })
            .ok);
        assert_eq!(engine.active_prediction_index(), 0);
        assert_eq!(engine.active_prediction().unwrap().name, engine.project.predictions[0].name);
        assert!(!engine
            .dispatch(EngineCommand::SetActivePredictionScenario { index: 5 })
            .ok);

        // Rename scheme & validation.
        assert!(engine
            .dispatch(EngineCommand::RenamePredictionScenario {
                index: 0,
                name: "  Base Case  ".to_owned(),
            })
            .ok);
        assert_eq!(engine.project.predictions[0].name, "Base Case");
        assert!(!engine
            .dispatch(EngineCommand::RenamePredictionScenario {
                index: 0,
                name: "   ".to_owned(),
            })
            .ok);

        // Reports list both schemes; filtered CSV keeps only the requested scheme.
        let csv_all = engine.export_forecast_csv();
        assert!(csv_all.contains("Base Case") && csv_all.contains("Scheme 2"));
        let csv_only_2 = engine.export_forecast_csv_for_scheme(Some(1));
        assert!(csv_only_2.contains("Scheme 2"));
        assert!(!csv_only_2.contains("Base Case"));
        assert!(
            csv_only_2
                .lines()
                .skip(1)
                .all(|l| l.starts_with("0,") && l.split(',').count() == 15)
        );
        assert_eq!(engine.export_forecast_csv_for_scheme(Some(9)).lines().count(), 1);
        let md = engine.export_markdown();
        assert!(md.contains("Base Case"));
        assert!(md.contains("Scheme 2"));
        let pdf = engine.export_pdf();
        let page_markers = pdf.windows(11).filter(|w| *w == b"/Type /Page").count();
        let pages_markers = pdf.windows(12).filter(|w| *w == b"/Type /Pages").count();
        // Page 1 summary + page 2 diagnostic/site plan + 2 forecast pages.
        assert_eq!(page_markers - pages_markers, 4);
        assert!(pdf.windows(3).any(|w| w == b"1/2"));
        assert!(pdf.windows(3).any(|w| w == b"2/2"));

        // Removal clamps the active index; Undo restores the removed scheme.
        assert!(engine.dispatch(EngineCommand::RemovePredictionScenario { index: 1 }).ok);
        assert_eq!(engine.project.predictions.len(), 1);
        assert_eq!(engine.active_prediction_index(), 0);
        assert!(!engine.dispatch(EngineCommand::RemovePredictionScenario { index: 9 }).ok);
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(engine.project.predictions.len(), 2);
        assert_eq!(engine.project.predictions[1].name, "Scheme 2");
        assert!(engine.dispatch(EngineCommand::RemovePredictionScenario { index: 0 }).ok);
        assert_eq!(engine.project.predictions.len(), 1);
        assert_eq!(engine.active_prediction_index(), 0);
        assert_eq!(engine.active_prediction().unwrap().name, "Scheme 2");
        assert!(engine.dispatch(EngineCommand::RemovePredictionScenario { index: 0 }).ok);
        assert!(engine.project.predictions.is_empty());
        assert_eq!(engine.active_prediction_index(), 0);
        assert!(engine.active_prediction().is_none());

        // Adding a probe after clearing all schemes lazily creates a fresh scenario.
        assert!(engine
            .dispatch(EngineCommand::AddPredictionTarget {
                name: "C".to_owned(),
                x_m: 5.0,
                y_m: 5.0,
            })
            .ok);
        assert_eq!(engine.project.predictions.len(), 1);
        assert_eq!(engine.project.predictions[0].target_points[0].0, "C");
        assert!(engine.project.predictions[0].name.contains("Forecast"));
    }

    #[test]
    fn relabel_unit_switch_preserves_displayed_inputs_across_test_types() {
        let target = UnitConfig::from_preset(UnitPreset::UsCustomary);
        for kind in [
            SampleKind::SlugBouwerRiceHvorslev,
            SampleKind::SlugOscillatoryVanDerKamp,
            SampleKind::LugeonPacker5Stage,
            SampleKind::MultiWellBoundaryInterference,
        ] {
            let mut engine = AquiferEngine::new_with_sample(kind);
            let u0 = engine.project.units.clone();
            let p0 = engine.project.clone();
            let out = engine.dispatch(EngineCommand::SetUnits {
                units: target.clone(),
                convert_existing: false,
            });
            assert!(out.ok);
            let u1 = engine.project.units.clone();
            let p1 = &engine.project;

            // Well coordinates & boundaries keep their displayed numbers.
            for (a, b) in p0.wells.iter().zip(&p1.wells) {
                assert!((u0.dimensions.from_si(a.x_m) - u1.dimensions.from_si(b.x_m)).abs() < 1e-9);
                assert!((u0.dimensions.from_si(a.y_m) - u1.dimensions.from_si(b.y_m)).abs() < 1e-9);
            }
            for (a, b) in p0.boundaries.iter().zip(&p1.boundaries) {
                assert!((u0.dimensions.from_si(a.x1_m) - u1.dimensions.from_si(b.x1_m)).abs() < 1e-9);
                assert!((u0.dimensions.from_si(a.y2_m) - u1.dimensions.from_si(b.y2_m)).abs() < 1e-9);
            }
            // Pumping analysis parameters keep their displayed T and leakage B.
            if let (Some(pt0), Some(pt1)) = (p0.pumping_tests.first(), p1.pumping_tests.first()) {
                let a0 = &pt0.analyses[0].params;
                let a1 = &pt1.analyses[0].params;
                assert!(
                    (u0.transmissivity.from_si(a0.transmissivity_m2s)
                        - u1.transmissivity.from_si(a1.transmissivity_m2s))
                    .abs()
                        < 1e-9
                );
                assert!(
                    (u0.dimensions.from_si(a0.leakage_b_m)
                        - u1.dimensions.from_si(a1.leakage_b_m))
                    .abs()
                        < 1e-9
                );
            }
            // Slug measurements keep their displayed time (head ratio is scale invariant).
            if let (Some(s0), Some(s1)) = (p0.slug_tests.first(), p1.slug_tests.first()) {
                assert_eq!(s0.measurements.len(), s1.measurements.len());
                for (m0, m1) in s0.measurements.iter().zip(&s1.measurements) {
                    assert!((u0.time.from_si(m0.time_s) - u1.time.from_si(m1.time_s)).abs() < 1e-9);
                }
                assert!(
                    (u0.conductivity.from_si(s0.analyses[0].k_ms)
                        - u1.conductivity.from_si(s1.analyses[0].k_ms))
                    .abs()
                        < 1e-9
                );
            }
            // Lugeon stages keep displayed pressure, flow, and interval length (LU invariant).
            if let (Some(l0), Some(l1)) = (p0.lugeon_tests.first(), p1.lugeon_tests.first()) {
                assert!(
                    (u0.dimensions.from_si(l0.interval_bottom_m - l0.interval_top_m)
                        - u1.dimensions.from_si(l1.interval_bottom_m - l1.interval_top_m))
                    .abs()
                        < 1e-9
                );
                for (st0, st1) in l0.stages.iter().zip(&l1.stages) {
                    assert!(
                        (u0.pressure.from_si(st0.gauge_pressure_pa)
                            - u1.pressure.from_si(st1.gauge_pressure_pa))
                        .abs()
                            < 1e-9
                    );
                    assert!(
                        (u0.discharge.from_si(st0.flow_rate_m3s)
                            - u1.discharge.from_si(st1.flow_rate_m3s))
                        .abs()
                            < 1e-9
                    );
                }
                // Derived LU is re-evaluated from relabeled inputs (gauge pressure and
                // water-column head are re-interpreted in the new unit system).
                assert!(l1.result.is_some());
            }
            // Forecast scenario targets, horizon, and schedule keep displayed values.
            if let (Some(sc0), Some(sc1)) = (p0.predictions.first(), p1.predictions.first()) {
                for ((_, x0, y0), (_, x1, y1)) in sc0.target_points.iter().zip(&sc1.target_points) {
                    assert!((u0.dimensions.from_si(*x0) - u1.dimensions.from_si(*x1)).abs() < 1e-9);
                    assert!((u0.dimensions.from_si(*y0) - u1.dimensions.from_si(*y1)).abs() < 1e-9);
                }
                assert!((u0.time.from_si(sc0.horizon_s) - u1.time.from_si(sc1.horizon_s)).abs() < 1e-9);
                assert!(
                    (u0.transmissivity.from_si(sc0.transmissivity_m2s)
                        - u1.transmissivity.from_si(sc1.transmissivity_m2s))
                    .abs()
                        < 1e-9
                );
            }
            // Round-trip back to the original unit system restores the project.
            assert!(
                engine
                    .dispatch(EngineCommand::SetUnits {
                        units: u0.clone(),
                        convert_existing: false,
                    })
                    .ok
            );
            assert_eq!(engine.project.units, u0);
        }
    }

    #[test]
    fn pumping_test_presets_and_real_csv_importers_work_end_to_end() {
        let mut engine = AquiferEngine::default();
        assert!(engine.dispatch(EngineCommand::NewProject).ok);
        assert!(engine.project.wells.is_empty());

        let wells_csv = "# name,role,x,y,elev,swl\nPW-A,Pumping,0,0,105,6\nMW-A,Observation,30,0,105,6.2\nMW-B,Observation,0,50,104.8,6.1\n";
        let r_w = engine.dispatch(EngineCommand::ImportWellsCsv {
            csv_text: wells_csv.to_owned(),
        });
        assert!(r_w.ok, "{}", r_w.message);
        assert_eq!(engine.project.wells.len(), 3);

        for &preset in PumpingTestPreset::ALL {
            let r = engine.dispatch(EngineCommand::AddPumpingTestPreset {
                preset,
                pumping_well_id: None,
            });
            assert!(r.ok, "{preset:?}: {}", r.message);
        }
        assert_eq!(engine.project.pumping_tests.len(), PumpingTestPreset::ALL.len());
        assert_eq!(engine.project.pumping_tests[3].discharge_schedule.len(), 4);
        assert!(!engine.project.pumping_tests[4].series[0].recovery_series.is_empty());

        let disc_csv = "0, 500\n120, 900\n240, 1400\n";
        let r_d = engine.dispatch(EngineCommand::ImportDischargeCsv {
            test_idx: 0,
            csv_text: disc_csv.to_owned(),
        });
        assert!(r_d.ok, "{}", r_d.message);
        assert_eq!(engine.project.pumping_tests[0].discharge_schedule.len(), 3);

        let lug_csv = "0.2, 6.0\n0.5, 15.0\n1.0, 30.0\n0.5, 14.5\n0.2, 5.8\n";
        let r_l = engine.dispatch(EngineCommand::ImportLugeonCsv {
            test_idx: 0,
            csv_text: lug_csv.to_owned(),
        });
        assert!(r_l.ok, "{}", r_l.message);
        assert_eq!(engine.project.lugeon_tests.len(), 1);
        assert!(engine.project.lugeon_tests[0].result.is_some());

        let before = engine.project.pumping_tests.len();
        assert!(engine.dispatch(EngineCommand::RemovePumpingTest(before - 1)).ok);
        assert_eq!(engine.project.pumping_tests.len(), before - 1);
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(engine.project.pumping_tests.len(), before);
    }

    #[test]
    fn batch_multi_well_csv_import_matches_by_filename_and_auto_fits() {
        let mut engine = AquiferEngine::new_blank();
        let wells_csv = "# name,role,x,y,elev,swl\nPW-1,Pumping,0,0,100,5\nMW-1,Observation,25,0,100,5.2\nMW-10,Observation,60,0,100,5.4\n";
        assert!(
            engine
                .dispatch(EngineCommand::ImportWellsCsv {
                    csv_text: wells_csv.to_owned(),
                })
                .ok
        );
        // Longest-token match distinguishes MW-10 from MW-1
        let m10 = match_well_id_from_filename("MW_10_drawdown.csv", &engine.project.wells);
        let m1 = match_well_id_from_filename("mw-1.csv", &engine.project.wells);
        assert_ne!(m1, m10);
        assert!(m1.is_some() && m10.is_some());
        assert!(match_well_id_from_filename("unrelated_notes.csv", &engine.project.wells).is_none());

        let csv_mw1 = "t(min),s(m)\n1,0.42\n5,0.95\n15,1.40\n60,2.05\n240,2.68\n";
        let csv_mw10 = "t(min),s(m)\n1,0.10\n5,0.34\n15,0.68\n60,1.25\n240,1.88\n";
        let res = engine.dispatch(EngineCommand::BatchImportWellCsvs {
            test_idx: 0,
            files: vec![
                ("MW-1_levels.csv".to_owned(), csv_mw1.to_owned()),
                ("MW_10.csv".to_owned(), csv_mw10.to_owned()),
                ("unknown_well.csv".to_owned(), csv_mw1.to_owned()),
            ],
        });
        assert!(res.ok, "{}", res.message);
        assert!(res.message.contains("Batch imported 2 wells"));
        assert!(res.message.contains("unknown_well.csv"));
        assert_eq!(engine.project.pumping_tests.len(), 1);
        let pt = &engine.project.pumping_tests[0];
        assert!(pt.series.iter().any(|s| s.raw_samples.len() == 5));
        assert!(pt.series.len() >= 2);
        // Single Undo rolls back the entire batch cleanly
        assert!(engine.dispatch(EngineCommand::Undo).ok);
        assert_eq!(engine.project.pumping_tests[0].series.iter().filter(|s| !s.raw_samples.is_empty()).count(), 0);
    }
}

/// Match a CSV/TSV filename stem (e.g., `MW-1_drawdown.csv`, `obs_mw10.tsv`) against project wells.
/// Prefers exact case-insensitive match, then normalized alphanumeric match, then longest contained well name/id.
pub fn match_well_id_from_filename(filename: &str, wells: &[Well]) -> Option<String> {
    let stem = std::path::Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .trim();
    if stem.is_empty() {
        return None;
    }
    let stem_lower = stem.to_lowercase();
    let normalize = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect()
    };
    let stem_norm = normalize(stem);

    // 1. Exact case-insensitive match against name or id
    for w in wells {
        let wn = w.name.trim().to_lowercase();
        let wi = w.id.trim().to_lowercase();
        if (!wn.is_empty() && stem_lower == wn) || (!wi.is_empty() && stem_lower == wi) {
            return Some(w.id.clone());
        }
    }
    // 2. Normalized alphanumeric exact match (e.g., `mw_1` == `MW-1`)
    if !stem_norm.is_empty() {
        for w in wells {
            let wn = normalize(&w.name);
            let wi = normalize(&w.id);
            if (!wn.is_empty() && stem_norm == wn) || (!wi.is_empty() && stem_norm == wi) {
                return Some(w.id.clone());
            }
        }
    }
    // 3. Longest normalized well name or id contained inside stem (distinguishes MW-10 vs MW-1)
    let mut best: Option<(usize, String)> = None;
    for w in wells {
        for cand in [normalize(&w.name), normalize(&w.id)] {
            if cand.len() >= 2 && stem_norm.contains(&cand) {
                if best.as_ref().is_none_or(|(bl, _)| cand.len() > *bl) {
                    best = Some((cand.len(), w.id.clone()));
                }
            }
        }
    }
    best.map(|(_, id)| id)
}
