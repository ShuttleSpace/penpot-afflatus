#!/bin/sh
# Package the standalone CLI binary with checksum + compatibility metadata.
set -eu
BINARY="${1:?usage: build_release.sh <di-cli-binary> <out-dir>}"
OUT="${2:?usage: build_release.sh <di-cli-binary> <out-dir>}"
VERSION="${DIW_VERSION:-0.1.0}"
TARGET="$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)"
NAME="diw-${VERSION}-${TARGET}"
mkdir -p "$OUT"
STAGE="$OUT/$NAME"
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/share/doc/diw"
cp "$BINARY" "$STAGE/bin/diw"
chmod 755 "$STAGE/bin/diw"
cp "$(dirname "$0")/README-RELEASE.md" "$STAGE/share/doc/diw/RELEASE.md"
BIN_SHA="$(shasum -a 256 "$STAGE/bin/diw" | awk '{print $1}')"
cat > "$STAGE/release-manifest.json" <<EOF
{
  "name": "diw",
  "version": "${VERSION}",
  "target": "${TARGET}",
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "bin_sha256": "${BIN_SHA}",
  "data_format_version": "6.5",
  "min_schema_version": 1,
  "max_schema_version": "latest bundled migration",
  "runtime": "standalone binary with bundled SQLite; no Docker, Node, Bun or external database required",
  "compatibility": "forward-only schema migrations; upgrade creates a verified backup first and rolls back on failure"
}
EOF
(cd "$OUT" && tar -czf "$NAME.tar.gz" "$NAME")
(cd "$OUT" && shasum -a 256 "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
ls -l "$OUT/$NAME.tar.gz" "$OUT/$NAME.tar.gz.sha256"
