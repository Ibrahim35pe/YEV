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

`YEV` names the binary to use; it defaults to `target/debug/yev`.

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
