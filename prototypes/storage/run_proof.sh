#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p prototypes/storage/evidence
.venv/bin/python prototypes/storage/test_storage.py 2>&1 | tee prototypes/storage/evidence/unittest.log
