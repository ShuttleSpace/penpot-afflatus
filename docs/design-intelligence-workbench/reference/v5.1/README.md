# Design Intelligence Workbench V5.1 — V4 对照修订稿

这是规范包，不是已实现的软件。基于上传的 V4 和此前 V5 进行对照，保留 V4 原件于 `reference/v4/`。V4 的 44 条 manifest 校验均通过；这只证明文件与清单一致，不证明内容正确。

## 阅读顺序
1. AGENTS.md：执行约束。
2. reconciliation/audit.md：差异、冲突与待批准事项。
3. reconciliation/implementation-addendum.md：补充实施约束与验收。
4. product/、architecture/、domain/、contracts/、design-ir/、penpot/。
5. implementation/phase-0/tasks.md：只在授权后执行 Phase 0。
6. reference/v4/：历史参考，按 audit.md 中的映射使用，不直接执行旧 SQL。

## 优先级
用户最新明确决定 > 本包 reconciliation 中明确的收敛规则 > V5 主规范 > V4 历史参考。冲突未解决时阻塞相关任务，不得自行选择。V4 Schema、SQL、Skills 均为待审候选，不视为已批准可直接运行。V5.1 是对照修订稿，完整接口 Schema 和逐任务细化仍待完成；不得将其宣称为全量实现规格。
