# Dependency Rules and CI Architecture Tests

1. `domain` has zero dependency on `storage`, `api`, `mcp`, `desktop`, `penpot`, model SDKs or OS-specific UI crates.
2. `application` may depend on `domain` and port traits only; adapters implement ports.
3. `contracts` imports domain primitives only through explicit DTO mapping; do not serialize DB rows directly.
4. `api`, `mcp`, `cli`, `desktop` call Application use cases; no route or tool contains business policy.
5. `storage` implements repositories/transaction ports; SQL never leaks above Application.
6. `penpot` adapter translates typed operation enums to official MCP capability calls; no arbitrary script input crosses the boundary.
7. `agent-kit` contains host-neutral instructions and schema references, no model-specific reasoning format or API secrets.
8. Any cycle between crates is a blocking architecture violation.

CI should include cargo metadata dependency checks, `cargo deny`/license review after tool selection, DTO Schema drift, migration smoke tests and contract tests. Specific CI tool versions are selected in Phase 0/1 and pinned.

## Cargo features and target matrix (Phase 1)
`apps/workbench` is the composition root with opt-in adapter features: `desktop`, `cli`, `api`, `mcp`.
All four features compile against the same `di_application::Application<S: RightsPort>` facade and
must not add SQL, policy or model-provider dependencies to transport code.

| Feature | Targets | Responsibility | Shared facade |
|---|---|---|---|
| `desktop` | macOS, Windows, Linux (GPUI host) | desktop views and commands | yes |
| `cli` | macOS, Windows, Linux | local operator commands | yes |
| `api` | headless service hosts | REST/SSE transport | yes |
| `mcp` | headless service hosts | Model Context Protocol tools | yes |

Architecture CI runs `cargo check --workspace --all-features` and the dependency architecture test;
`crates/domain` stays free of GUI, DB, network and vendor SDK dependencies.
