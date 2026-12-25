#!/usr/bin/env bash
# Fails when belay-core has a normal dependency, direct or not, on a crate that
# only an adapter may use. A feature or another platform that adds one counts.
#
# Usage: scripts/check-core-deps.sh [--self-test]
#
# Cargo runs offline, so outside Nix run `cargo fetch --locked` first.
# --self-test injects such a dependency into a copy of the repository and expects
# the check to fail. Exit status: 0 on success, 1 on a forbidden dependency or a
# failed self-test, 2 on bad usage, otherwise cargo's.

set -euo pipefail

forbidden=(clap axum rmcp tokio)

# Checks the repository at $1. Every caller may use it in `||`, where `set -e` is
# off, so each failure is returned explicitly.
check() {
  local tree name found=()
  tree=$(cargo tree --offline --manifest-path "$1/Cargo.toml" -p belay-core \
    --all-features --target all -e normal --prefix none --format '{p}') || return
  for name in "${forbidden[@]}"; do
    # A line is the package name, a space, then the version and source.
    if [[ $'\n'$tree == *$'\n'"$name "* ]]; then found+=("$name"); fi
  done
  if ((${#found[@]})); then
    echo "check-core-deps: belay-core depends on: ${found[*]}" >&2
    return 1
  fi
}

# Copies what cargo needs from the repository at $1 into the new directory $2.
# A Nix build has the sources without a git repository.
copy_repository() {
  mkdir -p "$2"
  if git -C "$1" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    git -C "$1" ls-files -z | tar -C "$1" --null -T - -cf - | tar -xf - -C "$2"
  else
    cp -R "$1/Cargo.toml" "$1/Cargo.lock" "$1/crates" "$2/"
    chmod -R u+w "$2"
  fi
}

self_test() {
  local name case_dir output status
  tmp=$(mktemp -d)
  trap 'rm -rf -- "$tmp"' EXIT
  # Names that Cargo.lock does not hold, so the local crate is what resolves.
  # Each case is a kind of normal dependency: plain, optional, and one that only
  # another platform has.
  local table extra
  for name in axum rmcp axum-optional rmcp-windows; do
    case $name in
    *-optional) table=dependencies extra='optional = true' ;;
    *-windows) table="target.'cfg(windows)'.dependencies" extra= ;;
    *) table=dependencies extra= ;;
    esac
    case_dir=$tmp/$name-case
    name=${name%-*}
    copy_repository "$1" "$case_dir/repo"
    if ! check "$case_dir/repo"; then
      echo "check-core-deps: self-test: the unchanged copy fails" >&2
      return 1
    fi

    mkdir -p "$case_dir/$name/src"
    printf '[package]\nname = "%s"\nversion = "0.0.0"\nedition = "2024"\n' "$name" \
      >"$case_dir/$name/Cargo.toml"
    : >"$case_dir/$name/src/lib.rs"
    printf '\n[%s.%s]\npath = "../../../%s"\n%s\n' "$table" "$name" "$name" "$extra" \
      >>"$case_dir/repo/crates/belay-core/Cargo.toml"

    status=0
    output=$(check "$case_dir/repo" 2>&1) || status=$?
    if ((status != 1)) || [[ $output != *"belay-core depends on: $name"* ]]; then
      printf '%s\n' "$output" >&2
      echo "check-core-deps: self-test: injected ${case_dir##*/} not reported (status $status)" >&2
      return 1
    fi
  done
}

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)

if (($# == 0)); then
  check "$root"
elif (($# == 1)) && [[ $1 == --self-test ]]; then
  # Not in `||` or `if`, so `set -e` stops a failed copy.
  self_test "$root"
else
  echo "usage: scripts/check-core-deps.sh [--self-test]" >&2
  exit 2
fi
