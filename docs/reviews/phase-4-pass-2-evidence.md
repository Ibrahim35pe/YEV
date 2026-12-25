# Phase 4, end-to-end pass: the next two findings

Scope of this file: the defects the second round of the phase's own pass found. Each row
names a requirement, the command that checks it, and the result of that command on this
commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 234 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `234`; `159`; `76` |
| §7.2 with §7.4: a generic function is not a value, because its type comes from a call | `./target/debug/yev run tests/conformance/cases/a_generic_function_is_not_a_value.yev` | exit 1, `error[YEV3079]: `identity` has a type parameter, so it is not a value: its type comes from a call, and a value has one type` at 5:9 |
| YEV-OBJ-10: a trait implemented for `String` returns a `String`, and `Self` on the trait's side is that type | `./target/debug/yev run tests/conformance/cases/a_trait_implemented_for_text.yev` | exit 0, prints `hi` |
| A trait implemented for an enum dispatches on a case's value | `./target/debug/yev run /tmp/pass/q1.yev` | exit 0, prints `colour` |
| A trait implemented for a builtin type dispatches on a literal | `./target/debug/yev run /tmp/pass/q6.yev` | exit 0, prints `number`, `number` |
| A `subsequence` copy inside a generic function keeps the element type | `./target/debug/yev run /tmp/pass/r2.yev` | exit 0, prints `3` |
| An extension written after the struct it extends still applies | `./target/debug/yev run /tmp/pass/r3.yev` | exit 0, prints `6` |
| An extension of `Range` is accepted, and the range still walks | `./target/debug/yev run /tmp/pass/r4.yev` | exit 0, prints `0`, `1` |
| A method named after a builtin function is refused | `./target/debug/yev run /tmp/pass/r5.yev` | exit 1, `error[YEV3043]: `len` is a builtin, so it cannot also name a function, a type or a case` at 2:8 |
| A trait named after a builtin function is refused | `./target/debug/yev run /tmp/pass/r6.yev` | exit 1, `error[YEV3043]: `len` is a builtin, so it cannot also name a function, a type or a case` at 1:7 |
| A generic function taking a function type infers its parameter | `./target/debug/yev run /tmp/pass/r8.yev` | exit 0, prints `8` |
| A generic function returning an optional narrows in the branch its guard protects | `./target/debug/yev run /tmp/pass/r10.yev` | exit 0, prints `1` |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
