{
  description = "Salicoque : cinq jeux de solitaire, défis du jour et carrière";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      each = f: lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (s: f nixpkgs.legacyPackages.${s});
      # Bibliothèques que le jeu ouvre au démarrage.
      libs = p: with p; [ libGL libxkbcommon wayland libx11 libxcursor libxi libxrandr libxcb ];
    in
    {
      packages = each (pkgs: rec {
        default = salicoque;
        salicoque = pkgs.rustPlatform.buildRustPackage {
          pname = "salicoque";
          version = (lib.importTOML ./Cargo.toml).package.version;
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./build.rs ./src ./assets ./paquets ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          nativeBuildInputs = [ pkgs.makeWrapper ];
          postInstall = ''
            install -Dm644 paquets/salicoque.desktop -t $out/share/applications
            install -Dm644 assets/icone.png $out/share/icons/hicolor/256x256/apps/salicoque.png
          '';
          # Le lecteur de sons du système passe d'abord, sinon celui de PipeWire.
          postFixup = ''
            wrapProgram $out/bin/salicoque \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath (libs pkgs)} \
              --suffix PATH : ${lib.makeBinPath [ pkgs.pipewire ]}
          '';
          meta = {
            description = "Cinq jeux de solitaire, défis du jour et carrière";
            license = lib.licenses.mit;
            mainProgram = "salicoque";
            platforms = lib.platforms.linux;
          };
        };
      });

      devShells = each (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc clippy rustfmt ];
          LD_LIBRARY_PATH = lib.makeLibraryPath (libs pkgs);
        };
      });
    };
}
