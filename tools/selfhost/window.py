#!/usr/bin/env python3
"""Rewrite a lowering program so it lowers only the window in DIR/window.txt.

The program is the walk itself: it reads the tree, the types and the source from fixed paths, and it
lowers every function in the file. This narrows both - the paths point at DIR, and the loop that
walks the functions skips everything outside the window - so a slice of a large file can be measured
on its own without touching the program's logic.
"""
import sys

src, directory, out = sys.argv[1], sys.argv[2], sys.argv[3]
s = open(src).read()
for name in ('tree.txt', 'source.txt', 'types.txt', 'body.txt', 'window.txt'):
    s = s.replace('/yev/lower/' + name, directory + '/' + name)
s = s.replace('''    var total: Int64 = functions;''', '''    var seen: Int64 = 0;
    let window_handle: File = open("%s/window.txt");
    let window: List < String > = split_lines(read_text(window_handle));
    let first_at: Int64 = text_int(window [0]);
    let count: Int64 = text_int(window [1]);
    var total: Int64 = functions;''' % directory, 1)
s = s.replace('''    out = push(out, "module structs " + int_text(structs) + " enums " + int_text(enums) + " functions " + int_text(total));''',
'''    if (first_at == 0) {
        out = push(out, "module structs " + int_text(structs) + " enums " + int_text(enums) + " functions " + int_text(total));
    }''', 1)
s = s.replace('''            let written: List < String > = lower_function(src, lines, at, table);''',
'''            var in_window: Bool = seen >= first_at && seen < first_at + count;
            seen = seen + 1;
            if (in_window == false) {
                at = at + 1;
            } else {
            let written: List < String > = lower_function(src, lines, at, table);''', 1)
s = s.replace('''            at = next;
        } else {''', '''            at = next;
            }
        } else {''', 1)
open(out, 'w').write(s)
