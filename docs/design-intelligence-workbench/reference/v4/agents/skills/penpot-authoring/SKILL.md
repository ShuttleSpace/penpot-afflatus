---
name: penpot-authoring
description: Create or update editable Penpot designs through the Design Intelligence Penpot Gateway MCP, which wraps the official Penpot MCP.
---

# Penpot Authoring

## Preconditions

- Design Brief and Design Direction are approved.
- Reference Lock exists.
- Target Penpot session/file is explicitly identified through the Penpot Gateway.
- Existing file structure has been inspected.

## Workflow

1. Read the current pages, components, styles and relevant nodes.
2. Propose a ChangeSet with operations, target nodes, impact and verification steps.
3. Ask for approval before writes.
4. Apply one page/component batch at a time.
5. Read the result back and verify structure and appearance.
6. Record ChangeSet ID, result and any unsupported capability.

## Rules

- Use only typed Gateway operations and native editable shapes, text and components wherever practical.
- Reuse existing components and tokens before adding new ones.
- Never overwrite or delete approved assets without explicit confirmation.
- Never call raw arbitrary `execute_code`; never claim success when a Gateway operation failed, timed out or was not verified.
- Do not blindly retry non-idempotent writes after a disconnect.
- Use Motion Spec for animation behavior that Penpot cannot represent.
