{
  lib,
  rustPlatform,
  pkg-config,
  cmake,
  clang,
  aws-lc,
  pipewire,
  alsa-lib,
  lilv,
  serd,
  lv2,
  gtk3,
  libx11,
  dbus,
  wayland,
  libxkbcommon,
  libGL,
  vulkan-loader,
  libX11,
  libXcursor,
  libXi,
  libXrandr,
  makeWrapper,
  ladspa-header,
  copyDesktopItems,
  makeDesktopItem,
}:

let
  root = ../..;
in
rustPlatform.buildRustPackage {
  pname = "zestbay";
  version = (lib.importTOML (root + "/Cargo.toml")).package.version;

  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (root + "/Cargo.toml")
      (root + "/Cargo.lock")
      (root + "/src")
      (root + "/crates")
      (root + "/fonts")
      (root + "/images")
      (root + "/LICENSE")
      (root + "/zestins")
    ];
  };

  cargoLock.lockFile = root + "/Cargo.lock";

  cargoBuildFlags = [ "--workspace" ];

  nativeBuildInputs = [
    pkg-config
    cmake
    clang
    makeWrapper
    copyDesktopItems
  ];

  buildInputs = [
    aws-lc
    pipewire
    alsa-lib
    lilv
    serd
    lv2
    libx11
    dbus
  ];

  checkInputs = [ ladspa-header ];

  env = {
    LIBCLANG_PATH = "${clang.cc.lib}/lib";
  };

  postInstall = ''
    install -Dm755 $out/bin/zestbay-ui-bridge $out/lib/zestbay/zestbay-ui-bridge
    rm $out/bin/zestbay-ui-bridge
    install -Dm755 $out/bin/zestbay-plugin-host $out/lib/zestbay/zestbay-plugin-host
    rm $out/bin/zestbay-plugin-host

    $out/bin/zestbay --completions bash | install -Dm644 /dev/stdin $out/share/bash-completion/completions/zestbay
    $out/bin/zestbay --completions zsh | install -Dm644 /dev/stdin $out/share/zsh/site-functions/_zestbay
    $out/bin/zestbay --completions fish | install -Dm644 /dev/stdin $out/share/fish/vendor_completions.d/zestbay.fish
    $out/bin/zbctl completions bash | install -Dm644 /dev/stdin $out/share/bash-completion/completions/zbctl
    $out/bin/zbctl completions zsh | install -Dm644 /dev/stdin $out/share/zsh/site-functions/_zbctl
    $out/bin/zbctl completions fish | install -Dm644 /dev/stdin $out/share/fish/vendor_completions.d/zbctl.fish

    install -Dm644 images/logo/zestbay-launcher.svg $out/share/icons/hicolor/scalable/apps/zestbay.svg
    install -Dm644 images/zesticon.png $out/share/icons/hicolor/256x256/apps/zestbay.png
    install -Dm644 images/zesttray.png $out/share/icons/hicolor/256x256/apps/zestbay-tray.png

    wrapProgram $out/bin/zestbay \
      --prefix LD_LIBRARY_PATH : ${
        lib.makeLibraryPath [
          gtk3
          wayland
          libxkbcommon
          libGL
          vulkan-loader
          libX11
          libXcursor
          libXi
          libXrandr
        ]
      }
  '';

  desktopItems = [
    (makeDesktopItem {
      name = "zestbay";
      desktopName = "ZestBay";
      comment = "PipeWire patchbay and audio routing manager";
      exec = "zestbay";
      icon = "zestbay";
      categories = [
        "AudioVideo"
        "Audio"
        "Mixer"
      ];
    })
  ];

  meta = with lib; {
    description = "PipeWire patchbay and audio routing manager with LV2/CLAP/VST3 plugin hosting";
    homepage = "https://github.com/lemonxah/zestbay";
    license = licenses.mit;
    maintainers = [ ];
    platforms = platforms.linux;
    mainProgram = "zestbay";
  };
}
