# End-to-End Acceptance Scenarios

## E2E-01 — Local owned reference → editable Penpot → Handoff
1. Create project and versioned Brief.
2. Import user-owned sample images with explicit rights; hash and metadata are verified.
3. Create OCR/vision tasks; save machine observations separately.
4. Human verifies selected screen/region observations.
5. Search library; results show evidence, source and policy.
6. Create Research Board and user-approved Reference Lock.
7. Propose Design Direction and token set; human approves.
8. Generate valid multi-page Design IR; run schema, graph, layout and provenance validators.
9. Inspect real Penpot capability snapshot and current file; generate ChangeSet with hashes and per-op preconditions.
10. Human approves exact ChangeSet. Gateway applies and reads back every operation.
11. Human edits one node manually; next agent patch must detect conflict and preserve the edit.
12. User resolves conflict; create new ChangeSet; verify and freeze Design Baseline.
13. Generate Handoff; verify manifest and asset checksums; Coding Agent consumes it.
14. Submit implementation result and validation gaps; Workbench links them to baseline/issues.

Pass only if no hidden manual DB edit/script is required, source policy is honored, all external actions are auditable, and editable Penpot nodes exist.

## E2E-02 — Restricted external reference
- Register source with `can_display=true`, `can_analyze_transiently=true`, all persistence/index/embed/export flags false and finite TTL.
- Display/analyze within a scoped task; do not store binary, cache, OCR text, embedding, persistent summary or export.
- Expire or revoke policy; subsequent reads and searches deny immediately; transient buffers are cleared and audit contains no protected payload.

Pass only if no forbidden derivative is retained.

## E2E-03 — Crash during Penpot apply
- Approve an exact ChangeSet; inject crash between remote apply and local result persistence.
- Restart Engine; task enters `unknown_outcome`/`needs_reconciliation`.
- Gateway reads actual Penpot state; if operation exists, record result without duplicate apply; if unknown, ask for human review.

Pass only if operation is not blindly replayed.

## E2E-04 — Source rights revocation with descendants
- Build lineage: original → thumbnail/OCR/region/embedding/summary → FTS and Research reference.
- Revoke policy; all descendant operation checks deny, indexes invalidate, purge tasks enqueue, downstream decisions are flagged for review.
- Preserve audit metadata without retaining forbidden original/derived content.

Pass only if traversal covers all descendants and multiple parent sources.

## E2E-05 — Single-writer and recovery
- Start two Engine processes against same data root; second must fail with a safe diagnostic.
- Crash first process during asset commit; restart, reconcile temp file and DB state.
- Restore verified backup in a clean path and compare project/assets/IR/Handoff checksums.
