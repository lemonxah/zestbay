#!/bin/bash
set -euo pipefail

USAGE="usage: pkg/ci-cache.sh plan NAME | start DIRECTORY | trim DIRECTORY"
ACTION="${1:?$USAGE}"
WHERE="${2:?$USAGE}"
OUTPUT="${GITHUB_OUTPUT:-/dev/stdout}"
cd "$(dirname "$0")/.."

case "$ACTION" in
    plan)
        name="${WHERE//:/-}"
        echo "dir=target/$name" >> "$OUTPUT"
        echo "prefix=$name-$(date -u +%Y%m)-" >> "$OUTPUT"
        ;;
    start)
        mkdir -p "$WHERE"
        touch "$WHERE/.started"
        ;;
    trim)
        release="$WHERE/release"
        find "$release"/{.fingerprint,build,deps,examples,incremental} -mindepth 1 -maxdepth 1 \
            \( -name '*zestbay*' -o -name '*zbctl*' \) -exec rm -rf {} + 2>/dev/null || true
        find "$release" -maxdepth 1 -type f -delete
        rm -rf "$WHERE/appimage-work" "$WHERE/zestins-appimage"
        built=$(find "$release" -type f -path '*fingerprint/*' -newer "$WHERE/.started" -printf '%h\n' | sort -u)
        if [ -n "$built" ]; then
            echo "Compiled in this build: $(wc -l <<< "$built") libraries"
            echo "changed=true" >> "$OUTPUT"
        else
            echo "Every library came from an earlier build"
            echo "changed=false" >> "$OUTPUT"
        fi
        du -sh "$WHERE"
        ;;
    *)
        echo "$USAGE" >&2
        exit 1
        ;;
esac
