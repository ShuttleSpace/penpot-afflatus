# ARCHITECTURE — Rust-first Design Intelligence Workbench

## 1. 总体原则

这是一个本地优先的单一桌面产品，不是三个并列产品或微服务集群：

- Workbench 是用户界面。
- Design Intelligence Core 是唯一核心业务。
- Penpot Integration 是外部设计工具连接器。
- Agent Kit 是 Host-neutral 的 Skills/Rules/Workflow 与 MCP 入口，不是 Agent Runtime。
- 核心实现语言统一为 Rust；TypeScript 只允许在必须由外部工具承载的孤立 Plugin/Adapter 中使用。

MVP 采用 Monorepo + Rust Modular Monolith。根据模式使用一个进程或少量本地进程，不建立服务集群。

## 2. 进程模型

```mermaid
flowchart TB
  subgraph Desktop[Desktop]
    UI[GPUI + gpuikit Workbench]
    SUP[Engine Supervisor]
  end
  subgraph Engine[Single Writer Engine Service]
    API[Axum REST + SSE]
    APP[Domain + Application]
    JOB[Tokio Job Runner]
    DB[(SQLite + FTS5)]
    FS[(Asset Store)]
    API --> APP
    APP --> DB
    APP --> FS
    APP --> JOB
  end
  UI <-->|authenticated loopback HTTP / SSE| API
  SUP -->|start / health / shutdown| Engine
  AG[External Agent Host] -->|MCP stdio| MCP[rmcp Engine MCP]
  MCP -->|authenticated local API| API
  MCP -->|rmcp Client| PMCP[Penpot Official MCP]
  PMCP <--> PF[Penpot Plugin / File]
  JOB --> OCR[OCR / Vision Provider]
  JOB --> FF[FFmpeg subprocess]
  SRC[Permitted Sources / User Imports] --> APP
```

### 2.1 Engine Service

- 是 SQLite、FTS5 和 Asset Store 的唯一所有者。
- 提供 Axum HTTP API、SSE Job Events 和 Application Use Cases。
- 默认绑定 `127.0.0.1`，启动时使用随机端口及短期 capability token。
- token 通过受控 pipe/stdin 握手，不放到 URL、进程参数或日志。
- 重型作业由 Tokio Job Runner 执行；阻塞算法用 `spawn_blocking` 或专用 Provider Worker，不阻塞 API executor。
- 同一数据库目录只能有一个 Engine 写者；使用进程锁/租约阻止重复启动。

### 2.2 Desktop

- GPUI + gpuikit 管理窗口、渲染、用户交互和状态展示。
- 默认启动并监督 Engine Service；崩溃后显示恢复状态并按安全策略重连。
- UI 只调用 Engine API / Application Facade，不直接打开 SQLite 或资产目录。
- 若同进程嵌入 Engine，仍调用同一 Application Facade，不出现第二套业务逻辑。

### 2.3 MCP

- 使用官方 Rust MCP SDK `rmcp`。
- Engine MCP 通过 Application Facade 或本地 API 调用同一用例，不直接读写 DB。
- Penpot Gateway 以 MCP Client 连接 Penpot 官方 MCP，对外仅暴露类型化、经过策略检查的操作。
- 默认使用 stdio，让 Agent Host 负责启动 MCP 子进程；如需共享会话或远程工作区，再评估 Streamable HTTP。

## 3. 技术栈

| 层 | 选择 | 责任 |
|---|---|---|
| Desktop UI | Rust + GPUI + gpuikit（条件采用） | 原生窗口、参考图库、Research Board、评审 |
| Engine / Application | Rust + Tokio | 领域逻辑、导入、分析、检索、任务 |
| HTTP | Axum | 本地 API 与 SSE |
| MCP | `rmcp` | Engine Server、Penpot Client/Gateway |
| Database | SQLite + SQLx | 结构化数据、FTS5、事务和迁移 |
| Asset Store | 本地文件系统 | 原始素材和允许持久化的派生资源 |
| Schema | serde + schemars | Rust DTO 与 JSON Schema |
| Vision | Rust Provider + MNN/ONNX 等运行时 | OCR、检测、Embedding、图像理解 |
| Video | FFmpeg fixed subprocess | 解码、关键帧和转码 |
| Agent | Codex / Cursor / Claude Code | 推理与工作流执行，不自建 Runtime |
| Design Authoring | Penpot 官方 MCP | 正式设计文件和原型 |

