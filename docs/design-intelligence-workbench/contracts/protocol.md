# API / MCP / Event Protocol — V6 normative contract

## Common rules
- REST base `/api/v1`; JSON UTF-8; `snake_case`; timestamps RFC3339 UTC; IDs opaque strings.
- Success envelope `{ "data": T, "meta": { "request_id", "api_version", "warnings?" } }`; error envelope `{ "error": ErrorDto, "meta": MetaDto }`.
- All list APIs use opaque cursor pagination (`items`, `next_cursor`, `limit`). Cursor is scoped to filters/sort and must not be client-constructed.
- Mutating API calls require `Idempotency-Key` (or MCP `idempotency_key`) except explicitly documented ephemeral operations. Same key+scope+same body replays prior result; same key+different body returns `IDEMPOTENCY_KEY_REUSED`.
- Conditional updates accept `If-Match` / `expected_version`. Mismatch returns `VERSION_CONFLICT`.
- REST errors use stable `code`, safe `message`, typed `details`, `retryable`, and `correlation_id`. Never include secrets or protected source content in errors.
- DTOs live in Rust `contracts`; `serde` + `schemars` produce the committed JSON Schema snapshots. CI fails on unreviewed schema drift.

## REST resource groups
| Group | Methods / path | Use case |
|---|---|---|
| Projects | GET/POST `/projects`; GET/PATCH `/projects/{id}`; POST `/projects/{id}/archive` | list/create/get/update/archive |
| Brief | GET/PUT `/projects/{id}/brief` | versioned DesignBrief update |
| Sources | GET/POST `/sources`; GET `/sources/{id}/policy`; POST `/sources/{id}/recheck-policy` | source registry and review requests; no automatic terms scraping |
| Imports | POST `/imports`; GET `/imports/{id}`; POST `/imports/{id}/cancel` | user-selected import manifest |
| Assets | GET `/assets`; GET `/assets/{id}`; GET `/assets/{id}/preview`; DELETE `/assets/{id}` | rights-filtered listing and controlled asset access |
| Analysis | POST `/assets/{id}/analysis-tasks`; GET `/analysis-tasks/{id}`; POST `/analysis-tasks/{id}/result`; POST `/analysis-tasks/{id}/verify` | task, observation submission, human verification |
| Library | GET `/library/apps|screens|flows|patterns`; POST `/library/search` | cursor-based mixed retrieval |
| Research | POST `/projects/{id}/research-runs`; GET `/research-runs/{id}`; POST `/projects/{id}/reference-locks` | evidence package and reference lock |
| Decisions | POST/GET `/projects/{id}/design-decisions` | proposed/approved decision records |
| Workflow | POST `/projects/{id}/workflow-runs`; GET `/workflow-runs/{id}`; PATCH `/workflow-runs/{id}/checkpoint` | checkpoint only, no chat transcript |
| Review | GET/POST `/projects/{id}/review-issues`; PATCH `/review-issues/{id}` | human feedback and issue lifecycle |
| Penpot | GET/POST `/projects/{id}/penpot-links`; POST `/penpot/changesets`; GET `/penpot/changesets/{id}`; POST `/{id}/approve|apply|verify` | typed ChangeSet workflow only |
| Handoff | POST `/projects/{id}/handoffs`; GET `/handoffs/{id}`; GET `/handoffs/{id}/manifest` | immutable output |
| Jobs | GET `/jobs/{id}`; POST `/jobs/{id}/cancel` | durable job status |

## Engine MCP tools (`di_*`)
Read-only: `di_list_projects`, `di_get_project`, `di_get_design_brief`, `di_search_design`, `di_get_app`, `di_get_screen`, `di_get_flow`, `di_get_pattern`, `di_get_evidence`, `di_get_analysis_task`, `di_get_workflow_checkpoint`, `di_get_review_issues`, `di_get_handoff_manifest`.

Controlled writes: `di_create_project`, `di_update_design_brief`, `di_import_user_assets`, `di_create_analysis_task`, `di_submit_analysis_result`, `di_verify_observation`, `di_save_design_decision`, `di_lock_references`, `di_create_review_issue`, `di_update_workflow_checkpoint`, `di_export_handoff`.

