#!/usr/bin/env bash
# Compares the inventory with the current binaries: runs every line of
# cases.json against them, then compares the `--help` of every command with the
# inventory trees.
#
# Usage: scripts/check-inventory.sh SCREE_BIN CAIRN_BIN
#
# Run inside `nix develop`. Exit status: 0 when nothing differs outside the
# allowed list, 1 on any failure, 2 on bad usage.

set -euo pipefail
export LC_ALL=C

if (($# != 2)); then
  echo "usage: scripts/check-inventory.sh SCREE_BIN CAIRN_BIN" >&2
  exit 2
fi

die() {
  printf 'check-inventory: %s\n' "$*" >&2
  exit 1
}

declare -A version=([scree]=0.7.0 [cairn]=0.3.0)
declare -A binary=([scree]=$1 [cairn]=$2)

# Every run happens in another directory, so the paths must be absolute.
for tool in scree cairn; do
  path=$(realpath -e -- "${binary[$tool]}") || die "$tool: no binary at '${binary[$tool]}'"
  [[ -f $path && -x $path ]] || die "$tool: not an executable file: $path"
  binary[$tool]=$path
done

repo=$(realpath -e -- "$(dirname -- "${BASH_SOURCE[0]}")/..")
cases=$repo/crates/belay-cli/tests/inventory/cases.json

root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
if env -i PATH="$PATH" git -C "$root" rev-parse --git-dir >/dev/null 2>&1; then
  die "the temporary directory $root is inside a git repository; set TMPDIR elsewhere"
fi

# isolated PROGRAM [ARGS...]: runs PROGRAM where it can reach neither the real
# databases nor a repository: a cleared environment, a new HOME (which is also
# where the database goes) and a new working directory. Sets `status`, `elapsed`
# (whole seconds) and `output` (a file with stdout and stderr).
runs=0
isolated() {
  runs=$((runs + 1))
  local dir=$root/$runs start=$SECONDS
  # The working directory is one level down, so that `../x` stays in `dir`.
  mkdir -p "$dir/home" "$dir/cwd"
  output=$dir/output
  status=0
  # Standard input is /dev/null rather than a closed descriptor, because Rust
  # reopens a closed descriptor 0 as /dev/null anyway.
  (cd "$dir/cwd" && exec env -i PATH="$PATH" HOME="$dir/home" SCREE_NO_SWEEP=1 \
    timeout -k 5 5 "$@") </dev/null >"$output" 2>&1 || status=$?
  elapsed=$((SECONDS - start))
}

# Prints the start of the last run's output, indented.
excerpt() {
  head -n 5 -- "$output" | sed 's/^/    /'
}

for tool in scree cairn; do
  isolated "${binary[$tool]}" --version
  if ((status != 0)) || [[ $(<"$output") != "$tool ${version[$tool]}" ]]; then
    die "${binary[$tool]}: expected '$tool ${version[$tool]}' from --version, got status $status and:
$(excerpt)"
  fi
done

failures=0
fail() {
  failures=$((failures + 1))
  printf 'FAIL %s\n' "$*"
}

# --- cases -------------------------------------------------------------------

# has WORD ARGS...: WORD is one of ARGS.
has() {
  local word=$1 arg
  shift
  for arg; do
    [[ $arg == "$word" ]] && return 0
  done
  return 1
}

# has_option --NAME ARGS...: ARGS pass the option, as `--NAME` or `--NAME=V`.
has_option() {
  local name=$1 arg
  shift
  for arg; do
    [[ $arg == "$name" || $arg == "$name="* ]] && return 0
  done
  return 1
}

starts_server() {
  local tool=$1
  shift
  if has help "$@" || has --help "$@" || has -h "$@"; then
    return 1
  fi
  case $tool in
    scree) has web "$@" && ! has status "$@" ;;
    cairn) has serve "$@" ;;
  esac
}

