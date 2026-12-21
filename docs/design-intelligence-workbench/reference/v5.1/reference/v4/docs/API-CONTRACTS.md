# API CONTRACTS — Rust Engine REST / rmcp MCP 与 Penpot Gateway MCP

## 1. 通用规则

- REST Base：`/api/v1`；JSON UTF-8；字段 `snake_case`。
- 成功：`{ "data": ..., "meta": ... }`；失败：`{ "error": { "code", "message", "details", "retryable" } }`。
- 列表支持 cursor pagination；写请求支持 `Idempotency-Key`。
- Rust `serde` / `schemars` DTO 是契约来源；从 Rust 类型生成 JSON Schema 快照供外部 Bundle 与工具互操作，并执行 drift tests。
- 仅本地访问；默认监听 loopback。

## 2. Engine REST API

### Projects / Briefs

| Method | Path | 用途 |
|---|---|---|
| GET/POST | `/projects` | 列出/创建项目 |
| GET/PATCH | `/projects/:id` | 读取/更新项目 |
| GET/PUT | `/projects/:id/brief` | 读取/更新 Design Brief |
| POST | `/projects/:id/archive` | 归档项目 |

### Sources / Imports / Assets

| Method | Path | 用途 |
|---|---|---|
| GET/POST | `/sources` | 来源列表/登记 |
| GET | `/sources/:id/policy` | 查看当前策略快照 |
| POST | `/sources/:id/recheck-policy` | 标记需人工复核，不自动抓取条款 |
| POST | `/imports` | 创建 ImportBatch |
| GET | `/imports/:id` | 查看导入进度 |
| POST | `/imports/:id/cancel` | 取消导入 |
| GET | `/assets` | 资产列表 |
| GET | `/assets/:id` | 资产元数据和权限 |
| GET | `/assets/:id/preview` | 受控预览 |
| DELETE | `/assets/:id` | 删除并处理派生数据 |

### Analysis

| Method | Path | 用途 |
|---|---|---|
| POST | `/assets/:id/analysis-tasks` | 创建 OCR/视觉分析任务 |
| GET | `/analysis-tasks/:id` | 获取分析任务和受控上下文 |
| POST | `/analysis-tasks/:id/result` | 提交符合 Schema 的 Observation |
| POST | `/analysis-tasks/:id/verify` | 人工确认/驳回提取结果 |

### Knowledge / Retrieval / Research

| Method | Path | 用途 |
|---|---|---|
| GET | `/library/apps` | App 搜索 |
| GET | `/library/screens` | Screen 搜索 |
| GET | `/library/flows` | Flow 搜索 |
| GET | `/library/patterns` | Pattern 搜索 |
| POST | `/library/search` | 混合检索 |
| POST | `/projects/:id/research-runs` | 创建 Research Run |
| GET | `/research-runs/:id` | 读取研究结果/证据 |
| POST | `/projects/:id/reference-locks` | 锁定参考 |
| POST | `/projects/:id/design-decisions` | 保存设计决策 |

### Workflow / Review / Handoff

| Method | Path | 用途 |
|---|---|---|
| POST | `/projects/:id/workflow-runs` | 创建工作流状态记录 |
| PATCH | `/workflow-runs/:id/checkpoint` | 写入阶段 Checkpoint |
| GET | `/workflow-runs/:id` | 恢复当前阶段 |
| GET/POST | `/projects/:id/review-issues` | 查询/创建 Review Issue |
| PATCH | `/review-issues/:id` | 更新状态和解释 |
| POST | `/projects/:id/handoffs` | 生成 Handoff 包 |
| GET | `/handoffs/:id` | 导出结果 |

## 3. Engine MCP — `di_*`

### Read Tools

- `di_list_projects`
- `di_get_project`
- `di_get_design_brief`
- `di_search_design(query, filters, limit)`
- `di_get_app(app_id)`
- `di_get_screen(screen_id)`
- `di_get_flow(flow_id)`
- `di_get_pattern(pattern_id)`
- `di_get_evidence(evidence_ids)`
- `di_get_analysis_task(task_id)`
- `di_get_workflow_checkpoint(project_id)`
- `di_get_review_issues(project_id, status?)`

