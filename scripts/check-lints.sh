#!/usr/bin/env bash
set -euo pipefail
# Shows that clippy rejects a call of every entry of belay's lint list in a tool
# that holds a copy of it. A path that clippy cannot resolve never fires, so an
# entry is proven only by a call that fails. It works on the sample, in a copy of
# the repository.
#
# Usage: scripts/check-lints.sh
if (($#)); then
  echo 'usage: scripts/check-lints.sh' >&2
  exit 2
fi

# For each path of the list, a statement that calls it from the sample's main.rs.
declare -A calls=(
  [std::process::exit]='std::process::exit(0);'
  [clap::Parser::parse]='let _ = <Root as clap::Parser>::parse();'
  [clap::Parser::try_parse]='let _ = <Root as clap::Parser>::try_parse();'
  [clap::Parser::parse_from]='let _ = <Root as clap::Parser>::parse_from(["sample"]);'
  [clap::Parser::try_parse_from]='let _ = <Root as clap::Parser>::try_parse_from(["sample"]);'
  [clap::Command::get_matches]='let _ = clap::Command::new("probe").get_matches();'
  [clap::Command::get_matches_from]='let _ = clap::Command::new("probe").get_matches_from(["probe"]);'
  [clap::error::Error::exit]='clap::Error::new(clap::error::ErrorKind::Format).exit();'
  [std::env::args]='let _ = std::env::args();'
  [std::env::args_os]='let _ = std::env::args_os();'
  [std::env::var]='let _ = std::env::var("PROBE");'
  [std::env::var_os]='let _ = std::env::var_os("PROBE");'
  [std::env::vars]='let _ = std::env::vars();'
  [std::env::vars_os]='let _ = std::env::vars_os();'
  [std::env::current_dir]='let _ = std::env::current_dir();'
  [std::env::home_dir]='let _ = std::env::home_dir();'
  [std::env::temp_dir]='let _ = std::env::temp_dir();'
  [std::io::stdin]='let _ = std::io::stdin();'
  [std::io::stdout]='let _ = std::io::stdout();'
  [std::io::stderr]='let _ = std::io::stderr();'
  [std::print]='std::print!("probe");'
  [std::println]='std::println!("probe");'
  [std::eprint]='std::eprint!("probe");'
  [std::eprintln]='std::eprintln!("probe");'
  [std::dbg]='std::dbg!(0);'
)

fail() {
  echo "check-lints: $*" >&2
  exit 1
}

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
export CARGO_TERM_COLOR=never

list=crates/belay-cli/lints/clippy.toml
sample=examples/sample
status=0
output=
# Runs clippy on the sample and leaves what it said in `output`.
clippy() {
  status=0
  output=$(cargo clippy --locked --manifest-path "$sample/Cargo.toml" -- -D warnings 2>&1) || status=$?
  if [[ $output == *'does not refer to a reachable'* ]]; then
    printf '%s\n' "$output" >&2
    fail 'a lint path is not reachable'
  fi
}

clippy
if ((status)); then
  printf '%s\n' "$output" >&2
  fail 'clippy fails on the unchanged sample'
fi
cmp -- "$list" "$sample/clippy.toml" || fail "$sample/clippy.toml differs from $list"

# The list holds one entry to a line, indented. Every such line must yield a path.
mapfile -t paths < <(sed -n 's/^[[:space:]].*path = "\([^"]*\)".*/\1/p' "$list")
entries=$(grep -cE '^[[:space:]]+[^[:space:]#]' "$list")
((${#paths[@]} == entries)) ||
  fail "read ${#paths[@]} paths from $entries entry lines of $list"
for path in "${paths[@]}"; do
  [[ -v calls[$path] ]] || fail "add a call of $path to the table"
done
for path in "${!calls[@]}"; do
  printf '%s\n' "${paths[@]}" | grep -qxF -- "$path" ||
    fail "the table holds $path, which $list lacks"
done

main=$sample/src/main.rs
cp -- "$main" main.rs.orig
for path in "${paths[@]}"; do
  cp -- main.rs.orig "$main"
  printf '\n#[allow(dead_code)]\nfn belay_lint_probe() {\n    %s\n}\n' "${calls[$path]}" >>"$main"
  clippy
  # A failure of any other kind, such as a call that does not compile, does not
  # count.
  if ((!status)) ||
    ! grep -qE "use of a disallowed (method|macro) \`$path\`" <<<"$output"; then
    printf '%s\n' "$output" >&2
    fail "clippy did not reject $path (status $status)"
  fi
  echo "rejected: $path"
done
echo "check-lints: clippy rejected all ${#paths[@]} entries"
