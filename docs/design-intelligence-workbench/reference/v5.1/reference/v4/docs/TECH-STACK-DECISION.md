# TECH STACK DECISION — Rust-first Workbench

**状态：Accepted for core / Prototype Gate for GPUI + gpuikit**  
**决策日期：2026-12-19**  
**决策目标：** 采用统一 Rust 技术栈实现原生桌面 Workbench、Design Intelligence Engine、REST API、MCP、CLI 和本地任务处理；外部设计工具、模型运行时和素材源以 Provider/Adapter 接入。

## 1. 最终决策

**核心业务全部使用 Rust，不把 Bun/TypeScript 作为运行时依赖。**

| 层 | 选型 | 责任 |
|---|---|---|
| Desktop UI | Rust + GPUI + `gpuikit` | 原生窗口、图库、Research Board、项目和评审界面 |
| Engine | Rust Modular Monolith | 导入、识别编排、知识模型、检索、分析、项目状态 |
| Async | Tokio | 并发、任务取消、后台作业、事件通知 |
| HTTP API | Axum | Workbench 与 Engine 的本地 API |
| MCP | 官方 Rust SDK `rmcp` | Engine MCP Server、Penpot MCP Client/Gateway |
| Database | SQLite + SQLx | 本地结构化数据、迁移、事务 |
| Full-text | SQLite FTS5 | MVP 全文检索 |
| CLI | clap | 导入、诊断、备份、批处理和开发工具 |
| Serialization | serde + schemars | Rust DTO、JSON Schema、Bundle 和 MCP 工具契约 |
| Image | `image`、`fast_image_resize` 等 | 解码、缩放、缩略图和基础特征 |
| Video | FFmpeg 作为固定子进程 | 解码、转码、拆帧；Rust 管理生命周期和结果 |
| OCR / Vision | 可替换 Provider（例如 MNN / ONNX Runtime） | OCR、检测、分类和视觉特征 |
| Agent Skills | Markdown / YAML / JSON | Host-neutral 的设计工作流和规则 |
| Design authoring | Penpot 官方 MCP + 必要 Plugin | 实际设计文件、页面、组件和原型 |

TypeScript 仅在外部系统硬性要求时作为边缘适配代码，例如 Penpot Plugin；不得把业务规则、数据库访问或 Engine 用例复制到 TS。

## 2. 为什么选择 Rust-only 核心

- GPUI/gpuikit UI 与 Engine 可以共享 Rust 类型、错误模型、任务和领域逻辑，减少语言边界。
- 本地优先应用需要处理大量图片、视频帧、哈希、文件系统和并发任务；Rust 的资源控制与原生部署更符合目标。
- 可将 Desktop、Headless Engine、CLI 和 MCP 编译为可版本化的原生程序，减少 Node/Bun Runtime 的安装和维护。
- 官方 Rust MCP SDK `rmcp` 已提供 Server/Client、Tools/Resources/Prompts，以及 stdio 和 Streamable HTTP 等常用传输；无需为了 MCP 强制引入 TS。
- Rust-first 不意味着所有依赖都必须纯 Rust。FFmpeg、MNN、ONNX Runtime、系统 Keychain 和 Penpot Plugin 都可以作为受控外部依赖。

## 3. gpuikit / GPUI 选择边界

