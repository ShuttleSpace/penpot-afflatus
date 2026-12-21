# Design Intelligence Workbench V6.6 — Relative Workspace Paths

**状态：Spec / Agent implementation pack；不是已实现软件。** 本版基于用户提供的 V4 原始 ZIP、此前 V5/V5.1 修订稿与 104 项已确认产品决策整理。V4 原件完整保留于 `reference/v4/`，V5.1 原稿完整保留于 `reference/v5.1/`。V6.2 增加 Ohm 与 Pi Loop Mode 执行规范，V6.3 修正 workspace 源码目录路径，V6.4 将完整规范树收纳到 `docs/design-intelligence-workbench/`，仅在仓库根保留小型 Agent Host 引导文件。本文档不声称 GPUI、Penpot、模型、Ohm 性能收益或 Agent Host 已在用户实际仓库完成真实联调。

## Workspace layout

本规范包必须直接合并到 `penpot-afflatus/` 核心 Git/Cargo workspace 根目录。实际产品代码直接位于 workspace 根目录。`workspace-layout.json` 使用相对路径 `project_root: "."`，不扫描目录名、不需要环境变量；任务源码路径使用 `{{PROJECT_ROOT}}/` 占位符。请先阅读 `WORKSPACE-LAYOUT.md`。IDE 与 Pi 均应打开 `penpot-afflatus/`。

## 必读顺序
1. `docs/design-intelligence-workbench/WORKSPACE-LAYOUT.md`：目录与路径约定。
2. 仓库根 `AGENTS.md`（自动加载引导），再读 `docs/design-intelligence-workbench/AGENTS.md`（规范权威源）。
3. `docs/design-intelligence-workbench/quality/README.md`、`AGENT-QUALITY-CONTRACT.md`、`QUALITY-GATES.md`。
4. `docs/design-intelligence-workbench/reconciliation/v4-v6-field-map.md`。
5. `docs/design-intelligence-workbench/architecture/` 与 `domain/`。
6. `docs/design-intelligence-workbench/contracts/`。
7. `docs/design-intelligence-workbench/security/` 与 `idempotency/`。
8. `docs/design-intelligence-workbench/design-ir/`。
9. `docs/design-intelligence-workbench/agent-kit/` 与当前任务所需 Skills。
10. `docs/design-intelligence-workbench/implementation/` 中当前获批 Phase 的任务。
11. `docs/design-intelligence-workbench/acceptance/`。
12. 按需阅读 `docs/design-intelligence-workbench/tooling/ohm/README.md` 或 `tooling/pi-loop-mode/README.md`。
13. `docs/design-intelligence-workbench/PI-LOOP-MODE.md`。

## 质量与风格基线
- 产品：Quiet Studio，精准、安静、专业；简洁而不空洞，统一而不模板化。
- 代码：idiomatic Rust、最小必要抽象、显式错误与证据化测试。
- UI：语义 Tokens、共享组件、真实状态、截图审查；不使用无意义装饰或假数据。
- Agent：根规则短而硬，Host rules 只作适配，专项流程通过 Skills，自动化质量门禁优先。

## 安装方式

在 `penpot-afflatus/` 根目录解压/合并本 ZIP。确认完整规范位于 `docs/design-intelligence-workbench/`；不要将其中的 `docs/design-intelligence-workbench/quality/`、`docs/design-intelligence-workbench/implementation/`、`docs/design-intelligence-workbench/scripts/` 等目录直接铺在仓库根目录。合并前应检查同名根级 Agent 文件，保留本地自定义规则并将本规范的入口引用合并进去。

## 不可覆盖的架构决策
- 一个桌面 Workbench，一个 Rust Engine 业务核心；Desktop、CLI、REST、MCP 共享 Application Use Cases。
- Engine 是项目、来源策略、资产、分析、知识、研究、工作流和 Handoff 的权威所有者。
- Penpot 是正式设计文件、页面、节点、组件、原型的权威所有者；Engine 仅保存引用、映射、ChangeSet、操作审计和验证快照。
- Agent Host 拥有对话和推理上下文；Workbench 只保存显式 Checkpoint、用户批准的决定与必要审计事件，不存隐藏思维链或完整聊天记录。
- Rust 是核心实现语言；GPUI + gpuikit 仅在 Prototype Gate 通过后采用。TypeScript 仅限外部系统强制要求的边缘插件。
- SQLite 单写者；同一数据目录不能被多个 Engine 实例同时写入。桌面嵌入模式和独立 Engine Service 模式使用相同 Application Facade。
- Source Policy 是执行控制，不是备注。未知、过期、撤销或未审核授权默认拒绝；所有衍生数据继承来源限制。
- Penpot 写入必须经过 typed ChangeSet、能力检查、权限检查、预条件、用户审批和读回验证。禁止向 Agent 暴露任意代码执行。

## 版本规则
- Rust DTO 是唯一协议源；JSON Schema 从 DTO 生成并做 drift test。此包中的 JSON Schema 是规范快照/实现目标，不声称已从尚不存在的 Rust DTO 生成。
- `docs/design-intelligence-workbench/reference/v4/database/migrations/001` 和 `002` 是 V4 历史迁移；`docs/design-intelligence-workbench/database/migrations/003`、`004` 是 V6 增量迁移。不要改写历史迁移；新项目从 001 顺序执行到 004。
- V4 旧字段保留为兼容输入；新代码使用规范化字段。数据回填须可重跑、有审计、可回滚。
- 未验证的集成标为 `unverified` / `experimental`，不得标成生产可用。

## 文件校验
`docs/design-intelligence-workbench/PACKAGE-MANIFEST.json` 列出规范目录文件哈希（不包含自身和 `SHA256SUMS`）；根目录 `SHA256SUMS` 覆盖整个 ZIP overlay 中除自身外的文件，可在解压目录执行 `sha256sum -c SHA256SUMS`。

## 交付状态
V6.2 additionally defines optional local Ohm toolchain policy and a Pi Loop Mode runbook with phase-specific objective checking and human-input handoff semantics. V6.6 makes `penpot-afflatus/` the fixed product source root through a workspace-relative layout file; No environment variable or directory-name discovery is required. The Python >=3.10 launcher remains independent of the mise-pinned 3.14.10 version.
完成了字段映射、DTO/Schema 快照、错误码契约、十个 Host-neutral Skills、Phase 0–7 独立任务包、增量迁移、权限/幂等契约与 Design IR Schema。真实 Rust 编译、Penpot 目标版本联调、GPUI 性能测量和 Agent Host 实际执行仍需在目标仓库环境完成。


## Workspace-root placement (V6.4)

The ZIP is a workspace overlay. Merge/extract it at `penpot-afflatus/`. All substantial specification files remain under `docs/design-intelligence-workbench/`. Only the two small root bootstrap files and `.cursor/rules/` / `.claude/rules/` host adapters are installed at the root. Do not unpack `docs/design-intelligence-workbench/implementation/`, `docs/design-intelligence-workbench/quality/`, `docs/design-intelligence-workbench/contracts/`, `reference/`, `docs/design-intelligence-workbench/scripts/` or `docs/design-intelligence-workbench/tooling/` beside the root Cargo manifest.

Run commands from the workspace root using `docs/design-intelligence-workbench/scripts/...`. `workspace_paths.py` discovers the root and spec directory independently of the caller's current directory.
