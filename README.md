# Design Intelligence Workbench

本地优先的设计研究与交付工作台：把产品需求整理、资料/竞品采集、Penpot 设计、评审迭代和交付给 Coding Agent 串成一条可追溯的工作流。

当前前端为 **Vue 3 + TSX + Vuetify + Vite** Web 工作台；后端为 Rust 单进程本地服务（Axum + SQLite），通过同一套 Workspace / MCP ToolExecutor 提供 REST 接口和 MCP 工具。

## 功能概览

- **项目五阶段流程**：定义需求 → 设计参考 → 原型与设计 → 评审与迭代 → 交付 Coding Agent。
- **需求分析**：输入原始需求，调用 OpenAI 兼容模型整理为事实、假设和待确认问题，可人工修改保存。
- **AI 评审修订**：在评审阶段输入修改意见，让模型生成需求修订草稿，确认后保存。
- **资产采集**：竞品 App 截图 OCR/视觉提取与已有资产导入统一入口。
- **资料库**：按权利策略检索应用、页面、流程、模式、风格与资产。
- **Penpot 集成**：Web 端配置 Penpot 服务地址、会话与文件引用，自动探测本机 Penpot，刷新会话，读取能力矩阵、检查页面与设计系统，通过受控 ChangeSet 完成创建、批准、应用与读回验证。
- **设计交付**：基于冻结基线生成可校验 Handoff 包。
- **设置**：模型与提取 Provider、Penpot 连接、MCP 工具目录与调试分别作为二级页面；API Key 只存系统凭据库。

## 目录结构

```text
apps/server/        本地 REST + Web 静态资源服务
apps/workbench/     Workspace 门面、截图/竞品提取、MCP ToolExecutor、Penpot 设置
apps/cli/           di-cli / diw 命令行（项目、导入校验、备份恢复、升级、移库、Handoff 校验）
web/                Vue + TSX + Vuetify + Vite 前端
crates/             domain / application / storage / ingestion / retrieval / vision / embedding /
                    intelligence / design-ir / penpot / mcp / handoff / api 等核心 crate
tests/              CLI、E2E、恢复、Penpot 联调与脚本
docs/design-intelligence-workbench/  产品规范、架构、质量门禁、迁移与验收文档
justfile            常用快捷命令
```

## 环境要求

