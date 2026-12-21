#!/bin/sh
# Verify a release archive checksum and install the standalone binary.
set -eu
ARCHIVE="${1:?usage: install.sh <diw-*.tar.gz> <prefix>}"
PREFIX="${2:?usage: install.sh <diw-*.tar.gz> <prefix>}"
SUMFILE="${ARCHIVE}.sha256"
[ -f "$ARCHIVE" ] || { echo "install: archive not found: $ARCHIVE" >&2; exit 1; }
[ -f "$SUMFILE" ] || { echo "install: checksum file not found: $SUMFILE" >&2; exit 1; }
EXPECTED="$(awk '{print $1}' "$SUMFILE")"
ACTUAL="$(shasum -a 256 "$ARCHIVE" | awk '{print $1}')"
[ "$EXPECTED" = "$ACTUAL" ] || { echo "install: checksum mismatch" >&2; exit 1; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
tar -xzf "$ARCHIVE" -C "$WORK"
ROOT="$(find "$WORK" -maxdepth 1 -mindepth 1 -type d | head -1)"
[ -n "$ROOT" ] || { echo "install: empty archive" >&2; exit 1; }
[ -x "$ROOT/bin/diw" ] || { echo "install: archive missing bin/diw" >&2; exit 1; }
mkdir -p "$PREFIX/bin" "$PREFIX/share/doc/diw"
cp "$ROOT/bin/diw" "$PREFIX/bin/diw"
cp "$ROOT/share/doc/diw/RELEASE.md" "$PREFIX/share/doc/diw/RELEASE.md"
cp "$ROOT/release-manifest.json" "$PREFIX/share/doc/diw/release-manifest.json"
chmod 755 "$PREFIX/bin/diw"
echo "installed $PREFIX/bin/diw ($(cat "$ROOT/release-manifest.json" | tr -d '\n' | sed 's/.*"version": "\([^"]*\)".*/v\1/'))"
