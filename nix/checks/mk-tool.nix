# Runs mkTool on the fixture tool and builds everything it returns, and asserts
# that the lint list comparison returns an entry taken out of a list.
{ pkgs, craneLib }:
let
  inherit (pkgs) lib;

  tool = import ../mk-tool.nix {
    inherit pkgs craneLib;
    pname = "fixture";
    src = lib.fileset.toSource { root = ./fixture; fileset = ./fixture; };
    clippyToml = ./fixture/clippy.toml;
  };

  belay = fromTOML (builtins.readFile ../../crates/belay-cli/lints/clippy.toml);
  lacking = actual: import ../lint-diff.nix { inherit lib actual; expected = belay; };
  # belay's list without the first entry of `key`, and that entry's path.
  without = key: lacking (belay // { ${key} = builtins.tail belay.${key}; });
  first = key: (builtins.head belay.${key}).path;

  failures = lib.runTests {
    testCheckNames = {
      expr = builtins.attrNames tool.checks;
      expected = [ "build" "clippy" "completions" "doc" "doctest" "fmt" "lints" "nextest" "skill" ];
    };
    # A workspace with member crates is linted and tested whole. The fixture's
    # member has the doc test; the sample is a tool without a library.
    testWholeWorkspace = {
      expr = map (lib.hasInfix "--workspace") [
        # crane writes the cargo command into the phase that runs it.
        tool.checks.clippy.buildPhase
        tool.checks.nextest.checkPhase
        tool.checks.doctest.checkPhase
      ];
      expected = [ true true true ];
    };
    testSameList = {
      expr = lacking belay;
      expected = [ ];
    };
    testRemovedMethod = {
      expr = without "disallowed-methods";
      expected = [ (first "disallowed-methods") ];
    };
    testRemovedMacro = {
      expr = without "disallowed-macros";
      expected = [ (first "disallowed-macros") ];
    };
    testPlainStringEntries = {
      expr = lacking (lib.mapAttrs (_: map (entry: entry.path)) belay);
      expected = [ ];
    };
    testAddedEntry = {
      expr = lacking (belay // {
        disallowed-methods = belay.disallowed-methods ++ [ "std::process::abort" ];
      });
      expected = [ ];
    };
  };
in
assert lib.assertMsg (failures == [ ]) "mkTool: ${lib.generators.toPretty { } failures}";
# Naming each output here makes this check build it.
pkgs.runCommand "mk-tool-check"
{
  built = [ tool.package tool.skill ] ++ builtins.attrValues tool.checks;
}
  "touch $out"
