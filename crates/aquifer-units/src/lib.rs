#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::fmt;

pub const METERS_PER_FOOT: f64 = 0.3048;
pub const METERS_PER_INCH: f64 = 0.0254;
pub const METERS_PER_YARD: f64 = 0.9144;
pub const METERS_PER_MILE: f64 = 1609.344;

pub const CUBIC_METERS_PER_US_GAL: f64 = 0.003_785_411_784;
pub const CUBIC_METERS_PER_IMP_GAL: f64 = 0.004_546_09;
pub const CUBIC_METERS_PER_CUBIC_FOOT: f64 = 0.028_316_846_592;

pub const SECONDS_PER_MINUTE: f64 = 60.0;
pub const SECONDS_PER_HOUR: f64 = 3600.0;
pub const SECONDS_PER_DAY: f64 = 86_400.0;

pub const PASCALS_PER_PSI: f64 = 6894.757_293_168_361;
pub const PASCALS_PER_M_H2O: f64 = 9806.65;
pub const PASCALS_PER_FT_H2O: f64 = 9806.65 * METERS_PER_FOOT;
pub const PASCALS_PER_MM_HG: f64 = 133.322_387_415;
pub const PASCALS_PER_IN_HG: f64 = 3386.388_640_341;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LengthUnit {
    Meter,
    Centimeter,
    Millimeter,
    Kilometer,
    Foot,
    Inch,
    Yard,
    Mile,
}

impl LengthUnit {
    pub const ALL: &'static [Self] = &[
        Self::Meter,
        Self::Centimeter,
        Self::Millimeter,
        Self::Kilometer,
        Self::Foot,
        Self::Inch,
        Self::Yard,
        Self::Mile,
    ];

    pub fn meters_per_unit(self) -> f64 {
        match self {
            Self::Meter => 1.0,
            Self::Centimeter => 0.01,
            Self::Millimeter => 0.001,
            Self::Kilometer => 1000.0,
            Self::Foot => METERS_PER_FOOT,
            Self::Inch => METERS_PER_INCH,
            Self::Yard => METERS_PER_YARD,
            Self::Mile => METERS_PER_MILE,
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.meters_per_unit()
    }

    pub fn from_si(self, si_meters: f64) -> f64 {
        si_meters / self.meters_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Meter => "m",
            Self::Centimeter => "cm",
            Self::Millimeter => "mm",
            Self::Kilometer => "km",
            Self::Foot => "ft",
            Self::Inch => "in",
            Self::Yard => "yd",
            Self::Mile => "mi",
        }
    }
}

impl fmt::Display for LengthUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeUnit {
    Second,
    Minute,
    Hour,
    Day,
}

impl TimeUnit {
    pub const ALL: &'static [Self] = &[Self::Second, Self::Minute, Self::Hour, Self::Day];

    pub fn seconds_per_unit(self) -> f64 {
        match self {
            Self::Second => 1.0,
            Self::Minute => SECONDS_PER_MINUTE,
            Self::Hour => SECONDS_PER_HOUR,
            Self::Day => SECONDS_PER_DAY,
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.seconds_per_unit()
    }

    pub fn from_si(self, si_seconds: f64) -> f64 {
        si_seconds / self.seconds_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Second => "s",
            Self::Minute => "min",
            Self::Hour => "h",
            Self::Day => "d",
        }
    }
}

impl fmt::Display for TimeUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VolumeUnit {
    CubicMeter,
    Liter,
    CubicFoot,
    UsGallon,
    ImpGallon,
}

impl VolumeUnit {
    pub const ALL: &'static [Self] = &[
        Self::CubicMeter,
        Self::Liter,
        Self::CubicFoot,
        Self::UsGallon,
        Self::ImpGallon,
    ];

    pub fn cubic_meters_per_unit(self) -> f64 {
        match self {
            Self::CubicMeter => 1.0,
            Self::Liter => 0.001,
            Self::CubicFoot => CUBIC_METERS_PER_CUBIC_FOOT,
            Self::UsGallon => CUBIC_METERS_PER_US_GAL,
            Self::ImpGallon => CUBIC_METERS_PER_IMP_GAL,
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.cubic_meters_per_unit()
    }

    pub fn from_si(self, si_m3: f64) -> f64 {
        si_m3 / self.cubic_meters_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::CubicMeter => "m³",
            Self::Liter => "L",
            Self::CubicFoot => "ft³",
            Self::UsGallon => "US gal",
            Self::ImpGallon => "Imp gal",
        }
    }
}

