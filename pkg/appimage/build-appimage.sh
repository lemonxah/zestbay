#!/bin/bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$PROJECT_DIR"

usage() {
    cat <<'EOT'
Build target/appimage/zestbay-<version>-x86_64.AppImage inside an Ubuntu
22.04 container (podman or docker). The AppImage runs on distros with
glibc 2.35 or newer and uses the host's PipeWire, GTK and libstdc++. It
brings its own PipeWire and X11 keyboard libraries for hosts without them.

Usage:
  pkg/appimage/build-appimage.sh [--image IMAGE]

  --image IMAGE  Base image (default ubuntu:22.04).
EOT
}

if [ "${ZESTBAY_APPIMAGE_INNER:-}" != 1 ]; then
    IMAGE="ubuntu:22.04"
    while [ $# -gt 0 ]; do
        case "$1" in
            --image)   IMAGE="$2"; shift 2 ;;
            -h|--help) usage; exit 0 ;;
            *)         echo "unknown option $1" >&2; exit 1 ;;
        esac
    done
    ENGINE=$(command -v podman || command -v docker || true)
    [ -n "$ENGINE" ] || { echo "podman or docker is required" >&2; exit 1; }
    SLUG="${IMAGE//[:\/]/-}"
    TAG="zestbay-appimage-build:$SLUG"
    "$ENGINE" build --build-arg "BASE=$IMAGE" -t "$TAG" -f "$SCRIPT_DIR/Containerfile" "$SCRIPT_DIR"
    USER_ARGS=()
    [[ "$ENGINE" == *docker ]] && USER_ARGS=(--user "$(id -u):$(id -g)" -e HOME=/tmp)
    "$ENGINE" run --rm "${USER_ARGS[@]}" \
        -v "$PROJECT_DIR:/src:Z" -w /src \
        -e ZESTBAY_APPIMAGE_INNER=1 \
        -e CARGO_TARGET_DIR="/src/target/appimage-$SLUG" \
        -e CARGO_HOME="/src/target/appimage-$SLUG/cargo-home" \
        -e APPIMAGE_OUT=/src/target/appimage \
        "$TAG" pkg/appimage/build-appimage.sh
    exit 0
fi

VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
OUT="${APPIMAGE_OUT:-target/appimage}"
WORK="$(realpath -m "$TARGET_DIR/appimage-work")"
APPDIR="$WORK/AppDir"
ZESTINS_BUILD="$(realpath -m "$TARGET_DIR/zestins-appimage")"
NAME="zestbay-${VERSION#*+}-x86_64.AppImage"
UPDATES=()
[[ "$VERSION" == *[+-]* ]] || UPDATES=(-u "gh-releases-zsync|lemonxah|zestbay|latest|zestbay-*-x86_64.AppImage.zsync")

cargo build --workspace --release --locked
make -C zestins BUILD="$ZESTINS_BUILD"

rm -rf "$WORK"
mkdir -p "$APPDIR/usr/bin" "$OUT"
install -m755 "$TARGET_DIR/release/zestbay" "$TARGET_DIR/release/zestbay-ui-bridge" "$TARGET_DIR/release/zestbay-plugin-host" "$APPDIR/usr/bin/"
strip "$APPDIR/usr/bin/zestbay" "$APPDIR/usr/bin/zestbay-ui-bridge" "$APPDIR/usr/bin/zestbay-plugin-host"

mkdir -p "$WORK/icons/256x256/apps" "$WORK/icons/scalable/apps"
cp images/zesticon.png "$WORK/icons/256x256/apps/zestbay.png"
cp images/logo/zestbay-launcher.svg "$WORK/icons/scalable/apps/zestbay.svg"
install -Dm644 images/zesttray.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/zestbay-tray.png"
install -Dm644 LICENSE "$APPDIR/usr/share/doc/zestbay/LICENSE"

