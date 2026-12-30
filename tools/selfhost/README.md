# Measuring a lowering program against the reference

`gate.sh` answers one question: how many of a file's functions does a program lower exactly as
`yev lower` does?

```
bash tools/selfhost/gate.sh SOURCE WALK_SOURCE [DIR]
```

The program built from `WALK_SOURCE` lowers `SOURCE`, and each function of its output is compared
with `yev lower`'s function of the same name. The tree, the types, the copied source text and the
reference lowering all come from `SOURCE` in one run, and the run prints the sha256 of `SOURCE` and
of `WALK_SOURCE`, because which program measured which file is the whole claim. For self-hosting,
pass the same file twice: the walk lowering its own source.

`YEV` names the binary to use; it defaults to `target/debug/yev`. `ARENA` names the arena the walk
is built with; it defaults to `1610612736`, which is 1.5 GiB.

The arena is a measurement parameter, not a detail. The backend's default arena is not enough to lower
the compiler's own source: the walk stops part way through with `YEV5029`, the run reaching the end of
its memory. Every self-hosting measurement since 0273 has been taken at 1610612736, so a number taken
at any other size is not comparable with them.

## Counting functions

`yev ast` prints one `Item::Fn` for each function the source declares - 60 for
`bootstrap/lower/lower.yev`. The lowering prints one more, `main`, because a program's entry point is
its top-level statements and the lowerer writes them as a function. So a comparison over that file
covers 61 functions: the 60 the source declares, and `main` separately. Say which one a count means;
"54 of 61" and "54 of the 60 ordinary functions, and main separately" are different claims.

## What it refuses

- No binary, no source file, no walk source: refused before anything is measured.
- A source whose tree holds no functions.
- A window that starts past zero, that names more functions than the file has, or whose count is
  zero. A window is the first line and the second line of `DIR/window.txt`: the index of the first
  function to lower, and how many. It defaults to the whole file. A window starting past zero is
  refused rather than honoured because a comparison that leaves the first function out looks exactly
  like a comparison that did not.
- A step that exits non-zero. The harness names the step and stops; a case that does not compile and
  a case the harness quietly ignored must not look the same from outside.
- A walk that reports a diagnostic, or whose output disagrees with the source it was given.

## Reading the result

`compare.py` aligns the two lowerings by function name, never by line count. It prints the functions
only the reference has and only the walk has as their own lines, then the identical count, then each
differing function with its diff-line count. A function that falls off the end of either side shows
up in the first two lines rather than quietly leaving the comparison.
