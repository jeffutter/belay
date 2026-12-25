{
  description = "A small tool that uses every belay crate";

  # The same inputs as the repository's root flake.
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    # Used only by checks.service-unit.
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  # Name this flake as `./examples/sample` from a checkout: it reads files above
  # its own directory, which a `path:` reference leaves out.
  outputs =
    { self
    , nixpkgs
    , flake-utils
    , rust-overlay
    , crane
    , home-manager
    ,
    }:
    let
      serviceModule = import ../../nix/mk-service-module.nix {
        inherit self;
        optionName = "sample";
        pname = "sample";
        binary = "sample";
        envPrefix = "SAMPLE";
        subcommand = "serve";
        defaultPort = 7979;
        description = "belay sample server";
      };
    in
    {
      homeManagerModules.default = serviceModule;
    }
    // flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs { inherit system overlays; };
        inherit (pkgs) lib;

        craneLib = (crane.mkLib pkgs).overrideToolchain (p: p.rust-bin.stable.latest.default);

        mkTool = import ../../nix/mk-tool.nix;
        tool = mkTool {
          inherit pkgs craneLib;
          # The sample and the library it depends on by path.
          src = lib.fileset.toSource {
            root = ../..;
            fileset = lib.fileset.unions [ ../../Cargo.toml ../../crates ./. ];
          };
          pname = "belay-sample";
          binary = "sample";
          clippyToml = ./clippy.toml;
          nativeCheckInputs = [ pkgs.git ];
          commonArgs = {
            cargoToml = ./Cargo.toml;
            cargoLock = ./Cargo.lock;
            postUnpack = ''
              cd "$sourceRoot/examples/sample"
              sourceRoot="."
            '';
          };
        };

        # The unit file that Home Manager renders for the enabled service. The
        # check only builds it: nothing runs systemd on it. To check it by hand,
        # on Linux:
        #   nix build ./examples/sample#checks.x86_64-linux.service-unit
        #   systemd-analyze --user verify result/sample.service
        serviceUnit =
          let
            home = home-manager.lib.homeManagerConfiguration {
              inherit pkgs;
              modules = [
                serviceModule
                {
                  home.username = "tester";
                  home.homeDirectory = "/home/tester";
                  home.stateVersion = "25.11";
                  services.sample = {
                    enable = true;
                    package = tool.package;
                  };
                }
              ];
            };
          in
          pkgs.runCommand "belay-sample-service-unit" { } ''
            mkdir $out
            cp ${home.config.xdg.configFile."systemd/user/sample.service".source} $out/sample.service
          '';
      in
      {
        packages = {
          default = tool.package;
          inherit (tool) skill;
        };

        checks = tool.checks // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
          service-unit = serviceUnit;
        };
      }
    );
}
