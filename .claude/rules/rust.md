---
paths:
  - "**/apps/**/*.rs"
  - "**/crates/**/*.rs"
  - "**/tests/**/*.rs"
  - "**/benches/**/*.rs"
---

Follow `docs/design-intelligence-workbench/quality/RUST-ENGINEERING-STYLE.md` and `docs/design-intelligence-workbench/architecture/dependency-rules.md`. Prefer typed, explicit and minimal Rust. Avoid unjustified unwrap/expect/panic/todo, abstractions, dependencies, blocking UI/async work, unbounded concurrency and unsafe code without a reviewed safety case.
