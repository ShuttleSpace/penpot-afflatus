# Design Intelligence Workbench

一个个人优先、Local-first 的 AI 产品设计工作台：从真实 App 的设计研究出发，形成有证据的设计方案，在 Penpot 中完成可编辑设计稿，再交付 Coding Agent。

## 产品形态

- **一个用户产品：** Design Intelligence Workbench（原生 Desktop-first）。
- **一个核心业务：** Rust Design Intelligence Engine。
- **一个外部设计集成：** Penpot 官方 MCP + typed Gateway。
- **一个 Agent 能力包：** Host-neutral MCP Tools / Skills / Rules / Workflows。

不是三个并列产品，不是截图爬虫，不是 Mobbin 替代品，也不是通用 Agent Runtime。

## 技术决策

- Desktop UI：Rust + GPUI + `iamnbutler/gpuikit`（必须通过 Prototype Gate；Pre-1.0 依赖需锁定）。
- Engine / API / CLI / MCP：Rust。
- Async：Tokio；HTTP：Axum；MCP：官方 Rust SDK `rmcp`；DB：SQLite + SQLx；全文：FTS5。
- JSON Schema 由 Rust `serde` / `schemars` 契约类型生成。
- 图片处理优先 Rust；视频使用受控 FFmpeg 子进程；OCR/Vision/Embedding 通过可替换 Provider 接入。
- Bun/Node/TypeScript 不属于核心运行时；只在外部插件强制要求时允许小型隔离适配。

## 仓库结构

```text
apps/
  workbench/                    # Rust GPUI + gpuikit Desktop
  engine-daemon/                # Rust Headless Engine + Axum
  mcp-server/                   # Rust rmcp Engine MCP + Penpot Gateway
  cli/                          # Rust clap CLI
crates/
  domain/ application/ contracts/ storage/ asset-store/
  ingestion/ sources/ media/ vision/ embedding/ retrieval/
  intelligence/ jobs/ api/ mcp/ penpot/ handoff/ common/
agent-kit/
  skills/ rules/ workflows/ host-configs/
schemas/ migrations/ models/ tests/ docs/
```

## 本地数据与竞品参考的边界

- 自制、合成或明确允许本地保存/派生的素材可以进入 Engine，按许可执行 OCR、Embedding、索引和导出。
- Appllama、Mobbin、Refero、ScreensDesign、Page Flows、UI Notes 等来源默认是 task-scoped live research；没有明确许可不爬取、不批量下载、不缓存、不做 OCR/Embedding、不建本地素材库。
- “仅用于学习”不自动消除网站条款或第三方作品的权利限制。
- 初始学习集优先使用原创合成样本和逐项许可核查的开放素材。见 `docs/LEARNING-DATA-BOOTSTRAP.md`。

## 模式

- **Workbench Mode：** GPUI 启动/监督 Engine Service，适合日常使用。
- **Library Mode：** 无 Agent/Penpot 也可导入、管理和检索获准保存的素材。
- **Agent Mode：** Agent Host 通过 Rust rmcp Engine MCP 与 Penpot Gateway 调用能力。
- **Headless Mode：** Engine Service 可独立运行，支持 CLI、批处理和自动化。

## 开发顺序

按 `docs/IMPLEMENTATION-PLAN.md` 的 Phase 0–6 执行。先完成 GPUI/GPUiKit Prototype Gate、Rust Engine Spike 和初始合规学习数据集，再进入截图识别、Agent Research、Penpot 和 Handoff。

## 文档地图

- `docs/VISION.md`：产品定位与原则。
- `docs/PRD.md`：Workbench 体验和功能要求。
- `docs/ARCHITECTURE.md`：Rust 进程、Crate 和数据所有权。
- `docs/SYSTEM-BOUNDARIES.md`：Workbench、Engine、Penpot、Agent 边界。
- `docs/TECH-STACK-DECISION.md`：Rust-first 技术决策和 Spike Gate。
- `docs/ENGINE-SPEC.md`：导入、识别、知识模型、检索。
- `docs/LEARNING-DATA-BOOTSTRAP.md`：初始学习素材获取与合规测试流程。
- `docs/SOURCE-POLICY.md` / `docs/REFERENCE-RESEARCH.md`：第三方来源权限和核查结果。
- `docs/PENPOT-INTEGRATION.md` / `docs/PENPOT-WORKFLOW.md`：Penpot 集成与工作流。
- `docs/AGENT-INTEGRATION.md`：MCP、Skills 和 Host 配置。
- `docs/IMPLEMENTATION-PLAN.md`：可执行阶段计划。
- `docs/DECISIONS.md`：Architecture Decision Records。

## MVP 非目标

- 不建立商业素材库、竞品镜像或通用爬虫。
- 不绕过登录、订阅、robots、限流、年龄/资格或其他门槛。
- 不开发自己的设计画布或通用 Agent Runtime。
- 不做云端多租户和收费系统。
- 不训练基础模型；模型是可选 Provider。
- 不要求用户安装 Bun/Node 作为核心运行环境。
