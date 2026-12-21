# Phase 5 — Penpot Authoring Loop

**Status:** not started

交付能力探测、ChangeSet 审批、安全应用、读回验证和 Review Loop。

## Task order / DAG
```mermaid
flowchart TD
  P5-01[P5-01 · Penpot Gateway session and capability adapter]
  P5-02[P5-02 · Typed ChangeSet compiler and node mapping]
  P5-03[P5-03 · Human approval, apply and read-back verification]
  P5-04[P5-04 · Penpot review issue and incremental iteration]
  P5-05[P5-05 · Approved design baseline freeze]
  P5-01 --> P5-02
  P5-02 --> P5-03
  P5-03 --> P5-04
  P5-04 --> P5-05
```

## Task files
- [P5-01 — Penpot Gateway session and capability adapter](tasks/P5-01.md)
- [P5-02 — Typed ChangeSet compiler and node mapping](tasks/P5-02.md)
- [P5-03 — Human approval, apply and read-back verification](tasks/P5-03.md)
- [P5-04 — Penpot review issue and incremental iteration](tasks/P5-04.md)
- [P5-05 — Approved design baseline freeze](tasks/P5-05.md)

## Phase gate
所有本阶段任务验收条件通过；输出阶段报告、未解决风险、真实集成证据和下一阶段授权申请。不得因阶段计划完成而自动推进。
