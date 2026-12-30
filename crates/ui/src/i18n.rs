#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

impl Lang {
    pub fn detect() -> Self {
        let loc = sys_locale::get_locale().unwrap_or_default();
        if loc.to_lowercase().starts_with("zh") {
            Self::Zh
        } else {
            Self::En
        }
    }
}

pub fn tr(lang: Lang, en: &'static str, zh: &'static str) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Zh => zh,
    }
}

pub fn pumping_method_label(
    m: aquifer_core::project::PumpingMethod,
    lang: Lang,
) -> &'static str {
    use aquifer_core::project::PumpingMethod;
    if lang == Lang::En {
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

pub fn slug_method_label(m: aquifer_core::project::SlugMethod, lang: Lang) -> &'static str {
    use aquifer_core::project::SlugMethod;
    if lang == Lang::En {
        return m.label();
    }
    match m {
        SlugMethod::Hvorslev => "Hvorslev (1951) 承压微水法",
        SlugMethod::BouwerRice => "Bouwer-Rice (1976) 潜水微水法",
        SlugMethod::CooperBredehoeftPapadopulos => "CBP 低渗承压微水配线",
        SlugMethod::KgsPartialPenetration => "KGS 非完整井三维微水法",
        SlugMethod::VanDerKampOscillatory => "Van der Kamp 高渗振荡微水法",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerSeverity {
    Info,
    Warning,
    Error,
}

pub fn classify_banner_severity(msg: &str) -> BannerSeverity {
    let lower = msg.to_lowercase();
    if lower.contains("error")
        || lower.contains("failed")
        || lower.contains("out of range")
        || lower.contains("cannot ")
        || lower.contains("invalid ")
        || lower.contains("already exists")
        || lower.contains("no valid")
        || msg.contains("失败")
        || msg.contains("错误")
        || msg.contains("越界")
        || msg.contains("无效")
    {
        BannerSeverity::Error
    } else if lower.contains("already open")
        || lower.contains("no active")
        || lower.contains("nothing to")
        || lower.contains("unsupported")
        || msg.contains("处于打开状态")
        || msg.contains("无活动")
        || msg.contains("无可")
        || msg.contains("不支持")
    {
        BannerSeverity::Warning
    } else {
        BannerSeverity::Info
    }
}

pub fn localize_status_message(msg: &str, lang: Lang) -> String {
    if lang == Lang::En || msg.trim().is_empty() {
        return msg.to_owned();
    }
    let exact = match msg {
        "Created blank project" => Some("已新建空白工程"),
        "Undid last change" => Some("已撤销上一步操作"),
        "Redid change" => Some("已重做操作"),
        "Loaded project from JSON" => Some("已从工程文件加载"),
        "Updated project metadata" => Some("已更新工程基本信息"),
        "Updated unit configuration" => Some("已更新单位系统设置"),
        "Updated well" => Some("已更新水井参数"),
        "Removed boundary" => Some("已删除边界条件"),
        "Updated model parameters" => Some("已更新模型参数"),
        "Added & fitted pumping analysis" => Some("已新增并拟合抽水解析"),
        "Updated target observation wells" => Some("已更新参与拟合观测井"),
        "Updated measurement mode & static water level" => Some("已更新水位测量模式与静水位"),
        "Auto-fit completed" => Some("自动拟合完成"),
        "Evaluated model" => Some("已完成模型评估"),
        "Updated barometric compensation" => Some("已更新气压补偿设置"),
        "Updated baseline trend correction" => Some("已更新区域水位趋势校正"),
        "Evaluated slug analysis" => Some("已完成微水试验拟合计算"),
        "Added slug analysis" => Some("已新增微水对比解析"),
        "Evaluated Lugeon packer test" => Some("已完成压水吕荣试验计算"),
        "Recomputed slug & Lugeon models" => Some("已完成微水拟合与压水吕荣重算"),
        "Added discharge step" => Some("已添加流量阶梯"),
        "Reset discharge to constant rate" => Some("已重置为单阶梯恒定流量"),
        "Reset report template to default" => Some("已重置报告模板为默认设置"),
        "Created pumping test" => Some("已新建抽水试验"),
        "Created blank pumping test (ready for field data)" => {
            Some("已新建空白抽水试验（可直接录入实测数据）")
        }
        "Created slug test" => Some("已新建微水试验"),
        "Created Lugeon packer test" => Some("已新建压水试验"),
        "Added well time series" => Some("已添加水井水位观测序列"),
        "Cleared forecast targets" => Some("已清空预测点位"),
        "Updated forecast horizon" => Some("已更新预测历时"),
        "Updated forecast riser pipe configuration" => Some("已更新预测方案设置"),
        "Activated all samples" => Some("已启用全部测点"),
        "Excluded all samples" => Some("已禁用全部测点"),
        "Deactivated all samples" => Some("已禁用全部测点"),
        "Cleared fit time window (using all points)" => Some("已清除拟合时间窗（使用全部测点）"),
        "Cannot remove the only remaining slug analysis" => Some("至少保留一个微水解析方法"),
        "Series already exists for well" => Some("该水井已存在水位观测序列"),
        "Pumping test index out of range" => Some("抽水试验索引越界"),
        "Slug test index out of range" => Some("微水试验索引越界"),
        "Lugeon test index out of range" => Some("压水试验索引越界"),
        "Series index out of range" => Some("观测序列索引越界"),
        "Forecast scenario index out of range" => Some("预测方案索引越界"),
        "Invalid pumping test name or index" => Some("抽水试验名称或索引无效"),
        "Invalid test/analysis index" => Some("试验或解析索引无效"),
        "Barometric estimation requires synchronous pressure records" => {
            Some("气压效率估算需要同步气压记录")
        }
        "Insufficient baseline points for trend regression" => {
            Some("基线测点不足，无法进行趋势回归")
        }
        "File dialog opened..." => Some("已打开系统文件对话框..."),
        _ => None,
    };
    if let Some(zh) = exact {
        return zh.to_owned();
    }

    if let Some(rest) = msg.strip_prefix("Loaded sample: ") {
        return format!("已加载内置示例: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Added well ") {
        return format!("已添加水井 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed well ") {
        return format!("已删除水井 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Added boundary ") {
        return format!("已添加边界 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed analysis ") {
        return format!("已删除解析 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed pumping test ") {
        return format!("已删除抽水试验 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Renamed pumping test to ") {
        return format!("已重命名抽水试验为 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed slug test ") {
        return format!("已删除微水试验 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed slug analysis ") {
        return format!("已删除微水解析 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed Lugeon test ") {
        return format!("已删除压水试验 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Added forecast target ") {
        return format!("已添加预测点 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed forecast target ") {
        return format!("已删除预测点 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Renamed forecast target to ") {
        return format!("已重命名预测点为 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Moved forecast target ") {
        return format!("已移动预测点 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Added forecast scheme ") {
        return format!("已添加预测方案 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Removed forecast scheme ") {
        return format!("已删除预测方案 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Selected forecast scheme ") {
        return format!("已切换预测方案 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Renamed forecast scheme to ") {
        return format!("已重命名预测方案为 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Estimated BE = ") {
        return format!("已估算气压效率 BE = {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Baseline trend slope = ") {
        return format!("基线趋势斜率 = {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Toggled sample #") {
        return format!("已切换测点 #{rest}");
    }
    if let Some(rest) = msg.strip_prefix("Locked IARF fit window ") {
        return format!("已锁定无限径向流拟合窗 {}", rest.replace(" & re-fitted", " 并重新拟合"));
    }
    if let Some(rest) = msg.strip_prefix("Created ") {
        return format!("已创建 {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported PDF: ") {
        return format!("已导出 PDF 报告: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported HTML: ") {
        return format!("已导出 HTML 报告: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported Markdown: ") {
        return format!("已导出 Markdown: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported SVG: ") {
        return format!("已导出 SVG 矢量图: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported Residuals CSV: ") {
        return format!("已导出残差 CSV: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported Forecast CSV: ") {
        return format!("已导出预测 CSV: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported Discharge CSV: ") {
        return format!("已导出流量 CSV: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Exported CSV: ") {
        return format!("已导出水位 CSV: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Read error: ") {
        return format!("读取失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("File read error: ") {
        return format!("文件读取失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Save error: ") {
        return format!("保存失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Serialize error: ") {
        return format!("序列化失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("PDF export error: ") {
        return format!("PDF 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("HTML export error: ") {
        return format!("HTML 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Markdown export error: ") {
        return format!("Markdown 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("SVG export error: ") {
        return format!("SVG 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("CSV export error: ") {
        return format!("CSV 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Residuals CSV export error: ") {
        return format!("残差 CSV 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Forecast CSV export error: ") {
        return format!("预测 CSV 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Discharge CSV export error: ") {
        return format!("流量 CSV 导出失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("XLSX parse error: ") {
        return format!("XLSX 解析失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("XLSX read error: ") {
        return format!("XLSX 读取失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("DXF read error: ") {
        return format!("DXF 读取失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Import wells CSV failed: ") {
        return format!("井位 CSV 导入失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Import discharge CSV failed: ") {
        return format!("流量 CSV 导入失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Import Lugeon CSV failed: ") {
        return format!("压水 CSV 导入失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Import recovery CSV failed: ") {
        return format!("恢复水位 CSV 导入失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Import slug CSV failed: ") {
        return format!("微水 CSV 导入失败: {rest}");
    }
    if let Some(rest) = msg.strip_prefix("Batch import failed: ") {
        let rest_zh = rest
            .replace("no files provided", "未选择任何文件")
            .replace("add wells before batch CSV import", "请先添加水井后再批量导入多井 CSV")
            .replace("unmatched: ", "未匹配井号: ")
            .replace("parse error: ", "解析失败: ");
        return format!("批量导入失败: {rest_zh}");
    }
    if let Some(rest) = msg.strip_prefix("Batch imported ") {
        let rest_zh = rest
            .replace(" wells (", " 口井 (")
            .replace(" rows]", " 条记录]")
            .replace("; unmatched: ", "；未匹配: ")
            .replace("; parse error: ", "；解析失败: ");
        return format!("已批量导入 {rest_zh}");
    }
    if let Some(rest) = msg.strip_prefix("Imported ") {
        if let Some(n) = rest.strip_suffix(" wells from CSV") {
            return format!("已导入 {n} 口水井");
        }
        if let Some(n) = rest.strip_suffix(" discharge steps") {
            return format!("已导入 {n} 个流量阶段");
        }
        if let Some(n) = rest.strip_suffix(" Lugeon pressure stages") {
            return format!("已导入 {n} 个压水阶段");
        }
        if let Some(n) = rest.strip_suffix(" spreadsheet rows & re-fitted") {
            return format!("已导入 {n} 行表格数据并重新拟合");
        }
        if let Some(n) = rest.strip_suffix(" water-level readings & re-fitted") {
            return format!("已导入 {n} 条水位记录并重新拟合");
        }
        if let Some(n) = rest.strip_suffix(" recovery readings") {
            return format!("已导入 {n} 条恢复水位记录");
        }
        if let Some(n) = rest.strip_suffix(" slug readings") {
            return format!("已导入 {n} 条微水试验记录");
        }
        return format!("已导入 {rest}");
    }

    msg.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localize_status_message_translates_exact_and_prefix_patterns() {
        assert_eq!(
            localize_status_message("Created blank project", Lang::Zh),
            "已新建空白工程"
        );
        assert_eq!(
            localize_status_message("Created blank project", Lang::En),
            "Created blank project"
        );
        assert_eq!(
            localize_status_message("Added well MW-3", Lang::Zh),
            "已添加水井 MW-3"
        );
        assert_eq!(
            localize_status_message("Imported 12 discharge steps", Lang::Zh),
            "已导入 12 个流量阶段"
        );
        assert_eq!(
            localize_status_message("Exported HTML: report.html", Lang::Zh),
            "已导出 HTML 报告: report.html"
        );
        assert_eq!(
            localize_status_message("PDF export error: disk full", Lang::Zh),
            "PDF 导出失败: disk full"
        );
    }

    #[test]
    fn classify_banner_severity_detects_errors_warnings_and_info() {
        assert_eq!(classify_banner_severity("Read error: nope"), BannerSeverity::Error);
        assert_eq!(classify_banner_severity("PDF 导出失败: disk full"), BannerSeverity::Error);
        assert_eq!(classify_banner_severity("已有文件对话框处于打开状态"), BannerSeverity::Warning);
        assert_eq!(classify_banner_severity("File dialog already open"), BannerSeverity::Warning);
        assert_eq!(classify_banner_severity("已导出 HTML 报告: ok.html"), BannerSeverity::Info);
    }
}
