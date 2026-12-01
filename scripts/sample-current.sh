#!/usr/bin/env bash
set -euo pipefail
# Tests and lints the sample against the library code in this work tree, whatever
# revision the sample's manifest names. It works in a copy of the repository, so
# nothing here changes. --self-test breaks the copy's library and expects that
# failure.
#
# Usage: scripts/sample-current.sh [--self-test]
self_test=0
if (($#)); then
  if (($# != 1)) || [[ $1 != --self-test ]]; then
    echo 'usage: scripts/sample-current.sh [--self-test]' >&2
    exit 2
  fi
  self_test=1
fi
cd -- "$(git rev-parse --show-toplevel)"
copy=$(mktemp -d)
trap 'rm -rf -- "$copy"' EXIT
# The tracked files and the untracked ones git does not ignore, as they are now.
git ls-files -z --cached --others --exclude-standard |
  while IFS= read -r -d '' file; do
    # A file removed from the work tree is still listed.
    if [[ -e $file || -L $file ]]; then printf '%s\0' "$file"; fi
  done |
  tar --null -T - -cf - |
  tar -xf - -C "$copy"
cd -- "$copy"
# The builds stay in the copy.
unset CARGO_TARGET_DIR

manifest=examples/sample/Cargo.toml
sed -E -i 's|^(belay-([a-z]+)[ =].*)git = "[^"]*", rev = "[^"]*"|\1path = "../../crates/belay-\2"|' "$manifest"
# A key, as opposed to the end of the name `belay-git`.
if grep -nE '(^|[{,])[[:space:]]*git[[:space:]]*=' "$manifest"; then
  echo 'sample-current: the lines above still name a git dependency' >&2
  exit 1
fi

# Not --locked: a changed manifest may need other lock entries.
check() {
  cargo nextest run --manifest-path "$manifest" &&
    cargo clippy --manifest-path "$manifest" --all-targets -- -D warnings
}

if ((!self_test)); then
  check
  exit
fi
echo 'compile_error!("current");' >>crates/belay-core/src/lib.rs
if output=$(CARGO_TERM_COLOR=never check 2>&1); then
  printf '%s\n' "$output" >&2
  echo 'sample-current: self-test: a broken belay-core passed' >&2
  exit 1
fi
if [[ $output != *'error: current'* ]]; then
  printf '%s\n' "$output" >&2
  echo 'sample-current: self-test: failed, but not on the broken belay-core' >&2
  exit 1
fi
