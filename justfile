version := `grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)"/\1/'`
manifests := "Cargo.toml crates/ui-bridge/Cargo.toml crates/ui-toolkit/Cargo.toml crates/zestbay-core/Cargo.toml crates/zestbay-ctl/Cargo.toml"

[doc('Show current version')]
current:
    @echo "{{version}}"

[doc('Bump version: just bump 0.3.0')]
bump new_version:
    sed -i '0,/^version = ".*"/s//version = "{{new_version}}"/' {{manifests}}
    cargo update --workspace
    nix flake update --flake ./pkg/nix
    sed -i 's/^pkgver=.*/pkgver={{new_version}}/' pkg/zestbay/PKGBUILD pkg/zestins/PKGBUILD
    sed -i 's/^Version:.*/Version:        {{new_version}}/' pkg/rpm/zestbay.spec pkg/rpm/zestins.spec
    @echo "Bumped to {{new_version}}"

[doc('Run all tests')]
test:
    cargo test --workspace

[doc('Build release binary')]
build:
    cargo build --workspace --release

[doc('Build and install locally')]
install: build
    sudo install -Dm755 target/release/zestbay /usr/bin/zestbay
    sudo install -Dm755 target/release/zestbay-ui-bridge /usr/bin/zestbay-ui-bridge
    sudo install -Dm755 target/release/zestbay-plugin-host /usr/bin/zestbay-plugin-host
    sudo install -Dm644 zestbay.desktop /usr/share/applications/zestbay.desktop
    target/release/zestbay --completions bash | sudo install -Dm644 /dev/stdin /usr/share/bash-completion/completions/zestbay
    target/release/zestbay --completions zsh | sudo install -Dm644 /dev/stdin /usr/share/zsh/site-functions/_zestbay
    target/release/zestbay --completions fish | sudo install -Dm644 /dev/stdin /usr/share/fish/vendor_completions.d/zestbay.fish
    sudo install -Dm755 target/release/zbctl /usr/bin/zbctl
    target/release/zbctl completions bash | sudo install -Dm644 /dev/stdin /usr/share/bash-completion/completions/zbctl
    target/release/zbctl completions zsh | sudo install -Dm644 /dev/stdin /usr/share/zsh/site-functions/_zbctl
    target/release/zbctl completions fish | sudo install -Dm644 /dev/stdin /usr/share/fish/vendor_completions.d/zbctl.fish
    sudo install -Dm644 images/logo/zestbay-launcher.svg /usr/share/icons/hicolor/scalable/apps/zestbay.svg
    sudo install -Dm644 images/zesticon.png /usr/share/icons/hicolor/256x256/apps/zestbay.png
    sudo install -Dm644 images/zesttray.png /usr/share/icons/hicolor/256x256/apps/zestbay-tray.png
    -sudo gtk-update-icon-cache -q /usr/share/icons/hicolor
    -kbuildsycoca6 --noincremental >/dev/null 2>&1
    @echo "Installed"
    @echo "KDE keeps loaded icons in memory: run 'systemctl --user restart plasma-plasmashell' (or log out and in) to see a new icon."

[doc('Test, bump, commit, tag, push, and upload to the PPA. Stops before changing anything if a test fails. Optional message: just release 0.5.0 "fix remapping"')]
release new_version msg="":
    @git diff --quiet HEAD || { echo "There are uncommitted changes. Commit them first: the tests run on the files on disk, but the release is made from what is committed."; exit 1; }
    pkg/deb/release-ppa.sh --dry-run >/dev/null
    just preflight
    just bump {{new_version}}
    git add {{manifests}} Cargo.lock pkg/zestbay/PKGBUILD pkg/zestins/PKGBUILD pkg/rpm/zestbay.spec pkg/rpm/zestins.spec pkg/nix/flake.lock
    if git diff --cached --quiet; then \
        echo "Version bump already committed; continuing release"; \
    else \
        git commit -m "v{{new_version}}{{ if msg != "" { ": " + msg } else { "" } }}"; \
    fi
    git tag -a "v{{new_version}}" -m "v{{new_version}}{{ if msg != "" { ": " + msg } else { "" } }}"
    git push && git push --tags
    gh release create "v{{new_version}}" --generate-notes
    just ppa

[doc('Build, sign and upload this version to the Ubuntu PPA. Options go to pkg/deb/release-ppa.sh: just ppa --rev 2')]
ppa *options:
    pkg/deb/release-ppa.sh {{options}}

[doc('Build a .deb inside an Ubuntu container (podman/docker): pkg/deb/zestbay_<version>-<image>_amd64.deb')]
deb image="ubuntu:24.04":
    pkg/deb/build-deb.sh --container {{image}}

[doc('Build an AppImage inside an Ubuntu 22.04 container (podman/docker): target/appimage/zestbay-<version>-x86_64.AppImage')]
appimage:
    pkg/appimage/build-appimage.sh

[doc('Build zestins/build/zestins.lv2')]
zestins:
    make -C zestins

[doc('Install the Zestins bundle into ~/.lv2 (for trying them without a package)')]
zestins-install:
    make -C zestins install

[doc('Remove the Zestins bundle from ~/.lv2')]
zestins-uninstall:
    make -C zestins uninstall

[doc('Build the Zestins .deb inside an Ubuntu container: pkg/deb/zestins_<version>-<image>_amd64.deb')]
zestins-deb image="ubuntu:24.04":
    pkg/deb/build-zestins-deb.sh --container {{image}}

