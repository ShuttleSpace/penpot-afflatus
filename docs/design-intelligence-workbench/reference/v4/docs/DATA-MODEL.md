# DATA MODEL — 三子系统数据边界

## 1. 所有权原则

- Engine 拥有设计参考知识、资产、来源策略、Evidence、Research 和 Workflow 状态。
- Penpot 文件拥有正式设计源数据；本地仅保存 File/Page/Node 引用、映射、ChangeSet 和操作日志。
- Agent Host 拥有模型对话上下文；系统仅保存阶段 Checkpoint、已批准决策和必要事件，不持久化完整思维链或全部聊天记录。

## 2. 核心实体

| 域 | 实体 | 归属 |
|---|---|---|
| Project | Project / DesignBrief / WorkflowRun | Engine |
| Source | Source / SourcePolicy / SourceItem | Engine |
| Import | ImportBatch / Asset / AssetDerivative / AnalysisTask | Engine |
| Knowledge | App / Flow / Screen / Region / ComponentPattern / StyleProfile / MotionSpec | Engine |
| Provenance | Evidence / ExtractionObservation / Verification | Engine |
| Research | ResearchRun / ResearchResult / ReferenceLock / DesignDecision | Engine |
| Penpot | PenpotLink / SessionRef / PageNodeMapping / ChangeSet / OperationLog | Penpot Gateway |
| Review | ReviewIssue / ReviewEvent | Engine（带 Penpot Anchor） |
| Handoff | Handoff / Manifest | Engine |

## 3. 来源政策字段

```json
{
  "can_display": false,
  "can_analyze_transiently": false,
  "can_store_metadata": false,
  "can_persist_binary": false,
  "can_cache": false,
  "can_index_text": false,
  "can_store_derived_summary": false,
  "can_embed": false,
  "can_export": false,
  "requires_attribution": true,
  "retention_ttl_seconds": 0,
  "policy_version": "reviewed-version",
  "evidence_url": "https://example.com/terms"
}
```

每项权限独立审核，未知值一律 false。法律/条款判断由人工复核，Policy 只是系统执行的操作配置。

## 4. ExtractionObservation

存放机器视觉/OCR/模型抽取，不直接改写 Screen 或 Pattern 的人工确认字段：

- `asset_id`、`analysis_task_id`、`observation_type`
- `payload_json`、`confidence`、`extraction_method`
- `model_provider`、`model_name`、`model_version`、`prompt_version`
- `verification_status`：`machine_extracted | human_verified | rejected`
- `policy_snapshot_id`、`created_at`

## 5. Penpot 引用

不保存 Penpot 文件全量节点树作为第二份真相。只保存：
- Penpot instance/domain reference；
- `file_ref`、`session_ref`（短期引用，可失效）；
- `page_ref`、`node_ref`；
- Engine entity 到 Penpot entity 的 Mapping；
- 最近读取的 snapshot hash 和过期时间；
- ChangeSet / 操作日志 / Verify 结果。

MCP Key/OAuth Token 永不进入 SQLite。

## 6. Workflow State

WorkflowRun 保存：`workflow_type`、`current_stage`、`status`、`context_version`、`checkpoint_json`、`started_at`、`updated_at`。WorkflowEvent 保存用户批准、Research 完成、ChangeSet 应用、Review 关闭等状态事实。不存储完整模型内部推理过程。

## 7. 检索索引策略

- FTS5：App 名、Screen 名、描述、OCR 文本、Pattern、Style、Decision。
- Metadata SQL：platform、category、screen_type、verified status、source policy。
- Vector：仅 `can_embed=true` 的内容；向量记录必须关联原始实体和 policy snapshot。
- 派生删除：从 Asset lineage 追踪缩略图、OCR、Regions、Embeddings、摘要和 Evidence，按许可要求清除或失效。
