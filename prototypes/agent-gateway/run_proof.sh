#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p prototypes/agent-gateway/evidence
.venv/bin/python prototypes/agent-gateway/test_gateway.py 2>&1 | tee prototypes/agent-gateway/evidence/unittest.log
