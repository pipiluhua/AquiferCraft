# AquiferCraft 全流程用户功能测试计划与用例（v24）

> 测试视角：水文地质工程师真实桌面端从零开始操作。
> 目标：覆盖空白启动、井位与边界、DXF/CSV/XLSX 导入、多类型抽水试验、水位预处理、解析拟合、微水试验（5 法）、压水试验（5 阶段）、场地平面 GIS 与远期预测、单位换算、撤销重做、工程持久化、纯 Rust PDF/HTML/MD/SVG/CSV 导出、异常处理与 UI 布局稳定性。

## 一、测试数据集（`tests/fixtures/`）

| 文件 | 用途 | 关键特征 |
| :--- | :--- | :--- |
| `wells_field.csv` | 井位表导入 | 4 口井（抽水井 `PW-Field`、观测井 `MW-N`/`MW-E`、压水钻孔 `BH-Pack`） |
| `discharge_steps.csv` | 流量阶梯导入 | 4 阶梯（`400 → 800 → 1200 → 1600 m³/d`） |
| `water_levels_depth.csv` | 水位埋深序列导入 | 含 `-60..-10 min` 静水位基线漂移及 `1..1440 min` Theis 抽水曲线 |
| `water_levels_drawdown.csv` | 降深序列导入 | 13 测点（`1..1440 min`，对应 `T≈300 m²/d, S≈2e-4`） |
| `slug_falling_head.csv` | 微水降头观测导入 | 10 测点（秒/米，`H₀=0.850 m` 指数衰减） |
| `lugeon_5stage.csv` | 压水 5 阶段导入 | `0.3→0.6→1.0→0.6→0.3 MPa` 扩张流回滞环 |
| `site_survey.dxf` | CAD 平面图导入 | 含 2 个 `POINT` 井位点与 1 条 `LINE` 隔水断层线 |
| `corrupted_input.csv` | 异常/脏数据容错 | 纯文本非数值垃圾行，用于验证诚实报错且不崩溃 |
| *(集成测试内存构造)* `field_workbook.xlsx` | OOXML 工作簿导入 | 标准 `xl/sharedStrings.xml` + `xl/worksheets/sheet1.xml` |

## 二、测试用例矩阵（TC-01 ~ TC-32）

