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

```sh
sudo pacman -S zestbay                                                  # Arch, CachyOS, EndeavourOS, Manjaro
sudo add-apt-repository ppa:lemonxah/tools && sudo apt install zestbay  # Ubuntu 24.04 / 26.04
```

Debian, Fedora, AppImage and building from source: [Installation](https://github.com/lemonxah/zestbay/wiki/Installation).

## Documentation

Everything is in the [wiki](https://github.com/lemonxah/zestbay/wiki/). Start with [Getting Started](https://github.com/lemonxah/zestbay/wiki/Getting-Started).

## License

[MIT](LICENSE). Fonts: [SIL Open Font License](fonts/OFL.txt). The ZestBay name, logo and app icon are not covered by the license; see [Name and logo](https://github.com/lemonxah/zestbay/wiki/Name-and-Logo).
