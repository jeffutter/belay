# The package, skill file and checks of one tool built on belay.
#
# `commonArgs` overrides the crane arguments of common-args.nix: its
# `nativeBuildInputs` and `buildInputs` are appended, and every other key
# replaces the default. `binary` must accept `skill` and `skill --check <PATH>`.
# `clippyToml` is the tool's clippy.toml, which must hold every entry of belay's
# lint list and may hold more.
# `clippyTestArgs`, when set, adds a second clippy check (`clippy-tests`) with
# those arguments, for a tool that lints its test code differently: pass
# `--lib --bins -- -D warnings` as `clippyExtraArgs` and the test targets here.
{ pkgs
, craneLib
, src
, pname
, clippyToml
, binary ? pname
, commonArgs ? { }
, clippyExtraArgs ? "--all-targets -- -D warnings"
, clippyTestArgs ? null
, nextestExtraArgs ? ""
, nativeCheckInputs ? [ ]
, extraChecks ? { }
}:
let
  inherit (pkgs) lib;

  defaults = import ./common-args.nix { inherit pkgs src pname; };
  args = defaults // commonArgs // {
    nativeBuildInputs = defaults.nativeBuildInputs ++ commonArgs.nativeBuildInputs or [ ];
    buildInputs = defaults.buildInputs ++ commonArgs.buildInputs or [ ];
  };
  cargoArtifacts = craneLib.buildDepsOnly args;

  package = craneLib.buildPackage (args // {
    inherit cargoArtifacts;
    doCheck = false; # nextest runs in checks.nextest
  });

  # SKILL.md as this build generates it. Fails if `skill --check` disagrees.
  skill = pkgs.runCommand "${pname}-skill" { } ''
    mkdir -p $out
    ${package}/bin/${binary} skill > $out/SKILL.md
    ${package}/bin/${binary} skill --check $out/SKILL.md
  '';

  missingLints = import ./lint-diff.nix {
    inherit lib;
    expected = fromTOML (builtins.readFile ../crates/belay-cli/lints/clippy.toml);
    actual = fromTOML (builtins.readFile clippyToml);
  };
  # A missing entry fails this build, so the other checks still evaluate and run.
  lints = pkgs.runCommand "${pname}-lints" { } (
    if missingLints == [ ] then
      "touch $out"
    else ''
      echo ${lib.escapeShellArg "clippy.toml lacks: ${lib.concatStringsSep ", " missingLints}"} >&2
      exit 1
    ''
  );
in
{
  inherit package skill;

  checks = {
    build = package;
    inherit skill lints;
    clippy = craneLib.cargoClippy (args // {
      inherit cargoArtifacts;
      cargoClippyExtraArgs = clippyExtraArgs;
    });
    fmt = craneLib.cargoFmt args;
    doc = craneLib.cargoDoc (args // {
      inherit cargoArtifacts;
      cargoDocExtraArgs = "--no-deps --workspace";
      # A broken intra-doc link fails the check.
      RUSTDOCFLAGS = "-D warnings";
    });
    nextest = craneLib.cargoNextest (args // {
      inherit cargoArtifacts nativeCheckInputs;
      cargoNextestExtraArgs = nextestExtraArgs;
    });
  } // lib.optionalAttrs (clippyTestArgs != null) {
    clippy-tests = craneLib.cargoClippy (args // {
      inherit cargoArtifacts;
      cargoClippyExtraArgs = clippyTestArgs;
    });
  } // extraChecks;
}
