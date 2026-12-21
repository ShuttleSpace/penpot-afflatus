# Coding Agent Entry Prompt — Phase 0 only

## Quality requirements

Every task inherits `docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`, the applicable code/UI/design standard in `docs/design-intelligence-workbench/quality/`, and `docs/design-intelligence-workbench/quality/QUALITY-GATES.md`. UI tasks also require screenshot review or an explicit `VISUAL_REVIEW_NOT_RUN` status. No AI-generated scaffolding, fake data, generic decorative UI or unrequested scope expansion is acceptable.


You are implementing Design Intelligence Workbench. Read root `docs/design-intelligence-workbench/AGENTS.md`, `docs/design-intelligence-workbench/README.md`, `docs/design-intelligence-workbench/reconciliation/v4-v6-field-map.md`, `docs/design-intelligence-workbench/architecture/system.md`, `docs/design-intelligence-workbench/contracts/`, `docs/design-intelligence-workbench/security/`, `docs/design-intelligence-workbench/design-ir/` and all Phase 0 task files.

**Authorization:** execute only P0-01 through P0-08. Do not start Phase 1 or modify production modules. First inspect the repository and report branch, dirty files, toolchain, target platforms and conflicts. Do not overwrite user work.

For each task:
- Implement a minimal real proof, not a mock presented as integration.
- Stay within `allowed_paths` and preserve user assets.
- Record exact dependency versions, platform, commands, raw outputs and artifact hashes.
- Mark unsupported capability honestly.
- For Penpot tests use a dedicated test file and never user production design.
- For storage tests use isolated temp directories and fault injection.
- For permissions test the deny path, not just the success path.
- End with one consolidated Phase 0 report and a go/conditional-go/no-go recommendation. Do not advance without explicit user approval.
