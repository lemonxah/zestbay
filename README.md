# ZestBay

<p align="center">
  <img src="images/logo/zestbay-logo.svg" alt="ZestBay" width="420">
</p>

<p align="center">
  <strong>A PipeWire patchbay with built-in LV2, LADSPA, VST2, VST3 and CLAP plugin hosting.</strong>
</p>

<p align="center">
  <a href="https://zestworx.com/zestbay"><strong>Website</strong></a>
  &middot; <a href="https://github.com/lemonxah/zestbay/wiki/Installation">Install</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/wiki/">Documentation</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/releases/latest">Releases</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/releases/tag/nightly">Nightly</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/releases/tag/dev-build">Dev build</a>
</p>

<p align="center">
  <a href="https://github.com/lemonxah/zestbay/actions"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fbuild.json" alt="Build of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/actions/workflows/check.yml"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ftests.json" alt="Tests of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fartifacts.json" alt="Files attached to the latest release"></a>
</p>

<p align="center">
  <img src="docs/screenshots/main-dark.png" alt="ZestBay patchbay" width="100%">
</p>

See every node on your system, wire them by dragging, drop plugins into any connection, and let patchbay rules restore your routing whenever a device or app appears. Each plugin runs in its own crash-safe process.

## Install

<table>
  <tr><th>Distro and Repo</th><th>Version</th></tr>
  <tr><td><a href="https://github.com/lemonxah/zestbay/releases/latest">Latest release</a> <sub>AppImage, Fedora RPM, Debian 12/13 .deb</sub></td><td><a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Frelease.json" alt="Latest release version"></a></td></tr>
  <tr><td><a href="https://github.com/lemonxah/zestbay/releases/tag/nightly">Nightly build</a> <sub>AppImage, Fedora RPM, Debian 12/13 .deb</sub></td><td>New every night</td></tr>
  <tr><td><a href="https://github.com/lemonxah/zestbay/releases/tag/dev-build">Dev build</a> <sub>AppImage, Fedora RPM, Debian 12/13 .deb</sub></td><td>New after every change</td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 24.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-24.04.json" alt="Ubuntu 24.04 version"></a></td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 26.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-26.04.json" alt="Ubuntu 26.04 version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">Arch Linux</a> <sub>extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Farch.json" alt="Arch Linux version"></a></td></tr>
  <tr><td><a href="https://packages.cachyos.org/package/extra/x86_64/zestbay">CachyOS</a> <sub>extra</sub></td><td><a href="https://packages.cachyos.org/package/extra/x86_64/zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fcachyos.json" alt="CachyOS version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">EndeavourOS</a> <sub>Arch extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fendeavouros.json" alt="EndeavourOS version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>stable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-stable.json" alt="Manjaro stable version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>unstable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-unstable.json" alt="Manjaro unstable version"></a></td></tr>
  <tr><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/">Fedora</a> <sub>Audinux COPR</sub></td><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ffedora-audinux.json" alt="Fedora version"></a></td></tr>
</table>

<p><sub>Green is the latest release, red is behind it. Distro packages are kept up to date by their packagers.</sub></p>

```sh
sudo pacman -S zestbay                                                  # Arch, CachyOS, EndeavourOS, Manjaro
sudo add-apt-repository ppa:lemonxah/tools && sudo apt install zestbay  # Ubuntu 24.04 / 26.04
```

Debian, Fedora, AppImage and building from source: [Installation](https://github.com/lemonxah/zestbay/wiki/Installation).

The [nightly build](https://github.com/lemonxah/zestbay/releases/tag/nightly) and the [dev build](https://github.com/lemonxah/zestbay/releases/tag/dev-build) have the newest changes before they are released. They may be broken.

### Nix Flake

Requires [Nix](https://nixos.org/download/) with flakes [enabled](https://wiki.nixos.org/wiki/Flakes#Setup). This will pull from and compile the main branch:

```bash
# run directly
nix run 'github:lemonxah/zestbay?dir=pkg/nix'

# install default package
nix profile add 'github:lemonxah/zestbay?dir=pkg/nix'
```

Examples using the zestbay flake as an input for NixOS and Home Manager with flakes are in the [installation wiki](https://github.com/lemonxah/zestbay/wiki/Installation).

## Documentation

Everything is in the [wiki](https://github.com/lemonxah/zestbay/wiki/). Start with [Getting Started](https://github.com/lemonxah/zestbay/wiki/Getting-Started).

## License

[MIT](LICENSE). Fonts: [SIL Open Font License](fonts/OFL.txt). The ZestBay name, logo and app icon are not covered by the license; see [Name and logo](https://github.com/lemonxah/zestbay/wiki/Name-and-Logo).
