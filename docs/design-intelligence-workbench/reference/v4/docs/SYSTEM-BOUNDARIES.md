# SYSTEM BOUNDARIES — 产品、核心与集成边界

## 1. 产品层级

1. **Workbench**：唯一用户产品和交互入口。
2. **Design Intelligence Core**：核心领域能力和数据所有者，全部 Rust 实现。
3. **Integrations**：Penpot Connector 与 Agent Kit 两种适配能力。

Agent Kit 不运行模型；Penpot Connector 不建立独立设计数据库；Workbench 不复制 Engine 业务逻辑。

## 2. Workbench

负责项目导航、资料浏览、导入状态、Research Board、设计决策查看、Penpot 连接状态、Review 和 Handoff。桌面 UI 使用 GPUI + gpuikit（通过 Prototype Gate 后定案），不直接打开数据库、不自行执行设计分析。

## 3. Design Intelligence Core

输入：用户自有素材、合成素材、明确授权的数据、公开许可资源、符合权限的即时 API/MCP 查询结果。

处理：来源策略、文件校验、导入、去重、OCR/CV、语义观察、标准化、知识管理、检索、Evidence、Project State。

输出：可解释的搜索结果、分析任务、Reference Set、Research Context、Handoff 数据。

独立运行：即使没有 Agent 或 Penpot，仍可导入、管理、搜索、导出和备份获准持久化的素材。

所有核心业务用例由 Rust Application 层实现。Rust Engine Service 是 SQLite 和 Asset Store 的唯一写入者；UI、CLI、MCP 复用同一 Application Use Cases。

## 4. Penpot Integration

负责发现官方 MCP 能力、连接 Session、Inspect、typed ChangeSet、审批、Apply、Verify、Preview Export 和 Review Anchor。Penpot 文件始终是正式设计稿的权威来源。

不负责：产品需求理解、风格选择、完整画布实现、通用素材知识库。官方 Penpot MCP 是上游依赖；本项目通过 Rust `rmcp` Client/Gateway 做受控连接。只有官方 Plugin API 强制要求时，才允许极少量 JS/TS 插件代码。

## 5. Agent Kit

提供 host-neutral Skills、Rules、Workflow Playbooks、MCP 工具说明和 Handoff 标准。由用户已有的 Codex、Cursor、Claude Code 等 Agent Host 提供模型推理与 Harness。MVP 不需要 Agent Kit 作为常驻服务器。

## 6. 契约与调用

| 调用方 | 目标 | 方式 | 限制 |
|---|---|---|---|
| Desktop UI | Rust Engine | 同进程 Application Facade，或认证 loopback HTTP + SSE | 不直接 SQL/文件系统 |
| CLI | Rust Application | 进程内调用 | 不复制业务逻辑 |
| Agent Host | Engine MCP | `rmcp` STDIO | 只暴露白名单业务工具 |
| Engine MCP | Rust Engine | Application Facade 或认证 loopback API | 不绕过应用层，不直写 DB |
| Agent Host | Penpot Gateway MCP | `rmcp` STDIO / 经验证的受支持传输 | 不暴露任意代码执行 |
| Penpot Gateway | Official Penpot MCP | `rmcp` Client | 动态探测工具/权限 |
| Engine | Media/Vision Provider | Rust Trait / 固定子进程 / 受控 HTTP | 不执行不可信命令 |

## 7. 单一事实来源

- 原始参考素材、许可和来源策略：Engine（仅包括允许持久化的内容）。
- 机器分析结果：Engine Observation 层；人工确认知识保留独立 provenance。
- Brief / Research / Decision / Workflow：Engine。
- 实际 Penpot 画布：Penpot。
- Penpot 同步映射、ChangeSet 和审计：Engine 保存引用与操作记录，Gateway 执行。
- Agent 对话：Agent Host；仅存必要的显式工作流 Checkpoint/Handoff。
- 外部竞品库受限内容：来源站点；本地默认只保留允许的 source link，不复制受限媒体及派生物。

## 8. 运行模式

| 模式 | Workbench | Engine Service | Agent | Penpot | 用途 |
|---|---|---|---|---|---|
| Library | 开/可选 | 开或嵌入 | 关 | 关 | 管理个人授权素材 |
| Research | 开 | 开 | 开 | 关 | 研究和方向决策 |
| Authoring | 开 | 开 | 开 | 开 | 创建/修改 Penpot |
| Handoff | 开 | 开 | 可选 | 可选 | 导出定稿规范 |
| Headless | 关 | 开 | 可选 | 可选 | API、批处理、测试 |

## 9. 边界原则

1. 以业务能力划分模块，以进程隔离处理运行时需要，不为微服务而拆分。
2. UI、CLI 和 Agent 共享同一套 Use Cases，不复制业务规则。
3. 同一个数据目录强制单一 Engine 写者。
4. 任何 Penpot 写入都经过权限校验、审计、审批和可恢复机制。
5. 未确认权限的外部内容不得持久化、索引或导出。
6. 访问资格和年龄/合同门槛不可绕过；不通过借用账号、伪造信息或代登录解决。
