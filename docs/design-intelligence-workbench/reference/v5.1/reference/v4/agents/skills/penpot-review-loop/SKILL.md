---
name: penpot-review-loop
description: Turn human Penpot feedback into small, approved, verifiable design changes.
---

# Penpot Review Loop

## Steps
1. Read the Review Issue and its exact Penpot Page/Node anchor.
2. Inspect the current Penpot state; do not rely on stale screenshots.
3. Restate the requested outcome and acceptance criteria.
4. Create a ChangeSet with explicit affected nodes and risk.
5. Pause for approval before any write.
6. Apply the approved ChangeSet in small batches.
7. Read the file again and verify expected results.
8. Attach before/after previews and update the Review Issue.

## Rules
- Do not expose or call raw arbitrary `execute_code`.
- Do not delete, overwrite or globally restyle without explicit confirmation.
- If the target changed since planning, re-inspect and rebase.
- On disconnect, reconcile actual Penpot state before retrying.
