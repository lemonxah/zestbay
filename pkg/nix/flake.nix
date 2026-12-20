{
  description = "ZestBay - PipeWire patchbay and audio routing manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
        zestbay = pkgs.callPackage ./default.nix { };
        zestins = pkgs.callPackage ./zestins.nix { };
      in
      {
        packages = {
          default = zestbay;
          inherit zestins;
        };

        devShells.default = pkgs.mkShell {
          inputsFrom = [ zestbay ];
          packages = with pkgs; [
            rust-analyzer
            clippy
            rustfmt
          ];
        };

        # `nix flake check`
        checks = import ./checks.nix {
          inherit (pkgs)
            runCommand
            desktop-file-utils
            xvfb-run
            dbus
            coreutils
            ;
          inherit zestbay zestins;
        };
      }
    );
}
