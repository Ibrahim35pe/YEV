# The object writer in YEV

Stage 0 writes a relocatable object from the encoded program, and this stage writes the same object
from the same encodings with no Rust in the chain: `bootstrap/assemble/write.yev`. This is the account
of the shape it writes, what it costs, and what that cost is made of.

## The object it has to write

Measured on the tree this document was written on, from the bootstrap project - 3,460 YEV lines - with
`yev build` and `readelf -S -W` on the object it leaves beside the binary:

| Section | Bytes | What it is |
| --- | --- | --- |
| `.text` | 302,357 | the encoded instructions |
| `.rodata` | 39,883 | the program's literals and the runtime's sentences |
| `.data` | 72 | the values that start with a value |
| `.bss` | 9,554,345 | the arena and the runtime's tables, with no bytes in the file |
| `.eh_frame` | 5,560 | the unwind description |
| `.note.yev` | 20 | the note that says which compiler wrote it |
| `.rela.text` | 275,040 | 11,460 fixups at 24 bytes each |
| `.rela.data` | 24 | one fixup |
| `.rela.eh_frame` | 3,336 | 139 fixups |
| `.symtab` | 379,896 | 15,827 symbols at 24 bytes each |
| `.strtab` | 449,160 | the symbols' names |
| `.shstrtab` | 109 | the sections' names |

The file is 1,456,368 bytes: 1,455,457 of sections, a 64-byte header, 13 section headers at 64 bytes
each, and the padding that puts each section on its own alignment.

## What writing it costs, and why

The sink is `write_bytes(handle, bytes: List<Int64>)`. A list is a run of slots at eight bytes an
element and the arena is never reclaimed, so writing `n` bytes through it costs `8n` bytes of arena -
**11,650,944 for this object** - and that number does not move with the size of the runs:

- The writer holds one section at a time and writes it in runs of `WRITE_CHUNK` = 4,096 bytes, so the
  largest single write is 4,096 bytes and the live set is one section and one run.
- **Chunking bounds the live set and not the total.** Each run is a new list, because the language has
  no assignment into a list, so the previous run's slots are spent and cannot be reused. A writer that
  built the whole object as one list and wrote it once would cost the same 11,650,944; the difference
  between the two is what is held at the same moment, and nothing else.
- The sections held as texts beside the write cost a byte a byte: 1,455,457 bytes for this object,
  because a text is bytes and a list is slots.

**A list built by `push` costs the sum of its lengths.** A `push` answers a new list, so building one
of `n` elements costs `1 + 2 + ... + n` slots - quadratic, not linear. The empty program's object is
1,000 bytes and costs about four megabytes of arena as one list; the bootstrap program's object is
1,456,368 and could not be built that way in any arena. So the writer never holds the object: it
writes the header, the sections, each symbol and each section header as its own small run, and the
largest list it holds is one of those (a section header is 64 bytes). Measured on the tree that added
the writer: the empty program's two objects, one per machine, build and run inside the default arena,
and the same program written as one list does not.

The cost is the language's rather than this writer's: part 07 §7.2 says a `push` copies the list, and
part 16 §16.5 says the arena is never reclaimed. What a bootstrap program is supposed to do about that
before phase 15's allocator exists is Q-31 in `docs/spec/OPEN-QUESTIONS.md`.

The same rule caught the writer's own last list: ten section headers in one list is 640 bytes and cost
more arena than everything else the writer did - the empty program's object needed between eight and
twelve megabytes of arena for a thousand bytes of object. Each header is written where it is built
now, and the same object needs between one and two megabytes, inside the default.

**The peak is about 13.1 MB**: 11,650,944 for the runs the writes leave behind, plus 1,455,457 for the
sections held as texts, plus the symbol and string tables while they are built. That is the number
this writer is built against, and it is recorded here rather than discovered later.

The alternative is a sink that takes a text, which would cost `n` rather than `8n` and put the peak
near 1.5 MB. The language cannot build such a text today - there is no byte-to-text builtin, and a
text built by joining one-byte pieces pays for the pieces and the joins - so the question is written
down in `docs/spec/OPEN-QUESTIONS.md` (Q-30) rather than answered here.

## What the writer is not

- It does not lay the object out for a particular address: it is relocatable, and the linker decides
  where each section goes.
- It writes the sections the table above lists. A program that needs another section - a second text
  section, a comment - is not covered, and no program has needed one.
- The arena cost above is the cost of writing one object once. A build that writes two objects pays it
  twice, and nothing reuses the runs between them.
