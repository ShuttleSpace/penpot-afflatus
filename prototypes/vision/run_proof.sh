#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT=prototypes/vision/evidence/run
mkdir -p "$OUT/raw" "$OUT/compiled"
swiftc prototypes/vision/generate_fixtures.swift -o "$OUT/compiled/generate_fixtures"
"$OUT/compiled/generate_fixtures" tests/fixtures/vision/images
.venv/bin/python prototypes/vision/build_dataset.py
swiftc prototypes/vision/ocr.swift -o "$OUT/compiled/ocr"
for img in tests/fixtures/vision/images/*.png; do
  id=$(basename "$img" .png)
  "$OUT/compiled/ocr" "$img" > "$OUT/raw/$id.json"
done
.venv/bin/python prototypes/vision/vision_proto.py --raw-dir "$OUT/raw" --out-dir "$OUT"
.venv/bin/python prototypes/vision/test_vision.py -v