| 编号 | 模块 | 操作步骤（用户视角） | 预期结果 | 自动化映射 |
| :--- | :--- | :--- | :--- | :--- |
| TC-01 | 启动状态 | 首次启动 `AquiferCraft` | 进入「工程与井群」页签；0 口井、0 项试验、`active_sample = None`、`is_dirty = false` | `tc01_blank_launch_and_unsaved_guard` |
| TC-02 | 未保存拦截 | 修改工程名称后点击「新建」或切换示例 | 弹出未保存确认弹窗（不直接覆盖当前工程）；保存或确认放弃后才重置 | `tc01_blank_launch_and_unsaved_guard` |
| TC-03 | 示例加载 | 从空白页 4×2 卡片加载任意示例 | 切换至对应模块，`is_dirty = false`，井位/试验/报告均正确呈现 | `tc01` / `tc07` |
| TC-04 | 井位 CSV 导入 | 导入 `wells_field.csv` | 新增 4 口井（类型、坐标、标高、静水位、滤水管深度精确解析） | `tc02` / `fixtures_io` |
| TC-05 | DXF 导入 | 导入 `site_survey.dxf`（重复导入两次） | 首次导入 2 口观测井（`DXF-1`/`DXF-2`）和 1 条隔水边界；二次导入自动去重点位不重复添加 | `tc02` / `fixtures_io` |
| TC-06 | 新建空白抽水试验 | 从空白工程创建「空白承压抽水试验」 | 新试验测点为 0（不注入任何假数据），可正常录入或导入实测数据 | `tc02` |
| TC-07 | 流量阶梯导入 | 导入 `discharge_steps.csv` | 4 个阶梯按时间升序排列，单位换算为 SI `m³/s` 正确 | `tc02` / `fixtures_io` |
| TC-08 | 水位埋深导入 | 导入 `water_levels_depth.csv`（模式：`DepthToWater`，静水位 `6.0 m`） | 正确区分基线期与抽水期，预处理后降深与实测一致 | `tc02` |
| TC-09 | 水位降深导入 | 导入 `water_levels_drawdown.csv` | 13 个有效降深测点进入抽水序列 | `tc02` |
| TC-10 | 气压/趋势补偿 | 估计基线趋势并开关补偿 | 趋势斜率可计算；开关即时重算校正后降深 | `tc02` |
| TC-11 | 抽水自动拟合 | 对导入数据执行 `Theis` 自动拟合 | 求解收敛，给出正值 `T`、`S` 及合理拟合优度 `R²` | `tc02` |
| TC-12 | 多分析方案对比 | 同一试验下新增 `Cooper-Jacob` 方案并切换/删除 | 支持并行对比多解析模型；删除当前方案后索引安全不越界 | `tc02` |
| TC-13 | 测点剔除/恢复 | 切换某观测点 `is_active` 开关并重算 | 被剔除点不参与拟合，残差 CSV 反映激活状态 | `tc02` |
| TC-14 | 多类型抽水创建 | 逐一创建全部 6 类抽水预设模板并重命名 | 每类均成功创建且含各自专属含水层/流量/方法配置 | `tc03` |
| TC-15 | 抽水试验全删 | 将所有抽水试验逐个删除至 0 | 允许删空最后一个抽水试验，无越界 panic，界面回退至空状态引导页 | `tc03` |
| TC-16 | 微水 5 种方法 | 逐一创建 `Hvorslev`/`BouwerRice`/`Cbp`/`Kgs`/`VanDerKamp` 试验 | 5 种方法均可新建并拟合给出有限正值 `K` | `tc04` |
| TC-17 | 微水 CSV 导入 | 导入 `slug_falling_head.csv`（秒→当前单位自动换算） | 10 测点正确换算入库，`EvaluateSlugAnalysis` 收敛 | `tc04` |
| TC-18 | 微水对比方案与删除 | 新增对比分析方案、删除单个分析与删除整个微水试验 | 状态一致、索引安全不越界 | `tc04` |
| TC-19 | 压水 5 阶段导入 | 新建压水试验并导入 `lugeon_5stage.csv` | 5 个阶段入库，`LU` 为正值，正确识别 Houlsby 流态 | `tc04` / `fixtures_io` |
| TC-20 | XLSX 导入 | 读取标准 `.xlsx` 工作簿（共享字符串 + 数值） | 按表格内容成功解析出工作表与数据行 | `fixtures_io` |
| TC-21 | 场地平面预测与探针 | 添加、重命名、移动、删除自定义预测探针 | 探针坐标与汇总表同步更新 | `tc05` |
| TC-22 | 多预测方案快照 | 新建、切换、重命名、删除预测方案 | 方案隔离互不串扰 | `tc05` |
| TC-23 | 井设计校核与 CSV/SVG | 导出预测 CSV 与场地 SVG | 输出含探针、井位及有效 `<svg>` 标记 | `tc05` |
| TC-24 | 单位换算往返 | `Metric` → `US Customary` → `Metric`（`convert_existing = true`） | 数值与 SI 底层保持等值往返误差 `< 1e-6` | `tc02` |
| TC-25 | 撤销与重做 | 添加井后执行 `Undo`、`Redo` | 井数精确回退与恢复 | `tc02` |
| TC-26 | 工程保存与重载 | 导出 `.aqc` JSON 后清空工程再重新加载 | 井位/试验/元数据完整恢复；`active_sample = None`、`is_dirty = false` | `tc06` |
| TC-27 | 损坏工程文件容错 | 加载非法 JSON 字符串 | 返回 `ok = false` 与明确报错，不覆盖原工程 | `tc06` |
| TC-28 | 纯 Rust PDF 导出 | 中英文导出含数据工程 PDF + 空白工程 PDF | 输出 `%PDF-1.4`..`%%EOF`、无浏览器依赖、中文含子集化字体（`> 40 KB`）；空白工程导出不 panic | `tc06` |
| TC-29 | HTML/MD/SVG 报告 | 导出 HTML、Markdown、SVG | 均非空且包含工程名称/关键表格/矢量图形标记 | `tc06` |
| TC-30 | 脏 CSV 容错 | 将 `corrupted_input.csv` 分别喂给井位/流量/水位/微水/压水导入 | 全部返回 `ok = false` 且给出可读报错，不破坏已有数据 | `tc08` |
| TC-31 | 左侧导航宽度稳定性（回归） | 在 `SlugLugeon` 页签连续渲染 20 帧 egui UI | `project_navigator` 宽度始终锁定 `<= 232 pt`，绝不逐帧膨胀出现黑色竖条 | `tc07_slug_lugeon_sidebar_never_grows_or_leaves_black_gap` |
| TC-32 | CLI 与实机截图回归 | 运行 `aquifer-craft-cli.exe check` + `--dump-screenshots` | 11 项数学基准、8 套示例全通过；12 张 PNG 像素扫描无 `RGB(8,8,8)` 异常黑竖线 | Release 验证 |
| TC-33 | 微水 CSV 秒→分钟单位换算 | 工程单位为 `min` 时导入 `slug_falling_head.csv`（秒/米） | 底层 `time_s` 精确保存为 `70.0 s`（非 `4200 s`），拟合 `K` 数量级正确 | `e2e_hydrogeologist_walkthrough` |
| TC-34 | 空白工程直接导入不注入假数据 | 空白工程导入井位后直接导入流量/水位，或新增观测井序列 | 仅生成空白试验/空序列（0 假测点），绝不混入内置演示数据 | `blank_project_direct_csv_imports_never_inject_fake_data` |
| TC-35 | 井参数继承与删井清理 | 新建抽水/微水/压水试验及删井 `RemoveWell` | 正确继承 `static_water_depth_m`/`aquifer_thickness_m`/`screen_top/bottom`；删井后无悬空 `well_id` 引用 | `hydrogeologist_full_workday_from_blank_to_pdf_and_aqc` |
| TC-36 | 恢复期 CSV 粘贴分流 | 在「水位预处理」切换到「停泵恢复期」后粘贴导入 | 调用 `ImportRecoveryCsv`，不覆盖抽水期 `drawdown_series` | UI 面板分流 + `hydrogeologist_full_workday_from_blank_to_pdf_and_aqc` |
| TC-37 | 压水静水柱高与逐级管损编辑 | 修改压水试验 `H_w` 与单阶段 `P_loss` 后重算 | 有效压力 `P_eff` 与 `LU` 立即随参数更新，7 列表格无裁切 | `hydrogeologist_full_workday_from_blank_to_pdf_and_aqc` + v27 截图 |
| TC-38 | 场地汇总表 3 位小数一致性 | 查看「场地平面 GIS」汇总表与井设计校核表 | `PW-South` 等井与探针终期降深统一显示 `{:.3}`（如 `3.040`） | v27 截图 |
