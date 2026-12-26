{
  description = "Jin Agent — autonomous pure-Rust coding agent with Neo-Terminal TUI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
    in {
      packages = forAllSystems (system:
        let pkgs = nixpkgs.legacyPackages.${system};
        in {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = "jin-agent";
            version = "0.91.0";
            src = self;
            cargoLock.lockFile = ./../../Cargo.lock;
            buildAndTestSubdir = "jin-cli";
            meta = with pkgs.lib; {
              description = "Autonomous pure-Rust coding agent with Neo-Terminal TUI";
              homepage = "https://github.com/JINROO1/Jin-Agent";
              license = licenses.mit;
              mainProgram = "jin";
            };
          };
        });
    };
}
