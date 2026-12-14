# ZestBay

<p align="center">
  <img src="images/logo/zestbay-logo.svg" alt="ZestBay" width="420">
</p>

<p align="center">
  <strong>A PipeWire patchbay and audio routing manager with integrated LV2, LADSPA, VST2, VST3, and CLAP plugin hosting.</strong>
</p>

<p align="center">
  Built with Rust + Qt6/QML for a fast, native Linux desktop experience.
</p>

<p align="center">
  <a href="https://zestworx.com/zestbay"><strong>Website</strong></a>
  &middot; <a href="https://github.com/lemonxah/zestbay/wiki/Installation">Install</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/wiki">Documentation</a>
  &middot; <a href="https://github.com/lemonxah/zestbay/releases/latest">Releases</a>
</p>

<p align="center">
  <a href="https://github.com/lemonxah/zestbay/actions"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fbuild.json" alt="Build of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/actions/workflows/check.yml"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ftests.json" alt="Tests of the latest release"></a>
  <a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fartifacts.json" alt="Files attached to the latest release"></a>
</p>

<table align="center">
  <tr><th>Where</th><th>Version</th></tr>
  <tr><td><a href="https://github.com/lemonxah/zestbay/releases/latest">Latest release</a> <sub>AppImage, Fedora RPM, Debian 12/13 .deb</sub></td><td><a href="https://github.com/lemonxah/zestbay/releases/latest"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Frelease.json" alt="Latest release version"></a></td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 24.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-24.04.json" alt="Ubuntu 24.04 version"></a></td></tr>
  <tr><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools">Ubuntu 26.04</a> <sub>PPA</sub></td><td><a href="https://launchpad.net/~lemonxah/+archive/ubuntu/tools"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fubuntu-26.04.json" alt="Ubuntu 26.04 version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">Arch Linux</a> <sub>extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Farch.json" alt="Arch Linux version"></a></td></tr>
  <tr><td><a href="https://packages.cachyos.org/package/cachyos-extra-v3/x86_64_v3/zestbay">CachyOS</a> <sub>cachyos-extra</sub></td><td><a href="https://packages.cachyos.org/package/cachyos-extra-v3/x86_64_v3/zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fcachyos.json" alt="CachyOS version"></a></td></tr>
  <tr><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/">EndeavourOS</a> <sub>Arch extra</sub></td><td><a href="https://archlinux.org/packages/extra/x86_64/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fendeavouros.json" alt="EndeavourOS version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>stable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-stable.json" alt="Manjaro stable version"></a></td></tr>
  <tr><td><a href="https://manjaristas.org/branch_compare?q=zestbay">Manjaro</a> <sub>unstable</sub></td><td><a href="https://manjaristas.org/branch_compare?q=zestbay"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Fmanjaro-unstable.json" alt="Manjaro unstable version"></a></td></tr>
  <tr><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/">Fedora</a> <sub>Audinux COPR</sub></td><td><a href="https://copr.fedorainfracloud.org/coprs/ycollet/audinux/package/zestbay/"><img src="https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Flemonxah%2Fzestbay%2Fbadges%2Ffedora-audinux.json" alt="Fedora version"></a></td></tr>
</table>

<p align="center"><sub>Green is the latest release, red is behind it. Distro packages are kept up to date by their packagers.</sub></p>

---

## What is ZestBay?

ZestBay is a visual audio routing tool for PipeWire on Linux. See every node on your system (apps, hardware, virtual sinks), connect ports by dragging, host LV2, LADSPA, VST2, VST3 and CLAP effects right in the graph, and let patchbay rules restore your routing whenever a device or app appears.

<p align="center">
  <img src="docs/screenshots/main-dark.png" alt="ZestBay patchbay (dark theme)" width="100%">
</p>

## Features