impl fmt::Display for VolumeUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlowUnit {
    CubicMeterPerSecond,
    CubicMeterPerMinute,
    CubicMeterPerHour,
    CubicMeterPerDay,
    LiterPerSecond,
    LiterPerMinute,
    LiterPerHour,
    CubicFootPerSecond,
    CubicFootPerMinute,
    CubicFootPerDay,
    UsGpm,
    UsGpd,
    ImpGpm,
}

impl FlowUnit {
    pub const ALL: &'static [Self] = &[
        Self::CubicMeterPerSecond,
        Self::CubicMeterPerMinute,
        Self::CubicMeterPerHour,
        Self::CubicMeterPerDay,
        Self::LiterPerSecond,
        Self::LiterPerMinute,
        Self::LiterPerHour,
        Self::CubicFootPerSecond,
        Self::CubicFootPerMinute,
        Self::CubicFootPerDay,
        Self::UsGpm,
        Self::UsGpd,
        Self::ImpGpm,
    ];

    pub fn m3_per_s_per_unit(self) -> f64 {
        match self {
            Self::CubicMeterPerSecond => 1.0,
            Self::CubicMeterPerMinute => 1.0 / SECONDS_PER_MINUTE,
            Self::CubicMeterPerHour => 1.0 / SECONDS_PER_HOUR,
            Self::CubicMeterPerDay => 1.0 / SECONDS_PER_DAY,
            Self::LiterPerSecond => 0.001,
            Self::LiterPerMinute => 0.001 / SECONDS_PER_MINUTE,
            Self::LiterPerHour => 0.001 / SECONDS_PER_HOUR,
            Self::CubicFootPerSecond => CUBIC_METERS_PER_CUBIC_FOOT,
            Self::CubicFootPerMinute => CUBIC_METERS_PER_CUBIC_FOOT / SECONDS_PER_MINUTE,
            Self::CubicFootPerDay => CUBIC_METERS_PER_CUBIC_FOOT / SECONDS_PER_DAY,
            Self::UsGpm => CUBIC_METERS_PER_US_GAL / SECONDS_PER_MINUTE,
            Self::UsGpd => CUBIC_METERS_PER_US_GAL / SECONDS_PER_DAY,
            Self::ImpGpm => CUBIC_METERS_PER_IMP_GAL / SECONDS_PER_MINUTE,
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.m3_per_s_per_unit()
    }

    pub fn from_si(self, si_m3_s: f64) -> f64 {
        si_m3_s / self.m3_per_s_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::CubicMeterPerSecond => "m³/s",
            Self::CubicMeterPerMinute => "m³/min",
            Self::CubicMeterPerHour => "m³/h",
            Self::CubicMeterPerDay => "m³/d",
            Self::LiterPerSecond => "L/s",
            Self::LiterPerMinute => "L/min",
            Self::LiterPerHour => "L/h",
            Self::CubicFootPerSecond => "ft³/s",
            Self::CubicFootPerMinute => "ft³/min",
            Self::CubicFootPerDay => "ft³/d",
            Self::UsGpm => "US gpm",
            Self::UsGpd => "US gpd",
            Self::ImpGpm => "Imp gpm",
        }
    }
}

impl fmt::Display for FlowUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TransmissivityUnit {
    M2PerSecond,
    M2PerMinute,
    M2PerHour,
    M2PerDay,
    Cm2PerSecond,
    Ft2PerSecond,
    Ft2PerDay,
    UsGpdPerFoot,
}

