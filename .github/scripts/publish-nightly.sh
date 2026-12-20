#!/bin/bash
set -euo pipefail

cd "${1:?usage: publish-nightly.sh DIRECTORY}"
: "${VERSION:?}" "${COMMIT:?}" "${GITHUB_REPOSITORY:?}"
export GH_REPO="$GITHUB_REPOSITORY"

rm -f SHA256SUMS
sha256sum -- * > SHA256SUMS

if ! gh release view nightly >/dev/null 2>&1; then
    gh release create nightly --prerelease --latest=false --target main \
        --title "Nightly" --notes "The first nightly build is being uploaded."
fi

gh release upload nightly -- * --clobber
gh release view nightly --json assets --jq '.assets[].name' | while read -r asset; do
    [ -e "$asset" ] || gh release delete-asset nightly "$asset" --yes
done

gh api --silent -X PATCH "repos/$GITHUB_REPOSITORY/git/refs/tags/nightly" -f sha="$COMMIT" -F force=true \
    || echo "::warning::GitHub did not let the nightly tag move to $COMMIT. The packages are up to date."
gh release edit nightly --prerelease --latest=false --title "Nightly ($VERSION)" --notes "Built automatically from the newest code on the dev branch. It may be broken; use the [latest release](https://github.com/$GITHUB_REPOSITORY/releases/latest) for anything important.

Version: \`$VERSION\`
Commit: $COMMIT"
