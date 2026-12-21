# Agent Kit — Host-neutral Skills and Tool Contracts

This Kit is designed for Cursor, Codex, Claude Code and other external Agent Hosts. The host remains responsible for model reasoning, conversation memory and tool loop. Workbench provides deterministic typed tools and durable checkpoints. Each Skill keeps the original V4 `SKILL.md` workflow, then appends the V6 contract.

## Skill contract files
Each `skills/<name>/` contains:
- `SKILL.md`: human/agent-readable workflow; original V4 content preserved before V6 contract appendix.
- `skill.json`: machine-readable capability allowlist, inputs, outputs, required approvals and failure behavior.

## Tool namespace
Engine tools are `di_*`; Penpot Gateway tools are `dp_*`. An Agent Host must use only tools exposed by its grant and the Skill manifest. The list in a manifest is a maximum allowlist, not a grant. Actual invocation also requires a live CapabilityGrant and SourcePolicy authorization.

## Safety rules
- Never call arbitrary shell, SQL, filesystem, browser automation or unrestricted URL-fetch through Workbench.
- Never pass secrets, provider credentials or full Agent transcripts to Engine.
- Do not claim machine observations are human-verified.
- Do not self-approve Penpot ChangeSets or final Design Direction/Handoff.
- Do not write external content into persistent local corpus unless all relevant permission flags explicitly allow it.
- On stale state or unknown external outcome, stop and request reconciliation.

## Host compatibility
Skills are host-neutral Markdown + JSON. Host-specific configuration (tool binding names, frontmatter conventions, MCP config paths) belongs in generated host adapters and must not alter this canonical Skill content.


## Quality Skills and shared standards
- `quality-preflight`: inspect scope, architecture, existing style and quality gates before non-trivial changes.
- `quality-review`: inspect complete diffs and evidence after implementation.
- `anti-ai-design`: audit design output against the shared Anti-AI Slop standard.
- Canonical rules live in `docs/design-intelligence-workbench/quality/`; do not maintain separate, contradictory rules inside individual Skills.
- Root `AGENTS.md` is the canonical project contract. `.cursor/rules/` and `.claude/rules/` are host adapters only.
- Use automation (formatters, linters, schema validators, tests, CI hooks) for deterministic gates; prompts alone are not enforcement.