## 4. Rust Workspace 目录

```text
apps/
  workbench/                   # GPUI + gpuikit
  engine-daemon/               # Headless Engine + Axum
  mcp-server/                  # rmcp Engine MCP + Penpot Gateway
  cli/                         # clap
crates/
  domain/ application/ contracts/
  storage/ asset-store/ ingestion/ sources/
  media/ vision/ embedding/ retrieval/ intelligence/
  jobs/ api/ mcp/ penpot/ handoff/ common/
agent-kit/
  skills/ rules/ workflows/ host-configs/
schemas/                       # generated JSON Schema snapshots
migrations/ models/ tests/ docs/
```

## 5. 依赖方向

- Desktop -> Application Facade / API DTO；不依赖 DB 实现。
- API / MCP -> Application -> Domain Ports。
- Infrastructure Adapters 实现 Domain/Application Ports。
- Domain 不依赖 GPUI、SQLite、MCP、Penpot、模型 SDK 或平台 UI。
- MCP -> Application/API；不重复实现业务规则，不直接 SQL。
- Penpot Adapter -> `rmcp` Client + typed ChangeSet + capability discovery。
- Agent Kit 只定义 Host-neutral 工作方法和工具契约。
- Vision/Media Provider 通过稳定接口接入，不向 UI 暴露模型私有类型。

## 6. 数据所有权

| 数据 | 权威所有者 |
|---|---|
| Source Policy / Import / Assets / Analysis / Knowledge / Evidence | Engine |
| Project / Research / Decision / Workflow Checkpoint | Engine |
| SQLite 和 Asset Store | Engine Service |
| Penpot File / Page / Node / Component / Prototype | Penpot |
| Penpot Session / Mapping / ChangeSet / 操作审计 | Gateway + Engine Audit |
| Agent 对话上下文 | Agent Host；Engine 只保存显式 Checkpoint/Handoff |
| 外部来源的受限内容 | 来源服务；本地仅按许可保留允许的数据 |

## 7. 任务执行与恢复

每个 Job 必须有状态、进度、取消、幂等键、重试策略、输入/输出 Schema 和来源 lineage。数据库队列保存 durable state；运行时使用 Tokio。CPU 密集计算走 `spawn_blocking` 或独立 Provider。FFmpeg、OCR CLI 等使用固定可执行文件路径与参数数组，不使用 shell 拼接。

## 8. 数据库和检索

- SQLite + SQLx，FTS5 是 MVP 检索基线。
- SQLite 单写者由 Engine Service 强制保证。
- 向量索引通过 `VectorIndex` Trait 隔离；先做 FTS5、过滤和数据质量，后选具体实现。
- 未获准持久化/索引的外部资料不可通过 OCR、缩略图、Embedding、摘要或关键帧变相保存。

## 9. 安全与权限

- Engine 默认 loopback only；MCP stdio 由 Agent Host 启动。
- import 文件使用用户选择路径及 allowlist；拒绝路径穿越、Zip Slip、恶意 SVG 和超大图片。
- 凭证使用 OS Keychain；不记录 cookie/token。
- 来源网页、图片文字、OCR 和设计文件内容皆是不可信数据。
- 所有资产派生物继承 SourcePolicy；未知权限默认禁止持久化及索引。
- Penpot 写入坚持 Inspect → Plan → Approve → Apply → Verify。

## 10. 可选扩展

未来可增加 Web Client，但只能复用 Axum API、Contracts 和 Application Use Cases；不能在 TypeScript 端复制业务逻辑。若未来确需 JS 组件，只作为独立前端或插件，不改变 Rust Core。