HOST_LIBS=(
    "libpipewire-0.3.so*" "libstdc++.so*" "libgcc_s.so*"
    "libgtk-3.so*" "libgdk-3.so*" "libgdk_pixbuf-2.0.so*"
    "libglib-2.0.so*" "libgobject-2.0.so*" "libgio-2.0.so*" "libgmodule-2.0.so*" "libgthread-2.0.so*"
    "libpango-1.0.so*" "libpangocairo-1.0.so*" "libpangoft2-1.0.so*"
    "libcairo.so*" "libcairo-gobject.so*" "libatk-1.0.so*" "libatk-bridge-2.0.so*" "libatspi.so*"
    "libharfbuzz.so*" "libfontconfig.so*" "libfreetype.so*" "libepoxy.so*"
    "libdbus-1.so*" "libsystemd.so*" "libwayland-*.so*" "libdrm.so*" "libgbm.so*" "libvulkan.so*"
    "libxkbcommon.so*" "libEGL.so*" "libGL.so*" "libGLX.so*" "libX11.so*" "libXcursor.so*" "libXi.so*" "libXrandr.so*"
)
EXCLUDES=()
for lib in "${HOST_LIBS[@]}"; do EXCLUDES+=(--exclude-library "$lib"); done

export NO_STRIP=1

linuxdeploy --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/zestbay" \
    --executable "$APPDIR/usr/bin/zestbay-ui-bridge" \
    --executable "$APPDIR/usr/bin/zestbay-plugin-host" \
    --desktop-file zestbay.desktop \
    --icon-file "$WORK/icons/256x256/apps/zestbay.png" \
    --icon-file "$WORK/icons/scalable/apps/zestbay.svg" \
    "${EXCLUDES[@]}"

shopt -s nullglob
for lib in "${HOST_LIBS[@]}"; do
    rm -f "$APPDIR"/usr/lib/$lib
done
shopt -u nullglob

while :; do
    NEEDED=$({ find "$APPDIR" -type f \( -name '*.so*' -o -path "$APPDIR/usr/bin/*" \) -exec readelf -d {} + 2>/dev/null || true; } \
        | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort -u)
    REMOVED=0
    for lib in "$APPDIR"/usr/lib/*.so*; do
        [ -f "$lib" ] || continue
        grep -qxF "$(basename "$lib")" <<<"$NEEDED" && continue
        rm -f "$lib"
        REMOVED=1
    done
    [ "$REMOVED" = 1 ] || break
done

SYSTEM_LIBS="/usr/lib/$(gcc -print-multiarch)"
FALLBACK="$APPDIR/usr/lib/fallback"
for lib in libpipewire-0.3.so.0 libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    install -Dm644 "$SYSTEM_LIBS/$lib" "$FALLBACK/$lib/$lib"
done
PIPEWIRE="$FALLBACK/libpipewire-0.3.so.0"
for module in rt protocol-native client-node client-device adapter metadata session-manager; do
    install -Dm644 -t "$PIPEWIRE/pipewire-0.3" "$SYSTEM_LIBS/pipewire-0.3/libpipewire-module-$module.so"
done
for plugin in support audioconvert; do
    install -Dm644 -t "$PIPEWIRE/spa-0.2/$plugin" "$SYSTEM_LIBS/spa-0.2/$plugin/libspa-$plugin.so"
done
install -Dm644 -t "$PIPEWIRE/config" /usr/share/pipewire/client.conf
for package in pipewire libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
    install -Dm644 "/usr/share/doc/$package/copyright" "$APPDIR/usr/share/doc/$package/copyright"
done
find "$FALLBACK" -name '*.so*' -type f -exec strip --strip-unneeded {} +

mkdir -p "$APPDIR/usr/lib/lv2"
cp -r "$ZESTINS_BUILD/zestins.lv2" "$APPDIR/usr/lib/lv2/"
strip --strip-unneeded "$APPDIR"/usr/lib/lv2/zestins.lv2/*.so

rm -f "$APPDIR/.DirIcon"
cp "$APPDIR/usr/share/icons/hicolor/256x256/apps/zestbay.png" "$APPDIR/.DirIcon"

rm -f "$APPDIR/AppRun" "$APPDIR/AppRun.wrapped"
install -m755 "$SCRIPT_DIR/AppRun" "$APPDIR/AppRun"

rm -f "$OUT/$NAME" "$OUT/$NAME.zsync"
(cd "$OUT" && ARCH=x86_64 VERSION="$VERSION" appimagetool \
    --runtime-file /opt/runtime-x86_64 \
    "${UPDATES[@]}" \
    "$APPDIR" "$NAME")

echo ""
echo "AppImage built: $OUT/$NAME"
du -h "$OUT/$NAME" | cut -f1
