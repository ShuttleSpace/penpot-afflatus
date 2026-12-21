#!/usr/bin/env bash
set -euo pipefail
SPEC_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PY="$SPEC_ROOT/scripts/diw-python"
if ! "$PY" -c 'import jsonschema, referencing' >/dev/null 2>&1; then
  echo "error: validation dependencies are missing for the selected Python interpreter." >&2
  echo "Install them with: bash $PY -m pip install -r $SPEC_ROOT/requirements-tools.txt" >&2
  exit 2
fi
"$PY" "$SPEC_ROOT/scripts/validate_specs.py"
"$PY" "$SPEC_ROOT/scripts/validate_migrations.py"
"$PY" "$SPEC_ROOT/scripts/validate_quality_rules.py"
"$PY" "$SPEC_ROOT/scripts/validate_workspace_layout.py"
