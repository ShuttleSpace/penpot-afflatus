# Phase 0 — Technical Feasibility

**Status:** not started

先消除 GUI、Penpot、IR、Vision、Storage 与 MCP 的技术不确定性。任何失败均须有用户批准的替代路径。

## Task order / DAG
```mermaid
flowchart TD
  P0-01[P0-01 · GPUI desktop feasibility prototype]
  P0-02[P0-02 · GPUiKit adoption gate]
  P0-03[P0-03 · Penpot official MCP capability matrix]
  P0-04[P0-04 · Penpot ChangeSet safety proof]
  P0-05[P0-05 · Design IR to Penpot editable mapping proof]
  P0-06[P0-06 · Vision observation quality proof]
  P0-07[P0-07 · Storage, single-writer and recovery proof]
  P0-08[P0-08 · MCP/CLI shared Application and auth proof]
  P0-01 --> P0-02
  P0-03 --> P0-04
  P0-03 --> P0-05
  P0-04 --> P0-05
```

## Task files
- [P0-01 — GPUI desktop feasibility prototype](tasks/P0-01.md)
- [P0-02 — GPUiKit adoption gate](tasks/P0-02.md)
- [P0-03 — Penpot official MCP capability matrix](tasks/P0-03.md)
- [P0-04 — Penpot ChangeSet safety proof](tasks/P0-04.md)
- [P0-05 — Design IR to Penpot editable mapping proof](tasks/P0-05.md)
- [P0-06 — Vision observation quality proof](tasks/P0-06.md)
- [P0-07 — Storage, single-writer and recovery proof](tasks/P0-07.md)
- [P0-08 — MCP/CLI shared Application and auth proof](tasks/P0-08.md)

## Phase gate
所有本阶段任务验收条件通过；输出阶段报告、未解决风险、真实集成证据和下一阶段授权申请。不得因阶段计划完成而自动推进。
