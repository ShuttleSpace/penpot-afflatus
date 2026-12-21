#!/usr/bin/env bash
# Runs the P7-02 performance/memory/large-library benchmark suite in release mode.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo test --release -p di-workbench --test phase7_perf -- --nocapture --test-threads=1