impl TransmissivityUnit {
    pub const ALL: &'static [Self] = &[
        Self::M2PerSecond,
        Self::M2PerMinute,
        Self::M2PerHour,
        Self::M2PerDay,
        Self::Cm2PerSecond,
        Self::Ft2PerSecond,
        Self::Ft2PerDay,
        Self::UsGpdPerFoot,
    ];

    pub fn m2_per_s_per_unit(self) -> f64 {
        match self {
            Self::M2PerSecond => 1.0,
            Self::M2PerMinute => 1.0 / SECONDS_PER_MINUTE,
            Self::M2PerHour => 1.0 / SECONDS_PER_HOUR,
            Self::M2PerDay => 1.0 / SECONDS_PER_DAY,
            Self::Cm2PerSecond => 1e-4,
            Self::Ft2PerSecond => METERS_PER_FOOT * METERS_PER_FOOT,
            Self::Ft2PerDay => (METERS_PER_FOOT * METERS_PER_FOOT) / SECONDS_PER_DAY,
            Self::UsGpdPerFoot => CUBIC_METERS_PER_US_GAL / (METERS_PER_FOOT * SECONDS_PER_DAY),
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.m2_per_s_per_unit()
    }

    pub fn from_si(self, si_m2_s: f64) -> f64 {
        si_m2_s / self.m2_per_s_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::M2PerSecond => "m²/s",
            Self::M2PerMinute => "m²/min",
            Self::M2PerHour => "m²/h",
            Self::M2PerDay => "m²/d",
            Self::Cm2PerSecond => "cm²/s",
            Self::Ft2PerSecond => "ft²/s",
            Self::Ft2PerDay => "ft²/d",
            Self::UsGpdPerFoot => "gpd/ft",
        }
    }
}

impl fmt::Display for TransmissivityUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConductivityUnit {
    MeterPerSecond,
    MeterPerMinute,
    MeterPerHour,
    MeterPerDay,
    CentimeterPerSecond,
    MillimeterPerSecond,
    FootPerSecond,
    FootPerDay,
    UsGpdPerFt2,
}

impl ConductivityUnit {
    pub const ALL: &'static [Self] = &[
        Self::MeterPerSecond,
        Self::MeterPerMinute,
        Self::MeterPerHour,
        Self::MeterPerDay,
        Self::CentimeterPerSecond,
        Self::MillimeterPerSecond,
        Self::FootPerSecond,
        Self::FootPerDay,
        Self::UsGpdPerFt2,
    ];

    pub fn m_per_s_per_unit(self) -> f64 {
        match self {
            Self::MeterPerSecond => 1.0,
            Self::MeterPerMinute => 1.0 / SECONDS_PER_MINUTE,
            Self::MeterPerHour => 1.0 / SECONDS_PER_HOUR,
            Self::MeterPerDay => 1.0 / SECONDS_PER_DAY,
            Self::CentimeterPerSecond => 0.01,
            Self::MillimeterPerSecond => 0.001,
            Self::FootPerSecond => METERS_PER_FOOT,
            Self::FootPerDay => METERS_PER_FOOT / SECONDS_PER_DAY,
            Self::UsGpdPerFt2 => {
                CUBIC_METERS_PER_US_GAL / (METERS_PER_FOOT * METERS_PER_FOOT * SECONDS_PER_DAY)
            }
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.m_per_s_per_unit()
    }

    pub fn from_si(self, si_m_s: f64) -> f64 {
        si_m_s / self.m_per_s_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::MeterPerSecond => "m/s",
            Self::MeterPerMinute => "m/min",
            Self::MeterPerHour => "m/h",
            Self::MeterPerDay => "m/d",
            Self::CentimeterPerSecond => "cm/s",
            Self::MillimeterPerSecond => "mm/s",
            Self::FootPerSecond => "ft/s",
            Self::FootPerDay => "ft/d",
            Self::UsGpdPerFt2 => "gpd/ft²",
        }
    }
}

impl fmt::Display for ConductivityUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PressureUnit {
    Pascal,
    Hectopascal,
    Kilopascal,
    Megapascal,
    Bar,
    Psi,
    Atmosphere,
    MillimeterHg,
    InchHg,
    MeterH2O,
    FootH2O,
}

