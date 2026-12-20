#!/bin/bash
set -euo pipefail

VERSION="${1:?usage: pkg/release-pr.sh VERSION [MESSAGE]}"
MESSAGE="${2:-}"
TITLE="v$VERSION${MESSAGE:+: $MESSAGE}"
BRANCH="release/v$VERSION"
cd "$(dirname "$0")/.."

die() { echo "error: $*" >&2; exit 1; }
current() { grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/'; }
on_latest_main() {
    [ "$(git branch --show-current)" = main ] || die "Releases are made from main. Merge dev into main, then switch to main."
    git diff --quiet HEAD || die "There are uncommitted changes. The release is made from what is on GitHub."
    git fetch --quiet origin main
    [ "$(git rev-parse HEAD)" = "$(git rev-parse FETCH_HEAD)" ] || die "main here is not the same as main on GitHub. Pull first."
}

on_latest_main
pkg/deb/release-ppa.sh --dry-run >/dev/null
just preflight
on_latest_main

if [ "$(current)" = "$VERSION" ]; then
    echo "main is already at $VERSION; continuing release"
else
    git switch -C "$BRANCH"
    pkg/set-version.sh "$VERSION"
    git commit -am "$TITLE"
    git push --force -u origin "$BRANCH"
    if [ "$(gh pr list --head "$BRANCH" --base main --json number --jq length)" = 0 ]; then
        gh pr create --base main --head "$BRANCH" --title "$TITLE" --body "Version bump to $VERSION."
    fi
    echo "Waiting for the checks to start"
    for _ in $(seq 60); do
        [ "$(gh pr view "$BRANCH" --json statusCheckRollup --jq '.statusCheckRollup | length')" = 0 ] || break
        sleep 5
    done
    gh pr checks "$BRANCH" --watch --fail-fast || die "A check failed. Nothing was released; see the pull request."
    gh pr merge "$BRANCH" --squash --subject "$TITLE" --body "" --delete-branch
    git switch main
    git pull --ff-only origin main
    [ "$(current)" = "$VERSION" ] || die "main is at $(current), not $VERSION"
fi

PREVIOUS="$(gh release view --json tagName --jq .tagName)"
git rev-parse --quiet --verify "refs/tags/v$VERSION" >/dev/null || git tag -a "v$VERSION" -m "$TITLE"
git push origin "v$VERSION"
gh release create "v$VERSION" --verify-tag --generate-notes --notes-start-tag "$PREVIOUS"
if ! gh api --silent -X POST "repos/{owner}/{repo}/merges" -f base=dev -f head=main -f commit_message="Merge v$VERSION into dev"; then
    echo "warning: main could not be merged into dev. Do it by hand, or nightly builds keep the old version number." >&2
fi
just ppa
