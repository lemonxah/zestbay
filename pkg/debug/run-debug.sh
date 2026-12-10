#!/bin/bash
set -u

DIR="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
LOG="$PWD/zestbay-debug-$(date +%Y%m%d-%H%M%S).log"

if ! command -v gdb >/dev/null; then
    echo "gdb is needed for this. Install it first, for example: sudo apt install gdb"
    exit 1
fi
if pgrep -x -u "$(id -u)" zestbay >/dev/null; then
    echo "ZestBay is already running. Quit it first (tray icon > Quit), then run this again."
    exit 1
fi

export RUST_BACKTRACE=full
export RUST_LOG="${RUST_LOG:-info,zestbay=debug,zestbay_core=debug}"
export DEBUGINFOD_URLS="${DEBUGINFOD_URLS:-https://debuginfod.debian.net}"

echo "Starting ZestBay under gdb. Make it crash, then wait until this says it is done."
{
    "$DIR/zestbay" --version
    uname -srm
    grep '^PRETTY_NAME' /etc/os-release
    pipewire --version
    echo "session: ${XDG_SESSION_TYPE:-unknown} ${XDG_CURRENT_DESKTOP:-unknown}"
    echo
    gdb -nx -q -batch \
        -iex "set debuginfod enabled off" \
        -ex "set pagination off" \
        -ex "set confirm off" \
        -ex "set print thread-events off" \
        -ex "handle SIGPIPE nostop noprint pass" \
        -ex "run" \
        -ex "echo \n=== crashed thread ===\n" \
        -ex "bt full" \
        -ex "info registers" \
        -ex "echo \n=== all threads ===\n" \
        -ex "thread apply all bt" \
        -ex "echo \n=== crashed thread with PipeWire symbols ===\n" \
        -ex "nosharedlibrary" \
        -ex "set debuginfod enabled on" \
        -ex "sharedlibrary pipewire" \
        -ex "sharedlibrary spa" \
        -ex "set debuginfod enabled off" \
        -ex "sharedlibrary" \
        -ex "bt full" \
        --args "$DIR/zestbay" "$@"
} </dev/null 2>&1 | tee "$LOG"

echo
echo "Done. Please send this file: $LOG"
