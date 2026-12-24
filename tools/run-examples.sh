#!/usr/bin/env bash
#
# Run every program in examples/ with the freshly built compiler and compare its
# output with examples/expected/<name>.out.
#
# Usage: bash tools/run-examples.sh

set -euo pipefail

cd "$(dirname "$0")/.."

cargo build --quiet
binary="./target/debug/yev"

status=0
count=0

for file in examples/*.yev; do
    name="$(basename "$file" .yev)"
    expected="examples/expected/$name.out"
    count=$((count + 1))

    if [ ! -f "$expected" ]; then
        echo "FAIL $name: examples/expected/$name.out is missing"
        status=1
        continue
    fi

    if ! actual="$("$binary" run "$file")"; then
        echo "FAIL $name: the program did not run"
        status=1
        continue
    fi

    if [ "$actual" = "$(cat "$expected")" ]; then
        echo "ok   $name"
    else
        echo "FAIL $name: output differs from examples/expected/$name.out"
        diff <(printf '%s\n' "$actual") "$expected" || true
        status=1
    fi
done

if [ "$status" -eq 0 ]; then
    echo "$count examples passed."
fi

exit "$status"
