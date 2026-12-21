# GPUI desktop feasibility prototype (P0-01)

Minimal native window proving the target platform builds, renders images, and takes keyboard
focus. Throwaway: nothing here is product code.

## Requirements

- macOS with Metal (the renderer has no software fallback — see
  `docs/design-intelligence-workbench/implementation/evidence/phase-0/gpui/degradation.log`)
- Rust 1.100+ (edition 2024)

## Build and run

```sh
cd prototypes/gpui
cargo build
./target/debug/di-gpui-prototype --tab 0 --zoom 1.0 --focus 0
```

Flags: `--tab 0|1|2` (Gallery/Nodes/Inspector), `--zoom 0.5..2.0`, `--focus 0..3`,
`--font <family>` (default `Helvetica Neue`; an unknown family falls back to the system face).

Keys: `Tab` cycles focus, `←/→` switch tabs, `+`/`-` zoom, `Esc` resets zoom.

## Evidence

`docs/design-intelligence-workbench/implementation/evidence/phase-0/gpui/` — clean build log,
environment, dependency licenses, degradation behaviour, screenshots.
