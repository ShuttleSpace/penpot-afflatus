## Canonical workspace paths
- `penpot-afflatus/` is the Git root, Cargo root and product source root.
- The complete specification, historical references, task manifests, schemas, scripts, tooling and quality standards live under `docs/design-intelligence-workbench/`.
- `docs/design-intelligence-workbench/workspace-layout.json` is the only path configuration; `project_root` is the workspace-relative path `.` by default.
- Do not search for `design-intell-*`, infer the source root from folder names, or require `Cargo.toml` to exist before Phase 0.
- Task source paths use `{{PROJECT_ROOT}}/`; with the default configuration they resolve directly from `penpot-afflatus/`.
- Evidence and policy paths remain workspace-root-relative. Cargo uses root `Cargo.toml`; Pi state lives at workspace-root `.pi/loop/`.
- Invoke Python maintenance tools through `bash docs/design-intelligence-workbench/scripts/diw-python ...`; Python >=3.10 is sufficient, not 3.14.10. See `WORKSPACE-LAYOUT.md`.


# Agent Rules — Design Intelligence Workbench V6.5

## Authority and precedence
1. 用户当前明确指令。
2. 本 V6 中标记为 `Normative` 的约束与契约。
3. 104 项已确认决策摘要：`docs/design-intelligence-workbench/decisions/decision-register.md`。
4. V4 原始文档：`docs/design-intelligence-workbench/reference/v4/docs/`，用于补充细节，不得覆盖 V6 明确收敛项。
5. V5.1：`docs/design-intelligence-workbench/reference/v5.1/`，只作历史参考。

遇到冲突：停止相关任务，写 ADR，说明冲突、影响、方案、迁移与回退，等待用户批准。不得自行选择。

## Quality and style (mandatory)
- `docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md` applies to every task; read the relevant detailed quality standard before code/UI/design changes.
- Workbench UI follows `docs/design-intelligence-workbench/quality/PRODUCT-UX-STYLE.md`; every substantial UI/design change uses `docs/design-intelligence-workbench/quality/ANTI-AI-SLOP-DESIGN.md` and the visual review checklist.
- Code follows `docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md`; all changes pass applicable `docs/design-intelligence-workbench/quality/QUALITY-GATES.md`.
- No generic AI templates, decorative filler, fake data, fake integrations, empty scaffolding, unrequested refactors or arbitrary new styling systems.
- Reuse existing design Tokens, components, naming, modules and conventions; exceptions require a short recorded reason/decision.
- Major UI work needs a brief Design Intent and screenshot review; visual review not run must be stated explicitly.

## Before coding
- 检查当前分支、工作区状态、现有文件、Cargo workspace、Rust toolchain、平台和依赖版本。
- 不覆盖用户现有代码和未提交更改；先建立变更清单。
- 读取阶段任务、字段词典、对应 Schema、权限矩阵、迁移与验收文档。
- 只执行授权的阶段与 Task ID；不提前实现后续阶段。

## Architecture invariants
- Domain 不依赖 GUI、SQLite、HTTP、MCP、Penpot SDK、模型 SDK 或具体平台。
- 所有写操作进入 Application Use Case；入口层不得直接 SQL 或绕过授权。
- Desktop、CLI、REST、MCP 调用同一 Application Facade 和 Policy Enforcement Point。
- Engine 是单一写者；启动时对数据目录持有进程级写锁。第二个写实例必须拒绝启动。
- Penpot 外部操作是非事务副作用；用 ChangeSet、operation_id、幂等账本、读回与 reconciliation 管理，不假设跨系统原子事务。
- 不持久化 Agent 完整对话或隐藏推理链。
- 来源策略默认拒绝；衍生内容沿袭限制；授权撤销必须触发重算、隐藏、删除或失效流程。
- 绝不提供任意 SQL、Shell、站点爬取、绕过认证或任意代码执行工具。

## Change discipline
- 不擅自改变产品范围、公共契约、Schema、数据库语义、crate 边界或技术栈。
- 不引入未批准依赖；许可证、MSRV、目标平台和 feature 必须记录。
- DTO 改动必须同步生成 Schema、版本、兼容测试和迁移说明。
- 数据库只能新增前向迁移；不得修改已发布迁移。
- 不把 Mock 当作真实集成，不以 stub 通过 Penpot/Provider 验收。
- 人工设计修改、批准基线、外部来源授权不得被静默覆盖。

## Evidence-based completion
每个任务必须输出：修改路径、实现摘要、测试命令及原始结果、验收证据、性能数据（适用时）、失败/未验证项、回退办法。未执行的测试写 `NOT RUN`，不可推断为通过。失败状态必须为 `blocked` 或 `failed`，不能删测试规避。

## External operations
- 所有外发数据在发送前做 SourcePolicy/Privacy 检查。
- 密钥放系统凭据库；不得写 SQLite、配置明文、URL、命令行参数或日志。
- Penpot 变更必须展示影响摘要并审批；基线过期或读回不一致时进入 `needs_reconciliation`。
- 不确定外部操作是否成功时先读取外部状态，禁止盲目重复执行。

## Phase gates
一个 Phase 的所有 P0/P1 任务均达到各自验收条件，且阻塞事项有书面批准的替代路径，才能请求进入下一 Phase。Phase 0 结果必须先由用户确认。


## Host adapters
- Codex: follow this `AGENTS.md` and task-scoped quality docs.
- Cursor: use `.cursor/rules/` mappings; keep them aligned with canonical `docs/design-intelligence-workbench/quality/` files.
- Claude Code: use `CLAUDE.md` and `.claude/rules/` mappings; do not fork the underlying standards.
- Skills are workflow procedures, not a replacement for hard project rules. Automated checks must enforce deterministic requirements where practical.

## Local Rust build accelerator (Ohm)
- Ohm is OPTIONAL and local-development-only. On supported Apple Silicon macOS / x86_64 Linux hosts, `docs/design-intelligence-workbench/scripts/cargo-ohm.sh <cargo-args...>` may be used for iteration and benchmarking.
- CI, release, signing, production artifacts and merge gates MUST use the repository-approved upstream Rust toolchain, not Ohm.
- Do not change `rust-toolchain.toml` to Ohm. Do not enable Ohm proc-macro/native-tool trust flags by default. See `docs/design-intelligence-workbench/tooling/ohm/README.md`.

## Pi Loop Mode execution
- `docs/design-intelligence-workbench/tooling/pi-loop-mode/README.md` is the canonical Pi unattended-loop adapter. Run only one approved phase per loop, from an isolated Git worktree.
- The loop MUST use `docs/design-intelligence-workbench/scripts/diw-python docs/design-intelligence-workbench/scripts/pi-loop-phase-check.py --phase N` with `--until-done`; a model-written `LOOP_DONE:` claim is not evidence.
- `needs_user_input` is a terminal handoff, not a passed phase. User phase-gate approval remains mandatory. Never advance phases automatically.
- Pi operational state under `.pi/loop/**` is allowed only for progress, assumptions, result records and evidence pointers; it does not widen any task's source-code `allowed_paths`.
- Because pi-loop-mode auto-continues after `LOOP_BLOCKED:`, do not use that marker for user-owned approval boundaries. Create a `needs_user_input` handoff and let the checker stop the current loop.

