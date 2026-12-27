# Phase 11: YIR and the first native back end — delivered

This file says what the phase built, what moved out of it, and what the acceptance rests on. It
does not give a verdict: that is the reviewer's.

## What the phase built

Part [16](../spec/16-compiler-and-ir.md) and part [31](../spec/31-independence-and-native-toolchain.md)
§31.2, over the subset §16.5 lists:

- **YIR and its validator.** Blocks, values, `phi`s, and a rule for each thing a module may not do;
  the compiler validates the module it lowers, so a defect the lowering makes is refused at the
  boundary rather than emitted.
- **The lowering**, from the typed and checked program, carrying the line every instruction was
  written on.
- **The four optimisation passes** of §16.3: constant folding, propagation, inlining and dead code,
  in that order and run twice around the inlining.
- **The back end**: instruction selection for x86-64, legalisation by refusal (a construct it cannot
  emit is refused by name, never answered as something else), stack-frame construction, encoding
  through the host's assembler and linker as the stopgap part 31 §31.3–§31.6 replace.
- **Debug information**: a `.loc` per source line, `.file` for the program's file, a debug build
  carrying the table and a release build carrying none, and the sequence closed at the end of the
  program's own code so the runtime is not attributed to the program's last line.
- **Unwind information**: every function and every routine of the runtime describes its frame as it
  builds it, so a walker inside `yev_print_i64` finds its caller as surely as one inside a function
  the program declares.
- **A first-cut register allocator**: one register, `%r11`, and an eligibility rule written as a
  refusal. On the corpus it removes 197 instructions from 11,353 across 115 cases, changes 77 of
  them and lengthens none; the largest single saving is `text_equality_after_a_choice`, 227 to 216.
- **The profiles**: `debug` and `release`. The other three are refused by name, because a profile
  that claims to be built and is not is the one thing a profile may not be.

## What moved out of the phase

- **More registers, the callee-saved ones with their save and restore, and a path that does not
  reserve a frame slot for a value kept in a register.** These are the allocator's next increment,
  and the ROADMAP cell says so rather than letting the phase read as complete when its allocator is
  a first cut.
- **The three profiles that are not built** — `profile`, `sanitized` and `reproducible` — stay
  refused by name until an instrumented runtime, a sanitizer and a fingerprint of the toolchain
  exist.

And one shape worth knowing rather than fixing: the only instructions in the object that no entry
covers are six in the two depth stubs, `yev_depth_<function>`, which a run reaches only when it
enters past the call-depth limit and which end in a `syscall`. Nothing unwinds out of them, so the
gap costs a walker nothing; it is written down so a reader with a walker of their own is not
surprised by six addresses that answer nothing.

## What the acceptance rests on

- Every case the back end accepts answers what the interpreter answers, byte for byte, including the
  cases that stop: `every_case_the_back_end_compiles_answers_what_the_interpreter_answers` over the
  corpus, with `compiler/tests/native-floor.txt` recording which cases enter and what each answered.
- The same over both profiles for every case the allocator changed:
  `every_case_the_allocator_changed_answers_the_same_in_both_profiles`, which runs each case through
  `--profile debug` and `--profile release`.
- The line table is decoded by the host's reader rather than assumed:
  `a_debug_build_maps_an_address_back_to_the_line_it_was_written_on`.
- The frame description is decoded the same way:
  `a_built_object_describes_the_frame_of_every_function` reads the row sequence of a function the
  program declares and of a routine of the runtime, and fails when the directives that make it true
  are removed. `every_address_of_every_routine_is_described_as_the_machine_stands_there` asks the
  question at every address of every entry instead of at the routines someone thought to name: it
  walks the disassembly, follows the stack as each instruction moves it, and requires the row in
  effect to be the frame the machine stands in. That is the guard that found two float routines
  which save registers and describe nothing, because they have no frame pointer.
- The allocator's refusal is held by a program whose answer changes when the rule is lifted:
  `a_constant_whose_use_follows_a_call_keeps_its_slot`.
- The lowering's cost is held by a shape rather than a benchmark:
  `the_lowering_is_not_quadratic_in_the_size_of_the_program`.
- `bash tools/check.sh` passes on the tree the phase closed at, and the two long sweeps are run at
  100,000 values per increment, both passing.

## What this phase paid for in defects found

Recorded because they are the phase's real history: an addition on two texts answered as a
comparison, which killed a debug build with a signal where the release build printed a sentence; a
line lookup that counted newlines from the start of the file for every statement, which made the
lowering quadratic and took the continuous integration job from three minutes to sixteen; a
comparison on a value wider than one slot answered from the first slot; and four guards that could
not fail, each replaced by one that was watched failing before it was trusted.
