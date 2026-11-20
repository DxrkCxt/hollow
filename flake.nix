{
  description = "Hollow, a native Minecraft limbo server";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { nixpkgs, ... }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
      manifest = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      forSystems = nixpkgs.lib.genAttrs systems;
    in {
      packages = forSystems (system:
        let
          pkgs = import nixpkgs { inherit system; };
          hollow = pkgs.rustPlatform.buildRustPackage {
            pname = "hollow";
            inherit (manifest.workspace.package) version;
            src = pkgs.lib.cleanSourceWith {
              src = pkgs.lib.cleanSource ./.;
              filter = path: _: baseNameOf path != "target";
            };
            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "--package" "hollow" "--bin" "hollow" ];
            cargoTestFlags = [ "--workspace" "--all-targets" ];
            meta = {
              inherit (manifest.workspace.package) description homepage;
              license = pkgs.lib.licenses.gpl3Only;
              mainProgram = "hollow";
              platforms = systems;
            };
          };
        in { inherit hollow; default = hollow; });
    };
}
