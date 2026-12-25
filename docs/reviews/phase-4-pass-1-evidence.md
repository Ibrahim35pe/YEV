# Phase 4, end-to-end pass: the first three findings

Scope of this file: the defects the phase's own end-to-end pass found, and the refusals
it made clearer. Each row names a requirement, the command that checks it, and the
result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 232 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `232`; `158`; `75` |
| YEV-OBJ-11: an `extension` names a type a value can have, and a type that takes arguments is refused where it is written | `./target/debug/yev run tests/conformance/cases/extension_of_a_type_that_takes_arguments.yev` | exit 1, `error[YEV3076]: `extension` adds methods to a type a value can have, and `List` is a type that takes arguments: write the arguments, or extend the type a value of it has` at 2:11 |
| A method that takes type parameters is refused as not built, rather than reporting its parameter as an unknown type | `./target/debug/yev run tests/conformance/cases/a_method_cannot_be_generic.yev` | exit 1, `error[YEV3077]: a method cannot be generic yet: a generic function is a declaration of its own, and a method that takes type parameters arrives with the rest of the function surface` at 3:8 |
| §7.9 with §7.4: equality on a type parameter is refused for its own reason, not blamed on a function the type does not hold | `./target/debug/yev run tests/conformance/cases/type_parameter_has_no_equality_yet.yev` | exit 1, `error[YEV3078]: `T` cannot be compared: a type parameter has equality only when a `where` clause grants it, and `where` is not built yet` at 3:12 |
| A function value of the wrong signature passed in a struct's field is refused | `./target/debug/yev run /tmp/pass/p1.yev` | exit 1, `error[YEV3016]: expected `(String) -> Int64`, found `(Int64) -> Int64`` at 4:28 |
| A function value passed to a generic function infers the type parameter | `./target/debug/yev run /tmp/pass/p2.yev` | exit 0, prints `6` |
| A generic function calling another generic function is checked through the same parameter | `./target/debug/yev run /tmp/pass/p5.yev` | exit 0, prints `3` |
| A type parameter used as a map key is refused | `./target/debug/yev run /tmp/pass/p6.yev` | exit 1, `error[YEV3054]: `T` cannot be a key: a key's equality has to hold for the value itself, and its value cannot change` at 1:24 |
| A trait implemented for an enum, called on a case's value | `./target/debug/yev run /tmp/pass/q1.yev` | exit 0, prints `colour` |
| A generic function returning a list of its parameter, walked by a `for` loop | `./target/debug/yev run /tmp/pass/q3.yev` | exit 0, prints `1`, `4` |
| A trait implemented for a builtin type, called on a literal | `./target/debug/yev run /tmp/pass/q6.yev` | exit 0, prints `number`, `number` |
| A nested generic call infers through the inner call | `./target/debug/yev run /tmp/pass/q8.yev` | exit 0, prints `7` |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
