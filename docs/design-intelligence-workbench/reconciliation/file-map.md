# File Map and Source Lineage

| V4 original | V6 canonical location | Purpose |
|---|---|---|
| `docs/VISION.md`, `docs/PRD.md` | `product/` + `decisions/decision-register.md` | Product intent, user flows, MVP |
| `docs/ARCHITECTURE.md`, `docs/SYSTEM-BOUNDARIES.md`, `docs/TECH-STACK-DECISION.md` | `docs/design-intelligence-workbench/architecture/` | single Engine, ports/adapters, runtime modes |
| `docs/DATA-MODEL.md` | `docs/design-intelligence-workbench/domain/model.md`, `docs/design-intelligence-workbench/domain/field-dictionary.md` | ownership and field contract |
| `docs/ENGINE-SPEC.md` | `docs/design-intelligence-workbench/contracts/`, `docs/design-intelligence-workbench/security/`, `docs/design-intelligence-workbench/domain/` | Engine API, retrieval and rights |
| `docs/API-CONTRACTS.md` | `docs/design-intelligence-workbench/contracts/protocol.md`, `docs/design-intelligence-workbench/contracts/schemas/` | REST/MCP/error/DTO contracts |
| `docs/SOURCE-POLICY.md` | `docs/design-intelligence-workbench/security/source-rights.md` | per-operation rights and lineage |
| `docs/PENPOT-INTEGRATION.md`, `PENPOT-WORKFLOW.md` | `docs/design-intelligence-workbench/design-ir/penpot-mapping.md`, `penpot/` | gateway and ChangeSet lifecycle |
| `docs/AGENT-INTEGRATION.md`, `AGENTS.md` | `docs/design-intelligence-workbench/agent-kit/`, root `AGENTS.md` | Host-neutral skills, grants and execution rules |
| `docs/design-intelligence-workbench/database/migrations/001_initial.sql` | same path under `reference/v4/` | immutable baseline |
| `docs/design-intelligence-workbench/database/migrations/002_engine_penpot_agent_extensions.sql` | same path under `reference/v4/` | immutable baseline |
| V6 migration 003/004 | `docs/design-intelligence-workbench/database/migrations/` | additive extension |
| `schemas/*.schema.json` | `reference/v4/schemas/`; new normalized files in `docs/design-intelligence-workbench/contracts/schemas/` and `docs/design-intelligence-workbench/design-ir/schemas/` | compatibility fixtures vs V6 contract |
| `agents/skills/*/SKILL.md` | `docs/design-intelligence-workbench/agent-kit/skills/*/SKILL.md` | original skill + V6 contract appendix |
| `examples/*` | `reference/v4/examples/`; V6 examples in `examples/` | historical and current fixtures |

## Which files are normative
V6 canonical docs/schemas/migrations/tasks are normative. `reference/v4/` and `reference/v5.1/` are immutable history only. Never execute SQL or install Skills from reference directories directly.
