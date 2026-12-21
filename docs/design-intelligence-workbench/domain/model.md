# Domain Model — normative boundaries

## Ownership contexts

| Context | Authoritative aggregates | External truth |
|---|---|---|
| Project | Project, DesignBrief, WorkflowRun, ResearchRun, Decision, ReviewIssue, Handoff | None |
| Source & Rights | Source, SourcePolicy, SourceItem, PolicySnapshot | Source provider terms/access remain external |
| Asset & Import | ImportBatch, Asset, AssetDerivative, AssetLineage, AnalysisTask | Original source remains external unless storage is allowed |
| Knowledge | App, Screen, Flow, ComponentPattern, StyleProfile, MotionSpec, ScreenRegion | Evidence references source/asset; confirmed knowledge is Engine-owned |
| Provenance | Evidence, ExtractionObservation, VerificationEvent | External source observation is never overwritten |
| Penpot Gateway | PenpotLink, SessionRef, EntityMapping, ChangeSet, OperationLog | Penpot owns file/page/node/component/prototype truth |
| Handoff | HandoffManifest, HandoffArtifact | Target code repository owns implementation truth |
| Infrastructure | Job, IdempotencyRecord, AuditEvent, OutboxEvent, CapabilityGrant | OS credential vault owns secrets |

## Aggregate rules
1. Project is the lifecycle root for Brief, Research, decisions, reviews, Penpot links and Handoffs.
2. SourcePolicy is immutable by version. Updating policy creates a new snapshot; older evidence keeps the snapshot used at capture time.
3. Asset binary is content-addressed by SHA-256. Metadata identity (`asset_id`) is separate from the digest. Identical bytes may be deduplicated only if rights/ownership constraints permit sharing.
4. AssetDerivative must reference all parents in `asset_lineage_edges`; `derived_from_asset_id` remains a legacy single-parent compatibility field only.
5. ExtractionObservation is append-only and never mutates confirmed Screen/Pattern fields. Human verification creates a separate VerificationEvent and optional confirmed projection.
6. DesignDecision must link one or more evidence references or explicitly declare `evidence_gap_reason` and require human approval.
7. Penpot entities are references, not copied source documents. Local `snapshot_hash` is a stale-detection token, not an editable duplicate.
8. ChangeSet is immutable after validation/approval except state/result metadata. A new intent creates a new ChangeSet.
9. Handoff is an immutable versioned snapshot. Re-export creates a new version; it does not rewrite previous deliveries.
10. Workflow checkpoint stores current stage and explicit approved context, never hidden chain-of-thought.

## Lifecycle states
- Source policy: `unknown → pending_review → approved | restricted | denied → expired | revoked`.
- Asset: `staged → rights_pending → eligible → indexed`; other terminal/holding states: `quarantined`, `expired`, `deletion_pending`, `deleted`.
- Observation: `machine_extracted → human_verified | rejected | superseded`.
- Job: `queued → running → succeeded | failed | cancelled`; retry returns to `queued` under a new attempt counter.
- ChangeSet: `draft → validated → awaiting_approval → approved → applying → partially_applied | applied → verified`; alternatives `rejected`, `blocked`, `failed`, `needs_reconciliation`, `cancelled`.
- Handoff: `draft → generated → validated → approved → superseded`.

## Data that must never be stored in Engine DB
- OAuth/API tokens, cookies, Penpot secret/session credentials, raw provider keys.
- Agent hidden reasoning / chain-of-thought or automatic full chat transcript.
- Proprietary asset bytes, OCR text, screenshots, embeddings, summaries or exports when SourcePolicy disallows that operation.
