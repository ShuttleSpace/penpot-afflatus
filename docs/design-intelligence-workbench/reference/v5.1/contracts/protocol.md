# 契约规范

所有外部 DTO 包含 schema_version、request_id、project_id（适用时）、payload；响应包含 result 或结构化 error。错误包含 code、message、retryable、details；禁止在 details 暴露密钥。未知主版本拒绝，兼容扩展字段按版本策略处理。

应用端口（逻辑签名，非已实现 API）：
- ImportSource(input, rights) → SourceVersion + Evidence[]
- AnalyzeEvidence(evidence_ids, capability, budget) → TaskId
- ReviewObservation(id, expected_version, decision) → ObservationVersion
- SearchKnowledge(query, filters, cursor, limit) → Page
- CreateDesignIR(brief_version, decision_versions) → IRVersion
- PreviewPenpotChange(ir_version, target, expected_snapshot) → ChangePlan
- ApplyPenpotChange(plan_id, approval, idempotency_key) → OperationStatus
- ApproveBaseline(ir_version, review_id) → Baseline
- ExportHandoff(baseline_id) → HandoffManifest
- SubmitVerification(baseline_id, report) → ReviewId

所有写操作执行授权、版本检查与审计。并发冲突返回 conflict；无权限返回 forbidden；外部结果未知返回 reconciliation_required。分页必须有稳定排序与上限。MCP、CLI、GUI 共用服务，传入各自身份与授权范围。

Phase 1 将上述逻辑契约落为版本化 JSON Schema 与 Rust 类型，配正反例和兼容测试；不得把本页当成已存在的实现。
