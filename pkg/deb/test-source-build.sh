#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$PROJECT_DIR"

usage() {
    cat <<'EOT'
Build the Debian source package offline in a clean container, the way the PPA
does: the vendored orig tarball, pkg/deb/debian copied in as debian/, and
dpkg-buildpackage with no network. Uses your working tree, committed or not.

Usage:
  pkg/deb/test-source-build.sh [--image IMAGE]

  --image IMAGE  Base image (default debian:13).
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

VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
SLUG="${IMAGE//[:\/]/-}"
WORK="$PROJECT_DIR/target/source-test-$SLUG"
TAG="zestbay-source-test:$SLUG"
SRC="$WORK/build-area/zestbay-$VERSION"

rm -rf "$WORK"
mkdir -p "$WORK/tarballs" "$WORK/build-area"
"$SCRIPT_DIR/make-orig.sh" --out "$WORK/tarballs" >/dev/null

CTX=$(mktemp -d)
trap 'rm -rf "$CTX"' EXIT
cp "$SCRIPT_DIR/debian/control" "$CTX/control"
"$ENGINE" build --build-arg "BASE=$IMAGE" -t "$TAG" -f "$SCRIPT_DIR/Containerfile.source" "$CTX"

tar -C "$WORK/build-area" -xJf "$WORK/tarballs/zestbay_$VERSION.orig.tar.xz"
cp "$WORK/tarballs/zestbay_$VERSION.orig.tar.xz" "$WORK/build-area/"
cp -r "$SCRIPT_DIR/debian" "$SRC/debian"
cat > "$SRC/debian/changelog" <<EOL
zestbay ($VERSION-1) unstable; urgency=medium

  * Release $VERSION.

 -- Ryno Kotze <lemon.xah@gmail.com>  $(date -R)
EOL

USER_ARGS=()
[[ "$ENGINE" == *docker ]] && USER_ARGS=(--user "$(id -u):$(id -g)" -e HOME=/work)

"$ENGINE" run --rm --network none "${USER_ARGS[@]}" -v "$WORK:/work:Z" "$TAG" bash -ec "
    cd /work/build-area/zestbay-$VERSION
    dpkg-buildpackage -us -uc
"

echo ""
echo "Built in $WORK/build-area:"
ls -1 "$WORK/build-area" | grep -E '\.(deb|dsc|changes)$'
