{
  description = "Super Simple File Manager (Rust/Rune, Wayland)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      # Everything Rune's window links against on Linux.
      libs = pkgs: with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        fontconfig
        freetype
        expat
        libGL
        libx11
        libxcursor
        libxrandr
        libxi
      ];
    in {
      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          buildInputs = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            gcc
            pkg-config
            desktop-file-utils
            # Optional at runtime: video thumbnails when it is on PATH.
            ffmpegthumbnailer
          ] ++ libs pkgs;
          shellHook = ''
            export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath (libs pkgs)}:$LD_LIBRARY_PATH"
          '';
        };
      });

      packages = forAllSystems (pkgs:
        let
          ssfm = pkgs.rustPlatform.buildRustPackage {
            pname = "ssfm";
            version = "0.1.0";
            src = pkgs.lib.cleanSourceWith {
              src = pkgs.lib.cleanSource ./.;
              filter = path: type: baseNameOf path != "target";
            };
            # Update with `nix build` after a dependency change; the mismatch error prints
            # the expected hash.
            cargoHash = "sha256-jVYjI03b6ckY/3SKDb01MNrYwjfuobQAoV2yTM36mJE=";
            nativeBuildInputs = [ pkgs.pkg-config pkgs.makeWrapper pkgs.desktop-file-utils ];
            buildInputs = libs pkgs;
            doCheck = true;
            postInstall = ''
              install -Dm644 assets/io.github.MiPSR.SuperSimpleFileManager.desktop \
                $out/share/applications/io.github.MiPSR.SuperSimpleFileManager.desktop
              install -Dm644 assets/ssfm.svg \
                $out/share/icons/hicolor/scalable/apps/io.github.MiPSR.SuperSimpleFileManager.svg
              desktop-file-validate $out/share/applications/io.github.MiPSR.SuperSimpleFileManager.desktop
            '';
            postFixup = ''
              wrapProgram $out/bin/ssfm --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath (libs pkgs)}"
            '';
            meta = {
              description = "A super simple file manager";
              mainProgram = "ssfm";
              platforms = pkgs.lib.platforms.linux;
            };
          };
        in {
          default = ssfm;
          ssfm = ssfm;
        });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.default}/bin/ssfm";
        };
      });

      overlays.default = final: prev: {
        ssfm = self.packages.${final.stdenv.hostPlatform.system}.default;
      };

      checks = forAllSystems (pkgs: {
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      });
    };
}
