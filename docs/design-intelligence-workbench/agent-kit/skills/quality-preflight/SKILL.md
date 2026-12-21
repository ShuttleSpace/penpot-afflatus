---
name: quality-preflight
description: Run before implementation to understand scope, existing conventions, architecture, quality gates and design constraints. Prevents unrequested changes and generic AI output.
---

# Quality Preflight

## When to use

Before any non-trivial code change, new module, schema/database change, new product screen, Penpot authoring task or multi-step Agent task.

## Workflow

1. Read root `AGENTS.md` and the relevant host/path rules.
2. Read `docs/design-intelligence-workbench/docs/design-intelligence-workbench/quality/AGENT-QUALITY-CONTRACT.md`, plus the relevant code, UX or design standard.
3. Inspect the actual repository state, adjacent code/screens, Git diff and existing components/Tokens.
4. Read the authorized Task ID, acceptance conditions, dependencies and forbidden paths.
5. Identify source-of-truth files, contracts, permissions, external side effects and data rights.
6. For UI work, draft a concise Design Intent and layout sketch when the change is significant; for small fixes, state which existing pattern will be reused.
7. Select only the tests/checks relevant to the change.
8. Return a brief preflight report before making changes.

## Required output

- task_id and authorized scope
- inspected files and existing patterns
- architecture/contract dependencies
- UI Design Intent or existing pattern to reuse (if applicable)
- risk and data/safety constraints
- planned minimal file changes
- test and screenshot plan
- blockers/unknowns

## Hard stops

- Scope or source of truth is ambiguous.
- Existing user changes may be overwritten.
- Task requires an unapproved dependency, schema or architecture change.
- Rights/permission status is unknown for an external source or asset.
- Required Penpot session/baseline cannot be identified.

Do not invent missing facts. Mark unknowns and stop only the affected operation.
