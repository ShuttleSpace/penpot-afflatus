---
name: design-to-code
description: Produce implementation-ready handoff material from an approved Penpot design.
---

# Design to Code

## Preconditions

- Penpot design is approved.
- Open Review Issues are listed.
- Target platform and implementation stack are known or explicitly marked as assumptions.

## Workflow

1. Inspect Penpot pages, components, variants, styles and prototype links.
2. Produce screen specifications and component inventory.
3. Export semantic design tokens.
4. Describe interactions as state transitions, including loading/empty/error/success.
5. Describe motion separately where prototype fidelity is limited.
6. Link screenshots to source Penpot page and version.
7. Package the handoff with an asset manifest and unresolved questions.

## Output

- `DESIGN.md`
- `design-tokens.json`
- `screen-specs/*.md`
- `component-inventory.md`
- `interaction-map.json`
- `motion-spec.md`
- `assets/manifest.json`

## Rules

- Never infer hidden behavior from a static screenshot without labeling it as an assumption.
- Do not hardcode colors or spacing when a named token exists.
- Do not replace real data requirements with decorative fake charts.
- Keep implementation notes separate from design observations.
