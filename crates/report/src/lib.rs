#![forbid(unsafe_code)]

pub mod pdf;

use crate::pdf::{PdfCanvas, PdfDocument};
use aquifer_core::project::{
    AquiferKind, AquiferProject, DewateringStatus, LugeonTestData, PumpingAnalysis, PumpingMethod,
    PumpingTestData, SlugMethod, SlugTestData, WellRole, localize_plausibility_warning_zh,
};
use aquifer_core::spatial::{evaluate_drawdown_grid, extract_contour_segments};
use aquifer_math::lithology_catalog;
use aquifer_math::lugeon::LugeonFlowRegime;
use aquifer_units::format_eng;
use std::fmt::Write as _;

fn has_non_ascii(s: &str) -> bool {
    s.chars().any(|c| !c.is_ascii())
}

pub fn project_has_cjk(project: &AquiferProject) -> bool {
    has_non_ascii(&project.metadata.name)
        || has_non_ascii(&project.metadata.site_name)
        || project.wells.iter().any(|w| has_non_ascii(&w.name))
        || project.pumping_tests.iter().any(|p| {
            has_non_ascii(&p.name) || p.analyses.iter().any(|a| has_non_ascii(&a.name))
        })
        || project.slug_tests.iter().any(|s| has_non_ascii(&s.name))
        || project.lugeon_tests.iter().any(|l| has_non_ascii(&l.name))
}

fn rtr<'a>(zh: bool, en: &'a str, cn: &'a str) -> &'a str {
    if zh { cn } else { en }
}

fn localize_aquifer_kind(kind: AquiferKind, zh: bool) -> &'static str {
    match (zh, kind) {
        (true, AquiferKind::Confined) => "承压含水层",
        (true, AquiferKind::Unconfined) => "潜水含水层",
        (true, AquiferKind::LeakyConfined) => "越流承压含水层",
        (true, AquiferKind::FracturedDualPorosity) => "双重介质裂隙含水层",
        (false, AquiferKind::Confined) => "Confined",
        (false, AquiferKind::Unconfined) => "Unconfined",
        (false, AquiferKind::LeakyConfined) => "Leaky Confined",
        (false, AquiferKind::FracturedDualPorosity) => "Dual-Porosity Fractured",
    }
}

fn localize_well_role(role: WellRole, zh: bool) -> &'static str {
    match (zh, role) {
        (true, WellRole::Pumping) => "抽水井",
        (true, WellRole::Observation) => "观测井",
        (true, WellRole::Piezometer) => "测压管",
        (true, WellRole::SlugWell) => "微水井",
        (true, WellRole::PackerBorehole) => "压水孔",
        (false, WellRole::Pumping) => "Pumping",
        (false, WellRole::Observation) => "Observation",
        (false, WellRole::Piezometer) => "Piezometer",
        (false, WellRole::SlugWell) => "Slug Well",
        (false, WellRole::PackerBorehole) => "Borehole",
    }
}

pub fn localize_pumping_method(m: PumpingMethod, zh: bool) -> &'static str {
    if !zh {
        return m.label();
    }
    match m {
        PumpingMethod::Theis => "Theis (1935) 承压非稳定流",
        PumpingMethod::TheisJacobUnconfined => "Theis-Jacob 潜水修正法",
        PumpingMethod::CooperJacobTime => "Cooper-Jacob 时间-降深直线法",
        PumpingMethod::CooperJacobDistance => "Cooper-Jacob 距离-降深法",
        PumpingMethod::CooperJacobComposite => "Cooper-Jacob 综合配线 (t/r²)",
        PumpingMethod::TheisRecovery => "Theis 停泵恢复法 (Horner t/t')",
        PumpingMethod::AgarwalRecovery => "Agarwal 等效时间恢复法",
        PumpingMethod::ThiemSteady => "Thiem 稳定流井公式",
        PumpingMethod::HantushJacobLeaky => "Hantush-Jacob 越流承压法",
        PumpingMethod::HantushModifiedLeaky => "Hantush 弱透水层储水越流法",
        PumpingMethod::NeumanWtaqUnconfined => "Neuman / WTAQ 潜水延迟给水",
        PumpingMethod::PapadopulosCooperWellbore => "Papadopulos-Cooper 井筒储集",
        PumpingMethod::MoenchFractured => "Moench / Warren-Root 双重裂隙",
        PumpingMethod::StepDrawdown => "Hantush-Bierschenk 阶梯流量井损",
        PumpingMethod::JacobLohmanFlowing => "Jacob-Lohman 自流井定降深法",
        PumpingMethod::MultiWellBoundarySuperposition => "多井叠加与镜像边界模型",
    }
}

pub fn localize_slug_method(m: SlugMethod, zh: bool) -> &'static str {
    if !zh {
        return m.label();
    }
    match m {
        SlugMethod::Hvorslev => "Hvorslev (1951) 承压微水法",
        SlugMethod::BouwerRice => "Bouwer-Rice (1976) 潜水微水法",
        SlugMethod::CooperBredehoeftPapadopulos => "Cooper-Bredehoeft-Papadopulos 配线",
        SlugMethod::KgsPartialPenetration => "KGS 非完整井三维微水法",
        SlugMethod::VanDerKampOscillatory => "Van der Kamp 高渗振荡微水法",
    }
}

fn localize_scheme_title(name: &str, zh: bool) -> String {
    if !zh {
        return name.to_owned();
    }
    name.replace("Constant-Rate Pumping Test", "恒定流量抽水试验")
        .replace("Theis Curve Match", "Theis 曲线拟合")
        .replace("Cooper-Jacob Straight Line", "Cooper-Jacob 直线法")
        .replace("Theis Recovery", "Theis 恢复法")
        .replace("Pumping Test", "抽水试验")
        .replace("Slug Test", "微水试验")
        .replace("Lugeon Test", "压水试验")
        .replace("Packer Test Interval", "止水塞压水段")
        .replace("30-Day Interference Forecast", "30天干扰预测")
}

fn localize_lithology(lith: &str, zh: bool) -> String {
    if !zh {
        return lith.to_owned();
    }
    lithology_catalog()
        .iter()
        .find(|l| l.name_en == lith)
        .map(|l| format!("{} ({})", l.name_zh, l.name_en))
        .unwrap_or_else(|| lith.to_owned())
}

fn localize_lugeon_regime(r: LugeonFlowRegime, zh: bool) -> &'static str {
    match (zh, r) {
        (true, LugeonFlowRegime::Laminar) => "层流 (Laminar)",
        (true, LugeonFlowRegime::Turbulent) => "紊流 (Turbulent)",
        (true, LugeonFlowRegime::Dilation) => "扩张流 (Dilation)",
        (true, LugeonFlowRegime::WashOut) => "冲蚀流 (Wash-Out)",
        (true, LugeonFlowRegime::VoidFilling) => "裂隙充填",
        (true, LugeonFlowRegime::InsufficientData) => "样本不足",
        (false, LugeonFlowRegime::Laminar) => "Laminar",
        (false, LugeonFlowRegime::Turbulent) => "Turbulent",
        (false, LugeonFlowRegime::Dilation) => "Dilation",
        (false, LugeonFlowRegime::WashOut) => "Wash-Out",
        (false, LugeonFlowRegime::VoidFilling) => "Void Filling",
        (false, LugeonFlowRegime::InsufficientData) => "Insufficient",
    }
}

/// Generate a complete, multi-page vector PDF 1.4 A4 engineering report (pure Rust, zero browser dependency).
pub fn generate_project_pdf(project: &AquiferProject) -> Vec<u8> {
    generate_project_pdf_lang(project, project_has_cjk(project))
}

