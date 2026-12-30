# 17 — The core, the runtime and resource management

**Status:** normative. **Merged from:** Draft §17, §17.1–§17.3.

## 17.1 YEV Core

The core is the smallest shared layer every YEV program depends on.

**YEV-RUN-01.** The core MUST stay small and auditable, with high-level functions
kept in separate libraries and engines.

The core provides:

- the ABI definition, the function calling rules and the type layout;
- resource allocation, release and memory-bound verification;
- the fundamental error, panic and diagnostic models;
- the basic task and synchronisation interfaces;
- module loading and type and symbol information when needed;
- a stable compatibility interface with C libraries and system components.

## 17.2 YEV Runtime

The runtime manages the execution of the program: task scheduling, stack and heap
management according to the target, running cleanup operations, exception handling,
loading the permitted dynamic modules, and binding resources.

**YEV-RUN-02.** The runtime MAY be reduced, and parts of it omitted, in freestanding
programs.

## 17.3 Runtime environments

| Environment | Use | Components |
| --- | --- | --- |
| Native App Runtime | Mobile and desktop applications. | Core, scheduler, platform bridge, application lifecycle. |
| Server Runtime | Back-end services. | Networking, async runtime, observability, process APIs. |
| Embedded / Freestanding | Limited devices or low-level programs. | A reduced core with limited allocation and device interfaces. |
| WebAssembly Runtime | Web programs or isolated plugins. | A WASM back end and limited host interfaces. |
| Plugin Runtime | Loadable extensions. | Sandbox, capabilities and ABI versions. |

## 17.4 The implemented subset

There is no core and no runtime in the specification's sense: there is no scheduler, no
module loading and no C compatibility layer, and the memory a compiled program has is one
fixed region rather than a heap. What the bootstrap does have is a back end and the
smallest runtime that back end needs. `yev build` writes an ELF object for
`x86_64-unknown-linux-gnu`, links it with the host `as` and `ld`, and the result runs; a
compiled program allocates from a `.bss` arena of 8,388,608 bytes by default, set at build
time with `--arena-bytes` and fixed there: the size is a `.space` in the emitted text, so the
arena is a link-time property and there is no run-time knob - an earlier revision of this
part named a `YEV_ARENA_BYTES` environment variable, and no build of this tree ever read one.
The most a build has been given here is 1,610,612,736 bytes, measured rather than declared:
`--arena-bytes 1610612736` links and runs on this machine and `--arena-bytes 2147483648`
fails at the link, because every reference to the arena is PC-relative and reaches 2 GiB and
no further. A run that uses the arena up is stopped with `YEV5029` rather than walking past
its own arena. `docs/bootstrap/limits.md` states both ceilings and the
tests that hold them. The rest of this part is Phase 15 in
[../ROADMAP.md](../../ROADMAP.md).

**The one ceiling the bootstrap does set.** A program that runs twenty million
statements and loop turns is stopped with `YEV4042` rather than left to run. The number
is a property of this interpreter and not of the language: a program that reaches it is
a program this bootstrap cannot run yet, and the diagnostic says that instead of
hanging. The ceiling is high enough that a loop which would finish is not mistaken for
one that does not, and low enough that a run which does not end is reported in seconds.
The conformance suite runs the cases it is given, so a case that loops fails the suite
with this diagnostic instead of hanging it.
