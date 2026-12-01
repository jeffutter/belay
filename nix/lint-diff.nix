# The entry paths of `expected` that `actual` lacks, for `disallowed-methods`
# and then `disallowed-macros`, each compared with the same list. Both arguments
# are parsed clippy.toml files. An entry is a path string or a table with `path`.
{ lib, expected, actual }:
let
  paths = config: key:
    map (entry: if builtins.isString entry then entry else entry.path) (config.${key} or [ ]);
in
lib.concatMap
  (key: lib.subtractLists (paths actual key) (paths expected key))
  [ "disallowed-methods" "disallowed-macros" ]