Forbidden tools: `di_scrape_site`, `di_bulk_download`, `di_bypass_auth`, `di_run_arbitrary_sql`, `di_execute_shell`, arbitrary filesystem access, unrestricted URL fetch.

## Penpot Gateway MCP (`dp_*`)
`dp_list_sessions`, `dp_select_session`, `dp_get_capabilities`, `dp_inspect_file`, `dp_inspect_page`, `dp_get_design_system`, `dp_export_preview`, `dp_create_changeset`, `dp_get_changeset`, `dp_approve_changeset`, `dp_apply_changeset`, `dp_verify_changeset`, `dp_get_review_context`.

The typed `PenpotOperation` allowlist includes `create_page`, `create_frame`, `create_shape`, `create_text`, `create_image`, `create_component`, `create_component_instance`, `set_design_token`, `set_prototype_interaction`, `update_node` and high-risk `delete_node`. Unsupported operations fail closed. Only typed `PenpotOperation` enums from the allowlist may compile to upstream MCP operations. No raw `execute_code` or user-supplied JavaScript is exposed. Capability absence returns `CAPABILITY_UNAVAILABLE`.

## ChangeSet lifecycle
`draft → validated → awaiting_approval → approved → applying → applied|partially_applied → verified`; also `rejected|blocked|failed|needs_reconciliation|cancelled`.
Approval binds to `(changeset_id, content_hash, base_snapshot_hash, approver, approved_at)`. Any content change invalidates approval. Before apply, verify base snapshot and operation preconditions. After each operation, persist result by unique `operation_id`. If outcome is uncertain, read current Penpot state; do not replay blindly. If manual edits changed targeted fields, enter `needs_reconciliation`.

## Error taxonomy
| Code | HTTP | Retryable | Meaning |
|---|---:|---:|---|
| `VALIDATION_ERROR` | 400 | no | schema/domain validation failed |
| `UNAUTHENTICATED` | 401 | no | caller identity/capability missing |
| `FORBIDDEN` | 403 | no | capability/resource/action denied |
| `NOT_FOUND` | 404 | no | resource not visible or missing |
| `CONFLICT` | 409 | no | lifecycle or uniqueness conflict |
| `VERSION_CONFLICT` | 409 | conditional | optimistic version stale |
| `IDEMPOTENCY_KEY_REUSED` | 409 | no | same key, different body |
| `POLICY_BLOCKED` | 403 | no | source policy forbids operation |
| `RIGHTS_REVIEW_REQUIRED` | 409 | no | human rights review required |
| `SOURCE_AUTH_REQUIRED` | 401 | no | external source auth needed |
| `SOURCE_RATE_LIMITED` | 429 | yes | provider throttling |
| `CAPABILITY_UNAVAILABLE` | 501 | no | external integration lacks capability |
| `PENPOT_NOT_CONNECTED` | 503 | yes | Penpot unavailable/unconfigured |
| `PENPOT_SESSION_REQUIRED` | 409 | no | active session selection required |
| `CHANGESET_NOT_APPROVED` | 403 | no | exact ChangeSet not approved |
| `STALE_BASE_SNAPSHOT` | 409 | no | base state changed |
| `PARTIAL_APPLY` | 409 | reconcile | some operations applied; state must be read back |
| `NEEDS_RECONCILIATION` | 409 | reconcile | actual external state uncertain/diverged |
| `STORAGE_QUOTA_EXCEEDED` | 507 | no | disk limit reached |
| `JOB_FAILED` | 500 | by policy | durable job failed |
| `INTERNAL_ERROR` | 500 | no | unexpected error; safe message only |

## Resource URIs
Optional read-only resources: `di://projects/{id}/brief`, `di://projects/{id}/research/{run_id}`, `di://assets/{id}/metadata`, `di://projects/{id}/handoff/{version}/manifest`. Resource resolution still enforces SourcePolicy and grants.
