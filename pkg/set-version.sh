#!/bin/bash
set -euo pipefail

VERSION="${1:?usage: pkg/set-version.sh VERSION}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+([+-][0-9A-Za-z.]+)?$ ]] || { echo "not a version: $VERSION" >&2; exit 1; }
cd "$(dirname "$0")/.."

new_flake_lock() {
    local engine
    if command -v nix >/dev/null; then
        cp pkg/nix/flake.nix pkg/nix/flake.lock "$1/"
        nix --extra-experimental-features "nix-command flakes" flake update --flake "path:$1"
    elif engine=$(command -v podman || command -v docker); then
        tar -C pkg/nix -c flake.nix flake.lock | "$engine" run --rm -i docker.io/nixos/nix:latest sh -c '
            mkdir /tmp/flake && tar -x -C /tmp/flake &&
            nix --extra-experimental-features "nix-command flakes" flake update --flake path:/tmp/flake >&2 &&
            cat /tmp/flake/flake.lock' > "$1/flake.lock"
    else
        echo "nix, podman or docker is needed to update it" >&2
        return 1
    fi
    [ -s "$1/flake.lock" ]
}

sed -i "0,/^version = \".*\"/s//version = \"$VERSION\"/" Cargo.toml crates/*/Cargo.toml
cargo update --workspace
sed -i "s/^pkgver=.*/pkgver=${VERSION/-/}/" pkg/zestbay/PKGBUILD pkg/zestins/PKGBUILD
sed -i "s/^Version:.*/Version:        $(tr - '~' <<< "$VERSION")/" pkg/rpm/zestbay.spec pkg/rpm/zestins.spec

if [[ "$VERSION" != *[+-]* ]]; then
    WORK="$(mktemp -d)"
    trap 'rm -rf "$WORK"' EXIT
    if new_flake_lock "$WORK"; then
        cat "$WORK/flake.lock" > pkg/nix/flake.lock
        echo "pkg/nix/flake.lock is up to date"
    else
        echo "warning: pkg/nix/flake.lock was not updated. The Nix package keeps building with the versions it had." >&2
    fi
fi
echo "Version is now $VERSION"
