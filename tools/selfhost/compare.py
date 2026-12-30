#!/usr/bin/env python3
"""Compare two lowering dumps function by function, aligned by name.

Usage: fncmp.py WALK ORACLE
Reports, in this order: functions the oracle has and the walk does not, the reverse, the identical
count, and each differing function with its diff-line count. Line counts are never used to align.
"""
import difflib, sys

def fns(path):
    out = {}
    cur = None
    buf = []
    for line in open(path, encoding='utf-8', errors='surrogateescape'):
        if line.startswith('fn '):
            if cur is not None:
                out.setdefault(cur, buf)
            cur = line.split()[1]
            buf = [line]
        elif cur is not None:
            buf.append(line)
    if cur is not None:
        out.setdefault(cur, buf)
    return out

w = fns(sys.argv[1])
o = fns(sys.argv[2])
only_o = [n for n in o if n not in w]
only_w = [n for n in w if n not in o]
print("functions: walk %d, oracle %d" % (len(w), len(o)))
print("only in oracle (%d): %s" % (len(only_o), " ".join(only_o) or "-"))
print("only in walk (%d): %s" % (len(only_w), " ".join(only_w) or "-"))
same = [n for n in o if n in w and w[n] == o[n]]
print("identical %d of %d" % (len(same), len([n for n in o if n in w])))
tot = 0
for n in o:
    if n not in w or w[n] == o[n]:
        continue
    d = list(difflib.unified_diff(o[n], w[n], lineterm=''))
    tot += len(d)
    print("DIFF %-24s %5d   walk %4d  oracle %4d" % (n, len(d), len(w[n]), len(o[n])))
print("total diff lines %d" % tot)