[doc('Build the Zestins .rpm inside a Fedora container: pkg/rpm/rpmbuild/RPMS/')]
zestins-rpm image="fedora:latest":
    pkg/rpm/build-zestins-rpm.sh --container {{image}}

[doc('Publish this version of Zestins to the AUR (run after just release): checksum, .SRCINFO, test build, commit and push. AUR checkout: ../aur/zestins or ZESTINS_AUR')]
release-zestins aur=env_var_or_default("ZESTINS_AUR", "../aur/zestins"):
    #!/usr/bin/env bash
    set -euo pipefail
    v="{{version}}"
    aur="$(realpath "{{aur}}")"
    [ -f "$aur/PKGBUILD" ] || { echo "No AUR checkout at $aur: clone ssh://aur@aur.archlinux.org/zestins.git there or set ZESTINS_AUR"; exit 1; }
    gh release view "v$v" >/dev/null 2>&1 || { echo "v$v is not released on GitHub yet: run just release $v first"; exit 1; }
    git -C "$aur" pull --ff-only --autostash
    work="$(mktemp -d)"
    trap 'rm -rf "$work"' EXIT
    curl -fsSL -o "$work/zestins-$v.tar.gz" "https://github.com/lemonxah/zestbay/archive/refs/tags/v$v.tar.gz"
    sum="$(sha256sum "$work/zestins-$v.tar.gz" | cut -d' ' -f1)"
    for f in pkg/zestins/PKGBUILD "$aur/PKGBUILD"; do
        if [ "$(sed -n 's/^pkgver=//p' "$f")" != "$v" ]; then
            sed -i -e "s/^pkgver=.*/pkgver=$v/" -e "s/^pkgrel=.*/pkgrel=1/" "$f"
        fi
        sed -i "s/^sha256sums=.*/sha256sums=('$sum')/" "$f"
    done
    (cd "$aur" && makepkg --printsrcinfo > .SRCINFO)
    cp "$aur/PKGBUILD" "$work/"
    (cd "$work" && makepkg -f --noconfirm)
    git -C "$aur" add PKGBUILD .SRCINFO
    if git -C "$aur" diff --cached --quiet; then
        echo "AUR zestins is already at $v"
    else
        git -C "$aur" commit -m "Update to $v"
        git -C "$aur" push
        echo "AUR zestins updated to $v"
    fi
    git diff --quiet -- pkg/zestins/PKGBUILD || echo "pkg/zestins/PKGBUILD now has the $v checksum: commit it with your next change"

[doc('Live tests: a private PipeWire, a real ZestBay and real plugin hosts (never touches your own audio)')]
test-live: zestins
    cargo build --workspace
    cargo test -p zestbay-ctl --test live -- --ignored --test-threads=1 --skip soak:: --skip bench:: --skip sweep::

[doc('Soak: random adds, removals, crashes, restarts, rate and period changes for the given minutes, with up to the given number of plugins')]
soak minutes="10" plugins="8": zestins
    cargo build --workspace
    ZESTBAY_SOAK_SECONDS=$(( {{minutes}} * 60 )) ZESTBAY_SOAK_PLUGINS={{plugins}} cargo test -p zestbay-ctl --test live -- --ignored --test-threads=1 --nocapture --exact soak::soak

[doc('Random clicks, keys and graph changes on the interface for the given minutes, sealed off from your session (needs bubblewrap)')]
monkey minutes="10" seed="1":
    cargo --config 'target."cfg(unix)".runner = ["bwrap", "--unshare-all", "--die-with-parent", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/run", "--tmpfs", "/tmp", "--dir", "/tmp/home", "--clearenv", "--setenv", "PATH", "/tmp/none", "--setenv", "HOME", "/tmp/home", "--setenv", "XDG_RUNTIME_DIR", "/tmp/home", "--setenv", "ZESTBAY_MONKEY_HOME", "/tmp/home", "--setenv", "ZESTBAY_MONKEY_SECONDS", "'$(( {{minutes}} * 60 ))'", "--setenv", "ZESTBAY_MONKEY_SEED", "{{seed}}", "--chdir", "/tmp/home"]' test --bin zestbay -- --ignored --exact gui::app::monkey::monkey --nocapture

[doc('Measure gaps, late cycles, XRUNs, CPU and memory over sample rates, periods and plugin counts')]
bench: zestins
    cargo build --workspace
    cargo test -p zestbay-ctl --test live -- --ignored --test-threads=1 --nocapture --exact bench::bench

[doc('Keep the last `just bench` run as the baseline later runs are compared with')]
bench-baseline:
    cp target/debug/live-bench/latest.json target/debug/live-bench/baseline.json

[doc('Load every installed plugin in turn in the sandbox (optionally only those matching a word) and report which fail')]
test-plugins filter="": zestins
    cargo build --workspace
    ZESTBAY_SWEEP_FILTER="{{filter}}" cargo test -p zestbay-ctl --test live -- --ignored --test-threads=1 --nocapture --exact sweep::sweep

test-dsp:
    make -C zestins test BUILD=../target/zestins-sanitized CFLAGS='-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all' LDFLAGS='-fsanitize=address,undefined'

check: test test-dsp
    cargo clippy --workspace --all-targets --locked -- -D warnings

[doc('What a release must pass: every check, then the live tests')]
preflight: check test-live