/// Generate a localized (`zh = true` Chinese / `zh = false` English) pure-Rust A4 PDF 1.4 report
/// with embedded subsetted TrueType Unicode CJK typography and vector scientific figures.
pub fn generate_project_pdf_lang(project: &AquiferProject, zh: bool) -> Vec<u8> {
    let zh = zh && PdfDocument::has_cjk_font();
    let mut doc = PdfDocument::new();
    let logo_dims = project
        .metadata
        .logo_png_base64
        .as_deref()
        .and_then(aquifer_core::project::decode_base64)
        .and_then(|bytes| doc.set_logo_png_bytes(&bytes));
    let units = &project.units;
    let margin_x = 38.0_f64;
    let content_w = 519.0_f64;

    let org_trim = project.metadata.organization.trim();
    let footer_left = if !project.metadata.report_footer.trim().is_empty() {
        project.metadata.report_footer.trim().to_owned()
    } else if !org_trim.is_empty() {
        format!(
            "{org_trim}  |  {}",
            rtr(
                zh,
                "AquiferCraft Technical Report",
                "AquiferCraft 水文地质计算报告",
            )
        )
    } else {
        rtr(
            zh,
            "AquiferCraft Technical Report  |  Pure-Rust Hydrogeology Engineering Suite",
            "AquiferCraft 水文地质计算报告  |  纯 Rust 桌面端水文地质解析工作台",
        )
        .to_owned()
    };

    let draw_page_footer = |c: &mut PdfCanvas, page_no: usize| {
        c.set_stroke_rgb(0.80, 0.84, 0.89);
        c.set_line_width(0.5);
        c.line(margin_x, 38.0, margin_x + content_w, 38.0);
        c.set_fill_rgb(0.38, 0.44, 0.53);
        c.text_clipped(margin_x, 26.0, content_w - 64.0, 7.8, false, &footer_left);
        let pg_lbl = if zh {
            format!("第 {page_no} 页")
        } else {
            format!("Page {page_no}")
        };
        c.text_right(margin_x + content_w, 26.0, 7.8, false, &pg_lbl);
    };

    // Page 1: Matches Tab 7 A4 Report Preview 1:1
    let mut p1 = PdfCanvas::new();
    p1.set_fill_rgb(0.114, 0.388, 0.929);
    p1.rect_fill(margin_x, 804.0, content_w, 3.0);

    let mut title_x = margin_x;
    if let Some((lw, lh)) = logo_dims {
        let aspect = (lw as f64) / (lh.max(1) as f64);
        let mut draw_h = 30.0_f64;
        let mut draw_w = draw_h * aspect;
        if draw_w > 78.0 {
            draw_w = 78.0;
            draw_h = draw_w / aspect.max(0.1);
        }
        let draw_y = 766.0 + (30.0 - draw_h) * 0.5;
        p1.draw_logo_image(margin_x, draw_y, draw_w, draw_h);
        title_x = margin_x + draw_w + 10.0;
    }

    let title = if project.metadata.name.trim().is_empty() {
        rtr(zh, "AquiferCraft Engineering Project", "AquiferCraft 水文地质试验工程")
    } else {
        project.metadata.name.as_str()
    };
    let site = if project.metadata.site_name.trim().is_empty() {
        rtr(zh, "Site Pending", "未命名试验场地")
    } else {
        project.metadata.site_name.as_str()
    };
    let proj_id = if project.metadata.project_number.trim().is_empty() {
        "—"
    } else {
        project.metadata.project_number.as_str()
    };
    let lith_str = localize_lithology(&project.metadata.lithology, zh);

    let title_max_w = (340.0 - (title_x - margin_x)).max(190.0);
    p1.set_fill_rgb(0.059, 0.090, 0.165);
    p1.text_clipped(title_x, 783.0, title_max_w, 14.5, true, title);
    p1.set_fill_rgb(0.294, 0.345, 0.424);
    let subtitle = if !org_trim.is_empty() {
        format!("{org_trim}  |  {site}")
    } else {
        format!(
            "{site}  |  {}",
            rtr(zh, "AquiferCraft Technical Report", "AquiferCraft 水文地质计算报告")
        )
    };
    p1.text_clipped(title_x, 767.0, title_max_w + 20.0, 8.8, false, &subtitle);
    p1.text_right(
        margin_x + content_w,
        783.0,
        7.8,
        false,
        &format!(
            "{}: {}, {}, {}, {}, {}",
            rtr(zh, "Units", "单位制"),
            units.dimensions,
            units.time,
            units.discharge,
            units.transmissivity,
            units.conductivity
        ),
    );

    // Metadata strip (#F6F8FB bordered box)
    p1.set_fill_rgb(0.965, 0.973, 0.984);
    p1.rect_fill(margin_x, 736.0, content_w, 22.0);
    p1.set_stroke_rgb(0.804, 0.839, 0.886);
    p1.set_line_width(0.6);
    p1.rect_stroke(margin_x, 736.0, content_w, 22.0);
    p1.set_fill_rgb(0.294, 0.345, 0.424);
    p1.text(margin_x + 8.0, 744.0, 8.0, false, rtr(zh, "Project ID", "项目编号"));
    p1.set_fill_rgb(0.059, 0.090, 0.165);
    p1.text_clipped(margin_x + 56.0, 744.0, 110.0, 8.4, true, proj_id);
    p1.set_fill_rgb(0.294, 0.345, 0.424);
    p1.text(margin_x + 175.0, 744.0, 8.0, false, rtr(zh, "Lithology", "主要岩性"));
    p1.set_fill_rgb(0.059, 0.090, 0.165);
    p1.text_clipped(margin_x + 224.0, 744.0, 162.0, 8.4, true, &lith_str);
    p1.set_fill_rgb(0.294, 0.345, 0.424);
    p1.text(margin_x + 395.0, 744.0, 8.0, false, rtr(zh, "Date", "日期"));
    p1.set_fill_rgb(0.059, 0.090, 0.165);
    p1.text_clipped(margin_x + 424.0, 744.0, 88.0, 8.4, true, &project.metadata.date_str);

    let sec = &project.metadata.report_sections;
    let hdr_h = 16.0;
    let row_h = 14.5;
    let mut y = 716.0;
    // Section 1: Well Geometry & Coordinates Schedule
    if sec.include_well_inventory {
        p1.set_fill_rgb(0.114, 0.388, 0.929);
        p1.text(
            margin_x,
            y,
            9.8,
            true,
            rtr(
                zh,
                "1. WELL GEOMETRY & COORDINATES SCHEDULE",
                "1. 试验井群几何结构与空间坐标台账",
            ),
        );
        y -= 6.0;
        let w_cols = [0.0, 108.0, 182.0, 244.0, 306.0, 368.0, 430.0];
        p1.set_fill_rgb(0.965, 0.973, 0.984);
        p1.rect_fill(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_stroke_rgb(0.804, 0.839, 0.886);
        p1.set_line_width(0.6);
        p1.rect_stroke(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_fill_rgb(0.059, 0.090, 0.165);
        for (ci, lbl) in [
            rtr(zh, "Well ID", "井号").to_owned(),
            rtr(zh, "Role", "井别").to_owned(),
            format!("X ({})", units.dimensions),
            format!("Y ({})", units.dimensions),
            format!("rc ({})", units.dimensions),
            format!("rw ({})", units.dimensions),
            format!("{} ({})", rtr(zh, "Screen", "滤水管段"), units.dimensions),
        ]
        .iter()
        .enumerate()
        {
            p1.text(margin_x + w_cols[ci] + 6.0, y - 11.2, 7.8, true, lbl);
        }
        y -= hdr_h;
        if project.wells.is_empty() {
            p1.set_stroke_rgb(0.804, 0.839, 0.886);
            p1.rect_stroke(margin_x, y - row_h, content_w, row_h);
            p1.set_fill_rgb(0.45, 0.48, 0.54);
            p1.text(
                margin_x + 6.0,
                y - 10.2,
                8.0,
                false,
                rtr(zh, "No wells configured in project.", "当前工程暂未配置试验井群。"),
            );
            y -= row_h;
        } else {
            for (ri, w) in project.wells.iter().take(10).enumerate() {
                if ri % 2 == 1 {
                    p1.set_fill_rgb(0.969, 0.976, 0.988);
                    p1.rect_fill(margin_x, y - row_h, content_w, row_h);
                }
                p1.set_stroke_rgb(0.882, 0.906, 0.941);
                p1.set_line_width(0.45);
                p1.rect_stroke(margin_x, y - row_h, content_w, row_h);
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                let vals = [
                    w.name.clone(),
                    localize_well_role(w.role, zh).to_owned(),
                    format!("{:.1}", units.dimensions.from_si(w.x_m)),
                    format!("{:.1}", units.dimensions.from_si(w.y_m)),
                    format!("{:.3}", units.dimensions.from_si(w.casing_radius_m)),
                    format!("{:.3}", units.dimensions.from_si(w.borehole_radius_m)),
                    format!(
                        "{:.1} – {:.1}",
                        units.dimensions.from_si(w.screen_top_depth_m),
                        units.dimensions.from_si(w.screen_bottom_depth_m)
                    ),
                ];
                p1.text_clipped(margin_x + w_cols[0] + 6.0, y - 10.2, 98.0, 7.8, true, &vals[0]);
                p1.text_clipped(margin_x + w_cols[1] + 6.0, y - 10.2, 68.0, 7.8, false, &vals[1]);
                for ci in 2..vals.len() {
                    p1.text(margin_x + w_cols[ci] + 6.0, y - 10.2, 7.8, false, &vals[ci]);
                }
                y -= row_h;
            }
        }
        y -= 16.0;
    }

    // Section 2: Pumping Test Analytical Results
    if sec.include_pumping_results && !project.pumping_tests.is_empty() {
        p1.set_fill_rgb(0.114, 0.388, 0.929);
        p1.text(
            margin_x,
            y,
            9.8,
            true,
            rtr(
                zh,
                "2. PUMPING TEST ANALYTICAL PARAMETERS & FIT DIAGNOSTICS",
                "2. 抽水试验解析模型参数反演与拟合优度汇总",
            ),
        );
        y -= 6.0;
        let p_cols = [0.0, 122.0, 250.0, 310.0, 370.0, 426.0, 476.0];
        p1.set_fill_rgb(0.965, 0.973, 0.984);
        p1.rect_fill(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_stroke_rgb(0.804, 0.839, 0.886);
        p1.set_line_width(0.6);
        p1.rect_stroke(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_fill_rgb(0.059, 0.090, 0.165);
        for (ci, lbl) in [
            rtr(zh, "Analysis", "解析方案").to_owned(),
            rtr(zh, "Method", "理论模型").to_owned(),
            format!("T ({})", units.transmissivity),
            format!("K ({})", units.conductivity),
            "S (-)".to_owned(),
            format!("RMSE ({})", units.drawdown),
            "R²".to_owned(),
        ]
        .iter()
        .enumerate()
        {
            p1.text(margin_x + p_cols[ci] + 5.0, y - 11.2, 7.6, true, lbl);
        }
        y -= hdr_h;
        let mut row_i = 0usize;
        for pt in &project.pumping_tests {
            let b = pt.aquifer_thickness_m.max(0.1);
            for a in &pt.analyses {
                if y < 335.0 {
                    break;
                }
                if row_i % 2 == 1 {
                    p1.set_fill_rgb(0.969, 0.976, 0.988);
                    p1.rect_fill(margin_x, y - row_h, content_w, row_h);
                }
                p1.set_stroke_rgb(0.882, 0.906, 0.941);
                p1.set_line_width(0.45);
                p1.rect_stroke(margin_x, y - row_h, content_w, row_h);
                let t_d = units.transmissivity.from_si(a.params.transmissivity_m2s);
                let k_d = units.conductivity.from_si(a.params.transmissivity_m2s / b);
                let rmse_s = a
                    .last_fit
                    .as_ref()
                    .map(|f| format_eng(units.drawdown.from_si(f.rmse)))
                    .unwrap_or_else(|| "—".to_owned());
                let r2_s = a
                    .last_fit
                    .as_ref()
                    .map(|f| format!("{:.4}", f.r_squared))
                    .unwrap_or_else(|| "—".to_owned());
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                p1.text_clipped(
                    margin_x + p_cols[0] + 5.0,
                    y - 10.2,
                    114.0,
                    7.4,
                    true,
                    &localize_scheme_title(&a.name, zh),
                );
                p1.text_clipped(
                    margin_x + p_cols[1] + 5.0,
                    y - 10.2,
                    122.0,
                    7.2,
                    false,
                    localize_pumping_method(a.method, zh),
                );
                p1.set_fill_rgb(0.114, 0.388, 0.929);
                p1.text(margin_x + p_cols[2] + 5.0, y - 10.2, 7.5, true, &format_eng(t_d));
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                p1.text(margin_x + p_cols[3] + 5.0, y - 10.2, 7.5, false, &format_eng(k_d));
                p1.text(
                    margin_x + p_cols[4] + 5.0,
                    y - 10.2,
                    7.5,
                    false,
                    &format!("{:.3e}", a.params.storativity),
                );
                p1.text(margin_x + p_cols[5] + 5.0, y - 10.2, 7.5, false, &rmse_s);
                p1.set_fill_rgb(0.020, 0.588, 0.412);
                p1.text(margin_x + p_cols[6] + 5.0, y - 10.2, 7.5, true, &r2_s);
                y -= row_h;
                row_i += 1;
            }
        }

        // Inline Figure 1 Type-Curve Diagnostic Plot directly on Page 1 (matching Tab 7 preview!)
        if let Some(pt) = project.pumping_tests.first()
            && let Some(an) = pt.analyses.first()
            && y > 265.0
        {
            y -= 18.0;
            let fig_h = (y - 186.0).clamp(150.0, 212.0);
            draw_pumping_plot_pdf(
                &mut p1,
                project,
                pt,
                an,
                (margin_x + 32.0, y - fig_h, content_w - 44.0, fig_h - 14.0),
                zh,
            );
            y -= fig_h + 28.0;
        }
    }

    // Section 3: Slug & Lugeon Summary Table
    if sec.include_slug_lugeon && y > 145.0 && (!project.slug_tests.is_empty() || !project.lugeon_tests.is_empty()) {
        p1.set_fill_rgb(0.114, 0.388, 0.929);
        p1.text(
            margin_x,
            y,
            9.8,
            true,
            rtr(
                zh,
                "3. SLUG & LUGEON PACKER TEST RESULTS",
                "3. 微水试验与钻孔压水(吕荣)试验成果汇总",
            ),
        );
        y -= 6.0;
        let sl_cols = [0.0, 145.0, 285.0, 395.0];
        p1.set_fill_rgb(0.965, 0.973, 0.984);
        p1.rect_fill(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_stroke_rgb(0.804, 0.839, 0.886);
        p1.set_line_width(0.6);
        p1.rect_stroke(margin_x, y - hdr_h, content_w, hdr_h);
        p1.set_fill_rgb(0.059, 0.090, 0.165);
        for (ci, lbl) in [
            rtr(zh, "Test Suite", "试验名称").to_owned(),
            rtr(zh, "Method / Interval", "解析方法 / 试验段").to_owned(),
            format!("K ({})", units.conductivity),
            rtr(zh, "Metric / Flow Regime", "特征参数 / 流态判定").to_owned(),
        ]
        .iter()
        .enumerate()
        {
            p1.text(margin_x + sl_cols[ci] + 6.0, y - 11.2, 7.6, true, lbl);
        }
        y -= hdr_h;
        let mut sri = 0usize;
        for st in &project.slug_tests {
            for a in &st.analyses {
                if y < 120.0 {
                    break;
                }
                if sri % 2 == 1 {
                    p1.set_fill_rgb(0.969, 0.976, 0.988);
                    p1.rect_fill(margin_x, y - row_h, content_w, row_h);
                }
                p1.set_stroke_rgb(0.882, 0.906, 0.941);
                p1.set_line_width(0.45);
                p1.rect_stroke(margin_x, y - row_h, content_w, row_h);
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                let title_s = format!(
                    "{} / {}",
                    localize_scheme_title(&st.name, zh),
                    localize_scheme_title(&a.name, zh)
                );
                let r2_or_s = if let Some(br) = &a.bouwer_rice_fit {
                    format!("ln(Re/rw)={:.2}, R²={:.4}", br.ln_re_over_rw, br.r_squared)
                } else if let Some(hv) = &a.hvorslev_fit {
                    format!("R²={:.4}", hv.r_squared)
                } else {
                    format!("S={:.2e}", a.storativity)
                };
                p1.text_clipped(margin_x + sl_cols[0] + 6.0, y - 10.2, 134.0, 7.5, true, &title_s);
                p1.text_clipped(
                    margin_x + sl_cols[1] + 6.0,
                    y - 10.2,
                    134.0,
                    7.4,
                    false,
                    localize_slug_method(a.method, zh),
                );
                p1.set_fill_rgb(0.114, 0.388, 0.929);
                p1.text(
                    margin_x + sl_cols[2] + 6.0,
                    y - 10.2,
                    7.6,
                    true,
                    &format_eng(units.conductivity.from_si(a.k_ms)),
                );
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                p1.text_clipped(margin_x + sl_cols[3] + 6.0, y - 10.2, 118.0, 7.4, false, &r2_or_s);
                y -= row_h;
                sri += 1;
            }
        }
        for lt in &project.lugeon_tests {
            if let Some(res) = &lt.result
                && y >= 120.0
            {
                if sri % 2 == 1 {
                    p1.set_fill_rgb(0.969, 0.976, 0.988);
                    p1.rect_fill(margin_x, y - row_h, content_w, row_h);
                }
                p1.set_stroke_rgb(0.882, 0.906, 0.941);
                p1.set_line_width(0.45);
                p1.rect_stroke(margin_x, y - row_h, content_w, row_h);
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                p1.text_clipped(
                    margin_x + sl_cols[0] + 6.0,
                    y - 10.2,
                    134.0,
                    7.5,
                    true,
                    &localize_scheme_title(&lt.name, zh),
                );
                p1.text(
                    margin_x + sl_cols[1] + 6.0,
                    y - 10.2,
                    7.5,
                    false,
                    &format!("{:.1} – {:.1} m", lt.interval_top_m, lt.interval_bottom_m),
                );
                p1.set_fill_rgb(0.114, 0.388, 0.929);
                p1.text(
                    margin_x + sl_cols[2] + 6.0,
                    y - 10.2,
                    7.6,
                    true,
                    &format_eng(units.conductivity.from_si(res.equivalent_k_ms)),
                );
                p1.set_fill_rgb(0.059, 0.090, 0.165);
                p1.text_clipped(
                    margin_x + sl_cols[3] + 6.0,
                    y - 10.2,
                    118.0,
                    7.4,
                    false,
                    &format!(
                        "{:.2} LU · {}",
                        res.representative_lu,
                        localize_lugeon_regime(res.flow_regime, zh)
                    ),
                );
                y -= row_h;
                sri += 1;
            }
        }
        y -= 10.0;
    }

    // Hydrogeological QA & Adequacy Check Box
    let qa_warns: Option<&[String]> = project
        .pumping_tests
        .first()
        .and_then(|pt| pt.analyses.first())
        .map(|an| an.warnings.as_slice())
        .or_else(|| {
            project
                .slug_tests
                .first()
                .and_then(|st| st.analyses.first())
                .map(|sa| sa.warnings.as_slice())
        });
    if sec.include_qa_check
        && let Some(warns) = qa_warns
        && y > 105.0
    {
        let box_h = if warns.is_empty() {
            32.0
        } else {
            (22.0 + warns.len().min(3) as f64 * 11.0).min(y - 76.0)
        };
        p1.set_fill_rgb(0.965, 0.973, 0.984);
        p1.rect_fill(margin_x, y - box_h, content_w, box_h);
        if warns.is_empty() {
            p1.set_stroke_rgb(0.020, 0.588, 0.412);
        } else {
            p1.set_stroke_rgb(0.851, 0.467, 0.024);
        }
        p1.set_line_width(0.8);
        p1.rect_stroke(margin_x, y - box_h, content_w, box_h);
        if warns.is_empty() {
            p1.set_fill_rgb(0.020, 0.588, 0.412);
        } else {
            p1.set_fill_rgb(0.851, 0.467, 0.024);
        }
        p1.text(
            margin_x + 8.0,
            y - 12.0,
            8.0,
            true,
            rtr(
                zh,
                "HYDROGEOLOGICAL QA & MODEL ADEQUACY CHECK",
                "水文地质物理合理性与模型适用性校核",
            ),
        );
        if warns.is_empty() {
            p1.text(
                margin_x + 8.0,
                y - 24.0,
                7.8,
                false,
                rtr(
                    zh,
                    "✓ Passed lithology K-band, storativity range, penetration, and residual bias checks.",
                    "✓ 已通过岩性渗透系数 K、贮水系数 S、完整井穿透度及多井残差偏差校核。",
                ),
            );
        } else {
            p1.set_fill_rgb(0.18, 0.22, 0.28);
            for (wi, warn) in warns.iter().take(3).enumerate() {
                let msg = if zh {
                    localize_plausibility_warning_zh(warn)
                } else {
                    warn.clone()
                };
                p1.text_clipped(
                    margin_x + 8.0,
                    y - 23.0 - (wi as f64) * 10.5,
                    content_w - 16.0,
                    7.4,
                    false,
                    &format!("⚠ {msg}"),
                );
            }
        }
        y -= box_h + 10.0;
    }

    // Section 4: Engineering Sign-Off & Quality Assurance Footer
    if sec.include_signoff {
        let sig_y = y.min(92.0).max(52.0);
        p1.set_fill_rgb(0.965, 0.973, 0.984);
        p1.rect_fill(margin_x, sig_y, content_w, 34.0);
        p1.set_stroke_rgb(0.804, 0.839, 0.886);
        p1.set_line_width(0.6);
        p1.rect_stroke(margin_x, sig_y, content_w, 34.0);
        p1.set_fill_rgb(0.294, 0.345, 0.424);
        p1.text(
            margin_x + 8.0,
            sig_y + 22.0,
            7.6,
            true,
            rtr(
                zh,
                "4. ENGINEERING SIGN-OFF & QUALITY ASSURANCE",
                "4. 计算复核与成果签署栏",
            ),
        );
        let prep_s = if project.metadata.author.trim().is_empty() {
            "____________"
        } else {
            project.metadata.author.trim()
        };
        let chk_s = if project.metadata.checked_by.trim().is_empty() {
            "____________"
        } else {
            project.metadata.checked_by.trim()
        };
        let app_s = if project.metadata.approved_by.trim().is_empty() {
            "____________"
        } else {
            project.metadata.approved_by.trim()
        };
        let date_s = if project.metadata.date_str.trim().is_empty() {
            "____________"
        } else {
            project.metadata.date_str.trim()
        };
        p1.set_fill_rgb(0.059, 0.090, 0.165);
        let sig_cols = [8.0, 144.0, 274.0, 404.0];
        let sig_entries = if zh {
            [
                format!("计算/编制: {prep_s}"),
                format!("复核: {chk_s}"),
                format!("审定: {app_s}"),
                format!("日期: {date_s}"),
            ]
        } else {
            [
                format!("Prepared: {prep_s}"),
                format!("Checked: {chk_s}"),
                format!("Approved: {app_s}"),
                format!("Date: {date_s}"),
            ]
        };
        for (ci, entry) in sig_entries.iter().enumerate() {
            p1.text_clipped(margin_x + sig_cols[ci], sig_y + 9.0, 126.0, 8.0, false, entry);
        }
    }

    draw_page_footer(&mut p1, 1);
    doc.add_canvas(p1);

    // Page 2+: Vector Hydrograph Curve-Matching Plot + Spatial Site Plan Contours, plus Slug/Lugeon Plots
    let mut page_num = 2_usize;
    if sec.include_diagnostic_figure
        && sec.include_pumping_results
        && let Some(pt) = project.pumping_tests.first()
        && let Some(an) = pt.analyses.first()
    {
        let mut p2 = PdfCanvas::new();
        p2.set_fill_rgb(0.114, 0.388, 0.929);
        p2.rect_fill(margin_x, 804.0, content_w, 3.0);
        p2.set_fill_rgb(0.059, 0.090, 0.165);
        let p2_hdr = if zh {
            format!(
                "抽水试验诊断曲线与场地等值线平面图 — {}",
                localize_scheme_title(&pt.name, true)
            )
        } else {
            format!("Diagnostic Curves & Site Plan - {}", pt.name)
        };
        p2.text_clipped(margin_x, 784.0, content_w, 12.8, true, &p2_hdr);
        p2.set_stroke_rgb(0.851, 0.878, 0.918);
        p2.set_line_width(0.8);
        p2.line(margin_x, 773.0, margin_x + content_w, 773.0);

        draw_pumping_plot_pdf(&mut p2, project, pt, an, (64.0, 444.0, 472.0, 282.0), zh);
        draw_site_plan_pdf(&mut p2, project, pt, an, (64.0, 76.0, 472.0, 306.0), zh);

        draw_page_footer(&mut p2, page_num);
        doc.add_canvas(p2);
        page_num += 1;
    }

    if !project.slug_tests.is_empty() || !project.lugeon_tests.is_empty() {
        let mut p_sl = PdfCanvas::new();
        p_sl.set_fill_rgb(0.114, 0.388, 0.929);
        p_sl.rect_fill(margin_x, 804.0, content_w, 3.0);
        p_sl.set_fill_rgb(0.059, 0.090, 0.165);
        p_sl.text(
            margin_x,
            784.0,
            12.8,
            true,
            rtr(
                zh,
                "Slug & Lugeon Diagnostic Plots",
                "微水试验与钻孔压水(吕荣)诊断图件",
            ),
        );
        p_sl.set_stroke_rgb(0.851, 0.878, 0.918);
        p_sl.set_line_width(0.8);
        p_sl.line(margin_x, 773.0, margin_x + content_w, 773.0);
        if let Some(st) = project.slug_tests.first() {
            draw_slug_plot_pdf(&mut p_sl, project, st, (64.0, 444.0, 472.0, 282.0), zh);
        }
        if let Some(lt) = project.lugeon_tests.first() {
            draw_lugeon_plot_pdf(&mut p_sl, lt, (64.0, 76.0, 472.0, 306.0), zh);
        }
        draw_page_footer(&mut p_sl, page_num);
        doc.add_canvas(p_sl);
        page_num += 1;
    }

    for (pred_idx, pred) in project.predictions.iter().enumerate() {
        let mut p_pred = PdfCanvas::new();
        p_pred.set_fill_rgb(0.114, 0.388, 0.929);
        p_pred.rect_fill(margin_x, 804.0, content_w, 3.0);
        p_pred.set_fill_rgb(0.059, 0.090, 0.165);
        let pred_title = if project.predictions.len() > 1 {
            format!(
                "{} ({}/{})",
                rtr(
                    zh,
                    "Forward Drawdown & Interference Forecast",
                    "远期降深与多井干扰预测分析",
                ),
                pred_idx + 1,
                project.predictions.len()
            )
        } else {
            rtr(
                zh,
                "Forward Drawdown & Interference Forecast",
                "远期降深与多井干扰预测分析",
            )
            .to_owned()
        };
        p_pred.comment(&pred_title);
        p_pred.text(margin_x, 784.0, 12.8, true, &pred_title);
        p_pred.set_stroke_rgb(0.851, 0.878, 0.918);
        p_pred.set_line_width(0.8);
        p_pred.line(margin_x, 773.0, margin_x + content_w, 773.0);

        let mut y = 754.0;
        p_pred.set_fill_rgb(0.059, 0.090, 0.165);
        p_pred.text(
            margin_x,
            y,
            9.6,
            true,
            &format!(
                "{}: {}",
                rtr(zh, "Scenario", "预测方案"),
                localize_scheme_title(&pred.name, zh)
            ),
        );
        y -= 14.0;
        p_pred.set_fill_rgb(0.294, 0.345, 0.424);
        p_pred.text(
            margin_x,
            y,
            8.4,
            false,
            &format!(
                "T = {} {}  |  S = {:.3e}  |  {} = {} {}  |  {} = {}",
                format_eng(units.transmissivity.from_si(pred.transmissivity_m2s)),
                units.transmissivity,
                pred.storativity,
                rtr(zh, "Horizon", "预测周期"),
                format_eng(units.time.from_si(pred.horizon_s)),
                units.time,
                rtr(zh, "Targets", "预测探针"),
                pred.target_points.len()
            ),
        );

        let palette = [
            (0.11, 0.39, 0.93),
            (0.85, 0.47, 0.02),
            (0.08, 0.64, 0.38),
            (0.55, 0.24, 0.68),
            (0.82, 0.22, 0.22),
            (0.05, 0.55, 0.60),
        ];
        let mut rows: Vec<(String, f64, f64)> = Vec::new();
        for w in &project.wells {
            if matches!(w.role, WellRole::Observation | WellRole::Piezometer) {
                rows.push((w.name.clone(), w.x_m, w.y_m));
            }
        }
        for (name, x, yy) in &pred.target_points {
            rows.push((name.clone(), *x, *yy));
        }
        let mut curves: Vec<(String, Vec<(f64, f64)>, (f64, f64, f64))> = Vec::new();
        for (si, (name, x, yy)) in rows.iter().enumerate() {
            if si >= palette.len() {
                break;
            }
            let mut pts = Vec::with_capacity(61);
            for i in 0..=60 {
                let t = pred.horizon_s * (i as f64) / 60.0;
                let s = if i == 0 {
                    0.0
                } else {
                    pred.drawdown_at(&project.boundaries, *x, *yy, t).max(0.0)
                };
                pts.push((t, s));
            }
            curves.push((name.clone(), pts, palette[si % palette.len()]));
        }

        let mut ly = 716.0;
        for (ci, (name, _, col)) in curves.iter().enumerate() {
            let col_i = ci % 3;
            if ci > 0 && col_i == 0 {
                ly -= 12.0;
            }
            let lx = margin_x + (col_i as f64) * 170.0;
            p_pred.set_stroke_rgb(col.0, col.1, col.2);
            p_pred.set_line_width(1.6);
            p_pred.line(lx, ly + 3.0, lx + 14.0, ly + 3.0);
            p_pred.set_fill_rgb(0.18, 0.20, 0.24);
            p_pred.text_clipped(lx + 18.0, ly, 146.0, 7.8, false, name);
        }

        let (bx, by, bw, bh) = (64.0_f64, 444.0_f64, 468.0_f64, 206.0_f64);
        p_pred.set_stroke_rgb(0.25, 0.28, 0.35);
        p_pred.set_line_width(0.8);
        p_pred.rect_stroke(bx, by, bw, bh);
        p_pred.set_fill_rgb(0.10, 0.14, 0.20);
        p_pred.text(
            bx,
            by + bh + 9.0,
            9.2,
            true,
            &format!(
                "{} ({} = {} {})",
                rtr(
                    zh,
                    "Forecast Drawdown Hydrographs",
                    "观测井与探针远期降深历时曲线",
                ),
                rtr(zh, "Horizon", "周期"),
                format_eng(units.time.from_si(pred.horizon_s)),
                units.time
            ),
        );
        let y_max = curves
            .iter()
            .flat_map(|(_, pts, _)| pts.iter().map(|(_, s)| *s))
            .fold(0.01_f64, f64::max)
            * 1.12;
        p_pred.set_stroke_rgb(0.88, 0.90, 0.93);
        p_pred.set_line_width(0.4);
        for k in 0..=5 {
            let frac = k as f64 / 5.0;
            let gx = bx + frac * bw;
            p_pred.line(gx, by, gx, by + bh);
            p_pred.set_fill_rgb(0.35, 0.38, 0.42);
            let t_val = units.time.from_si(pred.horizon_s * frac);
            p_pred.text(gx - 10.0, by - 11.0, 7.3, false, &format_eng(t_val));
        }
        for k in 0..=4 {
            let frac = k as f64 / 4.0;
            let gy = by + frac * bh;
            p_pred.line(bx, gy, bx + bw, gy);
            p_pred.set_fill_rgb(0.35, 0.38, 0.42);
            p_pred.text_right(
                bx - 5.0,
                gy - 3.0,
                7.3,
                false,
                &format_eng(units.drawdown.from_si(frac * y_max)),
            );
        }
        for (_, pts, col) in &curves {
            p_pred.set_stroke_rgb(col.0, col.1, col.2);
            p_pred.set_line_width(1.5);
            let screen: Vec<(f64, f64)> = pts
                .iter()
                .map(|(t, s)| {
                    let fx = (t / pred.horizon_s.max(1e-6)).clamp(0.0, 1.0);
                    let fy = (s / y_max).clamp(0.0, 1.0);
                    (bx + fx * bw, by + fy * bh)
                })
                .collect();
            p_pred.polyline(&screen);
        }

        // Forecast summary table (bordered zebra grid)
        let mut y = 414.0;
        let f_cols = [0.0, 190.0, 290.0, 390.0];
        p_pred.set_fill_rgb(0.114, 0.388, 0.929);
        p_pred.text(
            margin_x,
            y,
            9.2,
            true,
            rtr(
                zh,
                "FORECAST TARGETS & OBSERVATION DRAWDOWN SCHEDULE",
                "预测探针与观测井终期降深汇总表",
            ),
        );
        y -= 5.0;
        p_pred.set_fill_rgb(0.965, 0.973, 0.984);
        p_pred.rect_fill(margin_x, y - hdr_h, content_w, hdr_h);
        p_pred.set_stroke_rgb(0.804, 0.839, 0.886);
        p_pred.set_line_width(0.6);
        p_pred.rect_stroke(margin_x, y - hdr_h, content_w, hdr_h);
        p_pred.set_fill_rgb(0.059, 0.090, 0.165);
        for (ci, lbl) in [
            rtr(zh, "Point / Well", "观测点 / 探针编号").to_owned(),
            format!("X ({})", units.dimensions),
            format!("Y ({})", units.dimensions),
            format!("{} ({})", rtr(zh, "Predicted s", "终期预测降深 s"), units.drawdown),
        ]
        .iter()
        .enumerate()
        {
            p_pred.text(margin_x + f_cols[ci] + 6.0, y - 11.2, 7.6, true, lbl);
        }
        y -= hdr_h;
        for (ri, (name, x, yy)) in rows.iter().take(12).enumerate() {
            if y < 170.0 {
                break;
            }
            if ri % 2 == 1 {
                p_pred.set_fill_rgb(0.969, 0.976, 0.988);
                p_pred.rect_fill(margin_x, y - 13.5, content_w, 13.5);
            }
            p_pred.set_stroke_rgb(0.882, 0.906, 0.941);
            p_pred.set_line_width(0.45);
            p_pred.rect_stroke(margin_x, y - 13.5, content_w, 13.5);
            let s = pred.drawdown_at(&project.boundaries, *x, *yy, pred.horizon_s);
            p_pred.set_fill_rgb(0.059, 0.090, 0.165);
            p_pred.text_clipped(margin_x + f_cols[0] + 6.0, y - 9.8, 178.0, 7.6, true, name);
            p_pred.text(
                margin_x + f_cols[1] + 6.0,
                y - 9.8,
                7.6,
                false,
                &format!("{:.2}", units.dimensions.from_si(*x)),
            );
            p_pred.text(
                margin_x + f_cols[2] + 6.0,
                y - 9.8,
                7.6,
                false,
                &format!("{:.2}", units.dimensions.from_si(*yy)),
            );
            p_pred.set_fill_rgb(0.114, 0.388, 0.929);
            p_pred.text(
                margin_x + f_cols[3] + 6.0,
                y - 9.8,
                7.6,
                true,
                &format_eng(units.drawdown.from_si(s)),
            );
            y -= 13.5;
        }

        // Well design & dewatering check table
        let checks = project.evaluate_well_design(pred);
        if !checks.is_empty() && y > 110.0 {
            y -= 14.0;
            p_pred.set_fill_rgb(0.114, 0.388, 0.929);
            p_pred.text(
                margin_x,
                y,
                9.2,
                true,
                rtr(
                    zh,
                    "Well Design & Dewatering Check",
                    "井设计校核（终期水位、滤水管淹没余量与建议泵深）",
                ),
            );
            y -= 5.0;
            let d_cols = [0.0, 96.0, 172.0, 266.0, 342.0];
            p_pred.set_fill_rgb(0.965, 0.973, 0.984);
            p_pred.rect_fill(margin_x, y - hdr_h, content_w, hdr_h);
            p_pred.set_stroke_rgb(0.804, 0.839, 0.886);
            p_pred.set_line_width(0.6);
            p_pred.rect_stroke(margin_x, y - hdr_h, content_w, hdr_h);
            p_pred.set_fill_rgb(0.059, 0.090, 0.165);
            for (ci, lbl) in [
                rtr(zh, "Well", "井号").to_owned(),
                format!("{} ({})", rtr(zh, "WL", "动水位"), units.dimensions),
                format!("{} ({})", rtr(zh, "Screen", "滤水管段"), units.dimensions),
                format!("{} ({})", rtr(zh, "Margin", "淹没余量"), units.dimensions),
                rtr(zh, "Status & Pump Depth", "状态与建议泵深").to_owned(),
            ]
            .iter()
            .enumerate()
            {
                p_pred.text(margin_x + d_cols[ci] + 6.0, y - 11.2, 7.5, true, lbl);
            }
            y -= hdr_h;
            for (ri, c) in checks.iter().take(8).enumerate() {
                if y < 56.0 {
                    break;
                }
                if ri % 2 == 1 {
                    p_pred.set_fill_rgb(0.969, 0.976, 0.988);
                    p_pred.rect_fill(margin_x, y - 13.5, content_w, 13.5);
                }
                p_pred.set_stroke_rgb(0.882, 0.906, 0.941);
                p_pred.set_line_width(0.45);
                p_pred.rect_stroke(margin_x, y - 13.5, content_w, 13.5);
                let (cr, cg, cb) = match c.status {
                    DewateringStatus::FullySubmerged => (0.02, 0.59, 0.41),
                    DewateringStatus::PartialDewater => (0.85, 0.47, 0.02),
                    DewateringStatus::DryScreen => (0.78, 0.14, 0.14),
                };
                let status_base = if zh {
                    c.status.label_zh()
                } else {
                    c.status.label_en()
                };
                let status_extra = match (c.suggested_pump_setting_depth_m, c.estimated_lift_head_m)
                {
                    (Some(d), Some(lift)) => {
                        if zh {
                            format!(
                                " · 泵深≥{:.1}{}, 扬程~{:.1}{}",
                                units.dimensions.from_si(d),
                                units.dimensions,
                                units.dimensions.from_si(lift),
                                units.dimensions
                            )
                        } else {
                            format!(
                                " | Pump>={:.1}{}, Lift~{:.1}{}",
                                units.dimensions.from_si(d),
                                units.dimensions,
                                units.dimensions.from_si(lift),
                                units.dimensions
                            )
                        }
                    }
                    _ => String::new(),
                };
                p_pred.set_fill_rgb(0.059, 0.090, 0.165);
                p_pred.text_clipped(
                    margin_x + d_cols[0] + 6.0,
                    y - 9.8,
                    88.0,
                    7.5,
                    true,
                    &c.well_name,
                );
                p_pred.text(
                    margin_x + d_cols[1] + 6.0,
                    y - 9.8,
                    7.5,
                    false,
                    &format!("{:.2}", units.dimensions.from_si(c.predicted_water_depth_m)),
                );
                p_pred.text(
                    margin_x + d_cols[2] + 6.0,
                    y - 9.8,
                    7.5,
                    false,
                    &format!(
                        "{:.1} – {:.1}",
                        units.dimensions.from_si(c.screen_top_depth_m),
                        units.dimensions.from_si(c.screen_bottom_depth_m)
                    ),
                );
                p_pred.set_fill_rgb(cr, cg, cb);
                p_pred.text(
                    margin_x + d_cols[3] + 6.0,
                    y - 9.8,
                    7.5,
                    true,
                    &format!("{:+.2}", units.dimensions.from_si(c.headroom_above_screen_m)),
                );
                p_pred.text_clipped(
                    margin_x + d_cols[4] + 6.0,
                    y - 9.8,
                    content_w - d_cols[4] - 10.0,
                    7.3,
                    false,
                    &format!("{status_base}{status_extra}"),
                );
                y -= 13.5;
            }
        }

        draw_page_footer(&mut p_pred, page_num);
        doc.add_canvas(p_pred);
        page_num += 1;
    }

    doc.to_bytes()
}

fn draw_pumping_plot_pdf(
    c: &mut PdfCanvas,
    project: &AquiferProject,
    pt: &PumpingTestData,
    an: &PumpingAnalysis,
    box_rect: (f64, f64, f64, f64),
    zh: bool,
) {
    let (bx, by, bw, bh) = box_rect;
    let u = &project.units;
    c.set_fill_rgb(0.10, 0.14, 0.20);
    c.text_clipped(
        bx,
        by + bh + 6.0,
        bw,
        8.8,
        true,
        &format!(
            "{} — {}",
            rtr(
                zh,
                "Figure 1: Log-Log Type-Curve & Bourdet Derivative",
                "图 1: 双对数配线与 Bourdet 对数导数诊断曲线",
            ),
            localize_pumping_method(an.method, zh)
        ),
    );

    let mut t_min = f64::INFINITY;
    let mut t_max = f64::NEG_INFINITY;
    let mut s_min = f64::INFINITY;
    let mut s_max = f64::NEG_INFINITY;
    for ts in &pt.series {
        for &(t, s) in &ts.drawdown_series {
            let td = u.time.from_si(t);
            let sd = u.drawdown.from_si(s);
            if td > 0.0 && sd > 1e-6 {
                t_min = t_min.min(td);
                t_max = t_max.max(td);
                s_min = s_min.min(sd);
                s_max = s_max.max(sd);
            }
        }
    }
    if let Some((_, diag)) = an.last_diagnostics.first() {
        for p in &diag.points {
            let dd = u.drawdown.from_si(p.derivative_m);
            if dd > 1e-6 {
                s_min = s_min.min(dd);
                s_max = s_max.max(dd);
            }
        }
    }
    c.set_fill_rgb(1.0, 1.0, 1.0);
    c.rect_fill(bx, by, bw, bh);
    if !t_min.is_finite() || t_max <= t_min || !s_min.is_finite() {
        c.set_stroke_rgb(0.25, 0.28, 0.35);
        c.set_line_width(0.8);
        c.rect_stroke(bx, by, bw, bh);
        return;
    }

    let lx0 = t_min.log10().floor();
    let lx1 = t_max.log10().ceil().max(lx0 + 1.0);
    let ly0 = (s_min * 0.7).log10().floor();
    let ly1 = (s_max * 1.4).log10().ceil().max(ly0 + 1.0);

    let map_x = |td: f64| -> f64 {
        let f = ((td.max(1e-12).log10() - lx0) / (lx1 - lx0)).clamp(0.0, 1.0);
        bx + f * bw
    };
    let map_y = |sd: f64| -> f64 {
        let f = ((sd.max(1e-12).log10() - ly0) / (ly1 - ly0)).clamp(0.0, 1.0);
        by + f * bh
    };

    // Shaded IARF fit window
    let win_s = match (an.params.window_t_min_s, an.params.window_t_max_s) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => an
            .last_diagnostics
            .first()
            .and_then(|(_, d)| d.radial_plateau_window_s),
    };
    if let Some((w0, w1)) = win_s {
        let sx0 = map_x(u.time.from_si(w0));
        let sx1 = map_x(u.time.from_si(w1));
        if sx1 > sx0 + 4.0 {
            c.set_fill_rgb(0.93, 0.96, 1.0);
            c.rect_fill(sx0, by, sx1 - sx0, bh);
            c.set_stroke_rgb(0.45, 0.64, 0.95);
            c.set_line_width(0.6);
            c.set_dash(3.0, 2.5);
            c.line(sx0, by, sx0, by + bh);
            c.line(sx1, by, sx1, by + bh);
            c.clear_dash();
        }
    }

    // Decade gridlines & labels
    c.set_stroke_rgb(0.89, 0.91, 0.95);
    c.set_line_width(0.4);
    let x_decs = (lx1 - lx0).round() as i32;
    for d in 0..=x_decs {
        let exp = lx0 as i32 + d;
        let x = bx + ((d as f64) / (x_decs.max(1) as f64)) * bw;
        c.line(x, by, x, by + bh);
        c.set_fill_rgb(0.35, 0.38, 0.44);
        c.text(x - 9.0, by - 10.0, 7.0, false, &format!("10^{exp}"));
    }
    let y_decs = (ly1 - ly0).round() as i32;
    for d in 0..=y_decs {
        let exp = ly0 as i32 + d;
        let y = by + ((d as f64) / (y_decs.max(1) as f64)) * bh;
        c.line(bx, y, bx + bw, y);
        c.set_fill_rgb(0.35, 0.38, 0.44);
        c.text_right(bx - 4.0, y - 2.5, 7.0, false, &format!("10^{exp}"));
    }
    c.set_stroke_rgb(0.25, 0.28, 0.35);
    c.set_line_width(0.8);
    c.rect_stroke(bx, by, bw, bh);

    // Plot each observation series + predicted curve
    let colors = [
        (0.11, 0.39, 0.93),
        (0.85, 0.47, 0.02),
        (0.08, 0.64, 0.38),
        (0.55, 0.24, 0.68),
    ];
    for (idx, ts) in pt.series.iter().enumerate() {
        let (r, g, b) = colors[idx % colors.len()];
        let mut curve = Vec::new();
        let t0_s = u.time.to_si(10.0_f64.powf(lx0)).max(1e-3);
        let t1_s = u.time.to_si(10.0_f64.powf(lx1)).max(t0_s * 10.0);
        let ln0 = t0_s.ln();
        let ln1 = t1_s.ln();
        for step in 0..=64 {
            let f = (step as f64) / 64.0;
            let t_s = (ln0 + f * (ln1 - ln0)).exp();
            let pred_m =
                pt.predict_well_drawdown(an, &project.wells, &project.boundaries, &ts.well_id, t_s);
            let pred_d = u.drawdown.from_si(pred_m);
            if pred_d >= 10.0_f64.powf(ly0) && pred_d <= 10.0_f64.powf(ly1) {
                curve.push((map_x(u.time.from_si(t_s)), map_y(pred_d)));
            }
        }
        c.set_stroke_rgb(r, g, b);
        c.set_line_width(1.3);
        c.polyline(&curve);

        c.set_fill_rgb(1.0, 1.0, 1.0);
        c.set_stroke_rgb(r, g, b);
        c.set_line_width(1.0);
        for &(t, s) in &ts.drawdown_series {
            let td = u.time.from_si(t);
            let sd = u.drawdown.from_si(s);
            if td > 0.0 && sd >= 10.0_f64.powf(ly0) {
                c.circle_hollow(map_x(td), map_y(sd), 1.9);
            }
        }
    }

    // Dashed Bourdet derivative overlay for first well
    if let Some((_, diag)) = an.last_diagnostics.first() {
        let pts: Vec<(f64, f64)> = diag
            .points
            .iter()
            .filter_map(|p| {
                let td = u.time.from_si(p.time_s);
                let dd = u.drawdown.from_si(p.derivative_m);
                if td > 0.0 && dd >= 10.0_f64.powf(ly0) {
                    Some((map_x(td), map_y(dd)))
                } else {
                    None
                }
            })
            .collect();
        c.set_stroke_rgb(0.85, 0.47, 0.02);
        c.set_line_width(1.0);
        c.set_dash(3.5, 2.2);
        c.polyline(&pts);
        c.clear_dash();
    }

    c.set_fill_rgb(0.30, 0.34, 0.42);
    c.text(
        bx + bw * 0.42,
        by - 19.0,
        7.3,
        false,
        &format!("{} t ({})", rtr(zh, "Time", "抽水历时"), u.time),
    );
}

fn draw_site_plan_pdf(
    c: &mut PdfCanvas,
    project: &AquiferProject,
    pt: &PumpingTestData,
    an: &PumpingAnalysis,
    box_rect: (f64, f64, f64, f64),
    zh: bool,
) {
    let (bx, by, bw, bh) = box_rect;
    c.set_fill_rgb(1.0, 1.0, 1.0);
    c.rect_fill(bx, by, bw, bh);
    c.set_stroke_rgb(0.25, 0.28, 0.35);
    c.set_line_width(0.8);
    c.rect_stroke(bx, by, bw, bh);
    c.set_fill_rgb(0.10, 0.14, 0.20);
    c.text(
        bx,
        by + bh + 8.0,
        9.4,
        true,
        rtr(
            zh,
            "Figure 2: Site Plan, Boundaries & Drawdown Contours",
            "图 2: 试验场地井位分布、边界与降深等值线图",
        ),
    );

    let bounds = project.site_bounds_m();
    let (xmin, xmax, ymin, ymax) = bounds;
    let map_pt = |x: f64, y: f64| -> (f64, f64) {
        let fx = ((x - xmin) / (xmax - xmin).max(1.0)).clamp(0.0, 1.0);
        let fy = ((y - ymin) / (ymax - ymin).max(1.0)).clamp(0.0, 1.0);
        (bx + fx * bw, by + fy * bh)
    };

    let sched = pt.pumping_schedules(&project.wells);
    let grid = evaluate_drawdown_grid(
        &sched,
        &project.boundaries,
        an.params.transmissivity_m2s,
        an.params.storativity,
        None,
        bounds,
        28,
        28,
        pt.pumping_duration_s.max(3600.0),
    );
    if grid.max_s_m > 1e-6 {
        let levels: Vec<f64> = (1..=6)
            .map(|i| grid.min_s_m + (i as f64 / 7.0) * (grid.max_s_m - grid.min_s_m))
            .collect();
        let segs = extract_contour_segments(&grid, &levels);
        c.set_stroke_rgb(0.20, 0.55, 0.85);
        c.set_line_width(0.65);
        for s in segs {
            let (x1, y1) = map_pt(s.x1, s.y1);
            let (x2, y2) = map_pt(s.x2, s.y2);
            c.line(x1, y1, x2, y2);
        }
    }

    for b in &project.boundaries {
        let (x1, y1) = map_pt(b.x1_m, b.y1_m);
        let (x2, y2) = map_pt(b.x2_m, b.y2_m);
        c.set_stroke_rgb(0.75, 0.20, 0.20);
        c.set_line_width(1.4);
        c.line(x1, y1, x2, y2);
    }

    for w in &project.wells {
        let (px, py) = map_pt(w.x_m, w.y_m);
        if w.role == WellRole::Pumping {
            c.set_fill_rgb(0.82, 0.18, 0.18);
        } else {
            c.set_fill_rgb(0.11, 0.39, 0.93);
        }
        c.circle_fill(px, py, 2.8);
        c.set_fill_rgb(0.08, 0.12, 0.20);
        c.text(px + 5.0, py - 3.0, 7.8, true, &w.name);
    }
}

fn draw_slug_plot_pdf(
    c: &mut PdfCanvas,
    project: &AquiferProject,
    st: &SlugTestData,
    box_rect: (f64, f64, f64, f64),
    zh: bool,
) {
    let (bx, by, bw, bh) = box_rect;
    c.set_fill_rgb(1.0, 1.0, 1.0);
    c.rect_fill(bx, by, bw, bh);
    c.set_stroke_rgb(0.25, 0.28, 0.35);
    c.set_line_width(0.8);
    c.rect_stroke(bx, by, bw, bh);
    c.set_fill_rgb(0.10, 0.14, 0.20);
    c.text_clipped(
        bx,
        by + bh + 8.0,
        bw,
        9.4,
        true,
        &format!(
            "{} — {}",
            rtr(
                zh,
                "Slug Normalized Head Response H(t)/H0",
                "微水试验归一化水头响应曲线 H(t)/H₀",
            ),
            localize_scheme_title(&st.name, zh)
        ),
    );
    let ratios = st.normalized_ratios();
    let t_max = ratios.iter().map(|p| p.0).fold(1.0_f64, f64::max).max(1.0);
    let y_min = ratios.iter().map(|p| p.1).fold(0.0_f64, f64::min).min(0.0);
    let y_max = ratios.iter().map(|p| p.1).fold(1.0_f64, f64::max).max(1.0);
    let y_span = (y_max - y_min).max(0.1);
    let map_x = |t: f64| bx + (t / t_max).clamp(0.0, 1.0) * bw;
    let map_y = |r: f64| by + ((r - y_min) / y_span).clamp(0.0, 1.0) * bh;

    if let Some(sa) = st.analyses.first()
        && let Some(w) = project.wells.iter().find(|w| w.id == st.well_id)
    {
        let curve: Vec<(f64, f64)> = (0..=60)
            .map(|i| {
                let t = (i as f64 / 60.0) * t_max;
                (map_x(t), map_y(st.predict_ratio(sa, w, t)))
            })
            .collect();
        c.set_stroke_rgb(0.85, 0.47, 0.02);
        c.set_line_width(1.4);
        c.polyline(&curve);
    }
    c.set_fill_rgb(1.0, 1.0, 1.0);
    c.set_stroke_rgb(0.11, 0.39, 0.93);
    c.set_line_width(1.1);
    for &(t, r) in &ratios {
        c.circle_hollow(map_x(t), map_y(r), 2.2);
    }
}

fn draw_lugeon_plot_pdf(
    c: &mut PdfCanvas,
    lt: &LugeonTestData,
    box_rect: (f64, f64, f64, f64),
    zh: bool,
) {
    let (bx, by, bw, bh) = box_rect;
    c.set_fill_rgb(1.0, 1.0, 1.0);
    c.rect_fill(bx, by, bw, bh);
    c.set_stroke_rgb(0.25, 0.28, 0.35);
    c.set_line_width(0.8);
    c.rect_stroke(bx, by, bw, bh);
    c.set_fill_rgb(0.10, 0.14, 0.20);
    c.text_clipped(
        bx,
        by + bh + 8.0,
        bw,
        9.4,
        true,
        &format!(
            "{} — {}",
            rtr(
                zh,
                "Lugeon P-Q Stage Curve (Houlsby Regime)",
                "钻孔压水试验 P-Q 关系曲线 (Houlsby 流态)",
            ),
            localize_scheme_title(&lt.name, zh)
        ),
    );
    let Some(res) = &lt.result else {
        return;
    };
    let p_max = res
        .stages
        .iter()
        .map(|s| s.effective_pressure_mpa)
        .fold(1.0_f64, f64::max)
        .max(0.2);
    let q_max = res
        .stages
        .iter()
        .map(|s| s.flow_rate_l_per_min)
        .fold(1.0_f64, f64::max)
        .max(1.0);
    let pts: Vec<(f64, f64)> = res
        .stages
        .iter()
        .map(|s| {
            (
                bx + (s.effective_pressure_mpa / (p_max * 1.12)) * bw,
                by + (s.flow_rate_l_per_min / (q_max * 1.15)) * bh,
            )
        })
        .collect();
    c.set_stroke_rgb(0.08, 0.64, 0.38);
    c.set_line_width(1.5);
    c.polyline(&pts);
    c.set_fill_rgb(0.08, 0.64, 0.38);
    for &(px, py) in &pts {
        c.circle_fill(px, py, 2.6);
    }
}

/// Generate a Unicode-safe Markdown report (supports full Chinese & English).
pub fn generate_project_markdown(project: &AquiferProject) -> String {
    let mut md = String::new();
    let u = &project.units;
    let _ = writeln!(md, "# {} — 水文地质试验分析报告 / Aquifer Test Report", project.metadata.name);
    if !project.metadata.organization.trim().is_empty() {
        let _ = writeln!(md, "\n- **编制单位 (Organization)**: {}", project.metadata.organization.trim());
        let _ = writeln!(md, "- **场地 (Site)**: {}", project.metadata.site_name);
    } else {
        let _ = writeln!(md, "\n- **场地 (Site)**: {}", project.metadata.site_name);
    }
    let _ = writeln!(md, "- **项目编号 (Project ID)**: {}", project.metadata.project_number);
    let _ = writeln!(md, "- **日期 (Date)**: {}", project.metadata.date_str);
    let _ = writeln!(md, "- **岩性参考 (Lithology)**: {}", localize_lithology(&project.metadata.lithology, true));
    let _ = writeln!(
        md,
        "- **单位制 (Units)**: L=`{}`, t=`{}`, Q=`{}`, T=`{}`, K=`{}`\n",
        u.dimensions, u.time, u.discharge, u.transmissivity, u.conductivity
    );

    let sec = &project.metadata.report_sections;
    if sec.include_well_inventory {
        let _ = writeln!(md, "## 1. 试验井基本信息 (Well Inventory)\n");
        let _ = writeln!(md, "| 井号 | 类型 | X ({}) | Y ({}) | 井径 r_w ({}) | 滤水管长 ({}) | 静水位埋深 ({}) |", u.dimensions, u.dimensions, u.dimensions, u.dimensions, u.dimensions);
        let _ = writeln!(md, "|---|---|---:|---:|---:|---:|---:|");
        for w in &project.wells {
            let _ = writeln!(
                md,
                "| {} | {} | {:.2} | {:.2} | {:.3} | {:.2} | {:.2} |",
                w.name,
                localize_well_role(w.role, true),
                u.dimensions.from_si(w.x_m),
                u.dimensions.from_si(w.y_m),
                u.dimensions.from_si(w.borehole_radius_m),
                u.dimensions.from_si(w.screen_length_m()),
                u.dimensions.from_si(w.static_water_depth_m),
            );
        }
    }

    if sec.include_pumping_results && !project.pumping_tests.is_empty() {
        let _ = writeln!(md, "\n## 2. 抽水试验解析成果 (Pumping Test Results)\n");
        for pt in &project.pumping_tests {
            let _ = writeln!(
                md,
                "### {} (`{}`, Q = {} {}, b = {} {})",
                pt.name,
                localize_aquifer_kind(pt.aquifer_kind, true),
                format_eng(u.discharge.from_si(pt.nominal_rate_m3s())),
                u.discharge,
                format_eng(u.dimensions.from_si(pt.aquifer_thickness_m)),
                u.dimensions
            );
            for a in &pt.analyses {
                let t_disp = u.transmissivity.from_si(a.params.transmissivity_m2s);
                let k_disp = u
                    .conductivity
                    .from_si(a.params.transmissivity_m2s / pt.aquifer_thickness_m.max(0.1));
                let r2 = a.last_fit.as_ref().map(|f| f.r_squared).unwrap_or(1.0);
                let rmse = a
                    .last_fit
                    .as_ref()
                    .map(|f| u.drawdown.from_si(f.rmse))
                    .unwrap_or(0.0);
                let _ = writeln!(
                    md,
                    "- **{}**: `T = {} {}`, `K = {} {}`, `S = {:.3e}`, `RMSE = {} {}`, `R² = {:.5}`",
                    localize_pumping_method(a.method, true),
                    format_eng(t_disp),
                    u.transmissivity,
                    format_eng(k_disp),
                    u.conductivity,
                    a.params.storativity,
                    format_eng(rmse),
                    u.drawdown,
                    r2
                );
                if sec.include_qa_check {
                    for w in &a.warnings {
                        let _ = writeln!(md, "  - ⚠️ {}", localize_plausibility_warning_zh(w));
                    }
                }
            }
        }
    }

    if sec.include_slug_lugeon && !project.slug_tests.is_empty() {
        let _ = writeln!(md, "\n## 3. 微水试验分析 (Slug Tests)\n");
        for st in &project.slug_tests {
            for a in &st.analyses {
                let _ = writeln!(
                    md,
                    "- **{}** ({}): `K = {} {}`, `S = {:.3e}`",
                    st.name,
                    localize_slug_method(a.method, true),
                    format_eng(u.conductivity.from_si(a.k_ms)),
                    u.conductivity,
                    a.storativity
                );
                if sec.include_qa_check {
                    for w in &a.warnings {
                        let _ = writeln!(md, "  - ⚠️ {}", localize_plausibility_warning_zh(w));
                    }
                }
            }
        }
    }

    if sec.include_slug_lugeon && !project.lugeon_tests.is_empty() {
        let _ = writeln!(md, "\n## 4. 压水试验分析 (Lugeon Packer Tests)\n");
        for lt in &project.lugeon_tests {
            if let Some(res) = &lt.result {
                let _ = writeln!(
                    md,
                    "- **{}**: 代表吕荣值 `{:.2} LU`, 流态 `{}`, 等效渗透系数 `K = {} {}`",
                    lt.name,
                    res.representative_lu,
                    localize_lugeon_regime(res.flow_regime, true),
                    format_eng(u.conductivity.from_si(res.equivalent_k_ms)),
                    u.conductivity
                );
            }
        }
    }

    if !project.predictions.is_empty() {
        let _ = writeln!(md, "\n## 5. 远期降深与井间干扰预测 (Forward Drawdown Forecast)\n");
        for pred in &project.predictions {
            let _ = writeln!(
                md,
                "### {} (`T = {} {}`, `S = {:.3e}`, 预测周期 = {} {})\n",
                pred.name,
                format_eng(u.transmissivity.from_si(pred.transmissivity_m2s)),
                u.transmissivity,
                pred.storativity,
                format_eng(u.time.from_si(pred.horizon_s)),
                u.time
            );
            let mut rows: Vec<(String, f64, f64)> = Vec::new();
            for w in &project.wells {
                if matches!(w.role, WellRole::Observation | WellRole::Piezometer) {
                    rows.push((w.name.clone(), w.x_m, w.y_m));
                }
            }
            for (name, x, y) in &pred.target_points {
                rows.push((name.clone(), *x, *y));
            }
            if !rows.is_empty() {
                let _ = writeln!(
                    md,
                    "| 预测点 / 观测井 | X ({}) | Y ({}) | 预测降深 s ({}) |",
                    u.dimensions, u.dimensions, u.drawdown
                );
                let _ = writeln!(md, "|---|---:|---:|---:|");
                for (name, x, y) in &rows {
                    let s = pred.drawdown_at(&project.boundaries, *x, *y, pred.horizon_s);
                    let _ = writeln!(
                        md,
                        "| {} | {:.2} | {:.2} | {} |",
                        name,
                        u.dimensions.from_si(*x),
                        u.dimensions.from_si(*y),
                        format_eng(u.drawdown.from_si(s))
                    );
                }
                let _ = writeln!(md);
            }
            let checks = project.evaluate_well_design(pred);
            if !checks.is_empty() {
                let _ = writeln!(md, "**井设计校核 (Well Design & Dewatering Check)**\n");
                let _ = writeln!(
                    md,
                    "| 井号 | 预测降深 ({}) | 预测水位埋深 ({}) | 滤水管顶/底 ({}) | 距管顶裕度 ({}) | 状态 | 建议传感器埋深 ({}) | 建议泵头安装深度/静扬程 ({}) |",
                    u.drawdown, u.dimensions, u.dimensions, u.dimensions, u.dimensions, u.dimensions
                );
                let _ = writeln!(md, "|---|---:|---:|---:|---:|---|---:|---:|");
                for c in &checks {
                    let pump_txt = match (
                        c.suggested_pump_setting_depth_m,
                        c.estimated_lift_head_m,
                        c.pipe_friction_loss_m,
                    ) {
                        (Some(setting), Some(lift), Some(hf)) => {
                            let vel_txt = c
                                .riser_velocity_ms
                                .map(|v| format!("; v {v:.2} m/s"))
                                .unwrap_or_default();
                            format!(
                                "{} (扬程 {}; 摩阻 {}{})",
                                format_eng(u.dimensions.from_si(setting)),
                                format_eng(u.dimensions.from_si(lift)),
                                format_eng(u.dimensions.from_si(hf)),
                                vel_txt
                            )
                        }
                        _ => "—".to_owned(),
                    };
                    let _ = writeln!(
                        md,
                        "| {} | {} | {} | {}–{} | {} | {} / {} | {} | {} |",
                        c.well_name,
                        format_eng(u.drawdown.from_si(c.predicted_drawdown_m)),
                        format_eng(u.dimensions.from_si(c.predicted_water_depth_m)),
                        format_eng(u.dimensions.from_si(c.screen_top_depth_m)),
                        format_eng(u.dimensions.from_si(c.screen_bottom_depth_m)),
                        format_eng(u.dimensions.from_si(c.headroom_above_screen_m)),
                        c.status.label_en(),
                        c.status.label_zh(),
                        format_eng(u.dimensions.from_si(c.recommended_transducer_depth_m)),
                        pump_txt,
                    );
                }
                for c in &checks {
                    if let Some(warn) = c.riser_velocity_warning() {
                        let _ = writeln!(md, "- ⚠ {}: {warn}", c.well_name);
                    }
                }
                let _ = writeln!(md);
            }
        }
    }

    if sec.include_signoff {
        let prep_md = if project.metadata.author.trim().is_empty() {
            "____________"
        } else {
            project.metadata.author.trim()
        };
        let chk_md = if project.metadata.checked_by.trim().is_empty() {
            "____________"
        } else {
            project.metadata.checked_by.trim()
        };
        let app_md = if project.metadata.approved_by.trim().is_empty() {
            "____________"
        } else {
            project.metadata.approved_by.trim()
        };
        let _ = writeln!(md, "\n---\n");
        let _ = writeln!(
            md,
            "**计算/编制 (Prepared)**: {}  |  **复核 (Checked)**: {}  |  **审定 (Approved)**: {}  |  **日期 (Date)**: {}",
            prep_md, chk_md, app_md, project.metadata.date_str
        );
    }
    if !project.metadata.report_footer.trim().is_empty() {
        let _ = writeln!(md, "\n*{}*", project.metadata.report_footer.trim());
    }

    md
}

/// Generate a standalone SVG vector graphic showing the pumping curve match and 2D contour site plan.
pub fn generate_project_svg(project: &AquiferProject) -> String {
    let mut svg = String::new();
    let u = &project.units;
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 960 440\" width=\"960\" height=\"440\" style=\"font-family:system-ui,-apple-system,sans-serif;background:#ffffff;\">"
    );
    let _ = writeln!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"960\" height=\"38\" fill=\"#1a4070\"/>"
    );
    let title_esc = xml_escape(&project.metadata.name);
    let _ = writeln!(
        svg,
        "<text x=\"18\" y=\"24\" fill=\"#ffffff\" font-size=\"15\" font-weight=\"bold\">AquiferCraft — {title_esc}</text>"
    );

    // Left frame: Drawdown vs log10(t)
    let (px, py, pw, ph) = (56.0_f64, 60.0_f64, 410.0_f64, 330.0_f64);
    let _ = writeln!(
        svg,
        "<rect x=\"{px}\" y=\"{py}\" width=\"{pw}\" height=\"{ph}\" fill=\"#f8fafc\" stroke=\"#94a3b8\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(
        svg,
        "<text x=\"{}\" y=\"{}\" fill=\"#0f172a\" font-size=\"12\" font-weight=\"bold\">Drawdown vs Time ({} / {})</text>",
        px,
        py - 8.0,
        u.time,
        u.drawdown
    );

    if let Some(pt) = project.pumping_tests.first()
        && let Some(an) = pt.analyses.first()
    {
        let mut t_min = f64::INFINITY;
        let mut t_max = f64::NEG_INFINITY;
        let mut s_max = 0.01_f64;
        for ts in &pt.series {
            for &(t, s) in &ts.drawdown_series {
                if t > 0.0 && s.is_finite() {
                    t_min = t_min.min(t);
                    t_max = t_max.max(t);
                    s_max = s_max.max(s);
                }
            }
        }
        if t_min.is_finite() && t_max > t_min {
            let lx0 = t_min.log10().floor();
            let lx1 = t_max.log10().ceil().max(lx0 + 1.0);
            let y_max = (s_max * 1.15).max(0.05);
            let map_x = |t_s: f64| -> f64 {
                px + ((t_s.max(1e-6).log10() - lx0) / (lx1 - lx0)).clamp(0.0, 1.0) * pw
            };
            let map_y = |s_m: f64| -> f64 { py + ph - (s_m / y_max).clamp(0.0, 1.0) * ph };

            let decs = (lx1 - lx0).round() as i32;
            for d in 0..=decs {
                let gx = px + ((d as f64) / (decs.max(1) as f64)) * pw;
                let _ = writeln!(
                    svg,
                    "<line x1=\"{gx:.1}\" y1=\"{py}\" x2=\"{gx:.1}\" y2=\"{}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>",
                    py + ph
                );
                let tv = u.time.from_si(10.0_f64.powf(lx0 + d as f64));
                let _ = writeln!(
                    svg,
                    "<text x=\"{gx:.1}\" y=\"{}\" text-anchor=\"middle\" fill=\"#475569\" font-size=\"10\">{}</text>",
                    py + ph + 15.0,
                    format_eng(tv)
                );
            }
            for k in 0..=4 {
                let frac = (k as f64) * 0.25;
                let gy = py + ph - frac * ph;
                let _ = writeln!(
                    svg,
                    "<line x1=\"{px}\" y1=\"{gy:.1}\" x2=\"{}\" y2=\"{gy:.1}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>",
                    px + pw
                );
                let sv = u.drawdown.from_si(frac * y_max);
                let _ = writeln!(
                    svg,
                    "<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#475569\" font-size=\"10\">{}</text>",
                    px - 6.0,
                    gy + 3.0,
                    format_eng(sv)
                );
            }

            let palette = ["#2563eb", "#dc2626", "#16a34a", "#9333ea"];
            for (idx, ts) in pt.series.iter().enumerate() {
                let col = palette[idx % palette.len()];
                for &(t, s) in &ts.drawdown_series {
                    let cx = map_x(t);
                    let cy = map_y(s);
                    let _ = writeln!(
                        svg,
                        "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"3\" fill=\"{col}\" opacity=\"0.85\"/>"
                    );
                }
                let mut pts_attr = String::new();
                for step in 0..=60 {
                    let f = (step as f64) / 60.0;
                    let t = 10.0_f64.powf(lx0 + f * (lx1 - lx0));
                    let pred = pt.predict_well_drawdown(
                        an,
                        &project.wells,
                        &project.boundaries,
                        &ts.well_id,
                        t,
                    );
                    let _ = write!(pts_attr, "{:.1},{:.1} ", map_x(t), map_y(pred));
                }
                let _ = writeln!(
                    svg,
                    "<polyline fill=\"none\" stroke=\"{col}\" stroke-width=\"2\" points=\"{pts_attr}\"/>"
                );
            }
        }

        // Right frame: Site Plan Contours & Wells
        let (sx, sy, sw, sh) = (510.0_f64, 60.0_f64, 420.0_f64, 330.0_f64);
        let _ = writeln!(
            svg,
            "<rect x=\"{sx}\" y=\"{sy}\" width=\"{sw}\" height=\"{sh}\" fill=\"#f8fafc\" stroke=\"#94a3b8\" stroke-width=\"1\"/>"
        );
        let _ = writeln!(
            svg,
            "<text x=\"{sx}\" y=\"{}\" fill=\"#0f172a\" font-size=\"12\" font-weight=\"bold\">Site Plan &amp; Contours ({})</text>",
            sy - 8.0,
            u.dimensions
        );

        let bounds = project.site_bounds_m();
        let (xmin, xmax, ymin, ymax) = bounds;
        let map_s = |wx: f64, wy: f64| -> (f64, f64) {
            let fx = ((wx - xmin) / (xmax - xmin).max(1.0)).clamp(0.0, 1.0);
            let fy = ((wy - ymin) / (ymax - ymin).max(1.0)).clamp(0.0, 1.0);
            (sx + 16.0 + fx * (sw - 32.0), sy + sh - 16.0 - fy * (sh - 32.0))
        };

        let sched = pt.pumping_schedules(&project.wells);
        if !sched.is_empty() {
            let grid = evaluate_drawdown_grid(
                &sched,
                &project.boundaries,
                an.params.transmissivity_m2s,
                an.params.storativity,
                None,
                bounds,
                26,
                26,
                pt.pumping_duration_s.max(3600.0),
            );
            if grid.max_s_m > 1e-6 {
                let levels: Vec<f64> = (1..=6)
                    .map(|i| grid.min_s_m + (i as f64 / 7.0) * (grid.max_s_m - grid.min_s_m))
                    .collect();
                for seg in extract_contour_segments(&grid, &levels) {
                    let (x1, y1) = map_s(seg.x1, seg.y1);
                    let (x2, y2) = map_s(seg.x2, seg.y2);
                    let _ = writeln!(
                        svg,
                        "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"#0284c7\" stroke-width=\"1.2\" opacity=\"0.85\"/>"
                    );
                }
            }
        }

        for b in &project.boundaries {
            let (x1, y1) = map_s(b.x1_m, b.y1_m);
            let (x2, y2) = map_s(b.x2_m, b.y2_m);
            let col = match b.kind {
                aquifer_math::pumping::LinearBoundaryKind::BarrierNoFlow => "#dc2626",
                aquifer_math::pumping::LinearBoundaryKind::RechargeConstantHead => "#06b6d4",
            };
            let _ = writeln!(
                svg,
                "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" stroke=\"{col}\" stroke-width=\"2.5\"/>"
            );
        }

        for w in &project.wells {
            let (wx, wy) = map_s(w.x_m, w.y_m);
            let col = if matches!(w.role, aquifer_core::project::WellRole::Pumping) {
                "#dc2626"
            } else {
                "#1d4ed8"
            };
            let wname = xml_escape(&w.name);
            let _ = writeln!(
                svg,
                "<circle cx=\"{wx:.1}\" cy=\"{wy:.1}\" r=\"4.5\" fill=\"{col}\" stroke=\"#0f172a\" stroke-width=\"1\"/>"
            );
            let _ = writeln!(
                svg,
                "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#0f172a\" font-size=\"10.5\">{wname}</text>",
                wx + 7.0,
                wy + 3.0
            );
        }
    } else if let Some(st) = project.slug_tests.first() {
        let _ = writeln!(
            svg,
            "<text x=\"{px}\" y=\"{}\" fill=\"#0f172a\" font-size=\"12\" font-weight=\"bold\">Slug Response H(t)/H0 — {}</text>",
            py - 8.0,
            xml_escape(&st.name)
        );
        let ratios = st.normalized_ratios();
        let t_max = ratios.iter().map(|p| p.0).fold(1.0_f64, f64::max).max(1.0);
        let y_min = ratios.iter().map(|p| p.1).fold(0.0_f64, f64::min).min(0.0);
        let y_max = ratios.iter().map(|p| p.1).fold(1.0_f64, f64::max).max(1.0);
        let y_span = (y_max - y_min).max(0.1);
        let map_sx = |t: f64| px + (t / t_max).clamp(0.0, 1.0) * pw;
        let map_sy = |r: f64| py + ph - ((r - y_min) / y_span).clamp(0.0, 1.0) * ph;
        for &(t, r) in &ratios {
            let _ = writeln!(
                svg,
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"3\" fill=\"#2563eb\"/>",
                map_sx(t),
                map_sy(r)
            );
        }
        if let Some(sa) = st.analyses.first()
            && let Some(w) = project.wells.iter().find(|w| w.id == st.well_id)
        {
            let mut pts_attr = String::new();
            for i in 0..=60 {
                let t = (i as f64 / 60.0) * t_max;
                let _ = write!(
                    pts_attr,
                    "{:.1},{:.1} ",
                    map_sx(t),
                    map_sy(st.predict_ratio(sa, w, t))
                );
            }
            let _ = writeln!(
                svg,
                "<polyline fill=\"none\" stroke=\"#dc2626\" stroke-width=\"2\" points=\"{pts_attr}\"/>"
            );
        }
    } else if let Some(lt) = project.lugeon_tests.first() {
        let _ = writeln!(
            svg,
            "<text x=\"{px}\" y=\"{}\" fill=\"#0f172a\" font-size=\"12\" font-weight=\"bold\">Lugeon P-Q Stage Curve — {}</text>",
            py - 8.0,
            xml_escape(&lt.name)
        );
        if let Some(res) = &lt.result {
            let p_max = res
                .stages
                .iter()
                .map(|s| s.effective_pressure_mpa)
                .fold(1.0_f64, f64::max)
                .max(0.2);
            let q_max = res
                .stages
                .iter()
                .map(|s| s.flow_rate_l_per_min)
                .fold(1.0_f64, f64::max)
                .max(1.0);
            let mut pts_attr = String::new();
            for s in &res.stages {
                let cx = px + (s.effective_pressure_mpa / (p_max * 1.1)) * pw;
                let cy = py + ph - (s.flow_rate_l_per_min / (q_max * 1.15)) * ph;
                let _ = writeln!(
                    svg,
                    "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"4\" fill=\"#16a34a\"/>"
                );
                let _ = write!(pts_attr, "{cx:.1},{cy:.1} ");
            }
            let _ = writeln!(
                svg,
                "<polyline fill=\"none\" stroke=\"#16a34a\" stroke-width=\"2\" points=\"{pts_attr}\"/>"
            );
        }
    }

    let _ = writeln!(svg, "</svg>");
    svg
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Generate a standalone SVG forecast hydrograph card for the persisted forecast scenarios
/// (one panel per scenario, up to two shown side by side). Returns `None` when the project
/// has no forecast scenario.
pub fn generate_forecast_svg(project: &AquiferProject) -> Option<String> {
    if project.predictions.is_empty() {
        return None;
    }
    let u = &project.units;
    let shown = project.predictions.len().min(2);
    let panel_w = 440.0_f64;
    let panel_h = 360.0_f64;
    let gap = 20.0_f64;
    let width = 20.0 + panel_w * (shown as f64) + gap * (shown.saturating_sub(1) as f64) + 20.0;
    let height = 38.0 + panel_h + 16.0;
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\" style=\"font-family:system-ui,-apple-system,sans-serif;background:#ffffff;\">"
    );
    let _ = writeln!(
        svg,
        "<rect x=\"0\" y=\"0\" width=\"{width:.0}\" height=\"38\" fill=\"#0f766e\"/>"
    );
    let _ = writeln!(
        svg,
        "<text x=\"18\" y=\"24\" fill=\"#ffffff\" font-size=\"15\" font-weight=\"bold\">Forward Drawdown Forecast Hydrographs</text>"
    );
    let palette = ["#2563eb", "#dc2626", "#16a34a", "#9333ea", "#d97706", "#0891b2"];
    for (pi, pred) in project.predictions.iter().take(shown).enumerate() {
        let ox = 20.0 + (pi as f64) * (panel_w + gap);
        let oy = 50.0;
        let title = xml_escape(&pred.name);
        let _ = writeln!(
            svg,
            "<text x=\"{ox:.1}\" y=\"{:.1}\" fill=\"#0f172a\" font-size=\"12\" font-weight=\"bold\">{title}</text>",
            oy + 12.0
        );
        let sub = format!(
            "T = {} {} | S = {:.3e} | Horizon = {} {}",
            format_eng(u.transmissivity.from_si(pred.transmissivity_m2s)),
            u.transmissivity.symbol(),
            pred.storativity,
            format_eng(u.time.from_si(pred.horizon_s)),
            u.time.symbol()
        );
        let _ = writeln!(
            svg,
            "<text x=\"{ox:.1}\" y=\"{:.1}\" fill=\"#475569\" font-size=\"10\">{}</text>",
            oy + 26.0,
            xml_escape(&sub)
        );
        let (px, py, pw, ph) = (ox + 54.0, oy + 40.0, panel_w - 72.0, 196.0_f64);
        let _ = writeln!(
            svg,
            "<rect x=\"{px:.1}\" y=\"{py:.1}\" width=\"{pw:.1}\" height=\"{ph:.1}\" fill=\"#f8fafc\" stroke=\"#94a3b8\" stroke-width=\"1\"/>"
        );
        let mut rows: Vec<(String, f64, f64)> = Vec::new();
        for w in &project.wells {
            if matches!(w.role, WellRole::Observation | WellRole::Piezometer) {
                rows.push((w.name.clone(), w.x_m, w.y_m));
            }
        }
        for (name, x, y) in &pred.target_points {
            rows.push((name.clone(), *x, *y));
        }
        let mut series: Vec<(String, Vec<(f64, f64)>)> = Vec::new();
        for (name, x, y) in rows.iter().take(palette.len()) {
            let pts: Vec<(f64, f64)> = (0..=60)
                .map(|i| {
                    let t = pred.horizon_s * (i as f64) / 60.0;
                    let s = if i == 0 {
                        0.0
                    } else {
                        pred.drawdown_at(&project.boundaries, *x, *y, t).max(0.0)
                    };
                    (t, s)
                })
                .collect();
            series.push((name.clone(), pts));
        }
        let y_max = series
            .iter()
            .flat_map(|(_, pts)| pts.iter().map(|(_, s)| *s))
            .fold(0.01_f64, f64::max)
            * 1.12;
        for k in 0..=5 {
            let ft = (k as f64) / 5.0;
            let gx = px + ft * pw;
            let _ = writeln!(
                svg,
                "<line x1=\"{gx:.1}\" y1=\"{py:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>",
                py + ph
            );
            let _ = writeln!(
                svg,
                "<text x=\"{gx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"#475569\" font-size=\"9.5\">{}</text>",
                py + ph + 14.0,
                format_eng(u.time.from_si(pred.horizon_s * ft))
            );
        }
        for k in 0..=4 {
            let fy = (k as f64) / 4.0;
            let gy = py + ph - fy * ph;
            let _ = writeln!(
                svg,
                "<line x1=\"{px:.1}\" y1=\"{gy:.1}\" x2=\"{:.1}\" y2=\"{gy:.1}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>",
                px + pw
            );
            let _ = writeln!(
                svg,
                "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" fill=\"#475569\" font-size=\"9.5\">{}</text>",
                px - 6.0,
                gy + 3.0,
                format_eng(u.drawdown.from_si(fy * y_max))
            );
        }
        for (si, (_, pts)) in series.iter().enumerate() {
            let col = palette[si % palette.len()];
            let attr: Vec<String> = pts
                .iter()
                .map(|(t, s)| {
                    let fx = (t / pred.horizon_s.max(1e-6)).clamp(0.0, 1.0);
                    let fy = (s / y_max).clamp(0.0, 1.0);
                    format!("{:.1},{:.1}", px + fx * pw, py + ph - fy * ph)
                })
                .collect();
            let _ = writeln!(
                svg,
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{col}\" stroke-width=\"2\"/>",
                attr.join(" ")
            );
        }
        for (si, (name, _)) in series.iter().enumerate() {
            let row = si / 3;
            let col_i = si % 3;
            let lx = ox + (col_i as f64) * 146.0;
            let ly = py + ph + 34.0 + (row as f64) * 13.5;
            let col = palette[si % palette.len()];
            let _ = writeln!(
                svg,
                "<line x1=\"{lx:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{col}\" stroke-width=\"2\"/>",
                ly - 3.0,
                lx + 12.0,
                ly - 3.0
            );
            let short: String = name.chars().take(16).collect();
            let _ = writeln!(
                svg,
                "<text x=\"{:.1}\" y=\"{ly:.1}\" fill=\"#334155\" font-size=\"9.5\">{}</text>",
                lx + 16.0,
                xml_escape(&short)
            );
        }
    }
    svg.push_str("</svg>");
    Some(svg)
}

/// Generate a standalone print-ready A4 HTML engineering report matching the Tab 7 Preview 1:1.
/// Supports full CJK typography and prints cleanly via browser or headless Edge PDF print.
pub fn generate_project_html(project: &AquiferProject) -> String {
    let u = &project.units;
    let title = xml_escape(if project.metadata.name.trim().is_empty() {
        "AquiferCraft 水文地质试验工程"
    } else {
        project.metadata.name.as_str()
    });
    let site = xml_escape(if project.metadata.site_name.trim().is_empty() {
        "未填写场地"
    } else {
        project.metadata.site_name.as_str()
    });
    let pid = xml_escape(if project.metadata.project_number.trim().is_empty() {
        "—"
    } else {
        project.metadata.project_number.as_str()
    });
    let lith = xml_escape(&localize_lithology(&project.metadata.lithology, true));
    let date = xml_escape(&project.metadata.date_str);

    let sec = &project.metadata.report_sections;
    let mut wells_section = String::new();
    if sec.include_well_inventory {
        let mut wells_rows = String::new();
        for w in &project.wells {
            let _ = write!(
                wells_rows,
                "<tr><td class=\"b\">{}</td><td>{}</td><td class=\"n\">{:.1}</td><td class=\"n\">{:.1}</td><td class=\"n\">{:.3}</td><td class=\"n\">{:.3}</td><td class=\"n\">{:.1} – {:.1}</td></tr>",
                xml_escape(&w.name),
                localize_well_role(w.role, true),
                u.dimensions.from_si(w.x_m),
                u.dimensions.from_si(w.y_m),
                u.dimensions.from_si(w.casing_radius_m),
                u.dimensions.from_si(w.borehole_radius_m),
                u.dimensions.from_si(w.screen_top_depth_m),
                u.dimensions.from_si(w.screen_bottom_depth_m),
            );
        }
        if wells_rows.is_empty() {
            wells_rows.push_str("<tr><td colspan=\"7\" class=\"muted\">暂无井位数据 / No wells configured.</td></tr>");
        }
        let _ = write!(
            wells_section,
            "<h2>1. 试验井群几何结构与空间坐标台账</h2>\
            <table><thead><tr><th>井号</th><th>井别</th><th class=\"n\">X ({})</th><th class=\"n\">Y ({})</th><th class=\"n\">rc ({})</th><th class=\"n\">rw ({})</th><th class=\"n\">滤水管段 ({})</th></tr></thead><tbody>{wells_rows}</tbody></table>",
            u.dimensions, u.dimensions, u.dimensions, u.dimensions, u.dimensions
        );
    }

    let mut pump_section = String::new();
    if sec.include_pumping_results && !project.pumping_tests.is_empty() {
        let mut rows = String::new();
        for pt in &project.pumping_tests {
            let b = pt.aquifer_thickness_m.max(0.1);
            for an in &pt.analyses {
                let td = u.transmissivity.from_si(an.params.transmissivity_m2s);
                let kd = u.conductivity.from_si(an.params.transmissivity_m2s / b);
                let rmse = an
                    .last_fit
                    .as_ref()
                    .map(|f| format!("{:.4}", u.drawdown.from_si(f.rmse)))
                    .unwrap_or_else(|| "—".to_owned());
                let r2 = an
                    .last_fit
                    .as_ref()
                    .map(|f| format!("{:.4}", f.r_squared))
                    .unwrap_or_else(|| "—".to_owned());
                let _ = write!(
                    rows,
                    "<tr><td class=\"b\">{}</td><td>{}</td><td class=\"n accent\">{}</td><td class=\"n\">{}</td><td class=\"n\">{:.3e}</td><td class=\"n\">{}</td><td class=\"n ok\">{}</td></tr>",
                    xml_escape(&an.name),
                    xml_escape(localize_pumping_method(an.method, true)),
                    format_eng(td),
                    format_eng(kd),
                    an.params.storativity,
                    rmse,
                    r2
                );
            }
        }
        let fig_html = if sec.include_diagnostic_figure {
            format!("<div class=\"fig\">{}</div>", generate_project_svg(project))
        } else {
            String::new()
        };
        let _ = write!(
            pump_section,
            "<h2>2. 抽水试验解析模型参数反演与拟合优度汇总</h2>\
            <table><thead><tr><th>解析方案</th><th>理论模型</th><th class=\"n\">T ({})</th><th class=\"n\">K ({})</th><th class=\"n\">S (-)</th><th class=\"n\">RMSE ({})</th><th class=\"n\">R²</th></tr></thead><tbody>{rows}</tbody></table>\
            {fig_html}",
            u.transmissivity, u.conductivity, u.drawdown
        );
    }

    let mut sl_section = String::new();
    if sec.include_slug_lugeon && (!project.slug_tests.is_empty() || !project.lugeon_tests.is_empty()) {
        let mut rows = String::new();
        for st in &project.slug_tests {
            for sa in &st.analyses {
                let r2 = sa
                    .bouwer_rice_fit
                    .as_ref()
                    .map(|f| format!("R² = {:.4}", f.r_squared))
                    .or_else(|| sa.hvorslev_fit.as_ref().map(|f| format!("R² = {:.4}", f.r_squared)))
                    .unwrap_or_else(|| "解析解".to_owned());
                let _ = write!(
                    rows,
                    "<tr><td class=\"b\">{} / {}</td><td>{}</td><td class=\"n accent\">{}</td><td class=\"n\">S = {:.3e}</td><td>{}</td></tr>",
                    xml_escape(&st.name),
                    xml_escape(&sa.name),
                    xml_escape(localize_slug_method(sa.method, true)),
                    format_eng(u.conductivity.from_si(sa.k_ms)),
                    sa.storativity,
                    r2
                );
            }
        }
        for lt in &project.lugeon_tests {
            if let Some(res) = &lt.result {
                let _ = write!(
                    rows,
                    "<tr><td class=\"b\">{}</td><td>{:.1}–{:.1} m</td><td class=\"n accent\">{}</td><td class=\"n\">{:.2} LU</td><td>{}</td></tr>",
                    xml_escape(&lt.name),
                    lt.interval_top_m,
                    lt.interval_bottom_m,
                    format_eng(u.conductivity.from_si(res.equivalent_k_ms)),
                    res.representative_lu,
                    localize_lugeon_regime(res.flow_regime, true)
                );
            }
        }
        let _ = write!(
            sl_section,
            "<h2>3. 微水试验与钻孔压水(吕荣)试验成果汇总</h2>\
            <table><thead><tr><th>试验名称</th><th>方法 / 试验段</th><th class=\"n\">K ({})</th><th class=\"n\">特征参数 / LU</th><th>拟合优度 / 流态</th></tr></thead><tbody>{rows}</tbody></table>",
            u.conductivity
        );
    }

    let qa_warns: Option<&[String]> = project
        .pumping_tests
        .first()
        .and_then(|pt| pt.analyses.first())
        .map(|an| an.warnings.as_slice())
        .or_else(|| {
            project
                .slug_tests
                .first()
                .and_then(|st| st.analyses.first())
                .map(|sa| sa.warnings.as_slice())
        });
    let qa_box = if sec.include_qa_check && let Some(warns) = qa_warns {
        if warns.is_empty() {
            "<div class=\"qa okbox\"><div class=\"qt\">水文地质物理合理性与模型适用性校核</div><div>✓ 已通过岩性渗透系数 K、贮水系数 S、完整井穿透度及多井残差偏差校核。</div></div>".to_owned()
        } else {
            let mut items = String::new();
            for w in warns {
                let _ = write!(
                    items,
                    "<div>⚠ {}</div>",
                    xml_escape(&localize_plausibility_warning_zh(w))
                );
            }
            format!("<div class=\"qa warnbox\"><div class=\"qt\">水文地质物理合理性与模型适用性校核</div>{items}</div>")
        }
    } else {
        String::new()
    };

    let forecast_card = generate_forecast_svg(project)
        .map(|s| format!("<div class=\"fig\">{s}</div>"))
        .unwrap_or_default();
    let org_html = if project.metadata.organization.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"org\">{}</div>",
            xml_escape(project.metadata.organization.trim())
        )
    };
    let logo_html = project
        .metadata
        .logo_png_base64
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|b64| {
            format!(
                "<img class=\"logo\" src=\"data:image/png;base64,{}\" alt=\"Organization Logo\" />",
                xml_escape(b64.trim())
            )
        })
        .unwrap_or_default();
    let prep_h = if project.metadata.author.trim().is_empty() {
        "____________".to_owned()
    } else {
        xml_escape(project.metadata.author.trim())
    };
    let chk_h = if project.metadata.checked_by.trim().is_empty() {
        "____________".to_owned()
    } else {
        xml_escape(project.metadata.checked_by.trim())
    };
    let app_h = if project.metadata.approved_by.trim().is_empty() {
        "____________".to_owned()
    } else {
        xml_escape(project.metadata.approved_by.trim())
    };
    let signoff_html = if sec.include_signoff {
        format!(
            "<div style=\"margin-top:14px;background:#f6f8fb;border:1px solid #cdd6e2;padding:9px 12px\">\
            <div class=\"st\">4. 计算复核与成果签署栏</div>\
            <div style=\"display:flex;justify-content:space-between;font-size:11.5px\"><span>计算/编制: <strong>{prep_h}</strong></span><span>复核: <strong>{chk_h}</strong></span><span>审定: <strong>{app_h}</strong></span><span>日期: <strong>{date}</strong></span></div></div>"
        )
    } else {
        String::new()
    };
    let footer_html = if project.metadata.report_footer.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<div class=\"ftr\">{}</div>",
            xml_escape(project.metadata.report_footer.trim())
        )
    };

    format!(
        "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>{title}</title>\
        <style>\
        @page{{size:A4 portrait;margin:12mm}}\
        *{{box-sizing:border-box}}\
        body{{font-family:\"Segoe UI\",\"Microsoft YaHei\",system-ui,sans-serif;background:#eef2f7;color:#0f172a;margin:0;padding:20px}}\
        .sheet{{max-width:860px;margin:0 auto;background:#fff;border:1px solid #cdd6e2;border-top:3px solid #0f62fe;padding:22px 26px}}\
        .hdr{{display:flex;justify-content:space-between;align-items:flex-start;margin-bottom:10px;gap:12px}}\
        .hdr-left{{display:flex;align-items:center;gap:12px}}\
        .logo{{max-height:42px;max-width:110px;object-fit:contain}}\
        .org{{font-size:11px;font-weight:700;color:#0f62fe;letter-spacing:.3px;margin-bottom:2px}}\
        h1{{font-size:19px;margin:0 0 3px 0}}\
        .sub{{font-size:12px;color:#4b586c}}\
        .units{{font-family:Consolas,monospace;font-size:11px;color:#4b586c}}\
        .meta{{display:grid;grid-template-columns:repeat(3,1fr);gap:10px;background:#f6f8fb;border:1px solid #cdd6e2;padding:8px 12px;font-size:12px;margin-bottom:16px}}\
        .meta span{{color:#4b586c;margin-right:6px}}\
        h2{{font-size:12.5px;color:#0f62fe;margin:16px 0 6px 0;letter-spacing:.3px}}\
        table{{width:100%;border-collapse:collapse;font-size:11.5px;border:1px solid #cdd6e2}}\
        th,td{{padding:5px 8px;border-bottom:1px solid #e1e7f0;text-align:left}}\
        th{{background:#f6f8fb;font-weight:600;border-bottom:1px solid #cdd6e2}}\
        tbody tr:nth-child(even){{background:#f7f9fc}}\
        .n{{text-align:right;font-family:Consolas,monospace}}\
        .b{{font-weight:600}}\
        .accent{{color:#0f62fe}}\
        .ok{{color:#059669;font-weight:600}}\
        .muted{{color:#64748b}}\
        .fig{{margin-top:12px;border:1px solid #cdd6e2;padding:8px;background:#fff;overflow-x:auto}}\
        .qa{{margin-top:12px;padding:8px 12px;background:#f6f8fb;font-size:11.5px;line-height:1.6}}\
        .okbox{{border:1px solid #10b981}}\
        .warnbox{{border:1px solid #d97706}}\
        .qt{{font-weight:700;margin-bottom:2px}}\
        .sig{{margin-top:14px;background:#f6f8fb;border:1px solid #cdd6e2;padding:10px 12px;font-size:11.5px;display:flex;justify-content:space-between}}\
        .st{{font-weight:600;color:#4b586c;font-size:11px;margin-bottom:6px}}\
        .ftr{{margin-top:10px;font-size:10.5px;color:#64748b;text-align:center;border-top:1px solid #e1e7f0;padding-top:6px}}\
        @media print{{body{{background:#fff;padding:0}}.sheet{{border:none;border-top:3px solid #0f62fe;max-width:none;padding:8px 0}}}}\
        </style></head><body><div class=\"sheet\">\
        <div class=\"hdr\"><div class=\"hdr-left\">{logo_html}<div>{org_html}<h1>{title}</h1><div class=\"sub\">{site} · AquiferCraft 水文地质计算报告</div></div></div>\
        <div class=\"units\">单位制: {}, {}, {}, {}, {}</div></div>\
        <div class=\"meta\"><div><span>项目编号</span><strong>{pid}</strong></div><div><span>主要含水层岩性</span><strong>{lith}</strong></div><div><span>日期</span><strong>{date}</strong></div></div>\
        {wells_section}\
        {pump_section}{sl_section}{forecast_card}{qa_box}\
        {signoff_html}\
        {footer_html}\
        </div></body></html>",
        u.dimensions, u.time, u.discharge, u.transmissivity, u.conductivity
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_generator_outputs_valid_pdf_header_and_eof() {
        let mut proj = AquiferProject::default();
        proj.metadata.name = "某水源地承压含水层多孔抽水试验".to_owned();
        proj.metadata.site_name = "北谷试验井群场地".to_owned();
        let bytes = generate_project_pdf_lang(&proj, true);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let tail = String::from_utf8_lossy(&bytes[bytes.len().saturating_sub(32)..]);
        assert!(tail.contains("%%EOF"));
        if PdfDocument::has_cjk_font() {
            assert!(
                bytes.windows(14).any(|w| w == b"/CIDFontType2 "),
                "expected embedded subsetted TrueType CIDFontType2 in pure-Rust PDF"
            );
            assert!(
                bytes.windows(10).any(|w| w == b"/ToUnicode"),
                "expected /ToUnicode CMap in pure-Rust PDF"
            );
            assert!(
                bytes.len() > 8_000 && bytes.len() < 450_000,
                "subsetted CJK PDF size should stay compact, got {} bytes",
                bytes.len()
            );
        }
        let svg = generate_project_svg(&proj);
        assert!(svg.starts_with("<svg") && svg.contains("</svg>"));
    }

    #[test]
    fn custom_report_template_logo_org_signoff_and_footer_render_across_formats() {
        use aquifer_core::project::encode_base64;
        let mut proj = AquiferProject::default();
        proj.metadata.name = "某设计院定制报告测试".to_owned();
        proj.metadata.organization = "华东水文地质勘察设计院".to_owned();
        proj.metadata.author = "张工".to_owned();
        proj.metadata.checked_by = "李高工".to_owned();
        proj.metadata.approved_by = "王总工".to_owned();
        proj.metadata.report_footer = "内部技术成果 · 未经许可不得翻印".to_owned();

        // Generate a tiny valid 4x4 cobalt PNG in memory
        let mut png_bytes = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([15, 98, 254, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
            .expect("encode png");
        proj.metadata.logo_png_base64 = Some(encode_base64(&png_bytes));

        let pdf = generate_project_pdf_lang(&proj, true);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(
            pdf.windows(14).any(|w| w == b"/Subtype /Image")
                || pdf.windows(15).any(|w| w == b"/Subtype /Image"),
            "expected embedded PNG XObject in PDF"
        );
        assert!(
            pdf.windows(7).any(|w| w == b"/ImLogo"),
            "expected /ImLogo resource reference in PDF"
        );

        let html = generate_project_html(&proj);
        assert!(html.contains("华东水文地质勘察设计院"));
        assert!(html.contains("data:image/png;base64,"));
        assert!(html.contains("张工"));
        assert!(html.contains("李高工"));
        assert!(html.contains("王总工"));
        assert!(html.contains("内部技术成果 · 未经许可不得翻印"));

        let md = generate_project_markdown(&proj);
        assert!(md.contains("华东水文地质勘察设计院"));
        assert!(md.contains("张工"));
        assert!(md.contains("李高工"));
        assert!(md.contains("王总工"));
        assert!(md.contains("内部技术成果 · 未经许可不得翻印"));
    }

    #[test]
    fn reports_localize_enums_and_support_slug_only_qa_box() {
        use aquifer_core::project::{
            PumpingParameters, PumpingTestData, SlugAnalysis, Well,
        };
        use aquifer_math::lugeon::LugeonStageInput;

        let mut proj = AquiferProject::default();
        proj.metadata.name = "综合水文地质报告本地化校验".to_owned();
        proj.metadata.lithology = "Medium Sand".to_owned();
        proj.wells = vec![
            Well {
                id: "pw1".into(),
                name: "PW-1".into(),
                role: WellRole::Pumping,
                x_m: 0.0,
                y_m: 0.0,
                ground_elevation_m: 50.0,
                casing_radius_m: 0.15,
                borehole_radius_m: 0.20,
                screen_top_depth_m: 15.0,
                screen_bottom_depth_m: 35.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 15.0,
                aquifer_thickness_m: 20.0,
            },
            Well {
                id: "ob1".into(),
                name: "OB-1".into(),
                role: WellRole::Observation,
                x_m: 30.0,
                y_m: 0.0,
                ground_elevation_m: 50.0,
                casing_radius_m: 0.05,
                borehole_radius_m: 0.08,
                screen_top_depth_m: 15.0,
                screen_bottom_depth_m: 35.0,
                static_water_depth_m: 5.0,
                aquifer_top_depth_m: 15.0,
                aquifer_thickness_m: 20.0,
            },
        ];
        proj.pumping_tests.push(PumpingTestData {
            id: "pt1".into(),
            name: "Leaky Test".into(),
            pumping_well_id: "pw1".into(),
            extra_pumping_wells: Vec::new(),
            aquifer_kind: AquiferKind::LeakyConfined,
            aquifer_thickness_m: 20.0,
            pumping_duration_s: 3600.0,
            discharge_schedule: Vec::new(),
            series: Vec::new(),
            analyses: vec![PumpingAnalysis {
                id: "an1".into(),
                name: "HJ".into(),
                method: PumpingMethod::HantushJacobLeaky,
                target_well_ids: vec!["ob1".into()],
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
        let mut lt = LugeonTestData {
            id: "lt1".into(),
            name: "Packer 1".into(),
            borehole_id: "pw1".into(),
            interval_top_m: 20.0,
            interval_bottom_m: 25.0,
            stages: vec![
                LugeonStageInput { stage_index: 1, gauge_pressure_pa: 0.25e6, water_column_head_m: 5.0, friction_loss_pa: 0.0, flow_rate_m3s: 10.0 / 60_000.0 },
                LugeonStageInput { stage_index: 2, gauge_pressure_pa: 0.50e6, water_column_head_m: 5.0, friction_loss_pa: 0.0, flow_rate_m3s: 20.0 / 60_000.0 },
                LugeonStageInput { stage_index: 3, gauge_pressure_pa: 1.00e6, water_column_head_m: 5.0, friction_loss_pa: 0.0, flow_rate_m3s: 80.0 / 60_000.0 },
                LugeonStageInput { stage_index: 4, gauge_pressure_pa: 0.50e6, water_column_head_m: 5.0, friction_loss_pa: 0.0, flow_rate_m3s: 21.0 / 60_000.0 },
                LugeonStageInput { stage_index: 5, gauge_pressure_pa: 0.25e6, water_column_head_m: 5.0, friction_loss_pa: 0.0, flow_rate_m3s: 11.0 / 60_000.0 },
            ],
            result: None,
        };
        lt.evaluate();
        proj.lugeon_tests.push(lt);

        let md = generate_project_markdown(&proj);
        assert!(!md.contains("| Pumping |"));
        assert!(!md.contains("`LeakyConfined`"));
        assert!(!md.contains("`Dilation`"));
        assert!(md.contains("抽水井"));
        assert!(md.contains("观测井"));
        assert!(md.contains("越流承压含水层"));
        assert!(md.contains("扩张流 (Dilation)"));

        let html = generate_project_html(&proj);
        assert!(!html.contains("<td>Observation</td>"));
        assert!(!html.contains("<td>Dilation</td>"));
        assert!(html.contains("抽水井"));
        assert!(html.contains("观测井"));
        assert!(html.contains("扩张流 (Dilation)"));

        // Slug-only project: omit empty pumping section header in Markdown, show QA box in HTML/PDF
        let mut slug_proj = AquiferProject::default();
        slug_proj.metadata.name = "微水单独报告校验".to_owned();
        slug_proj.slug_tests.push(SlugTestData {
            id: "st1".into(),
            name: "Slug 1".into(),
            well_id: "w1".into(),
            slug_volume_m3: 0.006,
            static_water_depth_m: 3.0,
            initial_displacement_y0_m: 0.8,
            aquifer_thickness_m: 15.0,
            measurements: Vec::new(),
            analyses: vec![SlugAnalysis {
                id: "sa1".into(),
                name: "BR".into(),
                method: SlugMethod::BouwerRice,
                hvorslev_geom: aquifer_math::slug::HvorslevIntakeGeometry::OpenEndFlushCasing,
                k_ms: 1e-5,
                storativity: 1e-4,
                kz_over_kr: 1.0,
                skin: 0.0,
                gamma_per_s: 0.0,
                omega_rad_s: 0.0,
                hvorslev_fit: None,
                bouwer_rice_fit: None,
                vdk_result: None,
                quality_report: None,
                fit_summary: None,
                warnings: vec!["Screen length is below 0.03 m (0.1 ft) minimum threshold.".to_owned()],
                window_t_min_s: None,
                window_t_max_s: None,
                excluded_indices: Vec::new(),
            }],
        });

        let smd = generate_project_markdown(&slug_proj);
        assert!(!smd.contains("## 2. 抽水试验解析成果"));
        assert!(smd.contains("滤水管长度低于最小阈值 0.03 m"));

        let shtml = generate_project_html(&slug_proj);
        assert!(shtml.contains("水文地质物理合理性与模型适用性校核"));
        assert!(shtml.contains("滤水管长度低于最小阈值 0.03 m"));

        let spdf = generate_project_pdf_lang(&slug_proj, true);
        assert!(spdf.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn report_sections_toggles_control_pdf_html_and_markdown() {
        let mut proj = AquiferProject::default();
        proj.metadata.name = "章节开关测试".to_owned();
        proj.metadata.report_sections.include_well_inventory = false;
        proj.metadata.report_sections.include_qa_check = false;
        proj.metadata.report_sections.include_signoff = false;

        let md = generate_project_markdown(&proj);
        assert!(!md.contains("## 1. 试验井基本信息"));
        assert!(!md.contains("计算/编制 (Prepared)"));

        let html = generate_project_html(&proj);
        assert!(!html.contains("<h2>1. 试验井群几何结构与空间坐标台账</h2>"));
        assert!(!html.contains("4. 计算复核与成果签署栏"));

        let pdf = generate_project_pdf_lang(&proj, true);
        assert!(pdf.starts_with(b"%PDF-1.4"));
    }
}
