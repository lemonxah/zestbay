#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$PROJECT_DIR"

OUT="$SCRIPT_DIR/ppa" FORCE=""
while [ $# -gt 0 ]; do
    case "$1" in
        --out)   OUT="$2"; shift 2 ;;
        --force) FORCE=1; shift ;;
        *)       echo "unknown option $1" >&2; exit 1 ;;
    esac
done

VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
ORIG="$OUT/zestbay_$VERSION.orig.tar.xz"

if [ -f "$ORIG" ] && [ -z "$FORCE" ]; then
    echo "$ORIG"
    exit 0
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
SRC="$WORK/zestbay-$VERSION"
mkdir -p "$SRC"

echo "Creating $ORIG (with vendored crates)..." >&2
tar -c \
    --exclude=./target --exclude=./.git --exclude=./builddir --exclude=./build-dir \
    --exclude=./.flatpak-builder --exclude=./repo --exclude=./dist --exclude='./.*' \
    --exclude=./debian --exclude=./pkg/deb/debian --exclude=./pkg/deb/ppa --exclude='./pkg/deb/*.deb' \
    --exclude='./pkg/deb/zestbay_*' --exclude=./pkg/rpm/rpmbuild --exclude=./vendor \
    --exclude=./zestins/build --exclude='__pycache__' --exclude='*.py[cod]' \
    . | tar -x -C "$SRC"
(cd "$SRC" && cargo vendor --locked -q vendor >/dev/null)
python3 - "$SRC/vendor" <<'PY'
import json, pathlib, sys
for ck in pathlib.Path(sys.argv[1]).glob("*/.cargo-checksum.json"):
    d = json.loads(ck.read_text())
    for f in [f for f in d["files"] if f.endswith(".orig")]:
        del d["files"][f]
        (ck.parent / f).unlink(missing_ok=True)
    ck.write_text(json.dumps(d, separators=(",", ":")))
PY
tar -C "$WORK" --sort=name --mtime='2026-01-01 00:00:00' --owner=0 --group=0 --numeric-owner \
    -cJf "$ORIG.tmp" "zestbay-$VERSION"
mv "$ORIG.tmp" "$ORIG"
echo "$ORIG"
