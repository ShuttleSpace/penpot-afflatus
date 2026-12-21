# V4 文件逐项去向

历史原件位于 `reference/v4/`。下表为迁移定位，不代表已逐字段完成迁移。

| V4 文件 | V5.1 去向 / 处置 |
|---|---|
| `AGENTS.md` | AGENTS.md：保留约束，冲突以新规则为准 |
| `MANIFEST.sha256` | 历史校验清单 |
| `README.md` | README.md：入口更新 |
| `agents/skills/anti-ai-design/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/design-direction/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/design-intake/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/design-research/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/design-review/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/design-to-code/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/handoff/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/penpot-authoring/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/penpot-review-loop/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `agents/skills/screenshot-analysis/SKILL.md` | 保留 Skill 候选；启用前校验工具权限与产物契约 |
| `database/migrations/001_initial.sql` | 历史 SQL；禁止直接作为新项目迁移，需重设计 |
| `database/migrations/002_engine_penpot_agent_extensions.sql` | 历史 SQL；禁止直接作为新项目迁移，需重设计 |
| `docs/AGENT-INTEGRATION.md` | agent-integration/handoff.md；工具与权限候选 |
| `docs/API-CONTRACTS.md` | contracts/protocol.md；端点候选 |
| `docs/ARCHITECTURE.md` | architecture/system.md；实现前核对进程拓扑 |
| `docs/DATA-MODEL.md` | domain/model.md；实体字段候选 |
| `docs/DECISIONS.md` | decisions/decision-register.md；保留 ADR 历史 |
| `docs/ENGINE-SPEC.md` | intelligence/pipeline.md、knowledge/spec.md；能力补充 |
| `docs/IMPLEMENTATION-PLAN.md` | roadmap/milestones.md；阶段重新映射 |
| `docs/LEARNING-DATA-BOOTSTRAP.md` | reconciliation/implementation-addendum.md；样本计划 |
| `docs/PENPOT-INTEGRATION.md` | penpot/integration.md；能力与安全流程 |
| `docs/PENPOT-WORKFLOW.md` | penpot/integration.md；页面组织与 Review |
| `docs/PRD.md` | product/spec.md；页面与用户任务补充 |
| `docs/REFERENCE-RESEARCH.md` | 历史来源记录；接入前重新核查 |
| `docs/SOURCE-POLICY.md` | security/policy.md；操作权限与沿袭 |
| `docs/SYSTEM-BOUNDARIES.md` | architecture/system.md；权威边界 |
| `docs/TECH-STACK-DECISION.md` | architecture/system.md；技术候选与 Gate |
| `docs/TEST-PLAN.md` | testing/strategy.md；测试补充 |
| `docs/VISION.md` | product/spec.md；北极星指标见本文件 |
| `examples/di-bundle-example.json` | 保留样例；需按正式契约重新校验 |
| `examples/learning-pack-manifest.example.json` | 保留样例；需按正式契约重新校验 |
| `schemas/analysis-observation.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/design-brief.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/di-bundle.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/evidence.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/flow.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/motion.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/pattern.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/penpot-changeset.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/screen.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/source-policy.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
| `schemas/style.schema.json` | 保留 Schema 候选；Phase 1 核对并由 Rust DTO 生成正式版本 |
