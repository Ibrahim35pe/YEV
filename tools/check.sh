#!/usr/bin/env bash
#
# The checks continuous integration runs, in the same order, so a contributor can
# reproduce a red build locally.
#
# Usage: bash tools/check.sh

set -euo pipefail

cd "$(dirname "$0")/.."

echo "==> formatting"
cargo fmt --all -- --check

echo "==> linting"
cargo clippy --all-targets -- -D warnings

echo "==> building"
cargo build --all-targets

echo "==> testing"
cargo test

echo "All checks passed."
