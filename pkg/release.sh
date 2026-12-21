#!/bin/bash
set -euo pipefail

VERSION="${1:?usage: pkg/release.sh VERSION [MESSAGE]}"
MESSAGE="${2:-}"
TITLE="v$VERSION${MESSAGE:+: $MESSAGE}"
cd "$(dirname "$0")/.."

die() { echo "error: $*" >&2; exit 1; }
current() { grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/'; }
on_latest_dev() {
    [ "$(git branch --show-current)" = dev ] || die "Releases start from dev. Switch to dev first."
    git diff --quiet HEAD || die "There are uncommitted changes. Commit them first: the release is made from what is committed."
    git fetch --quiet origin dev
    git merge-base --is-ancestor FETCH_HEAD HEAD || die "dev on GitHub has commits that are not here. Pull first."
}

on_latest_dev
! gh release view "v$VERSION" >/dev/null 2>&1 || die "v$VERSION is already released."
pkg/deb/release-ppa.sh --dry-run >/dev/null
just preflight
on_latest_dev

if [ "$(current)" != "$VERSION" ]; then
    pkg/set-version.sh "$VERSION"
    git commit -am "$TITLE"
fi
git push origin dev

PR="$(gh pr list --head dev --base main --state open --json number --jq '.[0].number // empty')"
if [ -z "$PR" ]; then
    gh pr create --base main --head dev --title "$TITLE" --body "Merging this releases v$VERSION. Use \"Create a merge commit\", not squash."
else
    gh pr edit "$PR" --title "$TITLE" --body "Merging this releases v$VERSION. Use \"Create a merge commit\", not squash."
fi

cat <<MSG

Next:
  - Merge the pull request when its checks are green. GitHub then tags v$VERSION, makes the release and builds the packages.
  - Switch to main, pull, and run: just ppa
MSG
