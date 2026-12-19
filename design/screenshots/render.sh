#!/usr/bin/env bash
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT=${1:-$ROOT/docs/screenshots}
TMP=$(mktemp -d /tmp/zestbay-screenshots.XXXXXX)
trap 'rm -rf "$TMP"' EXIT

mkdir -p "$OUT" "$TMP/out" "$TMP/home"
OUT=$(cd "$OUT" && pwd)
cd "$ROOT"

echo "Building the renderer"
BIN=$(cargo test --release --locked --bin zestbay --no-run --message-format=json |
    sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1)
cp "$BIN" "$TMP/render"

echo "Drawing the windows"
run=("$TMP/render" --ignored --exact gui::app::screenshots::render_screenshots)
clean=(env -i "PATH=$PATH" "ZESTBAY_SCREENSHOTS=$TMP/out")
if unshare -Urm true 2>/dev/null; then
    unshare -Urm sh -c 'mount -t tmpfs tmpfs /home && mkdir /home/user && cd / && exec "$@"' sh \
        "${clean[@]}" HOME=/home/user "${run[@]}" >"$TMP/log" 2>&1 || { cat "$TMP/log"; exit 1; }
else
    echo "No private /home here: the Preferences picture will show a temporary folder"
    (cd "$TMP" && "${clean[@]}" "HOME=$TMP/home" "${run[@]}") >"$TMP/log" 2>&1 || { cat "$TMP/log"; exit 1; }
fi

DARK='#1a1d23'
LIGHT='#f6f7f8'

picture() {
    local name=$1 background=$2 border=${3:-0}
    magick "$TMP/out/$name.pam" -background "$background" -flatten \
        -bordercolor "$background" -border "$border" -alpha off -strip "$OUT/$name.png"
}

crop() {
    magick "$TMP/out/$1.pam" -alpha off -crop "$3" +repage -strip "$OUT/$2.png"
}

volume() {
    local raw=$TMP/out/profile-menu.pam
    magick \( \( "$raw" -crop 440x420+2216+410 +repage \) \( "$raw" -crop 440x380+1790+1170 +repage \) -append \) \
        \( "$raw" -crop 500x800+2216+842 +repage \) +append +repage -alpha off -strip "$OUT/volume-crop.png"
}

themes() {
    local tile=(-crop 1240x900+640+270 +repage -resize 800x)
    magick \( "$TMP/out/theme-catppuccin.pam" "$TMP/out/theme-gruvbox.pam" "${tile[@]}" +append \) \
        \( "$TMP/out/theme-nord.pam" "$TMP/out/theme-solarized.pam" "${tile[@]}" +append \) \
        -append +repage -alpha off -strip "$OUT/themes.png"
}

echo "Writing $OUT"
jobs=()
start() {
    "$@" &
    jobs+=($!)
}

for name in main-dark profile-menu sessions port-menu meter-menu node-meters \
    rules add-plugin parameters cpu-usage; do
    start picture "$name" "$DARK"
done
start picture main-light "$LIGHT"
start picture preferences "$LIGHT" 48
start crop presets presets 640x1180+1662+340
start crop sessions sessions-crop 1180x430+0+0
start crop port-menu port-menu-crop 700x640+1650+370
start crop main-dark meters-crop 1500x1150+110+275
start crop meter-menu meter-menu-crop 920x1230+1355+215
start crop node-meters node-meters-crop 860x820+1150+280
start crop mixer mixer 1580x636+2818+930
start crop wires-circuit wires-crop 2050x1200+620+270
start volume
start themes
for job in "${jobs[@]}"; do
    wait "$job"
done
