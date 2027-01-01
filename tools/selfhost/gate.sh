#!/usr/bin/env bash
#
# Measure one lowering program against the reference `yev lower`, function by function.
#
# A program built from WALK_SOURCE lowers SOURCE, and the result is compared with `yev lower` on that
# same SOURCE. For self-hosting both arguments are the same file: the walk lowering its own source.
#
# Usage: bash tools/selfhost/gate.sh SOURCE WALK_SOURCE [DIR]
#
#   SOURCE       the file measured; its tree, its types, its text and the reference lowering are all
#                produced from it in this one run
#   WALK_SOURCE  the program that lowers SOURCE (usually the same file)
#   DIR          scratch directory, default target/selfhost
#
# A window is `first` then `count`, in DIR/window.txt: the walk lowers the `count` functions of
# SOURCE starting at index `first`, so a slice of a large file can be measured on its own. A window
# that starts past zero, or that names more functions than the file has, is refused rather than
# silently lowered in part.

set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)

die() {
    echo "REFUSED: $*" >&2
    exit 2
}

step() {
    local what=$1
    shift
    "$@"
    local status=$?
    if [ "$status" -ne 0 ]; then
        echo "FAILED: $what exited $status" >&2
        exit 3
    fi
}

if [ "$#" -lt 2 ]; then
    echo "usage: bash tools/selfhost/gate.sh SOURCE WALK_SOURCE [DIR]" >&2
    exit 2
fi

source_file=$1
walk_source=$2
dir=${3:-target/selfhost}
yev=${YEV:-target/debug/yev}
# The arena the walk is built with. The default backend arena is not enough to lower the compiler's
# own source: the walk stops with YEV5029 part way through the file. 1610612736 is 1.5 GiB, the value
# every self-hosting measurement since 0273 has been taken with, and a measurement is only comparable
# with another one taken at the same size.
#
# How much the walk needs, measured by bisecting this number over windows of the lowering's own
# source: 8 functions fit in 96 MiB, 32 in about 300 MiB (384 passes, 192 fails), the whole 64 in
# about 850 MiB (896 passes, 805 fails). The growth is superlinear - doubling the functions roughly
# triples the arena - so this number is a ceiling on every line of YEV added to a self-hosted
# program, not a comfortable margin: four times this source would want something like sixteen times
# the arena. Raising it is not free either: at 2147483648 the walk segfaults. Before `module_name`
# stopped splitting every line at every call site the whole file did not fit at 1.5 GiB at all.
arena=${ARENA:-1610612736}

[ -x "$yev" ] || die "no yev binary at $yev; build it with cargo build, or set YEV"
[ -f "$source_file" ] || die "no such source: $source_file"
[ -f "$walk_source" ] || die "no such walk source: $walk_source"
mkdir -p "$dir"

step "yev ast $source_file" "$yev" ast "$source_file" > "$dir/tree.txt" || exit 3
declared=$(grep -c '^Item::Fn ' "$dir/tree.txt" || true)
[ "$declared" -gt 0 ] || die "the tree of $source_file holds no functions"
# A program's entry point is its top-level statements, and the lowerer writes them as a function of
# their own, so a file that declares N functions lowers N + 1 of them.
functions=$((declared + 1))

if [ ! -f "$dir/window.txt" ]; then
    printf '0\n%s\n' "$functions" > "$dir/window.txt"
fi
first=$(sed -n 1p "$dir/window.txt")
count=$(sed -n 2p "$dir/window.txt")
case "$first" in ''|*[!0-9]*) die "window first is not a number: $first" ;; esac
case "$count" in ''|*[!0-9]*) die "window count is not a number: $count" ;; esac
[ "$count" -gt 0 ] || die "window count is zero: nothing to lower"
[ "$first" -eq 0 ] || die "window starts at $first, not 0: a window past the first function would leave function 0 out of the comparison"
[ $((first + count)) -le "$functions" ] || die "window names functions $first..$((first + count - 1)) but the file lowers $functions ($declared declared, plus the entry point)"

step "yev typetable $source_file" "$yev" typetable "$source_file" > "$dir/types.txt" || exit 3
step "copy $source_file" cp "$source_file" "$dir/source.txt" || exit 3
if [ "$(sha256sum "$dir/source.txt" | cut -d' ' -f1)" != "$(sha256sum "$source_file" | cut -d' ' -f1)" ]; then
    die "the copied source is not the measured source"
fi
step "yev lower $source_file" "$yev" lower "$source_file" > "$dir/oracle.txt" || exit 3

echo "measured source $(sha256sum "$source_file" | cut -d' ' -f1)"
echo "walk source $(sha256sum "$walk_source" | cut -d' ' -f1)"
echo "declared $declared, lowered $functions, window $first..$((first + count - 1)), arena $arena"

out=$dir/walk
python3 "$here/window.py" "$walk_source" "$dir" "$out.yev"
status=$?
if [ "$status" -ne 0 ]; then
    echo "FAILED: rewriting the walk for the window exited $status" >&2
    exit 3
fi

step "build $out.yev" "$yev" build "$out.yev" -o "$out" --arena-bytes "$arena" || exit 3
echo "built $out from walk source $(sha256sum "$walk_source" | cut -d' ' -f1)"

start=$(date +%s)
"$out" > "$dir/gate.out" 2>&1
status=$?
if [ "$status" -ne 0 ]; then
    echo "FAILED: the walk exited $status; its output is $dir/gate.out" >&2
    exit 3
fi
echo "ran in $(( $(date +%s) - start ))s"

if grep -q '^error\[YEV' "$dir/gate.out"; then
    echo "FAILED: the walk reported a diagnostic; see $dir/gate.out" >&2
    exit 3
fi

# The reference's first line is its module summary, which a windowed walk does not print.
tail -n +2 "$dir/oracle.txt" > "$dir/oracle.form"
python3 "$here/compare.py" "$dir/gate.out" "$dir/oracle.form"
