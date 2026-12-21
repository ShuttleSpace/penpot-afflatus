# Acceptance Matrix — V6

| Capability | Contract / task | Positive evidence | Negative / abuse test | Gate |
|---|---|---|---|---|
| Domain boundaries | architecture/dependency-rules.md; P1-01 | clean dependency graph; same use case through all adapters | attempt direct DB/UI dependency | P1 |
| DTO/schema | contracts; P1-02 | generated schemas match committed snapshots | unknown enum, invalid hash, NaN confidence rejected | P1 |
| Source permissions | security/source-rights.md; P1-05 | per-op permission works, evidence links to policy snapshot | unknown/revoked/expired parent denies child | P1 |
| Asset ingest | P1-04/P2-02 | authorized images import and hash stable | zip slip, symlink escape, oversized file rejected | P2 |
| Data lineage | migration 003; P1-05 | all ancestors traversed and policies intersected | cycle and orphan edges rejected | P1 |
| Single writer | P0-07/P1-03 | second process blocked, lock release safe | stale PID cannot steal live lock | P1 |
| Job recovery | P1-06 | restart recovers expired leases and outbox | duplicate delivery causes no duplicate effect | P1 |
| Research provenance | P3-03/P3-04 | every result carries evidence, source and limitations | rights-invalid result filtered | P3 |
| Observation verification | P3-02 | machine extraction and human verification are distinct records | Agent cannot self-verify | P3 |
| Design IR | design-ir schemas; P4-03/P4-04 | valid multi-page IR canonical hash stable | bad refs, tree cycles, token alias cycle fail | P4 |
| Penpot safety | P0-04/P5-02/P5-03 | exact approved hash applies and reads back | stale base/manual edit/unknown outcome => reconcile | P5 |
| Handoff | P6-01 | manifest and artifact hashes verify | export rights revoked => export blocked | P6 |
| Agent tools | P6-02/P6-04 | grant intersection and Skill allowlist enforced | self-approval, SQL/Shell, arbitrary path denied | P6 |
| Product E2E | P7-01 | user completes Brief→research→Penpot→handoff | restart/revocation/error cases recover safely | P7 |
| Performance | P7-02 | measured on fixed hardware/dataset | no unbounded memory/index growth | P7 |
| Release/recovery | P7-03/P7-04 | signed package, backup restore and security report | secret/path/permission violations fail release | P7 |

## Release rule
No capability is marked passed from a design document or mock. The report must identify environment, build version, test dataset and rights, command, raw result, artifact hash, and reviewer. `NOT RUN` is not pass. Known limitations remain visible in release notes and Handoff.
