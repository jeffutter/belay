# The package, skill file and checks of one tool built on belay.
#
# `commonArgs` overrides the crane arguments of common-args.nix: its
# `nativeBuildInputs` and `buildInputs` are appended, and every other key
# replaces the default. `binary` must accept `skill`, `skill --check <PATH>` and,
# unless `completions` is false, `completions <shell>` for bash, zsh and fish.
# The package installs those three completion files.
# `clippyToml` is the tool's clippy.toml, which must hold every entry of belay's
# lint list and may hold more.
# `clippyTestArgs`, when set, adds a second clippy check (`clippy-tests`) with
# those arguments, for a tool that lints its test code differently: pass
# `--workspace --lib --bins -- -D warnings` as `clippyExtraArgs` and the test
# targets here. The defaults of `clippyExtraArgs` and `nextestExtraArgs` take the
# whole workspace, so a value that replaces one says `--workspace` itself.
{ pkgs
, craneLib
, src
, pname
, clippyToml
, binary ? pname
, commonArgs ? { }
, clippyExtraArgs ? "--workspace --all-targets -- -D warnings"
, clippyTestArgs ? null
, completions ? true
, nextestExtraArgs ? "--workspace"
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

  # Run the built binary, which cannot be done when cross compiling to a
  # platform the build machine cannot execute.
  canComplete = completions && pkgs.stdenv.buildPlatform.canExecute pkgs.stdenv.hostPlatform;

  package = craneLib.buildPackage (args // {
    inherit cargoArtifacts;
    doCheck = false; # nextest runs in checks.nextest
  } // lib.optionalAttrs canComplete {
    nativeBuildInputs = args.nativeBuildInputs ++ [ pkgs.installShellFiles ];
    postInstall = (args.postInstall or "") + ''
      installShellCompletion --cmd ${binary} \
        --bash <($out/bin/${binary} completions bash) \
        --zsh <($out/bin/${binary} completions zsh) \
        --fish <($out/bin/${binary} completions fish)
    '';
  });

  # Fails unless the package ships a completion file for each shell.
  completionFiles = pkgs.runCommand "${pname}-completions" { } ''
    for file in \
      share/bash-completion/completions/${binary}.bash \
      share/zsh/site-functions/_${binary} \
      share/fish/vendor_completions.d/${binary}.fish
    do
      test -s ${package}/$file || { echo "missing or empty: $file" >&2; exit 1; }
    done
    touch $out
  '';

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
    # nextest does not run doc tests, and `cargo test --doc` fails on a workspace
    # without a library, as many tools are.
    doctest = craneLib.mkCargoDerivation (args // {
      inherit cargoArtifacts nativeCheckInputs;
      pnameSuffix = "-doctest";
      doInstallCargoArtifacts = false;
      nativeBuildInputs = args.nativeBuildInputs ++ [ pkgs.jq ];
      doCheck = true;
      buildPhaseCargoCommand = "";
      checkPhaseCargoCommand = ''
        metadata=$(cargo metadata --format-version 1 --no-deps)
        if [ "$(jq '[.packages[].targets[].doctest] | any' <<<"$metadata")" = true ]; then
          cargoWithProfile test --doc --workspace ${args.cargoExtraArgs or "--locked"}
        else
          echo "no library with doc tests"
        fi
      '';
    });
  } // lib.optionalAttrs canComplete {
    completions = completionFiles;
  } // lib.optionalAttrs (clippyTestArgs != null) {
    clippy-tests = craneLib.cargoClippy (args // {
      inherit cargoArtifacts;
      cargoClippyExtraArgs = clippyTestArgs;
    });
  } // extraChecks;
}
