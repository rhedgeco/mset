{
  description = "Union, intersect, and difference JSON/JSONC files";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
    in
    {
      packages = forAllSystems (system: {
        mset = nixpkgs.legacyPackages.${system}.callPackage ./package.nix { };
        default = self.packages.${system}.mset;
      });

      overlays.default = final: _prev: {
        mset = final.callPackage ./package.nix { };
      };
    };
}
