#!/bin/bash
set -euo pipefail

USAGE="usage: publish-prerelease.sh nightly|dev-build start | nightly|dev-build appimage|deb|rpm DIRECTORY"
CHANNEL="${1:?$USAGE}"
KIND="${2:?$USAGE}"
[ "$KIND" = start ] || cd "${3:?$USAGE}"
: "${VERSION:?}" "${COMMIT:?}" "${GITHUB_REPOSITORY:?}"
export GH_REPO="$GITHUB_REPOSITORY"
SITE="https://github.com/$GITHUB_REPOSITORY"

case "$CHANNEL" in
    nightly)   NAME="Nightly build"; WHEN="Built at night from the newest code on the \`dev\` branch."; KEEP=14 ;;
    dev-build) NAME="Dev build"; WHEN="Built after a change to the \`dev\` branch."; KEEP=10 ;;
    *)         echo "unknown channel $CHANNEL" >&2; exit 1 ;;
esac
case "$KIND" in
    start|appimage|deb|rpm) ;;
    *) echo "unknown kind $KIND" >&2; exit 1 ;;
esac

BASE="${VERSION%%+*}+"
LABEL="${VERSION#"$BASE"}"
TAG="$CHANNEL-$(grep -oE '[0-9]{8}\.g?[0-9a-f]+$' <<< "$VERSION" | tr . -)"

builds() {
    gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq \
        ".[] | select(.prerelease and (.tag_name | test(\"^$CHANNEL-[0-9]{8}-\"))) | \"\(.published_at) \(.tag_name) \(.assets | length)\"" \
        | sort -r
}

remove() {
    echo "Removing $1"
    gh release delete "$1" --cleanup-tag --yes || echo "::warning::$1 could not be removed"
}

if ! gh release view "$TAG" >/dev/null 2>&1; then
    gh release create "$TAG" --prerelease --latest=false --target "$COMMIT" \
        --title "$NAME" --notes "The packages are being built."
fi

if [ "$KIND" = start ]; then
    kept=0
    while read -r _ tag files; do
        [ -n "$tag" ] && [ "$tag" != "$TAG" ] || continue
        if [ "$files" = 0 ] || [ $((kept += 1)) -ge "$KEEP" ]; then
            remove "$tag"
        fi
    done <<< "$(builds)"
else
    for file in *; do
        name="${file/"$BASE"/}"
        name="${name//\~/-}"
        [ "$name" = "$file" ] || mv -- "$file" "$name"
    done
    sums=$(sha256sum -- *)
    echo "$sums" > "SHA256SUMS.$KIND"
    gh release upload "$TAG" --clobber -- *
fi

published=$(gh release view "$TAG" --json assets --jq '.assets[].name')
ROWS=""
READY=true
row() {
    local asset found=false
    while read -r asset; do
        [[ "$asset" == $2 ]] || continue
        found=true
        ROWS+="| $1 | [$asset]($SITE/releases/download/$TAG/${asset//+/%2B}) |"$'\n'
    done <<< "$published"
    if [ "$found" = false ]; then
        READY=false
        ROWS+="| $1 | Not ready yet |"$'\n'
    fi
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

NOTES="$WHEN It may be broken; use the [latest release]($SITE/releases/latest) for anything important, or go back to an [earlier build]($SITE/releases?q=tag%3A$CHANNEL).

| For | Download |
|---|---|
$ROWS
Version: \`$LABEL\`
$STATE"

gh release edit "$TAG" --prerelease --latest=false --title "$NAME (${LABEL#nightly.})" --notes "$NOTES"
