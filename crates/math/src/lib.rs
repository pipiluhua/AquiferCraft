#![forbid(unsafe_code)]

pub mod diagnostic;
pub mod fitting;
pub mod lugeon;
pub mod pumping;
pub mod slug;
pub mod special;

use serde::{Deserialize, Serialize};

/// Lithology horizontal hydraulic conductivity reference range (in m/s) from USGS OFR 02-197 Table 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LithologyReference {
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub extreme_min_ms: f64,
    pub likely_min_ms: f64,
    pub likely_max_ms: f64,
    pub extreme_max_ms: f64,
    pub typical_sy: Option<(f64, f64)>,
}

const FT_DAY_TO_MS: f64 = 0.3048 / 86_400.0;

pub fn lithology_catalog() -> Vec<LithologyReference> {
    vec![
        LithologyReference {
            name_en: "Gravel",
            name_zh: "砾石",
            extreme_min_ms: 90.0 * FT_DAY_TO_MS,
            likely_min_ms: 300.0 * FT_DAY_TO_MS,
            likely_max_ms: 3000.0 * FT_DAY_TO_MS,
            extreme_max_ms: 3000.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.12, 0.26)),
        },
        LithologyReference {
            name_en: "Sand & Gravel Mix",
            name_zh: "砂砾混合层",
            extreme_min_ms: 1.0 * FT_DAY_TO_MS,
            likely_min_ms: 30.0 * FT_DAY_TO_MS,
            likely_max_ms: 300.0 * FT_DAY_TO_MS,
            extreme_max_ms: 300.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.20, 0.35)),
        },
        LithologyReference {
            name_en: "Coarse Sand",
            name_zh: "粗砂",
            extreme_min_ms: 50.0 * FT_DAY_TO_MS,
            likely_min_ms: 70.0 * FT_DAY_TO_MS,
            likely_max_ms: 300.0 * FT_DAY_TO_MS,
            extreme_max_ms: 300.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.20, 0.35)),
        },
        LithologyReference {
            name_en: "Medium Sand",
            name_zh: "中砂",
            extreme_min_ms: 1.0 * FT_DAY_TO_MS,
            likely_min_ms: 20.0 * FT_DAY_TO_MS,
            likely_max_ms: 70.0 * FT_DAY_TO_MS,
            extreme_max_ms: 200.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.15, 0.32)),
        },
        LithologyReference {
            name_en: "Fine Sand",
            name_zh: "细砂",
            extreme_min_ms: 0.05 * FT_DAY_TO_MS,
            likely_min_ms: 3.0 * FT_DAY_TO_MS,
            likely_max_ms: 20.0 * FT_DAY_TO_MS,
            extreme_max_ms: 20.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.10, 0.28)),
        },
        LithologyReference {
            name_en: "Silt / Loess",
            name_zh: "粉砂 / 黄土",
            extreme_min_ms: 0.0003 * FT_DAY_TO_MS,
            likely_min_ms: 0.001 * FT_DAY_TO_MS,
            likely_max_ms: 0.1 * FT_DAY_TO_MS,
            extreme_max_ms: 6.0 * FT_DAY_TO_MS,
            typical_sy: Some((0.03, 0.19)),
        },
        LithologyReference {
            name_en: "Clay",
            name_zh: "黏土",
            extreme_min_ms: 1e-6 * FT_DAY_TO_MS,
            likely_min_ms: 1e-5 * FT_DAY_TO_MS,
            likely_max_ms: 1e-4 * FT_DAY_TO_MS,
            extreme_max_ms: 1e-3 * FT_DAY_TO_MS,
            typical_sy: Some((0.0, 0.05)),
        },
        LithologyReference {
            name_en: "Karst Limestone",
            name_zh: "岩溶灰岩",
            extreme_min_ms: 0.3 * FT_DAY_TO_MS,
            likely_min_ms: 10.0 * FT_DAY_TO_MS,
            likely_max_ms: 1000.0 * FT_DAY_TO_MS,
            extreme_max_ms: 10_000.0 * FT_DAY_TO_MS,
            typical_sy: None,
        },
        LithologyReference {
            name_en: "Limestone / Dolomite",
            name_zh: "灰岩 / 白云岩",
            extreme_min_ms: 0.0003 * FT_DAY_TO_MS,
            likely_min_ms: 0.004 * FT_DAY_TO_MS,
            likely_max_ms: 0.1 * FT_DAY_TO_MS,
            extreme_max_ms: 2.0 * FT_DAY_TO_MS,
            typical_sy: None,
        },
        LithologyReference {
            name_en: "Sandstone (Medium)",
            name_zh: "中粒砂岩",
            extreme_min_ms: 0.001 * FT_DAY_TO_MS,
            likely_min_ms: 1.0 * FT_DAY_TO_MS,
            likely_max_ms: 10.0 * FT_DAY_TO_MS,
            extreme_max_ms: 80.0 * FT_DAY_TO_MS,
            typical_sy: None,
        },
        LithologyReference {
            name_en: "Fractured Igneous / Metamorphic",
            name_zh: "裂隙岩浆岩 / 变质岩",
            extreme_min_ms: 0.001 * FT_DAY_TO_MS,
            likely_min_ms: 0.05 * FT_DAY_TO_MS,
            likely_max_ms: 10.0 * FT_DAY_TO_MS,
            extreme_max_ms: 100.0 * FT_DAY_TO_MS,
            typical_sy: None,
        },
        LithologyReference {
            name_en: "Permeable Basalt",
            name_zh: "透水玄武岩",
            extreme_min_ms: 0.1 * FT_DAY_TO_MS,
            likely_min_ms: 1.0 * FT_DAY_TO_MS,
            likely_max_ms: 100.0 * FT_DAY_TO_MS,
            extreme_max_ms: 6000.0 * FT_DAY_TO_MS,
            typical_sy: None,
        },
    ]
}
