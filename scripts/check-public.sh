#!/usr/bin/env bash
set -euo pipefail
# Checks the history of every ref, run from the repository root: only listed paths
# may exist, and no file or commit message may name a private one.
#
# Usage: scripts/check-public.sh [--self-test]
if (($#)); then
  if (($# != 1)) || [[ $1 != --self-test ]]; then
    echo 'usage: scripts/check-public.sh [--self-test]' >&2
    exit 2
  fi
  self=$(realpath -- "${BASH_SOURCE[0]}")
  tmp=$(mktemp -d)
  trap 'rm -rf -- "$tmp"' EXIT
  # The caller's repository, signing and hooks must not apply.
  unset GIT_DIR GIT_WORK_TREE
  export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
  export GIT_AUTHOR_NAME=Test GIT_AUTHOR_EMAIL=test@example.com
  export GIT_COMMITTER_NAME=Test GIT_COMMITTER_EMAIL=test@example.com
  new_repository() {
    git -c init.defaultBranch=main init -q "$tmp/$1"
    cd "$tmp/$1"
  }
  commit() { # path, content
    mkdir -p "$(dirname -- "$1")"
    printf '%s\n' "$2" >"$1"
    git add -- "$1"
    git commit -qm 'Add a file'
  }
  expect() { # case, exit status, text in the output
    local status=0 output
    output=$("$BASH" "$self" 2>&1) || status=$?
    if ((status != $2)) || [[ $output != *"$3"* ]]; then
      printf '%s\n' "$output" >&2
      echo "check-public: self-test: $1: status $status, expected $2 and '$3'" >&2
      exit 1
    fi
  }
  new_repository paths
  commit README.md 'Public.'
  expect 'allowed commit' 0 ''
  commit docs/designs/x.md 'Public.'
  expect 'private path' 1 'paths above are not allowed'
  new_repository contents
  commit README.md 'See docs/designs/x.md.'
  expect 'private name' 1 'README.md:1:See docs/designs/x.md.'
  exit
fi
allowed='^(\.envrc|\.gitignore|\.github/.+|Cargo\.(toml|lock)|flake\.(nix|lock)|README\.md|LICENSE|AGENTS\.md|CLAUDE\.md|release\.toml|crates/.+|examples/.+|nix/.+|scripts/.+|docs/contract\.md|docs/adopting\.md|docs/adr/.+)$'
private='docs/designs|review-archive|belay-design|belay-phase|belay-plan|concepts_brief|design_draft|_report[A-Za-z0-9._-]*\.md|/home/jeffutter'
fail=0
# grep exits 1 for "no match"; anything above that is an error and stops the check.
found() { local status=0; "$@" || status=$?; ((status < 2)) || exit "$status"; ((status == 0)); }
revlist=$(git rev-list --all)
[[ -n $revlist ]] || { echo 'no commits to check'; exit 1; }
paths=$(git -c core.quotePath=false log --all -m --no-renames --pretty=format: --name-only | sed '/^$/d' | sort -u)
# An empty list would reach grep as one blank line, which is not an allowed path.
if [[ -n $paths ]] && found grep -Ev "$allowed" <<<"$paths"; then echo 'paths above are not allowed'; fail=1; fi
mapfile -t revs <<<"$revlist"
if found git grep -nIE "$private" "${revs[@]}" -- . ':(exclude).gitignore' ':(exclude)scripts/check-public.sh'; then fail=1; fi
messages=$(git log --all --format=%B)
if found grep -nE "$private" <<<"$messages"; then fail=1; fi
exit $fail
