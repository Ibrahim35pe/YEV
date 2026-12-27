p = 'compiler/src/elf.rs'
s = open(p).read()
old = """    entry.push(0x90); // DW_CFA_offset for the return address column, 16
    uleb(&mut entry, 1);"""
new = """    entry.push(0x90); // DW_CFA_offset for the return address column, 16
    uleb(&mut entry, 2);"""
assert old in s
open(p, 'w').write(s.replace(old, new, 1))
print('mutated')
