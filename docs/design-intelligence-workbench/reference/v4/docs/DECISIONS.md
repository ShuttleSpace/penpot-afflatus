# DECISIONS — Architecture Decision Records

## ADR-001：Local-first single-user Monorepo

**Status: Accepted**  
单用户本地部署，Rust Modular Monolith + 少量进程适配器，不建立微服务集群。

## ADR-002：第三方来源权限分级

**Status: Accepted**  
外部内容每种操作权限独立判定。未知权限默认拒绝；不通过 OCR/摘要/Embedding 绕过限制。

## ADR-003：Penpot 官方 MCP 作为设计编辑主通道

**Status: Accepted**  
不重写画布；用 Gateway、typed ChangeSet、审批和 Verify 访问官方能力。

## ADR-004：MVP 先 FTS5，向量检索后置

**Status: Accepted**  
先做数据质量、过滤和全文搜索，再做向量和视觉重排。

## ADR-005：Review Issue 先于原生评论同步

**Status: Accepted**  
评论 CRUD 按运行时能力探测；Review Issue 是可控降级方案。

## ADR-006：用户现有 Agent 提供模型推理

**Status: Accepted**  
不自建通用 Agent Runtime 或强制模型 API。

## ADR-007：Penpot Gateway 作为受控 MCP Client

**Status: Accepted**  
Agent 默认访问 Gateway，不直接暴露任意 `execute_code`。

## ADR-008：Machine Observation 与 Human Verified Knowledge 分离

**Status: Accepted**  
机器识别结果需保留置信度、模型版本和证据；人工修订不会被覆盖。

## ADR-009：Workbench 是唯一用户产品

**Status: Accepted**  
Engine 是核心业务；Penpot 是外部创作集成；Agent Kit 是 Skills/Rules/工具适配，不把三者定义为三个并列应用。

## ADR-010：Desktop UI 采用 GPUI + gpuikit，受 Prototype Gate 约束

**Status: Proposed / Prototype Gate**  
采用 Rust GPUI + `iamnbutler/gpuikit` 构建原生 Desktop-first Workbench，但 gpuikit/GPUI 仍需验证。Phase 0 必须测试 Gallery、Image Inspector、Drag & Drop、Accessibility、打包和跨平台构建；未通过则保留 Engine Core/API，替换 UI 层。

## ADR-011：Rust-first / Rust-only Core

**Status: Accepted**  
Workbench、Engine、API、MCP、CLI、任务编排、数据导入和存储全部以 Rust 实现。Bun/Node/TypeScript 不作为核心运行时依赖。允许在 Penpot Plugin 等外部平台强制要求时保留少量 TS/JS，但不得承载 Engine 业务逻辑、数据库所有权或第二套 API。

## ADR-012：Official Rust MCP SDK (`rmcp`)

**Status: Accepted, subject to host integration tests**  
使用官方 Rust MCP SDK 实现 Engine MCP Server 和 Penpot MCP Client/Gateway。先验证 `rmcp` stdio 与目标 Agent Host 的互操作，再扩展 Streamable HTTP。锁定版本并跟踪协议兼容性。

## ADR-013：Rust DTO 是契约来源

**Status: Accepted**  
Rust `serde`/`schemars` 类型是应用 DTO 与 MCP Tool Schema 的主要来源；生成 JSON Schema 快照用于外部 Bundle/API 互操作，运行 drift tests。避免维护互不一致的 Rust/TS 两份 DTO。

## ADR-014：Competitor References 与 Local Learning Corpus 分流

**Status: Accepted**  
Appllama/Mobbin/Refero/ScreensDesign/Page Flows/UI Notes 等商业或权利不明来源，默认只作为按任务即时参考；没有明确许可不得爬取、批量下载、持久化截图、OCR、Embedding 或建立索引。Engine 的本地学习/验收语料使用自制、合成或明确允许持久化和派生处理的素材。

## ADR-015：External Source Policy is operation-specific

**Status: Accepted**  
`display`、`transient_analysis`、`metadata_persist`、`binary_persist`、`derived_persist`、`embed`、`index`、`export` 逐项授权。访问可见不等于可下载；可研究不等于可本地训练/索引。
