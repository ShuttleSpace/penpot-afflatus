# Decision Register — 104 confirmed decisions

本登记按 11 轮已确认决策归纳，完整选项讨论保留在会话历史；本文是实施约束摘要。

| 主题 | 已确认决策 | 工程约束 |
|---|---|---|
| 产品定位 / Q1–14 | 设计研究→知识→决策→创作→评审→交付闭环；项目与全局知识并存；证据驱动 | Research-first；事实/推断/人工确认分离；用户对重要方向做最终批准 |
| 来源 / Q15–21 | 多来源统一导入；细粒度权利；来源版本和溯源；冲突有条件并存 | SourcePolicy 每种操作独立授权；unknown deny；派生数据继承策略 |
| 智能分析 / Q22–30 | 层级化场景树；页面/流程/系统设计；多模态检索；反馈闭环 | L1–L3 稳定优先；L4–L5 辅助；模型输出不得自动成为确认事实 |
| Agent / Q31–40 | 外部 Agent Host + MCP/CLI/API；任务图；多角色；检查点和权限 | Engine 不自研通用 Runtime；外部副作用可审计、可恢复、有人类审批 |
| Penpot / Q41–50 | Penpot 可编辑项目；独立 Design IR；增量写入；保护人工修改 | Penpot 为设计文档真相；ChangeSet 必须审批、前置条件与读回验证 |
| Handoff / Q51–60 | 结构化交付、组件契约、平台适配、验收基线 | Design Handoff 版本化、可验证、可回溯；业务代码由 Coding Agent 实现 |
| UX / Q61–72 | 项目工作空间、渐进式引导、多种输入、Research Board、任务中心、多窗口、专业视觉设计 | 工作台围绕 Projects/Library/Import/Research/Project/Review/Handoff/Settings 组织 |
| 工程 / Q73–88 | Rust 模块化单体、SQLite+资产库、任务 DAG、Capability Router、细粒度权限 | Domain 隔离；SQLite 单写者；持久化队列；扩展隔离；本地优先 |
| MVP / Q89–104 | 移动端多页面优先；Phase 0–7；端到端验收；Non-goals | Phase 0 技术验证先行；不以功能数量/模型分数代替产品闭环验收 |

## Binding decisions
- 一个 Workbench + 一个 Engine；Penpot 与 Agent Host 是外部系统，不拆成三个用户产品。
- 本地原创/自制/开放许可/明确授权数据可进入持久知识库。商业参考平台的限制内容默认仅在许可允许范围内短时分析，不持久化二进制、文本索引、Embedding 或衍生摘要。
- “来源链接可访问”不等于“允许下载、分析、保存或再分发”。每种操作单独授权。
- GPUI + gpuikit 必须通过 Phase 0 Prototype Gate；不能把“推荐选择”误写成“技术已验证”。
- Rust DTO + schemars 是 Schema 唯一来源；外部 JSON Schema 是生成快照。
