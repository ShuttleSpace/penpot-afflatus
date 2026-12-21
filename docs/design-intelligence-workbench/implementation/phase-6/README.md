# Phase 6 — Agent Handoff

**Status:** not started

交付版本化 Handoff、Engine MCP、CLI 和十个正式 Agent Skills。

## Task order / DAG
```mermaid
flowchart TD
  P6-01[P6-01 · Design Handoff manifest and artifact pack]
  P6-02[P6-02 · Engine MCP tools and resource server]
  P6-03[P6-03 · CLI diagnostics and workflow commands]
  P6-04[P6-04 · Agent Kit host adapters and Skill contract tests]
  P6-01 --> P6-02
  P6-02 --> P6-03
  P6-02 --> P6-04
  P6-03 --> P6-04
```

## Task files
- [P6-01 — Design Handoff manifest and artifact pack](tasks/P6-01.md)
- [P6-02 — Engine MCP tools and resource server](tasks/P6-02.md)
- [P6-03 — CLI diagnostics and workflow commands](tasks/P6-03.md)
- [P6-04 — Agent Kit host adapters and Skill contract tests](tasks/P6-04.md)

## Phase gate
所有本阶段任务验收条件通过；输出阶段报告、未解决风险、真实集成证据和下一阶段授权申请。不得因阶段计划完成而自动推进。
