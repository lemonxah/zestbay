#!/bin/bash
set -euo pipefail
shopt -s extglob

USAGE="usage: publish-prerelease.sh nightly|dev-build appimage|deb|rpm DIRECTORY"
CHANNEL="${1:?$USAGE}"
KIND="${2:?$USAGE}"
cd "${3:?$USAGE}"
: "${VERSION:?}" "${COMMIT:?}" "${GITHUB_REPOSITORY:?}"
export GH_REPO="$GITHUB_REPOSITORY"
SITE="https://github.com/$GITHUB_REPOSITORY"

case "$CHANNEL" in
    nightly)   NAME="Nightly build"; WHEN="Rebuilt every night from the newest code on the \`dev\` branch." ;;
    dev-build) NAME="Dev build"; WHEN="Rebuilt after every change to the \`dev\` branch." ;;
    *)         echo "unknown channel $CHANNEL" >&2; exit 1 ;;
esac

case "$KIND" in
    appimage) OURS="@(*.AppImage|*.AppImage.zsync|SHA256SUMS?(.appimage))" ;;
    deb)      OURS="@(*.deb|*.tar.gz|SHA256SUMS?(.deb))" ;;
    rpm)      OURS="@(*.rpm|SHA256SUMS?(.rpm))" ;;
    *)        echo "unknown kind $KIND" >&2; exit 1 ;;
esac

BASE="${VERSION%%+*}+"
LABEL="${VERSION#"$BASE"}"
for file in *; do
    name="${file/"$BASE"/}"
    name="${name//\~/-}"
    [ "$name" = "$file" ] || mv -- "$file" "$name"
done

sums=$(sha256sum -- *)
echo "$sums" > "SHA256SUMS.$KIND"

assets() {
    gh release view "$CHANNEL" --json assets --jq '.assets[].name'
}

if ! gh release view "$CHANNEL" >/dev/null 2>&1; then
    gh release create "$CHANNEL" --prerelease --latest=false --target main \
        --title "$NAME" --notes "The first build is being uploaded."
fi

gh release upload "$CHANNEL" --clobber -- *
published=$(assets)
while read -r asset; do
    if [[ "$asset" == $OURS ]] && [ ! -e "$asset" ]; then
        gh release delete-asset "$CHANNEL" "$asset" --yes
    fi
done <<< "$published"
published=$(assets)

ROWS=""
READY=true
row() {
    local asset for found=false
    while read -r asset; do
        [[ "$asset" == $2 ]] || continue
        for="$1"
        if [[ "$asset" == *"$LABEL"* ]]; then
            found=true
        else
            for="$1 (previous build, the new one is not ready yet)"
        fi
        ROWS+="| $for | [$asset]($SITE/releases/download/$CHANNEL/${asset//+/%2B}) |"$'\n'
    done <<< "$published"
    [ "$found" = true ] || READY=false
}
row "Any distro (AppImage)" "zestbay-*.AppImage"
row "Debian 12" "*-debian12_amd64.deb"
row "Debian 13" "*-debian13_amd64.deb"
row "Fedora" "zest*.rpm"

if [ "$READY" = true ]; then
    STATE="Commit: $COMMIT"
else
    STATE="Commit (some packages are not ready yet): $COMMIT"
fi

NOTES="$WHEN It may be broken; use the [latest release]($SITE/releases/latest) for anything important.

| For | Download |
|---|---|
$ROWS
Version: \`$LABEL\`
$STATE"

gh api --silent -X PATCH "repos/$GITHUB_REPOSITORY/git/refs/tags/$CHANNEL" -f sha="$COMMIT" -F force=true \
    || echo "::warning::GitHub did not let the $CHANNEL tag move to $COMMIT. The packages are up to date."
gh release edit "$CHANNEL" --prerelease --latest=false --title "$NAME (${LABEL#nightly.})" --notes "$NOTES"
