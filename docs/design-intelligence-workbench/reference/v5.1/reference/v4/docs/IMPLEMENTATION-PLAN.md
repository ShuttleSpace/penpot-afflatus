# IMPLEMENTATION PLAN — Rust-first 垂直交付路线

## 0. 执行原则

- Workbench 是唯一用户产品；按完整用户价值交付，不先做完三个“子系统”再拼接。
- Rust 是 UI、Engine、API、MCP、CLI 的核心实现语言。
- 第一阶段验证 GPUI/gpuikit 和 Rust Engine 基础；不以 UI Spike 未通过为由耦合或重写 Domain。
- 先打通小而真实的闭环，再增强 OCR、Vision、Embedding 和视频能力。
- 不做通用爬虫；第三方来源必须逐项通过 Source Policy。

## 1. Phase 0 — Rust Foundation + UI/Engine Spike

### A. Desktop Spike
1. 创建 Rust Cargo Workspace 与锁定 toolchain。
2. 创建最小 GPUI + gpuikit 应用。
3. 实现 Sidebar、Split View、Tabs、Dialog、Toast。
4. 实现 1,000 张缩略图虚拟图库、过滤、选择和键盘导航。
5. 实现图片 Inspector、缩放/平移、双图对照和文件拖拽。
6. 完成 macOS 打包；Windows/Linux 至少跑构建 CI 并记录问题。

### B. Engine Spike
1. Rust Engine Application + Axum `/health`、版本协商和启动认证。
2. SQLite + SQLx migration，确认 FTS5、WAL、备份/恢复。
3. 图片导入、MIME/尺寸校验、SHA-256、缩略图和 Asset Store。
4. Tokio Job Runner：进度、取消、失败重试、幂等与恢复。
5. GPUI 调用 Engine API；SSE 事件重连。
6. `rmcp` 实现一个 Engine MCP 测试工具，并由目标 Agent Host 实际调用。

### Go / No-Go
按 `TECH-STACK-DECISION.md` 的 Prototype Gate 验收。若 gpuikit 不达标，替换 UI 方案；Engine Domain / API / Schema 不受影响。

## 2. Phase 1 — Workbench + Import + Core Library

1. Projects Home 和 Project CRUD。
2. Reference Library Grid/List、详情、过滤、标签和收藏。
3. Import Center：拖拽、目录、ZIP、JSON Bundle。
4. 来源授权检查、路径安全、哈希去重、缩略图。
5. SQLite Core Schema、Asset Store、备份和恢复。
6. Import Job 状态、进度、取消和失败重试。

**验收：** 不连接 Agent/Penpot，也能导入、管理、搜索基础元数据并在重启后恢复。

## 3. Phase 2 — Screenshot Analysis + Search

1. 图片元数据、色彩统计、感知哈希和缩略图。
2. OCR Provider Port；使用中文/英文/日文样本比较 `ocr_rs`、`ocrs` 或其他可用后端。
3. AnalysisTask、Observation、confidence、model_version、provenance。
4. 人工复核界面；Machine Observation 与 Human Verified 分离。
5. FTS5、标签、页面类型和许可过滤。
6. 可选视觉模型 Provider；不绑定模型或云端付费 API。

**验收：** 用户可查看/修订识别结果，搜索 OCR、标签和页面信息；重新分析不覆盖人工确认。

## 4. Phase 3 — Learning Dataset Bootstrap + Research Workspace + Agent Kit

1. 建立 20–50 个合规、可持久化的初始测试资产；优先自制、合成或逐项审核开放许可素材。
2. 增加 `LEARNING-DATA-BOOTSTRAP.md` 的 manifest/rights/lineage 流程。
3. 建立 Research Board、Reference Lock、Design Decisions。
4. `rmcp` Engine MCP：search、get_screen_metadata、get_asset（仅允许资产）、create_research_run、save_decision 等工具。
5. Skills：design-intake、research、reference-analysis、style-analysis、design-direction、anti-ai-design。
6. Context Builder 与 workflow checkpoints。
7. 外部竞品库仅做按任务即时查询；在无保存许可时不保存截图、OCR、Embedding、分析派生物。

**验收：** 输入 Brief，Agent 返回本地可索引的真实授权参考、证据、比较、反例和设计方向；外部即时参考与本地知识库清楚分开。

## 5. Phase 4 — Penpot Inspect + Authoring

1. `rmcp` Client 连接 Penpot 官方 MCP，探测能力和 Session。
2. 只读 Inspect：文件、Page、Node、组件、Token、预览。
3. Design Mapping 和文件链接。
4. Typed ChangeSet、风险摘要、审批、幂等和审计。
5. 创建页面、基础元素、文本、图片、样式和组件（以官方能力为准）。
6. Apply 后读回 Verify。

**验收：** Agent 能把 Research/Direction 转成 Penpot 可编辑页面，所有写入可审计和验证。

## 6. Phase 5 — Review Loop + Handoff

1. Review Issue 与 Page/Node Anchor。
2. 人工反馈转修改任务。
3. 小批量 ChangeSet、前后预览、验证和撤销策略。
4. Design QA Checklist。
5. Handoff 导出 Brief、Reference Lock、Direction、Tokens、Components、Screen Specs、Interactions、Motion、Evidence Manifest。
6. 新 Agent 会话读取 Handoff 并开始实现。

**验收：** 完成需求 → Research → Penpot → 人工点评 → Agent 修改 → Handoff。

## 7. Phase 6 — Advanced Intelligence（后续）

- 图像 Embedding 和布局相似度检索。
- 视频切帧、Flow 与 Motion 分析。
- 经许可的 Source Connectors。
- 本地视觉模型和硬件加速。
- 个人设计偏好和跨项目模式记忆。
- 可选 Web Client（复用 Rust API，不复制业务逻辑）。

## 8. 依赖关系

```mermaid
flowchart TD
  S[Phase 0: Rust + GPUI Spike] --> I[Phase 1: Workbench + Import]
  I --> V[Phase 2: Screenshot Analysis + FTS]
  V --> R[Phase 3: Learning Pack + Research + rmcp]
  R --> P[Phase 4: Penpot Inspect + Author]
  P --> H[Phase 5: Review + Handoff]
  H --> X[Phase 6: Advanced Vision / Flow / Motion]
```

## 9. MVP 端到端 Demo

- 创建一个健康管理 App 项目。
- 导入 20–50 个自有/合成/许可允许持久化的测试资产。
- 系统校验来源、生成缩略图、元数据和 OCR Observation。
- Workbench 浏览和搜索；人工修正 OCR/页面类型。
- Agent 通过 Rust MCP 检索本地知识并形成 Evidence-based Research Board。
- 外部竞品库仅作为 task-scoped live references，不落地未经许可的图像/派生数据。
- 连接 Penpot Sandbox，Inspect 并创建 Dashboard 页面及组件。
- 用户提出 Review Issue；Agent 修改并 Verify。
- 导出 Handoff，交给新 Coding Agent 会话。

## 10. 总体验收

- 从干净环境可按 README 构建、启动、测试和打包；核心无需 Bun/Node Runtime。
- Engine 无 Agent/Penpot 依赖可独立运行；Workbench 无 Agent/Penpot 也能导入和搜索。
- UI / CLI / MCP 使用同一套 Application Use Cases。
- SQLite 只有 Engine Service 一个写者。
- Penpot 正式文件是设计稿事实来源。
- Source Policy 阻止未授权内容的持久化、派生和索引。
- MCP 工具 schema、审批、断线恢复及安全测试通过。
