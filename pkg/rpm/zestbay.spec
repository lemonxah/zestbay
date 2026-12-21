%global debug_package %{nil}
%{!?cargo_target:%global cargo_target target}

Name:           zestbay
Version:        1.6.5
Release:        1%{?dist}
Summary:        PipeWire patchbay and audio routing manager

License:        MIT
URL:            https://github.com/lemonxah/zestbay
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  rust >= 1.97
BuildRequires:  cargo >= 1.97
BuildRequires:  clang
BuildRequires:  cmake
BuildRequires:  pkg-config
BuildRequires:  pipewire-devel
BuildRequires:  alsa-lib-devel
BuildRequires:  lilv-devel
BuildRequires:  lv2-devel
BuildRequires:  libX11-devel
BuildRequires:  dbus-devel

Requires:       pipewire
Requires:       alsa-lib
Requires:       libwayland-client
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       mesa-libEGL
Requires:       vulkan-loader
Requires:       libXcursor
Requires:       libXi
Requires:       libXrandr
Requires:       lilv
Requires:       libX11
Requires:       dbus
Recommends:     gtk3

%description
ZestBay is a PipeWire patchbay application with LV2, CLAP, and VST3
plugin hosting, MIDI mapping, and a visual node-graph editor for
routing audio and MIDI between applications and devices.

%prep
%autosetup

%build
export RUSTUP_TOOLCHAIN=stable
export CARGO_TARGET_DIR=%{cargo_target}
export RUSTFLAGS="${RUSTFLAGS/-Cdebuginfo=2/-Cdebuginfo=0}"
cargo build --workspace --release

%install
install -Dm755 %{cargo_target}/release/%{name} %{buildroot}%{_bindir}/%{name}
install -Dm755 %{cargo_target}/release/zestbay-ui-bridge %{buildroot}%{_prefix}/lib/%{name}/zestbay-ui-bridge
install -Dm755 %{cargo_target}/release/zestbay-plugin-host %{buildroot}%{_prefix}/lib/%{name}/zestbay-plugin-host
strip %{buildroot}%{_bindir}/%{name} %{buildroot}%{_prefix}/lib/%{name}/zestbay-ui-bridge %{buildroot}%{_prefix}/lib/%{name}/zestbay-plugin-host
install -Dm644 zestbay.desktop %{buildroot}%{_datadir}/applications/zestbay.desktop
%{cargo_target}/release/%{name} --completions bash | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/bash-completion/completions/%{name}
%{cargo_target}/release/%{name} --completions zsh | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/zsh/site-functions/_%{name}
%{cargo_target}/release/%{name} --completions fish | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/fish/vendor_completions.d/%{name}.fish
install -Dm755 %{cargo_target}/release/zbctl %{buildroot}%{_bindir}/zbctl
strip %{buildroot}%{_bindir}/zbctl
%{cargo_target}/release/zbctl completions bash | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/bash-completion/completions/zbctl
%{cargo_target}/release/zbctl completions zsh | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/zsh/site-functions/_zbctl
%{cargo_target}/release/zbctl completions fish | install -Dm644 /dev/stdin %{buildroot}%{_datadir}/fish/vendor_completions.d/zbctl.fish
install -Dm644 images/logo/zestbay-launcher.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/zestbay.svg
install -Dm644 images/zesticon.png %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/zestbay.png
install -Dm644 images/zesttray.png %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/zestbay-tray.png
install -Dm644 LICENSE %{buildroot}%{_datadir}/licenses/%{name}/LICENSE

%files
%license LICENSE
%{_bindir}/%{name}
%{_prefix}/lib/%{name}/zestbay-ui-bridge
%{_prefix}/lib/%{name}/zestbay-plugin-host
%{_datadir}/applications/zestbay.desktop
%{_datadir}/bash-completion/completions/%{name}
%{_datadir}/zsh/site-functions/_%{name}
%{_datadir}/fish/vendor_completions.d/%{name}.fish
%{_bindir}/zbctl
%{_datadir}/bash-completion/completions/zbctl
%{_datadir}/zsh/site-functions/_zbctl
%{_datadir}/fish/vendor_completions.d/zbctl.fish
%{_datadir}/icons/hicolor/scalable/apps/zestbay.svg
%{_datadir}/icons/hicolor/256x256/apps/zestbay.png
%{_datadir}/icons/hicolor/256x256/apps/zestbay-tray.png

%changelog
* Wed Apr 01 2026 Ryno Kotze <lemon.xah@gmail.com> - 0.7.0-1
- MIDI input support for LV2, CLAP, and VST3 plugins
- Media type validation for port connections
- Fix plugin processing when output ports are unconnected
