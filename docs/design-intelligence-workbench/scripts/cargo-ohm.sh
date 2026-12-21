#!/usr/bin/env bash
set -euo pipefail

# Local-only Ohm wrapper. CI/release MUST use the official Rust toolchain.
# Run from any directory inside penpot-afflatus; cargo is always invoked from
# the canonical core workspace root, from the workspace root.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$("$SCRIPT_DIR/diw-python" "$SCRIPT_DIR/workspace_paths.py" 2>/dev/null | sed -n 's/^WORKSPACE_ROOT=//p')"
if [[ -z "$ROOT" ]]; then
  echo "error: cannot resolve penpot-afflatus workspace root; invoke this script from inside the Git workspace" >&2
  exit 2
fi

# The canonical Cargo workspace manifest belongs at penpot-afflatus/Cargo.toml.
CARGO_MANIFEST="$ROOT/Cargo.toml"
if [[ ! -f "$CARGO_MANIFEST" ]]; then
  echo "error: Cargo workspace manifest not found: $CARGO_MANIFEST" >&2
  echo "The canonical Cargo manifest is penpot-afflatus/Cargo.toml; no environment override is used." >&2
  exit 2
fi

TOOLCHAIN="${DIW_OHM_TOOLCHAIN:-ohm-1.100.0-18}"
if ! command -v rustup >/dev/null 2>&1; then
  echo "error: rustup is required; see docs/design-intelligence-workbench/tooling/ohm/README.md" >&2
  exit 127
fi
if ! rustup run "$TOOLCHAIN" rustc --version >/dev/null 2>&1; then
  echo "error: Ohm toolchain '$TOOLCHAIN' is not installed." >&2
  echo "Install Ohm or set DIW_OHM_TOOLCHAIN to an installed exact Ohm toolchain." >&2
  exit 127
fi

if [[ -z "${CARGO_TARGET_DIR:-}" ]]; then
  if command -v shasum >/dev/null 2>&1; then
    WORKTREE_KEY="$(printf '%s' "$ROOT" | shasum -a 256 | cut -c1-16)"
  else
    WORKTREE_KEY="$(printf '%s' "$ROOT" | sha256sum | cut -c1-16)"
  fi
  case "$(uname -s)" in
    Darwin) CACHE_ROOT="${HOME}/Library/Caches" ;;
    Linux) CACHE_ROOT="${XDG_CACHE_HOME:-${HOME}/.cache}" ;;
    *) echo "error: Ohm helper supports upstream-listed macOS/Linux hosts only" >&2; exit 2 ;;
  esac
  export CARGO_TARGET_DIR="${CACHE_ROOT}/design-intelligence-workbench/targets/${TOOLCHAIN}/${WORKTREE_KEY}"
fi

if [[ -z "${CARGO_BUILD_BUILD_DIR:-}" ]]; then
  case "$(uname -s)" in
    Darwin) CACHE_ROOT="${HOME}/Library/Caches" ;;
    Linux) CACHE_ROOT="${XDG_CACHE_HOME:-${HOME}/.cache}" ;;
    *) echo "error: Ohm helper supports upstream-listed macOS/Linux hosts only" >&2; exit 2 ;;
  esac
  export CARGO_BUILD_BUILD_DIR="${CACHE_ROOT}/ohm/${TOOLCHAIN}/shared-build"
fi

mkdir -p "$CARGO_TARGET_DIR" "$CARGO_BUILD_BUILD_DIR"
if [[ "$(cd "$CARGO_TARGET_DIR" && pwd)" == "$(cd "$CARGO_BUILD_BUILD_DIR" && pwd)" ]]; then
  echo "error: CARGO_TARGET_DIR and CARGO_BUILD_BUILD_DIR must be different directories" >&2
  exit 2
fi

cd "$ROOT"
# If caller explicitly passed --manifest-path, preserve it; otherwise force the
# canonical core workspace manifest regardless of the caller's original CWD.
HAS_MANIFEST_ARG=0
for arg in "$@"; do
  if [[ "$arg" == "--manifest-path" || "$arg" == --manifest-path=* ]]; then
    HAS_MANIFEST_ARG=1
    break
  fi
done
if [[ "$HAS_MANIFEST_ARG" -eq 1 ]]; then
  exec cargo "+${TOOLCHAIN}" "$@"
else
  exec cargo "+${TOOLCHAIN}" --manifest-path "$CARGO_MANIFEST" "$@"
fi
