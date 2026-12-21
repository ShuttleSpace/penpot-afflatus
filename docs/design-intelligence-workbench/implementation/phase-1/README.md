# Phase 1 — Engine Foundations

**Status:** not started

建立 Rust Workspace、DTO/Schema、SQLite/Asset Store、权限和持久任务基础。

## Task order / DAG
```mermaid
flowchart TD
  P1-01[P1-01 · Rust workspace and dependency boundaries]
  P1-02[P1-02 · Canonical Rust DTO and schema generation]
  P1-03[P1-03 · SQLite migrations and repository layer]
  P1-04[P1-04 · Asset Store and safe ingestion primitives]
  P1-05[P1-05 · Source policy and capability enforcement]
  P1-06[P1-06 · Durable jobs, DAG and transactional outbox]
  P1-01 --> P1-02
  P1-01 --> P1-03
  P1-02 --> P1-03
  P1-01 --> P1-04
  P1-03 --> P1-04
  P1-02 --> P1-05
  P1-03 --> P1-05
  P1-04 --> P1-05
  P1-03 --> P1-06
  P1-05 --> P1-06
```

## Task files
- [P1-01 — Rust workspace and dependency boundaries](tasks/P1-01.md)
- [P1-02 — Canonical Rust DTO and schema generation](tasks/P1-02.md)
- [P1-03 — SQLite migrations and repository layer](tasks/P1-03.md)
- [P1-04 — Asset Store and safe ingestion primitives](tasks/P1-04.md)
- [P1-05 — Source policy and capability enforcement](tasks/P1-05.md)
- [P1-06 — Durable jobs, DAG and transactional outbox](tasks/P1-06.md)

## Phase gate
所有本阶段任务验收条件通过；输出阶段报告、未解决风险、真实集成证据和下一阶段授权申请。不得因阶段计划完成而自动推进。
