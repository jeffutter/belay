#!/bin/sh
# Bring the sample's lock file along for a version bump.
#
# The sample is a workspace of its own with path dependencies, so a bump of the
# library updates the root lock file and leaves examples/sample/Cargo.lock
# naming the previous versions. Every `--locked` build of the sample fails until
# something reads it again, which is what this does.
#
# cargo-release runs it as a pre-release hook, once per release, from the
# directory of the crate that declares it. It also runs during a dry run, where
# leaving the work tree dirty would be a surprise, so DRY_RUN says stop.

set -eu

if [ "${DRY_RUN:-false}" = "true" ]; then
    exit 0
fi

root=${WORKSPACE_ROOT:?expected cargo-release to set WORKSPACE_ROOT}
cd "$root"

cargo build --manifest-path examples/sample/Cargo.toml
git add examples/sample/Cargo.lock
