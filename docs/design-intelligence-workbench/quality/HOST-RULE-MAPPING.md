# Host Rule Mapping

Canonical source: `AGENTS.md` + `docs/design-intelligence-workbench/quality/` + `docs/design-intelligence-workbench/agent-kit/skills/`. Host files are lightweight loading adapters only.

| Host | Entry | Scoped rules | Workflow reuse | Notes |
|---|---|---|---|---|
| Codex | `AGENTS.md` | nested `AGENTS.md` / supported overrides | Skills, MCP | Keep root instructions concise; detail lives in linked docs. |
| Cursor | `.cursor/rules/*.mdc` | rule `globs` | project rules / Skills where supported | Each rule points to canonical quality docs; avoid duplicate full texts. |
| Claude Code | `CLAUDE.md` | `.claude/rules/*.md` with paths | Skills, hooks, subagents | Root file stays short; deterministic checks belong in hooks/CI. |

Do not assume one Host automatically discovers another Host's file. Verify rule loading in the actual installed Host version. Do not place private credentials, personal preferences or machine-specific paths in committed project rules.

## Rule placement principle

- Always-loaded entry: product identity, hard safety constraints, authority and where to find details.
- Path-scoped rule: language, directory, UI or schema-specific constraints.
- Skill: multi-step repeatable procedure such as preflight, design review, migrations or release.
- Hook/CI: deterministic check such as formatting, lint, schema validation, tests, secret scan or generated-file drift.

This avoids bloated root context and reduces rules that conflict or become stale.