- Rust stable（workspace 当前 `rust-version` 见 `Cargo.toml`）
- Node.js 20+ 与 pnpm
- Python 3.10+（Penpot live bridge 脚本使用）
- 可选：[`just`](https://github.com/casey/just) 命令运行器

## 快速开始

### 使用 just

```bash
just setup       # 安装前端依赖并构建 Rust workspace
just build       # 构建前端（tsc + vite）并编译 Rust
just run         # 构建并启动本地服务
```

启动后打开 <http://127.0.0.1:4317>。

### 手动命令

```bash
cd web && pnpm install && pnpm build && cd ..
cargo run -p di-server
```

服务默认参数：

- 监听地址：`127.0.0.1:4317`（`--bind` / `DIW_BIND`）
- 数据目录：`./diw-data`（`--data-dir` / `DIW_DATA_DIR`），SQLite 文件为 `workbench.sqlite3`
- 迁移目录：`docs/design-intelligence-workbench/database/migrations`（`--migrations` / `DIW_MIGRATIONS`）
- 静态前端目录：`web/dist`（`--web-dir` / `DIW_WEB_DIR`）
- 资产目录与命名空间：`--asset-dir` / `DIW_ASSET_ROOT`、`--asset-namespace` / `DIW_ASSET_NAMESPACE`

### 前端开发模式

开两个终端：

```bash
# 终端 1：启动后端 API
just server

# 终端 2：启动 Vite（/api 代理到 127.0.0.1:4317）
just web-dev
```

访问 <http://127.0.0.1:5173>。如后端不在默认端口，可设置 `DIW_API_TARGET`。

## 配置说明

### 模型与截图提取

在 Web 界面进入 **设置 → 模型与提取**：

- `关闭自动分析`：不调用外部模型，仅人工填写与本地元数据。
- `本地命令`：用于截图 OCR/视觉提取，读取 stdin JSON，向 stdout 输出 ProviderOutput JSON。
- `云端 OpenAI 兼容模型`：用于需求分析、需求修订和截图提取；需要填写 Base URL、模型名、确认外部发送授权，并在系统凭据库保存 API Key。
- `外部 Agent 分析`：记录给外部 Agent 的说明，不自动执行。

API Key 读取顺序：`DIW_EXTRACTION_API_KEY` 环境变量或系统凭据库（macOS Keychain，service 为 `design-intelligence-workbench.extraction`）。不会写入 SQLite 或浏览器存储。

### Penpot

在 **Penpot 设计 → 连接配置** 中配置：

- Penpot 服务地址（必填，例如 `http://localhost:9001`）
- 会话 ID、文件引用、项目引用（可稍后从会话列表刷新后修改）
- 页面名、超时、Bridge 命令（留空时使用内置 `tests/penpot/live_bridge.py`）

点击“自动探测 Penpot”会检查本机常见地址（`127.0.0.1:9001`、`localhost:9001`、`127.0.0.1:3000` 的 `/api/health`、`/api/v1/health`、`/`），探测结果会填入服务地址；保存后即可刷新会话列表。

也支持通过环境变量注入运行时配置：`DIW_PENPOT_BRIDGE_ARGV`（JSON 数组）、`DIW_PENPOT_SESSION_ID`、`DIW_PENPOT_BASE_URL`、`DIW_PENPOT_FILE_REF`、`DIW_PENPOT_PROJECT_REF`、`DIW_PENPOT_PAGE`、`DIW_PENPOT_TIMEOUT_MS`。数据库仅保存非敏感连接描述，不保存令牌。

## 常用命令（just）

```bash
just               # 列出所有命令
just setup         # 安装 web 依赖 + 构建 workspace
just web-install   # cd web && pnpm install
just web-build     # cd web && pnpm run build（vue-tsc + vite）
just web-dev       # 启动 Vite 开发服务器
just build         # web-build + cargo build --workspace
just server        # cargo run -p di-server
just run           # build 后启动 server
just check         # cargo check --workspace
just test          # cargo test --workspace
just fmt-check     # cargo fmt --all -- --check
just validate      # 运行规范/迁移/质量规则校验脚本
just check-all     # check + test + web-build + validate
just cli <args>    # 运行 di-cli，例如：just cli project list --data-dir ./diw-data
```

## CLI 示例

```bash
cargo run -p di-cli -- project list --data-dir ./diw-data
cargo run -p di-cli -- version
cargo run -p di-cli -- backup create --data-dir ./diw-data --name backup-1
cargo run -p di-cli -- handoff verify ./handoff.zip
```

更多 CLI 参数可直接运行 `cargo run -p di-cli -- --help` 或查看 `apps/cli/src/lib.rs`。

## 数据与安全边界

- SQLite 单写者；同一数据目录只允许一个服务实例写入。
- 所有写操作经 Application / Workspace 用例，REST 层不直接写 SQL。
- Penpot 写入必须走 typed ChangeSet、能力/权限检查、人工批准和读回验证；未知结果会停止后续修改并要求核对。
- 未知/过期/撤销的来源授权默认拒绝；派生数据继承来源限制。
- `diw-data/`、`workbench.sqlite3*`、`web/node_modules/`、`web/dist/` 已在 `.gitignore` 中忽略。

## 测试与质量门禁

```bash
just validate    # 规范文件、JSON、迁移、布局与质量规则
just test        # Rust workspace 全量测试
just web-build   # 前端类型检查 + 生产构建
```

规范与任务包位于 `docs/design-intelligence-workbench/`；Agent 开发规则见根 `AGENTS.md` 与 `docs/design-intelligence-workbench/AGENTS.md`。

## 已知范围与后续工作

- 需求分析与评审修订目前要求配置 OpenAI 兼容云端模型；本地命令 Provider 仅用于截图提取。
- 参考资料选择目前保存在浏览器本地，尚未写入项目关联表，也不会自动生成 Penpot ChangeSet。
- Penpot 自动探测只发现服务地址，不会自动创建授权会话；真实使用需填写/刷新会话与文件引用。
- API Key 凭据后端目前实现 macOS Keychain，其他平台需补充系统凭据适配。
- Handoff 导出依赖已有冻结基线 ID，尚未提供一键打包当前 Penpot 文件与设计规范。
