# The assembler, written down

The seventh step of the chain from a `.yev` source to a running binary is the assembler: YMA text in,
an ELF object out. It is being written in YEV, and this page is the form each piece of it is held to.

`bootstrap/assemble/src/encode.yev` is the reader and the encoder so far, and
`bootstrap/assemble/src/assemble.yev` is the entry that puts a case a line out. It reads a line of YMA into
its parts and answers the bytes that line encodes to, and it answers both because neither can stand in
for the other: a line read as the wrong register, the wrong scale or the wrong displacement can still
encode to bytes that another case holds, and a line read correctly can encode wrongly.

One line of the answer is one case, three fields: the reading, the bytes in hex, and the fields a
name in them reaches as `offset:type:symbol:addend`.

## The reader

The first field is the reading: the mnemonic, whether the line carries a prefix, and each operand as
the assembler classifies it.

    <mnemonic>|p=<prefix or ->|<operand>|<operand>|...

and an operand is one of four shapes:

| Shape | Written | Meaning |
| --- | --- | --- |
| register | `R:rax/w64/0` | the name, the width the name carries, the number the encoding uses |
| immediate | `I:-16` | the value the text names |
| name | `S:yev_task` | a symbol the linker resolves |
| memory | `M:rbp/-/1/-16/-` | base, index, scale, displacement, symbol, `-` where one is absent |

A `rip`-relative operand has no base and carries its name: `M:-/-/1/0/yev_task`.

The cases are the 2,159 distinct instruction lines the back end emits on the corpus, in
`compiler/tests/yma-cases.txt`; Stage 0's reading of them is `compiler/tests/yma-reads.txt`, written
by `YEV_BLESS=1 cargo test --test yma` through the same reader `yev build` calls.
`compiler/tests/bootstrap_assemble.rs` holds the file to that table, case for case, and it is the
only thing that says which parts a line was read into.

## The encoder

The second and third fields are the bytes. The forms table is the 119 forms of Stage 0's
`compiler/src/yma_forms.rs`, in the same order, built inside `forms()` because a module cannot hold a
table (YEV2040, Q-29); the encoder is `encode_form`'s rule, ported: the legacy prefixes written before
REX and the opcode after it, the accumulator's own opcode (with `al` one below it), the register in
the opcode's low three bits for the `PlusRegister` forms, the ModRM byte and the SIB byte a memory
operand needs, the displacement at the width its mod bits say, the immediate at the width the form
takes, and the fixup whose addend is counted from the end of the whole instruction.

Two things the language does not have and the port does without:

- **No bitwise operators.** A mask is `% 2^n`, a shift is `* 2^n` or `/ 2^n`, and taking a byte of a
  negative number is `floor_div` followed by `unsigned_mod`, because `/` truncates towards zero where
  the machine's arithmetic shift fills with the sign.
- **No assignment into a list.** The `PlusRegister` forms write the register's number into the
  opcode's last byte, so that byte is written once, with the number, rather than pushed and changed.

**The arena.** The arena is never reclaimed, so the run costs a few kilobytes a case. Measured by
bisecting `--arena-bytes` over the 2,159 cases: the nearest failing value is 9,961,472 (the run
reaches the end of the arena and stops with `YEV5029`) and the nearest passing one is 10,027,008,
probed in steps of 65,536. `compiler/tests/bootstrap_assemble.rs` builds at the passing value.

**What the table is thin on.** The accumulator's own form is reached by two cases (`cmp rax, 4096`
and `xor al, 1`), which is the form that was silently wrong in Stage 0 for a long time: it is covered,
and barely.

## What the reader is not

- **It does not refuse what Stage 0 refuses.** The table holds the lines Stage 0 accepts, so an
  unknown register, a line that is none of the three, and a memory operand with neither a base nor a
  name are not measured here. A reader that answered something for them would not be caught.
- **It reads instructions and nothing else.** A label, a directive, `.quad`, `.byte`, `.ascii` and
  the `.cfi_*` directives the back end writes are the object writer's input and are not read yet.
- **It is one file that runs.** The five passes before it are the same shape; the driver that chains
  them is where the entry point moves to.