# fixed_port ARGS...: some `--port` in ARGS is a number other than 0.
fixed_port() {
  local previous='' arg value
  for arg; do
    value=
    if [[ $arg == --port=* ]]; then
      value=${arg#--port=}
    elif [[ $previous == --port ]]; then
      value=$arg
    fi
    [[ $value =~ ^[0-9]+$ && ! $value =~ ^0+$ ]] && return 0
    previous=$arg
  done
  return 1
}

jq -e '
  type == "array" and length > 0 and all(.[];
    (.tool == "scree" or .tool == "cairn")
    and (.expect == "accept" or .expect == "reject")
    and (.argv | type == "array" and all(.[]; type == "string"))
    and (.differs == null or (.differs | type == "string" and . != "")))
' "$cases" >/dev/null || die "$cases is not a non-empty array of cases"
count=$(jq length "$cases")

ran=0
differing=0
mismatches=0
for ((i = 0; i < count; i++)); do
  # NUL-delimited, so that empty and multi-line arguments survive.
  mapfile -d '' fields < <(jq -j ".[$i]
    | (.tool, .expect, .differs // \"\", (.argv | tojson), .argv[]) + \"\\u0000\"" "$cases")
  tool=${fields[0]} expect=${fields[1]} differs=${fields[2]} shown=${fields[3]}
  argv=("${fields[@]:4}")

  # A server gets a free port; a fixed one could collide with a real server.
  if starts_server "$tool" "${argv[@]}"; then
    if ! has_option --port "${argv[@]}"; then
      argv+=(--port 0)
    elif [[ $expect == accept ]] && fixed_port "${argv[@]}"; then
      fail "case $tool $shown: not run, because it starts a server on a fixed port"
      continue
    fi
  fi
  if [[ $tool == cairn ]] && has comment "${argv[@]}" && has list "${argv[@]}" &&
    has --wait "${argv[@]}" && ! has_option --timeout "${argv[@]}"; then
    argv+=(--timeout 1)
  fi

  isolated "${binary[$tool]}" "${argv[@]}"
  ran=$((ran + 1))

  # A usage error from clap is a rejection. Anything else, including a command
  # that fails on the empty database or runs into the timeout, got past parsing.
  observed=accept
  if ((status == 2)) && grep -qF 'For more information, try' "$output"; then
    observed=reject
  fi

  # A panic, a program that cannot run, or death by a signal. 137 after the
  # timeout is its own kill of a program that ignored the first signal.
  if ((status == 101 || status == 126 || status == 127 || status >= 128)) &&
    ! ((status == 137 && elapsed >= 5)); then
    fail "case $tool $shown: fatal exit status $status"
    excerpt
  elif [[ -n $differs ]]; then
    differing=$((differing + 1))
    printf 'differs %s: %s %s: observed %s, status %s\n' \
      "$differs" "$tool" "$shown" "$observed" "$status"
  elif [[ $observed != "$expect" ]]; then
    mismatches=$((mismatches + 1))
    fail "case $tool $shown: expect $expect, observed $observed, status $status"
    excerpt
  fi
done

# --- help --------------------------------------------------------------------

inventory=$(cargo build -q -p belay-cli --example inventory \
  --manifest-path "$repo/Cargo.toml" --message-format=json-render-diagnostics |
  jq -r 'select(.reason == "compiler-artifact" and .target.name == "inventory")
    | .executable // empty') || die "cannot build the inventory example"
[[ -x $inventory ]] || die "cargo reported no executable for the inventory example"

# normalize FILE: reduces clap's short help to one tab-separated line for each
# command, positional and long flag:
#   command NAME
#   positional VALUE DEFAULT POSSIBLE
#   flag --NAME VALUE DEFAULT POSSIBLE
# Fails on anything it does not understand, so that nothing is silently dropped.
normalize() {
  awk '
    function found(pattern) {
      return match($0, pattern) ? substr($0, RSTART, RLENGTH) : ""
    }
    function attributes() {
      return found("\\[default: [^]]*\\]") "\t" found("\\[possible values: [^]]*\\]")
    }
    function unknown() {
      print "unrecognized help line: " $0 > "/dev/stderr"
      bad = 1
    }
    /^[[:space:]]*$/ { next }
    /^[^[:space:]]/ {
      section = ""
      if ($0 ~ /^(Commands|Arguments|Options):$/) section = $0
      else if (usage && /:$/) unknown()
      if (/^Usage:/) usage = 1
      next
    }
    section == "Commands:" {
      if (/^  [A-Za-z0-9][A-Za-z0-9_-]*( {2,}.*)?$/) print "command\t" $1
      else unknown()
      next
    }
    section == "Arguments:" {
      if (/^  (<[^<>]+>|\[[^][]+\])(\.\.\.)?( {2,}.*)?$/)
        print "positional\t" found("(<[^<>]+>|\\[[^][]+\\])(\\.\\.\\.)?") "\t" attributes()
      else unknown()
      next
    }
    section == "Options:" {
      if (/^  (-[^ -], |    )--[A-Za-z0-9][A-Za-z0-9-]*( <[^<>]+>| \[<[^<>]+>\])?(\.\.\.)?( {2,}.*)?$/) {
        name = found("--[A-Za-z0-9][A-Za-z0-9-]*")
        rest = substr($0, RSTART + RLENGTH)
        match(rest, /^( <[^<>]+>| \[<[^<>]+>\])?(\.\.\.)?/)
        value = substr(rest, 1, RLENGTH)
        sub(/^ /, "", value)
        print "flag\t" name "\t" value "\t" attributes()
      } else unknown()
    }
    END { exit bad }
  ' "$1" | sort
}

allowed=0
help_differences=0

# allow KEY COMMAND BINARY_LINE INVENTORY_LINE
allow() {
  allowed=$((allowed + 1))
  printf 'allowed %s: %s: binary: %s | inventory: %s\n' \
    "$1" "$2" "${3//$'\t'/ }" "${4//$'\t'/ }"
}

# subject LINE: sets `subject` to what LINE describes, ignoring how.
subject() {
  local kind name
  IFS=$'\t' read -r kind name _ <<<"$1"
  [[ $kind == positional ]] && name=${name//[^A-Za-z0-9_-]/}
  subject="$kind $name"
}

# compare TOOL COMMAND BINARY_HELP INVENTORY_HELP: takes two normalized helps,
# prints the allowed differences and fails on every other one.
compare() {
  local tool=$1 command=$2 ours=$3 theirs=$4
  local tab=$'\t' line expected name key subject i found
  local -a left right
  comm -23 "$ours" "$theirs" >"$ours.only"
  comm -13 "$ours" "$theirs" >"$theirs.only"
  : >"$ours.allowed"
  : >"$theirs.allowed"

  # file-flag: a new `--<name>-file` flag.
  local file_flag="^flag$tab(--(title|description|plan|criterion|option|handoff|evidence|rationale|answer|reason|question|body)-file)$tab<PATH>$tab$tab\$"
  while IFS= read -r line; do
    if [[ $line =~ $file_flag ]] && ! grep -qF "flag$tab${BASH_REMATCH[1]}$tab" "$ours"; then
      allow file-flag "$command" '(none)' "$line"
      printf '%s\n' "$line" >>"$theirs.allowed"
    fi
  done <"$theirs.only"

  local required="^positional$tab<([^<>]+)>(.*)\$"
  local role="^flag$tab--role$tab([^$tab]*)$tab\\[default: agent\\]$tab(.*)\$"
  while IFS= read -r line; do
    key=
    if [[ $line =~ $required ]]; then
      # file-flag: a positional is optional because a file flag can replace it.
      name=${BASH_REMATCH[1]}
      expected="positional${tab}[$name]${BASH_REMATCH[2]}"
      name="flag$tab--${name,,}-file$tab"
      if grep -qF "$name" "$theirs" && ! grep -qF "$name" "$ours"; then
        key=file-flag
      fi
    elif [[ $tool == cairn && $line =~ $role ]]; then
      expected="flag$tab--role$tab${BASH_REMATCH[1]}$tab$tab${BASH_REMATCH[2]}"
      key='role-default'
    fi
    if [[ -n $key ]] && grep -qxF -- "$expected" "$theirs.only"; then
      allow "$key" "$command" "$line" "$expected"
      printf '%s\n' "$line" >>"$ours.allowed"
      printf '%s\n' "$expected" >>"$theirs.allowed"
    fi
  done <"$ours.only"

  # grep exits 1 when it leaves nothing.
  mapfile -t left < <(grep -vxF -f "$ours.allowed" "$ours.only" || true)
  mapfile -t right < <(grep -vxF -f "$theirs.allowed" "$theirs.only" || true)
  for line in "${left[@]}"; do
    subject "$line"
    name=$subject found='(none)'
    for i in "${!right[@]}"; do
      subject "${right[i]}"
      if [[ $subject == "$name" ]]; then
        found=${right[i]}
        unset 'right[i]'
        break
      fi
    done
    help_differences=$((help_differences + 1))
    fail "help $command: binary: ${line//$tab/ } | inventory: ${found//$tab/ }"
  done
  for line in "${right[@]}"; do
    help_differences=$((help_differences + 1))
    fail "help $command: binary: (none) | inventory: ${line//$tab/ }"
  done
}

# help_of COMMAND PROGRAM [ARGS...]: runs PROGRAM and sets `normalized` to the
# file with its normalized help.
help_of() {
  local command=$1
  shift
  isolated "$@"
  if ((status != 0)); then
    fail "help $command: $1 exited with status $status"
    excerpt
    return 1
  fi
  normalized=$output.help
  if ! normalize "$output" >"$normalized"; then
    fail "help $command: cannot read the help of $1"
    return 1
  fi
}

# walk TOOL [SUBCOMMAND...]: compares the help of one command and of every
# subcommand that both sides have.
walk() {
  local tool=$1 command="$*" ours name
  local -a names
  shift
  help_of "$command" "${binary[$tool]}" "$@" --help || return 0
  ours=$normalized
  help_of "$command" "$inventory" "$tool" "$@" || return 0
  compare "$tool" "$command" "$ours" "$normalized"
  mapfile -t names < <(comm -12 "$ours" "$normalized" | sed -n 's/^command\t//p')
  for name in "${names[@]}"; do
    [[ $name == help ]] || walk "$tool" "$@" "$name"
  done
}

walk scree
walk cairn

printf 'cases run: %d of %d, differs: %d, mismatches: %d\n' \
  "$ran" "$count" "$differing" "$mismatches"
printf 'help differences: %d allowed, %d not allowed\n' "$allowed" "$help_differences"
printf 'failures: %d\n' "$failures"
((failures == 0))