本决策讨论的是 [`iamnbutler/gpuikit`](https://github.com/iamnbutler/gpuikit)，不是 [`longbridge/gpui-kit`](https://github.com/longbridge/gpui-kit)。两者不同，不混用依赖说明。

`gpuikit` 是建立在 GPUI 上的 Rust UI 工具包；它目前仍处于 Pre-1.0 阶段，依赖的 GPUI 分发与上游版本必须锁定并验证。

### 必须验证的桌面能力

1. Sidebar、Tabs、多栏 Split View 和可调整分隔线。
2. 至少 1,000 张缩略图的虚拟化 Gallery、过滤、批量选择与键盘导航。
3. Image Inspector：缩放、平移、原图/缩略图切换和双图比较。
4. 文件/目录拖拽、文件选择、导入进度和失败恢复。
5. Research Board 的分组、标注和重排。
6. Dialog、Toast、Table、Tree、Markdown/代码预览。
7. Dark/Light Theme、字体、长文本和多窗口。
8. 键盘可操作、焦点可见、基本屏幕阅读器语义。
9. macOS 正式打包；Windows/Linux 至少有 CI 构建和可追踪的兼容性问题清单。

### Go / No-Go

Go：关键交互不依赖大量 fork；图库和图片查看性能可接受；文件交互、键盘焦点与无障碍可用；构建可复现。

No-Go：如果虚拟化、图像交互、输入焦点、文件拖放、可访问性或打包任一关键路径持续不达标，不得为坚持 GPUiKit 而无限重写基础控件。保留 Engine API 和领域模型，评估其他 Rust UI 技术，或把 Web UI 作为可替换前端。

## 4. 进程模型

采用 Rust Modular Monolith，按使用模式选择单进程或少量进程，不拆成微服务集群。

```mermaid
flowchart TB
  subgraph Desktop[Desktop Mode]
    UI[GPUI + gpuikit Workbench]
    SUP[Sidecar Supervisor]
  end
  subgraph Engine[唯一 Engine Service / SQLite Owner]
    API[Axum REST + SSE]
    APP[Application + Domain]
    JOB[Tokio Job Runner]
    DB[(SQLite + FTS5)]
    FS[(Asset Store)]
    API --> APP
    APP --> DB
    APP --> FS
    APP --> JOB
  end
  UI <-->|HTTP + SSE / IPC| API
  SUP -->|start / health / shutdown| Engine
  AG[External Agent Host] -->|MCP stdio| EM[ Rust rmcp Server ]
  EM -->|Authenticated local API| API
  EM -->|rmcp Client| PG[Penpot Official MCP]
  PG <--> PF[Penpot Plugin / File]
  JOB --> OCR[OCR / Vision Providers]
  JOB --> FF[FFmpeg subprocess]
```

### 进程责任

- **Workbench：** GPUI 界面、用户交互、渲染、导航；不直接打开 SQLite。
- **Engine Service：** 唯一数据库/Asset Store 所有者；包含 Domain、Application、Repositories、Job Runner 和 Axum API。
- **Engine MCP：** stdio 或 Streamable HTTP MCP 入口，调用 Engine Application/API，不复制业务规则，也不直接绕过 Repository。
- **Penpot Gateway：** Rust `rmcp` Client 调用官方 Penpot MCP；执行 typed ChangeSet、审批和读回验证。
- **CLI：** 复用 Engine Application，不能实现第二套导入或分析逻辑。

单进程模式可由 Workbench 在同一进程中嵌入 Engine Application，但必须仍经过相同 Use Case 边界。需要 Agent 独立调用、批处理或无界面运行时，启动 Engine Service。任何模式下同一数据目录必须有单写者锁，禁止多个进程并发写 SQLite。

## 5. Rust Workspace 结构

```text
apps/
  workbench/                 # GPUI + gpuikit
  engine-daemon/             # Headless Engine + Axum
  mcp-server/                # rmcp Engine MCP + Penpot Gateway
  cli/                       # clap
crates/
  domain/                    # entities, value objects, policies
  application/               # use cases, ports, workflow
  contracts/                 # DTO, serde, schemars
  storage/                   # SQLite, migrations, repositories
  asset-store/               # path safety, hashes, derivatives
  ingestion/                 # files, archives, DI Bundle
  sources/                   # rights-aware source adapters
  media/                     # image/video metadata and processing
  vision/                    # OCR/CV providers and observations
  embedding/                 # embedding provider abstraction
  retrieval/                 # FTS5 and replaceable vector index
  intelligence/              # pattern synthesis and evidence
  jobs/                      # durable queue, retry, cancellation
  api/                       # Axum endpoints and SSE
  mcp/                        # rmcp server/client and typed tools
  penpot/                     # Penpot mapping, ChangeSet, verify
  handoff/                    # design-to-code export
  common/                     # tracing, errors, config
agent-kit/
  skills/ rules/ workflows/ host-configs/
schemas/                      # generated JSON Schema snapshots
migrations/
models/                       # manifests only; do not bundle large models by default
tests/
docs/
```

## 6. API、Schema 和进程通信

- Rust domain structs 是唯一领域类型来源；跨边界 DTO 放在 `contracts`。
- 通过 `schemars` 从 Rust DTO 生成 JSON Schema；生成结果作为可读协议工件提交并执行 drift test。
- Workbench 与 Engine Service 使用 loopback HTTP + SSE；同进程模式直接调用 Application Facade。
- 外部 Agent 通过 `rmcp` stdio（默认）或受认证的 Streamable HTTP 访问 MCP。
- 本地 API 默认只绑定 `127.0.0.1`；启动随机端口和短期 capability token；token 走受控 stdin/pipe 握手，不写入 URL、进程参数和日志。
- 不使用跨语言 FFI；不要求 Bun/Node 运行时。

## 7. 图像、OCR、模型和视频 Provider

Engine 只定义稳定 Provider Port，避免某个模型或硬件后端渗入 Domain：

- Image Decode / Thumbnail Provider：Rust image crates。
- OCR Provider：可评估 `ocr_rs`（PaddleOCR + MNN）或 `ocrs`（ONNX/RTen）；必须用真实中文/英文/日文 App 截图集做准确率与性能对比，不能仅按 Crate 存在与否定案。
- Vision / Embedding：可用 `ort` / ONNX Runtime、MNN 或外部 HTTP Provider；本地模型按需安装，不随 MVP 强制捆绑。
- Video：FFmpeg 固定可执行路径与参数数组；不得拼接 shell 命令。
- Remote LLM：Rust `reqwest` 等调用兼容 API；Agent Host 也可作为可选推理 Provider。系统不实现通用 Agent Runtime。

## 8. 数据库和搜索

- SQLite + SQLx，FTS5 为 MVP 搜索基线。
- 单一 Engine Service 写数据库；事务、WAL、备份、恢复、锁和迁移必须测试。
- 向量索引在接口后面可替换；先完成元数据、来源策略、全文搜索和人工复核，再接入向量检索。
- 不将受限制的外部站点内容通过 OCR、Embedding、摘要或截图派生物变相持久化。

## 9. 何时允许使用 TypeScript

只有满足以下条件之一才允许在边缘目录出现 TS/JS：

1. 外部工具/插件 API 只提供 TS/JS 运行入口（例如 Penpot Plugin）。
2. 某个官方连接器只有 JS SDK，且 Rust 原生协议实现会造成不合理维护成本；必须保持薄适配、无业务规则、无本地 DB 写入。
3. 一次性开发/模型训练工具，不进入用户运行时和发行包。

每项例外都要记录 ADR、边界、许可证、维护者和移除条件。不能仅因为某个库有 TS SDK 就引入第二套应用运行时。

## 10. 许可证与依赖治理

锁定 `rust-toolchain.toml`、Cargo.lock、GPUI/gpuikit 兼容版本和推理运行时版本。所有依赖记录许可证、系统依赖、平台支持和构建脚本。大模型文件默认按需下载并由用户确认存储位置。

## 11. 技术 Spike 验收

除 UI Prototype Gate 外，还必须验证：

- `rmcp` stdio MCP Server 能被至少一个目标 Agent Host 调用。
- `rmcp` Client 能连接一个受控 MCP 测试服务；Penpot 官方 MCP 的真实 Transport/Auth 兼容性另做联调。
- Rust API / SSE 事件在 UI 重连后可恢复。
- SQLite FTS5 在目标打包产物中可用。
- 图像导入、中文/英文/日文 OCR 样本准确率、批处理内存和耗时有基线。
- Engine Daemon 崩溃/重启不会破坏数据库或重复提交导入任务。
- macOS 构建通过；Windows/Linux 兼容性不可在未实测前宣称完整支持。

## 12. 参考资料（核对日期：2026-12-19）

- [gpuikit](https://github.com/iamnbutler/gpuikit) — GPUI Rust UI Toolkit；Pre-1.0，需锁定版本并做 Spike。
- [GPUI](https://github.com/zed-industries/gpui) — GPUI 上游。
- [Official MCP Rust SDK / rmcp](https://github.com/modelcontextprotocol/rust-sdk) — MCP Server/Client 与 Rust 实现。
- [rmcp docs](https://docs.rs/rmcp/latest/rmcp/) — 当前 SDK API 和 feature flags。
- [Axum](https://github.com/tokio-rs/axum) — HTTP API。
- [SQLx](https://github.com/launchbadge/sqlx) — SQLite access。
- [ort](https://github.com/pykeio/ort) — ONNX Runtime Rust bindings。
- [ocr_rs](https://docs.rs/ocr-rs/latest/ocr_rs/) — PaddleOCR/MNN Rust OCR 路线，需本地评测。
- [ocrs](https://github.com/robertknight/ocrs) — Rust OCR early preview，作为比较候选，不默认生产采用。
- [fast_image_resize](https://github.com/Cykooz/fast_image_resize) — Rust image resize。
- [Longbridge gpui-kit](https://github.com/longbridge/gpui-kit) — 仅用于澄清同名项目，不是本决策对象。

## 13. 决策摘要

**Accepted：** Rust 是 Workbench 与 Engine 的默认/核心实现语言；Bun/Node 不作为运行时依赖；rmcp 作为 MCP SDK 候选/默认实现；Rust DTO + schemars 作为契约来源。

**Conditional：** GPUI + gpuikit 必须通过图库、图片、文件交互、无障碍和打包 Prototype Gate；OCR / Vision / Embedding Provider 必须经过真实素材质量测试。
