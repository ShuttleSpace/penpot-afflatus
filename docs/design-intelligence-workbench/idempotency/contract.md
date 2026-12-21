# Idempotency and External Side-Effect Contract

## Scope and key
Every mutating use case has `scope = actor_id + operation_name + resource_scope`. Client supplies `Idempotency-Key` (UUID/opaque 16–128 chars). Server stores a cryptographic hash of normalized request body, contract version and target resource. Unique constraint is `(scope,key)`.

## Behavior
| Existing record | Incoming request | Result |
|---|---|---|
| none | any valid body | reserve `in_progress`, execute once |
| completed + same request hash | replay | return same status/result reference; do not repeat side effect |
| in_progress + same hash | concurrent duplicate | return `202` + operation reference / wait boundedly |
| failed retryable + same hash | retry requested | resume same operation only if provider proves safe or operation itself is idempotent |
| any + different hash | key reused | `IDEMPOTENCY_KEY_REUSED` (409) |
| expired record | new request | allowed only after retention window and if operation's external idempotency guarantee permits |

## Penpot operation protocol
1. Persist ChangeSet + exact content hash + base snapshot hash + operation IDs before apply.
2. Require user approval bound to same hash and current base snapshot.
3. For each operation persist `started` + request hash before calling Penpot.
4. After response persist result and external node refs; unique `(changeset_id,operation_id)` prevents duplicate rows.
5. If process crashes after send but before response, state is `unknown_outcome`; perform read-after-write reconciliation using target refs, names, content hash and capability-specific probes.
6. Replay only if read-back proves operation did not happen and provider call is safe. Otherwise mark `needs_reconciliation` and ask for review.
7. `applied` is not `verified`; verification is a separate read-back step.

## Job and outbox delivery
- Job retries use bounded attempts, exponential backoff with jitter, `available_at`, lease owner/expiry and cancellation token.
- At-least-once outbox delivery requires consumer inbox/dedup by event ID.
- A DB transaction writes aggregate change + audit event + outbox event atomically.
- Provider call must not occur while holding an SQLite write transaction.
- Jobs must be safe under process restart; state transitions persisted before/after every external boundary.

## Key retention
Retain idempotency record at least for the maximum provider retry/recovery window; Penpot operation keys remain for the lifetime of ChangeSet audit. Store hashes and opaque refs only; no secrets or raw protected payload in idempotency table.
