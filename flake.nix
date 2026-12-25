{
  description = "AsciiWm: an infinite canvas Wayland compositor drawn in characters";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }:
    let each = f: nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (system: f nixpkgs.legacyPackages.${system});
    in {
      packages = each (pkgs: rec { asciiwm = pkgs.callPackage ./packaging/package.nix { }; default = asciiwm; });
      overlays.default = final: _: { asciiwm = final.callPackage ./packaging/package.nix { }; };
      nixosModules.default = import ./packaging/module.nix self;
      checks = each (pkgs: { vm = import ./packaging/test.nix { inherit pkgs; module = self.nixosModules.default; }; });
    };
}
