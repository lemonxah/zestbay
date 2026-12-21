#!/bin/bash
set -euo pipefail

CHANNEL="${1:?usage: publish-prerelease.sh nightly|dev-build DIRECTORY}"
cd "${2:?usage: publish-prerelease.sh nightly|dev-build DIRECTORY}"
: "${VERSION:?}" "${COMMIT:?}" "${GITHUB_REPOSITORY:?}"
export GH_REPO="$GITHUB_REPOSITORY"
SITE="https://github.com/$GITHUB_REPOSITORY"

case "$CHANNEL" in
    nightly)   NAME="Nightly build"; WHEN="Rebuilt every night from the newest code on the \`dev\` branch." ;;
    dev-build) NAME="Dev build"; WHEN="Rebuilt after every change to the \`dev\` branch." ;;
    *)         echo "unknown channel $CHANNEL" >&2; exit 1 ;;
esac

BASE="${VERSION%%+*}+"
LABEL="${VERSION#"$BASE"}"
for file in *; do
    name="${file/"$BASE"/}"
    name="${name//\~/-}"
    [ "$name" = "$file" ] || mv -- "$file" "$name"
done

rm -f SHA256SUMS
sha256sum -- * > SHA256SUMS

row() {
    local file
    for file in $2; do
        [ -e "$file" ] || continue
        echo "| $1 | [$file]($SITE/releases/download/$CHANNEL/${file//+/%2B}) |"
    done
}

NOTES="$WHEN It may be broken; use the [latest release]($SITE/releases/latest) for anything important.

| For | Download |
|---|---|
$(row "Any distro (AppImage)" "zestbay-*.AppImage")
$(row "Debian 12" "*-debian12_amd64.deb")
$(row "Debian 13" "*-debian13_amd64.deb")
$(row "Fedora" "*.rpm")

Version: \`$LABEL\`
Commit: $COMMIT"

if ! gh release view "$CHANNEL" >/dev/null 2>&1; then
    gh release create "$CHANNEL" --prerelease --latest=false --target main \
        --title "$NAME" --notes "The first build is being uploaded."
fi

gh release upload "$CHANNEL" --clobber -- *
gh release view "$CHANNEL" --json assets --jq '.assets[].name' | while read -r asset; do
    [ -e "$asset" ] || gh release delete-asset "$CHANNEL" "$asset" --yes
done

gh api --silent -X PATCH "repos/$GITHUB_REPOSITORY/git/refs/tags/$CHANNEL" -f sha="$COMMIT" -F force=true \
    || echo "::warning::GitHub did not let the $CHANNEL tag move to $COMMIT. The packages are up to date."
gh release edit "$CHANNEL" --prerelease --latest=false --title "$NAME (${LABEL#nightly.})" --notes "$NOTES"
