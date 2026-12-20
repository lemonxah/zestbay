#!/bin/bash
set -euo pipefail

: "${GITHUB_SHA:?}" "${GITHUB_REPOSITORY:?}"
export GH_REPO="$GITHUB_REPOSITORY"
VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
TAG="v$VERSION"

if [ "$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq "any(.[]; .tag_name == \"$TAG\")")" = true ]; then
    echo "$TAG is already released; nothing to do"
    exit 0
fi

PREVIOUS=$(gh release view --json tagName --jq .tagName)
gh release create "$TAG" --target "$GITHUB_SHA" --title "$TAG" --generate-notes --notes-start-tag "$PREVIOUS"

FAILED=()
for workflow in appimage.yml deb.yml rpm.yml; do
    gh workflow run "$workflow" --ref "$TAG" -f tag="$TAG" || FAILED+=("$workflow")
done
gh workflow run check.yml --ref "$TAG" || FAILED+=(check.yml)
[ ${#FAILED[@]} = 0 ] || { echo "::error::$TAG is released, but these did not start: ${FAILED[*]}. Start them by hand for $TAG from the Actions tab."; exit 1; }
