# The assembler, written down

The seventh step of the chain from a `.yev` source to a running binary is the assembler: YMA text in,
an ELF object out. It is being written in YEV, and this page is the form each piece of it is held to.

## The reader

`bootstrap/assemble/read.yev` reads a line of YMA into its parts: the mnemonic, whether the line
carries a prefix, and each operand as the assembler classifies it. It answers a line of text rather
than bytes, because the bytes have a guard of their own and the reader has to have one too: a line
read as the wrong register, the wrong scale or the wrong displacement can still encode to bytes that
another case holds.

One line of the answer is one case:

    <mnemonic>|p=<prefix or ->|<operand>|<operand>|...

and an operand is one of four shapes:

| Shape | Written | Meaning |
| --- | --- | --- |
| register | `R:rax/w64/0` | the name, the width the name carries, the number the encoding uses |
| immediate | `I:-16` | the value the text names |
| name | `S:yev_task` | a symbol the linker resolves |
| memory | `M:rbp/-/1/-16/-` | base, index, scale, displacement, symbol, `-` where one is absent |

A `rip`-relative operand has no base and carries its name: `M:-/-/1/0/yev_task`.

The cases are the 2,125 distinct instruction lines the back end emits on the corpus, in
`compiler/tests/yma-cases.txt`; Stage 0's reading of them is `compiler/tests/yma-reads.txt`, written
by `YEV_BLESS=1 cargo test --test yma` through the same reader `yev build` calls.
`compiler/tests/bootstrap_assemble.rs` holds the file to that table, case for case, and it is the
only thing that says which parts a line was read into.

## What the reader is not

- **It does not refuse what Stage 0 refuses.** The table holds the lines Stage 0 accepts, so an
  unknown register, a line that is none of the three, and a memory operand with neither a base nor a
  name are not measured here. A reader that answered something for them would not be caught.
- **It reads instructions and nothing else.** A label, a directive, `.quad`, `.byte`, `.ascii` and
  the `.cfi_*` directives the back end writes are the object writer's input and are not read yet.
- **It is one file that runs.** The five passes before it are the same shape; the driver that chains
  them is where the entry point moves to.
