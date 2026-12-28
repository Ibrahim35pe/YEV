p = 'compiler/tests/slots.rs'
s = open(p).read()
start = s.index("        programs += 1;\n        for function in &module.functions {")
end = s.index('    println!("PROGRAMS={programs} LABELS={labels} DIFFERING={differing} LOWERED={compiled_count}");')
new = '''        programs += 1;
        let placed = match yev::ydi::places(&object_path, &module) {
            Ok(placed) => placed,
            Err(_) => continue,
        };
        for (function, ats) in &placed {
            let label = yev::native::label(function);
            // The offsets are compared from each function's first slot, so the prologue, which the
            // two assemblers place the same way but count from different labels, cancels.
            let Some((_, their_first, _)) = ats.first() else {
                continue;
            };
            let Some(mine_first) = mine.get(&format!(".L{label}_s1")) else {
                continue;
            };
            for (slot, their, _) in ats {
                let Some(my) = mine.get(&format!(".L{label}_s{slot}")) else {
                    continue;
                };
                labels += 1;
                if their - their_first != my - mine_first {
                    differing += 1;
                }
            }
        }
    }
'''
s = s[:start] + new + s[end:]
open(p, 'w').write(s)
print('ok')