- **Patchbay**: real-time PipeWire graph, drag-and-drop wiring, five wire styles, undo/redo, auto layout. [Graph View](https://github.com/lemonxah/zestbay/wiki/Graph-View)
- **Plugin hosting**: LV2, LADSPA, VST2, VST3 and CLAP with native UIs, each plugin in its own crash-safe process. [Plugin Hosting](https://github.com/lemonxah/zestbay/wiki/Plugin-Hosting)
- **Patchbay rules**: learned from your own wiring, with block rules and Exclusive mode. [Patchbay Rules](https://github.com/lemonxah/zestbay/wiki/Patchbay-Rules)
- **Subgraphs and virtual devices**: group plugin chains and offer them to apps as a microphone or speaker. [Subgraphs](https://github.com/lemonxah/zestbay/wiki/Subgraphs-and-Virtual-Devices)
- **Presets, MIDI and keyboard control, shared plugin tempo**. [Presets](https://github.com/lemonxah/zestbay/wiki/Plugin-Presets) · [MIDI](https://github.com/lemonxah/zestbay/wiki/MIDI-and-Keyboard-Control) · [Tempo](https://github.com/lemonxah/zestbay/wiki/Plugin-Tempo)
- **Level meters** on any wire or port. [Level Meters](https://github.com/lemonxah/zestbay/wiki/Level-Meters)
- **Volume control** from the mixer, tray icons, volume keys and the command line. [Volume Control](https://github.com/lemonxah/zestbay/wiki/Volume-Control)
- **Sessions**, also under RaySession, NSM and Agordejo. [Sessions](https://github.com/lemonxah/zestbay/wiki/Sessions)
- **Remote control** over OSC and with `zbctl`. [OSC](https://github.com/lemonxah/zestbay/wiki/OSC-Remote-Control) · [zbctl](https://github.com/lemonxah/zestbay/wiki/zbctl)
- **Themes**: five palettes in dark and light, or your own live-reloading CSS (pywal, matugen). [Themes](https://github.com/lemonxah/zestbay/wiki/Themes)

How it compares with qpwgraph, Carla and Helvum: [Comparison](https://github.com/lemonxah/zestbay/wiki/Comparison). More pictures: [Screenshots](https://github.com/lemonxah/zestbay/wiki/Screenshots).

## Install

```bash
sudo pacman -S zestbay                                  # Arch Linux, CachyOS, EndeavourOS, Manjaro
sudo add-apt-repository ppa:lemonxah/tools && sudo apt install zestbay   # Ubuntu 24.04 / 26.04
```

Debian, Fedora, the AppImage and the Zestins plugins: [Installation](https://github.com/lemonxah/zestbay/wiki/Installation). Flatpak is not supported.

## Build from source

```sh
cargo build --release
./target/release/zestbay
```

Dependencies per distro and the test suites: [Building from Source](https://github.com/lemonxah/zestbay/wiki/Building-from-Source).

## Documentation

Everything else is in the [wiki](https://github.com/lemonxah/zestbay/wiki/): [Getting Started](https://github.com/lemonxah/zestbay/wiki/Getting-Started), [Preferences](https://github.com/lemonxah/zestbay/wiki/Preferences), [Keyboard Shortcuts](https://github.com/lemonxah/zestbay/wiki/Keyboard-Shortcuts), [Configuration Files](https://github.com/lemonxah/zestbay/wiki/Configuration-Files) and [Troubleshooting](https://github.com/lemonxah/zestbay/wiki/Troubleshooting).

## Feedback

Found a bug or want a feature? Open an [issue](https://github.com/lemonxah/zestbay/issues), or use **Report an issue** and **Request a feature** in **About ZestBay**.

## License

[MIT](LICENSE). The bundled IBM Plex fonts are under the [SIL Open Font License](fonts/OFL.txt).

The license covers the code, not the ZestBay name, logo and app icon. Distributions may use them for packages built from the released source, with patches limited to packaging, building and security fixes. Modified versions and forks need their own name, logo and app ID, and may say they are based on ZestBay. Flatpak builds may not be published under the ZestBay name, logo or app ID.