impl PressureUnit {
    pub const ALL: &'static [Self] = &[
        Self::Pascal,
        Self::Hectopascal,
        Self::Kilopascal,
        Self::Megapascal,
        Self::Bar,
        Self::Psi,
        Self::Atmosphere,
        Self::MillimeterHg,
        Self::InchHg,
        Self::MeterH2O,
        Self::FootH2O,
    ];

    pub fn pa_per_unit(self) -> f64 {
        match self {
            Self::Pascal => 1.0,
            Self::Hectopascal => 100.0,
            Self::Kilopascal => 1000.0,
            Self::Megapascal => 1_000_000.0,
            Self::Bar => 100_000.0,
            Self::Psi => PASCALS_PER_PSI,
            Self::Atmosphere => 101_325.0,
            Self::MillimeterHg => PASCALS_PER_MM_HG,
            Self::InchHg => PASCALS_PER_IN_HG,
            Self::MeterH2O => PASCALS_PER_M_H2O,
            Self::FootH2O => PASCALS_PER_FT_H2O,
        }
    }

    pub fn to_si(self, value: f64) -> f64 {
        value * self.pa_per_unit()
    }

    pub fn from_si(self, si_pa: f64) -> f64 {
        si_pa / self.pa_per_unit()
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Pascal => "Pa",
            Self::Hectopascal => "hPa",
            Self::Kilopascal => "kPa",
            Self::Megapascal => "MPa",
            Self::Bar => "bar",
            Self::Psi => "psi",
            Self::Atmosphere => "atm",
            Self::MillimeterHg => "mmHg",
            Self::InchHg => "inHg",
            Self::MeterH2O => "mH₂O",
            Self::FootH2O => "ftH₂O",
        }
    }
}

impl fmt::Display for PressureUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.symbol())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitPreset {
    MetricHydroDay,
    MetricSi,
    UsCustomary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitConfig {
    pub dimensions: LengthUnit,
    pub drawdown: LengthUnit,
    pub time: TimeUnit,
    pub volume: VolumeUnit,
    pub discharge: FlowUnit,
    pub transmissivity: TransmissivityUnit,
    pub conductivity: ConductivityUnit,
    pub pressure: PressureUnit,
}

impl Default for UnitConfig {
    fn default() -> Self {
        Self::from_preset(UnitPreset::MetricHydroDay)
    }
}

impl UnitConfig {
    pub fn from_preset(preset: UnitPreset) -> Self {
        match preset {
            UnitPreset::MetricHydroDay => Self {
                dimensions: LengthUnit::Meter,
                drawdown: LengthUnit::Meter,
                time: TimeUnit::Minute,
                volume: VolumeUnit::CubicMeter,
                discharge: FlowUnit::CubicMeterPerDay,
                transmissivity: TransmissivityUnit::M2PerDay,
                conductivity: ConductivityUnit::MeterPerDay,
                pressure: PressureUnit::Kilopascal,
            },
            UnitPreset::MetricSi => Self {
                dimensions: LengthUnit::Meter,
                drawdown: LengthUnit::Meter,
                time: TimeUnit::Second,
                volume: VolumeUnit::CubicMeter,
                discharge: FlowUnit::CubicMeterPerSecond,
                transmissivity: TransmissivityUnit::M2PerSecond,
                conductivity: ConductivityUnit::MeterPerSecond,
                pressure: PressureUnit::Kilopascal,
            },
            UnitPreset::UsCustomary => Self {
                dimensions: LengthUnit::Foot,
                drawdown: LengthUnit::Foot,
                time: TimeUnit::Minute,
                volume: VolumeUnit::UsGallon,
                discharge: FlowUnit::UsGpm,
                transmissivity: TransmissivityUnit::Ft2PerDay,
                conductivity: ConductivityUnit::FootPerDay,
                pressure: PressureUnit::Psi,
            },
        }
    }

    pub fn specific_storage_symbol(&self) -> String {
        format!("1/{}", self.dimensions.symbol())
    }

    pub fn specific_storage_from_si(&self, ss_per_m: f64) -> f64 {
        ss_per_m * self.dimensions.meters_per_unit()
    }

    pub fn specific_storage_to_si(&self, ss_display: f64) -> f64 {
        ss_display / self.dimensions.meters_per_unit()
    }

