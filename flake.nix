{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self
    , nixpkgs
    , flake-utils
    , rust-overlay
    ,
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };
      in
      {
        devShells.default = pkgs.mkShell {
          packages = [
            # One rust-overlay toolchain for rustc, cargo, rustfmt and clippy.
            pkgs.rust-bin.stable.latest.default
            pkgs.cargo-nextest
            pkgs.git
            pkgs.jq
          ];
        };

        formatter = pkgs.nixpkgs-fmt;
      }
    );
}
