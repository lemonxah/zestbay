{
  runCommand,
  desktop-file-utils,
  xvfb-run,
  dbus,
  coreutils,
  zestbay,
  zestins,
}:

{
  packaging =
    runCommand "zestbay-packaging-check"
      {
        nativeBuildInputs = [ desktop-file-utils ];
      }
      ''
        set -euo pipefail

        check_exec() { test -x "$1" || { echo "MISSING EXEC: $1" >&2; exit 1; }; }
        check_file() { test -s "$1" || { echo "MISSING FILE: $1" >&2; exit 1; }; }

        check_exec "${zestbay}/bin/zestbay"
        check_exec "${zestbay}/bin/zbctl"
        check_exec "${zestbay}/lib/zestbay/zestbay-ui-bridge"
        check_exec "${zestbay}/lib/zestbay/zestbay-plugin-host"

        lv2_dir="${zestins}/lib/lv2/zestins.lv2"
        check_exec "$lv2_dir/zestins.so"
        check_exec "$lv2_dir/zestins_ui.so"
        check_file "$lv2_dir/manifest.ttl"

        for ttl in \
          synth.ttl \
          meter.ttl \
          midi-switch.ttl \
          reverb.ttl \
          midi-utility.ttl \
          utility.ttl \
          delay.ttl \
          tone.ttl \
          compressor.ttl \
          eq.ttl \
          gate.ttl \
          push-to-talk.ttl
        do
          check_file "$lv2_dir/$ttl"
        done

        desktop-file-validate "${zestbay}/share/applications/zestbay.desktop"

        for f in \
          share/bash-completion/completions/zestbay \
          share/zsh/site-functions/_zestbay \
          share/fish/vendor_completions.d/zestbay.fish \
          share/bash-completion/completions/zbctl \
          share/zsh/site-functions/_zbctl \
          share/fish/vendor_completions.d/zbctl.fish \
          share/icons/hicolor/scalable/apps/zestbay.svg \
          share/icons/hicolor/256x256/apps/zestbay.png \
          share/icons/hicolor/256x256/apps/zestbay-tray.png
        do
          check_file "${zestbay}/$f"
        done

        "${zestbay}/bin/zestbay" --help >/dev/null
        "${zestbay}/bin/zbctl" --help >/dev/null
        touch "$out"
      '';

  smoke-gui =
    runCommand "zestbay-gui-smoke-check"
      {
        nativeBuildInputs = [
          xvfb-run
          dbus
          coreutils
        ];
      }
      ''
        set -euo pipefail
        export HOME="$TMPDIR"
        export XDG_RUNTIME_DIR="$TMPDIR/runtime"
        mkdir -p "$XDG_RUNTIME_DIR"

        DBUS_ADDR_FILE="$TMPDIR/dbus.addr"
        dbus-daemon \
          --config-file="${dbus}/share/dbus-1/session.conf" \
          --print-address=1 \
          --fork \
          > "$DBUS_ADDR_FILE"
        export DBUS_SESSION_BUS_ADDRESS="$(cat "$DBUS_ADDR_FILE")"

        xvfb-run -a -s "-screen 0 1280x720x24" \
          sh -c '
            timeout -s TERM 3 ${zestbay}/bin/zestbay
            code=$?
            test "$code" -eq 124 -o "$code" -eq 0
          '
        touch "$out"
      '';
}