    pub fn leakance_from_si(&self, leakance_per_s: f64) -> f64 {
        leakance_per_s * self.time.seconds_per_unit()
    }

    pub fn leakance_to_si(&self, leakance_display: f64) -> f64 {
        leakance_display / self.time.seconds_per_unit()
    }

    pub fn leakance_symbol(&self) -> String {
        format!("1/{}", self.time.symbol())
    }

    pub fn linear_well_loss_from_si(&self, b_s_per_m2: f64) -> f64 {
        // B has units T / L^2 = drawdown / Q
        // s_disp = s_si / L_dd, Q_disp = Q_si / Q_u => B_disp = s_disp / Q_disp = B_si * Q_u / L_dd
        b_s_per_m2 * self.discharge.m3_per_s_per_unit() / self.drawdown.meters_per_unit()
    }

    pub fn linear_well_loss_to_si(&self, b_disp: f64) -> f64 {
        b_disp * self.drawdown.meters_per_unit() / self.discharge.m3_per_s_per_unit()
    }

    pub fn linear_well_loss_symbol(&self) -> String {
        format!("{}/({})", self.drawdown.symbol(), self.discharge.symbol())
    }

    pub fn quad_well_loss_from_si(&self, c_s2_per_m5: f64) -> f64 {
        // C has units s / Q^2 => C_disp = C_si * Q_u^2 / L_dd
        let q = self.discharge.m3_per_s_per_unit();
        c_s2_per_m5 * q * q / self.drawdown.meters_per_unit()
    }

    pub fn quad_well_loss_to_si(&self, c_disp: f64) -> f64 {
        let q = self.discharge.m3_per_s_per_unit();
        c_disp * self.drawdown.meters_per_unit() / (q * q)
    }

    pub fn quad_well_loss_symbol(&self) -> String {
        format!("{}/({})²", self.drawdown.symbol(), self.discharge.symbol())
    }
}

/// Format numbers cleanly for engineering display: scientific notation when extreme, fixed significant precision otherwise.
pub fn format_eng(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    let abs = value.abs();
    if abs == 0.0 {
        return "0".to_owned();
    }
    if !(1e-3..1e5).contains(&abs) {
        format!("{value:.4e}")
    } else if abs >= 1000.0 {
        format!("{value:.2}")
    } else if abs >= 10.0 {
        format!("{value:.3}")
    } else {
        format!("{value:.4}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_and_flow_roundtrip_match_engineering_identities() {
        let ft = LengthUnit::Foot;
        assert!((ft.to_si(100.0) - 30.48).abs() < 1e-12);
        assert!((ft.from_si(30.48) - 100.0).abs() < 1e-12);

        // 1 ft^2/d in m^2/d = 0.3048^2 = 0.09290304
        let t_ft2d = TransmissivityUnit::Ft2PerDay;
        let t_m2d = TransmissivityUnit::M2PerDay;
        let si = t_ft2d.to_si(1000.0);
        let m2d = t_m2d.from_si(si);
        assert!((m2d - 92.903_04).abs() < 1e-9);

        // 100 US gpm in m3/d ~ 545.099 m3/d
        let gpm = FlowUnit::UsGpm;
        let m3d = FlowUnit::CubicMeterPerDay;
        let q_m3d = m3d.from_si(gpm.to_si(100.0));
        assert!((q_m3d - 545.099_296_896).abs() < 1e-6);
    }

    #[test]
    fn pressure_and_well_loss_conversions_are_consistent() {
        let p_si = PressureUnit::MeterH2O.to_si(10.0);
        let p_mpa = PressureUnit::Megapascal.from_si(p_si);
        assert!((p_mpa - 0.098_066_5).abs() < 1e-12);

        let units = UnitConfig::from_preset(UnitPreset::MetricHydroDay);
        let b_si = 1200.0; // s/m^2
        let b_disp = units.linear_well_loss_from_si(b_si);
        assert!((units.linear_well_loss_to_si(b_disp) - b_si).abs() < 1e-9);

        let c_si = 50000.0;
        let c_disp = units.quad_well_loss_from_si(c_si);
        assert!((units.quad_well_loss_to_si(c_disp) - c_si).abs() < 1e-6);
    }
}
