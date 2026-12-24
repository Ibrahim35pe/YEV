# 23 — Testing, debugging, analysis and performance

**Status:** normative. **Merged from:** Draft §23, §23.1–§23.3; Mobile §11.1 (the
mandatory test types), §11.2 (diagnostic logs).

## 23.1 The kinds of test

- Unit tests.
- Integration tests.
- User interface tests.
- Snapshot and golden tests for interfaces and graphics.
- Property-based tests and fuzzing.
- ABI and platform-interface conformance tests.
- Memory and concurrency tests under sanitiser tools.
- Reproducible-build tests.
- Energy, thermal and performance tests on real devices.

**YEV-TEST-01.** Every language feature MUST have positive and negative acceptance
tests and example diagnostics.

## 23.2 The debugger

YEV needs its own debugger and its own debug information format, YDI, which links
the source to symbols, instructions and memory locations.

**YEV-TEST-02.** The debugger MUST support breakpoints and memory watchpoints,
step-by-step execution, stack and variable inspection, tracing of asynchronous
tasks with their parent relationships and isolation, ownership and resource state,
and reading crash reports.
**YEV-TEST-03.** Early versions MAY use converters to platform debuggers when that
is necessary, provided those converters never become the language's interface or a
condition of the compiler working.

## 23.3 Performance measurement

**YEV-TEST-04.** Performance comparisons MUST NOT be accepted without publishing
the device, the operating system, the compiler version, the optimisation settings,
the source data and the measurement method.

**YEV-TEST-05.** Start-up time, interface response time, compilation time, package
size, memory consumption, energy consumption, throughput and network time MUST each
be measured separately.

## 23.4 The mandatory mobile test types

The mobile extension document makes these test types mandatory for a mobile
release.

| Test type | What it covers |
| --- | --- |
| Unit tests | Business logic, transformations and data validation. |
| Integration tests | Databases, networking and platform adapters. |
| UI tests | Core usage paths and accessibility. |
| Lifecycle tests | Stop, resume, memory loss and permission change. |
| Device tests | Camera, location, audio, Bluetooth and notifications on a real device. |
| Performance tests | Start-up, frame time, memory and energy. |
| Security tests | Inputs, storage, connections, packages and system interfaces. |
| Localisation tests | Long text, Arabic RTL, numbers and dates. |

**YEV-TEST-06.** Every one of these test types MUST run for a mobile release, and
the results MUST be part of the release record.

## 23.5 Diagnostic logs

**YEV-TEST-07.** YEV MUST provide logging levels, automatic masking of sensitive
values, trace identifiers for operations, and local export of reports.
**YEV-TEST-08.** Any remote transmission of crash or usage reports MUST be optional
and declared, and MUST NOT carry secrets or unnecessary personal content without
consent.

## 23.6 The implemented subset

`cargo test` runs three layers: unit tests next to the code they cover, integration
tests that run every example against its expected output and exercise the command
line, and a doctest. The examples are the behaviour contract: a program in
`examples/` cannot drift from its documented output, because the suite fails until
both files exist and agree.

There is no debugger, no profiler, no fuzzer and no test framework in YEV itself.
The YEV test framework is part of the standard library (part
[20](20-standard-library.md)); the debugger and the tooling are Phase 14 in
[../ROADMAP.md](../../ROADMAP.md).
