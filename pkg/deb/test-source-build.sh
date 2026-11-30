#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$PROJECT_DIR"

usage() {
    cat <<'EOT'
Test the Debian source package build in a clean container.

Usage:
  pkg/deb/test-source-build.sh [--gbp] [--image IMAGE]

  (default)      Offline dpkg-buildpackage on the tree gbp's overlay produces:
                 the orig tarball unpacked, the working tree copied over it.
                 Uses your working tree, committed or not. No network.
  --gbp          Run the real gbp buildpackage on a clone of this repo.
                 Uses committed code only, so commit debian/ changes first.
  --image IMAGE  Base image (default debian:13).
EOT
}

IMAGE="debian:13" GBP=""
while [ $# -gt 0 ]; do
    case "$1" in
        --gbp)     GBP=1; shift ;;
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

rm -rf "$WORK"
mkdir -p "$WORK/tarballs" "$WORK/build-area"
"$SCRIPT_DIR/make-orig.sh" --out "$WORK/tarballs" >/dev/null

CTX=$(mktemp -d)
trap 'rm -rf "$CTX"' EXIT
cp debian/control "$CTX/control"
"$ENGINE" build --build-arg "BASE=$IMAGE" -t "$TAG" -f "$SCRIPT_DIR/Containerfile.source" "$CTX"

USER_ARGS=()
[[ "$ENGINE" == *docker ]] && USER_ARGS=(--user "$(id -u):$(id -g)" -e HOME=/work)

if [ -n "$GBP" ]; then
    "$ENGINE" run --rm "${USER_ARGS[@]}" -v "$PROJECT_DIR:/src:ro,Z" -v "$WORK:/work:Z" "$TAG" bash -ec '
        export HOME=/work
        git config --global --add safe.directory "*"
        git clone -q /src /work/repo
        cd /work/repo
        gbp buildpackage --git-ignore-branch \
            --git-tarball-dir=/work/tarballs --git-export-dir=/work/build-area \
            --git-builder="debuild -us -uc"
    '
else
    SRC="$WORK/build-area/zestbay-$VERSION"
    tar -C "$WORK/build-area" -xJf "$WORK/tarballs/zestbay_$VERSION.orig.tar.xz"
    tar -c \
        --exclude=./target --exclude=./.git --exclude=./builddir --exclude=./build-dir \
        --exclude=./.flatpak-builder --exclude=./repo --exclude=./dist \
        --exclude=./pkg/deb/ppa --exclude='./pkg/deb/*.deb' --exclude='./pkg/deb/zestbay_*' \
        --exclude=./pkg/rpm/rpmbuild --exclude=./docs/ppa --exclude=./zestins/build \
        --exclude='__pycache__' --exclude='*.py[cod]' \
        . | tar -x -C "$SRC"
    cp "$WORK/tarballs/zestbay_$VERSION.orig.tar.xz" "$WORK/build-area/"
    "$ENGINE" run --rm --network none "${USER_ARGS[@]}" -v "$WORK:/work:Z" "$TAG" bash -ec "
        cd /work/build-area/zestbay-$VERSION
        dpkg-buildpackage -us -uc
    "
fi

echo ""
echo "Built in $WORK/build-area:"
ls -1 "$WORK/build-area" | grep -E '\.(deb|dsc|changes)$'
