#!/usr/bin/env bash
#
# Regenerates compiler/tests/yma-lengths.txt: every distinct instruction line the back end writes
# over the conformance corpus, each assembled with the host `as` and measured, with the count
# recorded beside it. Run it after a change to the emitter, and commit the file with the change.
#
# Usage: bash tools/yma-lengths.sh

set -euo pipefail

cd "$(dirname "$0")/.."

cargo test --test yma regenerate_the_measured_lengths -- --ignored --exact
