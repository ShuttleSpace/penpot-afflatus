# Source Rights and Derived-Data Lineage

## Per-operation permission vector
The following fields are independent booleans and default to `false`: `can_display`, `can_analyze_transiently`, `can_store_metadata`, `can_persist_binary`, `can_cache`, `can_index_text`, `can_store_derived_summary`, `can_embed`, `can_export`. `requires_attribution` defaults true. `retention_ttl_seconds` defaults zero unless explicitly reviewed. A general `approved` label does not implicitly set any operation flag.

## Origin classes
- `user_owned`: user asserts ownership/control; still require no third-party embedded rights conflict.
- `open_licensed`: license ID, URL, version and attribution rules captured; only permitted uses enabled.
- `authorized_external`: written permission or specific terms grant; each operation mapped explicitly.
- `transient_external`: may be displayed/analyzed transiently under limited task scope; no durable binary, cache, FTS, vector, summary or export unless each permission separately enabled.
- `unknown`: quarantine; no display outside rights-review screen, no analysis, storage beyond minimal review metadata, indexing, embedding or export.

## Inheritance rule
For any derived asset/data `D` with parents `P1..Pn`, effective permission for operation `op` is:

`allow(D, op) = all(allow(Pi, op)) AND child_policy_not_more_permissive_than_parent_intersection AND policy_currently_active(D)`

If no child-specific policy exists, it inherits the intersection of all parent policies. If a child-specific policy exists, it may only restrict that intersection, never broaden it. A derived graph must be acyclic; all ancestors are checked at use time. Multi-parent derivations use the strictest intersection.

Affected derivatives include thumbnails, crops, OCR text, region boxes, labels, captions, extracted layout, flow inference, style summary, embeddings, caches, FTS rows, comparison reports and exported artifacts.

## Revocation/expiry response
- Deny new reads/processing immediately.
- Mark dependent jobs blocked/cancelled.
- Remove or invalidate FTS/vector entries and caches as required.
- Purge stored binaries/derivatives when policy or user request requires; record purge evidence without retaining protected content.
- Mark dependent Evidence/Observations as `policy_invalidated`; do not silently delete historical decision audit, but prevent reuse in new Research/Handoff.
- Regenerate a dependency report identifying projects/decisions/hand-offs that used affected evidence. User decides whether to reopen/revise them.

## External-source defaults
No generic site crawler or bulk download. Source adapters are explicit, rate-limited and terms-reviewed. Login/auth bypass, access-control circumvention, hotlinking, unauthorized screenshot extraction or copying are forbidden. If permission is unclear, do not automate persistence; use a manual user-provided reference under a separately reviewed rights declaration.
