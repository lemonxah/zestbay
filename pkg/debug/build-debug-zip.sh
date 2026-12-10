#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$PROJECT_DIR"

usage() {
    cat <<'EOT'
Build target/debug-zip/zestbay-<version>-debug-<date>-x86_64.zip: the release
programs with debug symbols, plus a script that runs ZestBay under gdb and
saves a crash log. For sending to someone who can reproduce a crash.
Built in a container (podman or docker). Uses your working tree, committed or
not.

Usage:
  pkg/debug/build-debug-zip.sh [--image IMAGE]

  --image IMAGE  Base image (default debian:13). The zip runs on that release
                 and newer ones.
EOT
}

IMAGE="debian:13"
while [ $# -gt 0 ]; do
    case "$1" in
        --image)   IMAGE="$2"; shift 2 ;;
        -h|--help) usage; exit 0 ;;
        *)         echo "unknown option $1" >&2; exit 1 ;;
    esac
done

ENGINE=$(command -v podman || command -v docker || true)
[ -n "$ENGINE" ] || { echo "podman or docker is required" >&2; exit 1; }
command -v zip >/dev/null || { echo "zip is required" >&2; exit 1; }

VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
SLUG="${IMAGE//[:\/]/-}"
TAG="zestbay-deb-build:$SLUG"
OUT="$PROJECT_DIR/target/debug-zip"
BUILD="$OUT/build-$SLUG"
NAME="zestbay-$VERSION-debug-$(date +%Y%m%d)-x86_64"

mkdir -p "$BUILD"
"$ENGINE" build --build-arg "BASE=$IMAGE" -t "$TAG" -f pkg/deb/Containerfile pkg/deb

USER_ARGS=()
[[ "$ENGINE" == *docker ]] && USER_ARGS=(--user "$(id -u):$(id -g)" -e HOME=/build)
"$ENGINE" run --rm "${USER_ARGS[@]}" \
    -v "$PROJECT_DIR:/src:ro" -v "$BUILD:/build" -w /src \
    -e CARGO_HOME=/build/cargo \
    -e CARGO_TARGET_DIR=/build/target \
    -e CARGO_PROFILE_RELEASE_DEBUG="${DEBUG_INFO:-2}" \
    -e CARGO_PROFILE_RELEASE_STRIP=none \
    -e RUSTFLAGS="-C force-frame-pointers=yes" \
    "$TAG" cargo build --workspace --release --locked

rm -rf "${OUT:?}/$NAME" "$OUT/$NAME.zip"
mkdir -p "$OUT/$NAME"
for program in zestbay zestbay-plugin-host zestbay-ui-bridge zbctl; do
    install -m755 "$BUILD/target/release/$program" "$OUT/$NAME/"
done
install -m755 "$SCRIPT_DIR/run-debug.sh" "$OUT/$NAME/"
install -m644 "$SCRIPT_DIR/README.txt" LICENSE "$OUT/$NAME/"
(cd "$OUT" && zip -q -9 -r "$NAME.zip" "$NAME")

echo ""
ls -lh "$OUT/$NAME"
ls -lh "$OUT/$NAME.zip"
