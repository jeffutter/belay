{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    # Used only by checks.service-module, to evaluate the service module against
    # real option definitions.
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self
    , nixpkgs
    , flake-utils
    , rust-overlay
    , crane
    , home-manager
    ,
    }:
    {
      # The functions a tool's flake calls. Each file states its arguments.
      lib = {
        mkTool = import ./nix/mk-tool.nix;
        mkServiceModule = import ./nix/mk-service-module.nix;
      };
    }
    // flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };
        inherit (pkgs) lib;

        # The dev shell's toolchain, which the trybuild .stderr files depend on.
        craneLib = (crane.mkLib pkgs).overrideToolchain (p: p.rust-bin.stable.latest.default);

        src = lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./crates ./scripts ];
        };

        # The workspace has no binary, so these checks call crane directly
        # instead of going through mkTool.
        commonArgs = import ./nix/common-args.nix {
          inherit pkgs src;
          pname = "belay";
        };
        cargoArtifacts = craneLib.buildDepsOnly commonArgs;
      in
      {
        checks = {
          build = craneLib.buildPackage (commonArgs // {
            inherit cargoArtifacts;
            doCheck = false; # nextest runs in checks.nextest
          });
          clippy = craneLib.cargoClippy (commonArgs // {
            inherit cargoArtifacts;
            cargoClippyExtraArgs = "--all-targets -- -D warnings";
          });
          fmt = craneLib.cargoFmt commonArgs;
          doc = craneLib.cargoDoc (commonArgs // {
            inherit cargoArtifacts;
            cargoDocExtraArgs = "--no-deps --workspace";
            # A broken intra-doc link fails the check.
            RUSTDOCFLAGS = "-D warnings";
          });
          nextest = craneLib.cargoNextest (commonArgs // {
            inherit cargoArtifacts;
            nativeCheckInputs = [ pkgs.git ];
          });
          # nextest does not run doc tests.
          doctest = craneLib.cargoDocTest (commonArgs // {
            inherit cargoArtifacts;
          });
          core-deps = craneLib.mkCargoDerivation (commonArgs // {
            pnameSuffix = "-core-deps";
            cargoArtifacts = null;
            doInstallCargoArtifacts = false;
            # The script runs `cargo tree --offline`.
            cargoVendorDir = craneLib.vendorCargoDeps { inherit src; };
            buildPhaseCargoCommand =
              "bash scripts/check-core-deps.sh && bash scripts/check-core-deps.sh --self-test";
          });
          service-module = import ./nix/checks/service-module.nix {
            inherit pkgs nixpkgs home-manager;
          };
          mk-tool = import ./nix/checks/mk-tool.nix { inherit pkgs craneLib; };
        };

        devShells.default = pkgs.mkShell {
          packages = [
            # One rust-overlay toolchain for rustc, cargo, rustfmt and clippy.
            pkgs.rust-bin.stable.latest.default
            pkgs.cargo-audit
            pkgs.cargo-nextest
            pkgs.cargo-release
            pkgs.git
            pkgs.jq
            pkgs.lefthook
          ];
        };

        formatter = pkgs.nixpkgs-fmt;
      }
    );
}