### Controlled Write / Job Tools

- `di_create_project(input)`
- `di_update_design_brief(project_id, brief)`
- `di_import_user_assets(manifest)` — 只处理用户明确选择的本地资产。
- `di_create_analysis_task(asset_id, analysis_profile)`
- `di_submit_analysis_result(task_id, observation)`
- `di_verify_observation(observation_id, decision)`
- `di_save_design_decision(input)`
- `di_lock_references(project_id, reference_ids)`
- `di_create_review_issue(input)`
- `di_update_workflow_checkpoint(input)`
- `di_export_handoff(project_id, options)`

不提供 `di_scrape_site`、`di_bulk_download`、`di_bypass_auth`、`di_run_arbitrary_sql`、`di_execute_shell`。

## 4. Penpot Gateway MCP — `dp_*`

- `dp_list_sessions`
- `dp_select_session(session_ref)`
- `dp_get_capabilities(session_ref)`
- `dp_inspect_file(session_ref, file_ref?)`
- `dp_inspect_page(session_ref, page_ref)`
- `dp_get_design_system(session_ref, page_ref?)`
- `dp_export_preview(session_ref, target_ref, format)`
- `dp_create_changeset(input)`
- `dp_get_changeset(changeset_id)`
- `dp_approve_changeset(changeset_id, approval_context)`
- `dp_apply_changeset(changeset_id)`
- `dp_verify_changeset(changeset_id)`
- `dp_get_review_context(project_id, review_issue_id)`

不得向外部 Agent 暴露 `execute_code` 原始工具；Gateway 内部可以调用官方 MCP 的工具，但只执行由白名单 Operation 编译出的代码/调用。

## 5. Penpot ChangeSet DTO

```json
{
  "project_id": "uuid",
  "penpot_link_id": "uuid",
  "session_ref": "session-reference",
  "file_ref": "file-reference",
  "base_snapshot_hash": "sha256",
  "operations": [
    {
      "operation_id": "op-001",
      "type": "create_page",
      "target_ref": "file",
      "payload": {"name": "01 - Dashboard"},
      "precondition": {"page_name_not_exists": true},
      "expected_result": {"page_exists": true},
      "risk": "low"
    }
  ],
  "impact_summary": "新增一个页面，不修改现有内容。",
  "requires_approval": true
}
```

状态包括：`draft | validated | awaiting_approval | approved | applying | partially_applied | applied | verified | rejected | blocked | failed | needs_reconciliation | cancelled`。

## 6. Error Codes

`VALIDATION_ERROR`、`NOT_FOUND`、`CONFLICT`、`POLICY_BLOCKED`、`RIGHTS_REVIEW_REQUIRED`、`SOURCE_AUTH_REQUIRED`、`SOURCE_RATE_LIMITED`、`CAPABILITY_UNAVAILABLE`、`PENPOT_NOT_CONNECTED`、`PENPOT_SESSION_REQUIRED`、`CHANGESET_NOT_APPROVED`、`STALE_BASE_SNAPSHOT`、`PARTIAL_APPLY`、`JOB_FAILED`、`STORAGE_QUOTA_EXCEEDED`、`INTERNAL_ERROR`。

## 7. MCP Resources

可选暴露只读 Resource：
- `di://projects/{id}/brief`
- `di://projects/{id}/research/{run_id}`
- `di://assets/{id}/metadata`
- `di://projects/{id}/handoff/{version}/manifest`

Resource 不能绕过 SourcePolicy。对受限来源只给允许的引用/元数据，不返回本地二进制。

## 8. 版本与兼容

Engine DTO 与 Penpot Gateway DTO 独立版本化。官方 Penpot MCP 变化由 `penpot-client` Adapter 适配，不要求 Agent Skill 随每次上游工具变化重写。未支持能力使用 `CAPABILITY_UNAVAILABLE`，不可静默模拟。
