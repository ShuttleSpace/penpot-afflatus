# Database Migration Rules

Migration order for a new database: V4 `001_initial.sql` → V4 `002_engine_penpot_agent_extensions.sql` → V6 `003_v6_rights_lineage.sql` → V6 `004_v6_ir_auth_idempotency.sql`.

Never edit 001/002 after release. Migrations 003/004 are additive and use conservative defaults. The migration runner must wrap each migration in a transaction, use a `schema_migrations` ledger with checksum, reject checksum mismatch, and serialize migrations under the Engine single-writer lock. Do not depend on `PRAGMA user_version` as the sole migration ledger.

After 003/004 run: `PRAGMA foreign_key_check`; verify `sqlite_master` expected objects; count source policies with all permission flags false pending explicit backfill; run source-rights lineage audit; scrub credentials from Penpot link metadata; rebuild search projections only after permissions are confirmed.

**Important:** The two new migration files must be executed in a SQLite integration test. A migration syntax test does not prove safe migration of a populated production database; restore and compare a copy of the user's actual database before rollout.
