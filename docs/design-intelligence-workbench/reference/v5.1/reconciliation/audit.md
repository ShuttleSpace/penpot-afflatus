# V4 → V5.1 文件级审查

## 审查范围
输入：V4 ZIP（45 文件，44 条 SHA-256 清单全部匹配）与 V5 ZIP。V5 的决策登记是主题摘要，不能还原未提供的逐题原文。以下是规范对照，不是运行验证或法律核查。

## 主要差异与处置

| V4 内容 | V5 情况 | 处置 |
|---|---|---|
| VISION、PRD | 产品定位保留，细节压缩 | V4 的用户任务、北极星指标和页面能力作为补充 |
| ENGINE-SPEC | 数据入口、图像分析、搜索细节不足 | 保留端口、文件安全、分析分层；以 V5 权限和版本规则为准 |
| LEARNING-DATA-BOOTSTRAP | 样本计划和双通道缺失 | 纳入首批原创/许可语料与即时参考分流 |
| SOURCE-POLICY | 权限原则保留 | 补齐操作级策略、派生沿袭、过期与撤销 |
| DATA-MODEL、SQL | V5 只有领域摘要 | V4 SQL 作为设计参考，不直接执行；先完成迁移设计 |
| API-CONTRACTS | V5 只有逻辑签名 | 保留端点与工具清单为候选，需补全 DTO、权限、错误和兼容测试 |
| PENPOT-INTEGRATION / WORKFLOW | V5 保留核心流程 | 补会话选择、能力探测、Review Issue、审批与断线核对 |
| AGENT-INTEGRATION、10 Skills | V5 未完整携带 | 保留原 Skills，按现行权限与工具契约审查后启用 |
| TECH-STACK-DECISION | V5 简化 | 保留 Rust-first、rmcp、GUI Gate、OCR 对比和依赖治理 |
| REFERENCE-RESEARCH | V5 未完整携带 | 仅作历史来源记录，接入前重新核查条款，不视为现时授权 |
| IMPLEMENTATION-PLAN | 阶段编号不同 | 采用 V5 Phase 0–7；旧阶段仅参考，不并行执行 |
| TEST-PLAN | V5 测试摘要 | 保留恶意文件、权限、单写者、恢复与真实集成测试 |
| 11 个 JSON Schema / 2 示例 | V5 契约不完整 | 保留候选；核对字段、版本、约束后生成正式 Rust DTO 快照 |
| AGENTS、README、MANIFEST | 入口与约束更新 | V5.1 为执行入口；V4 清单只验证历史原件 |

## 必须先解决的冲突
1. V4 把 Penpot Gateway 列为部分数据的所有者；V5 统一由 Engine 持久化映射与审计，Penpot 文件仍为画布权威。
2. V4 Phase 1–5 与 V5 Phase 1–7 不同，采用 V5 阶段编号。
3. V4 的部分分析等级与 V5 L1–L5 命名不同；以能力描述映射，不按数字直接转换。
4. V4 的隔离区不等于允许保存未知许可的二进制；无持久化许可时只保留获准的最小引用或拒绝导入。
5. V4 的策略字段存在命名差异（can_index_text / can_index、can_store_ocr）；须在契约阶段统一，不能默认为互相授权。
6. V4 的 schema 与 SQL 不是 V5 已批准迁移；必须检查约束、删除沿袭、租户/项目范围、幂等与版本字段。
7. V4 中具体网站条款和工具能力为历史记录；实际连接前重新核查，未核实保持关闭。
8. V5 对完整 Schema、任务细化仍不足；Phase 0 可执行，后续阶段须补齐契约并获批准。
