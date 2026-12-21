# Rust DTO and Validation Map

## Source-of-truth rule
The canonical Rust types below are implementation targets in `crates/contracts`. Domain entities remain separate from transport DTOs. Never serialize SQLx row structs directly. `schemars` generation writes snapshots to `docs/design-intelligence-workbench/contracts/schemas/`; include schema `$id`, `title`, `description`, and `additionalProperties: false` for closed input DTOs.

## Canonical DTO inventory
| Rust type | Schema snapshot | Required fields / validation |
|---|---|---|
| `ApiMetaDto` | `meta.schema.json` | request_id, api_version; timestamp optional |
| `ApiErrorEnvelope` / `ErrorDto` | `error.schema.json` | code, message, retryable; details object; correlation_id |
| `PageDto<T>` | `page.schema.json` | items, next_cursor, limit; cursor opaque |
| `ProjectDto` / `CreateProjectRequest` | `project.schema.json` | id/name/status/platforms/version/timestamps; name 1–120 |
| `DesignBriefDto` | `design-brief.schema.json` | project_id/version/content; facts/assumptions/open_questions separated |
| `SourcePolicyDto` | `source-policy.schema.json` | all operation flags explicit; missing flag invalid in V6 |
| `AssetDto` | `asset.schema.json` | hash, MIME, bytes, origin, rights_state, policy_snapshot |
| `EvidenceDto` | `evidence.schema.json` | claim/source_ref/captured_at/verification/confidence |
| `ObservationDto` | `observation.schema.json` | task/asset/type/payload/confidence/provider/model/prompt/status |
| `ScreenDto` | `screen.schema.json` | name/platform/type/state/evidence refs; no machine result mutation |
| `FlowDto` | `flow.schema.json` | ordered steps, user action, system response and evidence refs |
| `PatternDto` | `pattern.schema.json` | problem, structure, variants, when/when-not, tradeoffs |
| `PenpotOperationDto` | `penpot-operation.schema.json` | discriminated operation enum; payload typed per variant |
| `ChangeSetDto` | `changeset.schema.json` | base hash, operations, approval, lifecycle state |
| `HandoffManifestDto` | `handoff-manifest.schema.json` | project/version/design baseline/artifacts/requirements/validation |
| `WorkflowTaskDto` | `workflow-task.schema.json` | task type/state/dependencies/idempotency/attempts |
| `DesignIrDocumentDto` / `DesignIrNodeDto` | `design-ir.schema.json` and `node.schema.json` | schema_version/document_id/root/pages/tokens/components |

| `SourceDto` / `SourceItemDto` | `source.schema.json`, `source-item.schema.json` | origin/access mode/status and captured policy snapshot/TTL |
| `AppDto` | `app.schema.json` | name/platforms/source provenance/metadata/evidence refs |
| `ScreenRegionDto` | `screen-region.schema.json` | region tree, coordinate space, bbox, confidence, verification |
| `StyleProfileDto` | `style-profile.schema.json` | platform, keywords, visual attributes, rules, evidence and status |
| `MotionSpecDto` | `motion-spec.schema.json` | trigger/type/duration/easing/estimation/evidence |
| `DesignDecisionDto` | `design-decision.schema.json` | decision/rationale/alternatives/evidence/evidence-gap/approval state |
| `ResearchRunDto` / `ResearchResultDto` | `research-run.schema.json`, `research-result.schema.json` | resumable query plan, score breakdown, limitations and evidence |
| `ReferenceLockDto` | `reference-lock.schema.json` | locked refs, purpose, policy snapshots and human approval |
| `ReviewIssueDto` | `review-issue.schema.json` | feedback, anchors, criteria and lifecycle |
| `PenpotLinkDto` / `PenpotEntityMappingDto` | `penpot-link.schema.json`, `penpot-mapping.schema.json` | external refs, capability snapshot and ownership mapping |
| `AssetDerivativeDto` | `asset-derivative.schema.json` | source asset, derivative type, policy snapshot, TTL |
| `JobDto` / `WorkflowRunDto` | `job.schema.json`, `workflow-run.schema.json` | durable status, leases, retries and checkpoint |
| `AuditEventDto` / `VerificationEventDto` | `audit-event.schema.json`, `verification-event.schema.json` | append-only actor action and human verification |

## Rust representation conventions
- IDs: newtype wrappers (`ProjectId`, `AssetId`, etc.) over validated string/UUID representation; no interchangeable raw IDs in domain code.
- Hashes: `Sha256Digest` exactly 64 lowercase hex chars.
- Timestamps: UTC `DateTime<Utc>` serialized RFC3339.
- Bounded confidence: `f32` with validation `0.0..=1.0`; reject NaN/infinity.
- URLs: parsed URL type; credentials, fragments containing tokens, and non-allowlisted schemes rejected.
- Paths in DTOs: logical asset refs only; never accept arbitrary absolute filesystem paths from MCP.
- Enums: serialize snake_case; unknown enum variants are rejected for write requests; read DTOs may preserve unknown future values only via explicit compatibility wrapper.
- JSON payloads: use typed nested DTOs; `serde_json::Value` only for extension metadata that has a separate schema and size limit.

## Validation layers
1. Serde/schema shape validation.
2. Domain validation (state machine, IDs, confidence, coordinate systems).
3. Authorization and SourcePolicy validation.
4. Persistence constraints (FK, uniqueness, transaction).
5. External capability/precondition validation before external side effects.

## Compatibility
- `/api/v1` is additive within minor schema revisions. Removing/renaming fields or changing semantics requires `/api/v2` or explicit compatibility window.
- Schema `x-contract-version` is semver; `$id` is stable.
- `deprecated` fields retain read compatibility for at least one major API version; do not write legacy-only fields after migration is complete.
- Contract tests compare generated schemas against committed snapshots and validate example bundles.
