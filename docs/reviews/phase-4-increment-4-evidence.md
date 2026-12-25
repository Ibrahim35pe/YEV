# Phase 4, increment 4: function types

Scope of this file: part 07 §7.2 for function types, `(A, B) -> R` and `() -> R`, with
a function named by the program as their value, and §7.9 for the equality column,
which now refuses a value that holds a function. Each row names a requirement, the
command that checks it, and the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 196 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `196`; `131`; `66` |
| §7.2: a function named by the program is a value of its function type, stored in a variable and called through it | `./target/debug/yev run tests/conformance/cases/function_values.yev` | exit 0, prints `10`, `5`, `14`, `16`, `42` |
| §7.2: a function value is passed as an argument and called in the callee | `./target/debug/yev run tests/conformance/cases/function_values.yev` | exit 0, prints `14` for `apply(double, 7)` and `16` for `apply(twice, 8)` |
| §7.2: a function value is returned from a function and called through the result | `./target/debug/yev run tests/conformance/cases/function_values.yev` | exit 0, prints `42` for `chooser()` returning `add`, called as `chosen(20, 22)` |
| §7.2: a call through a value checks how many arguments it takes | `./target/debug/yev run tests/conformance/cases/function_arity_mismatch.yev` | exit 1, `error[YEV3007]: `twice` takes 1 but 2 were given` at 7:7 |
| §7.2: a call through a value checks its argument types | `./target/debug/yev run tests/conformance/cases/function_argument_mismatch.yev` | exit 1, `error[YEV3016]: expected `Int64`, found `String`` at 7:13 |
| §7.2: a function value's type is its signature, and a different signature is refused | `./target/debug/yev run tests/conformance/cases/function_type_mismatch.yev` | exit 1, `error[YEV3016]: expected `(String) -> Int64`, found `(Int64) -> Int64`` at 6:32 |
| YEV3056: only a function can be called | `./target/debug/yev run tests/conformance/cases/call_a_value_that_is_not_a_function.yev` | exit 1, `error[YEV3056]: `number` is `Int64`, and only a function can be called` at 3:7 |
| YEV3057: a function has no equality, so `==` on two function values is refused | `./target/debug/yev run tests/conformance/cases/function_cannot_be_compared.yev` | exit 1, `error[YEV3057]: `(Int64) -> Int64` cannot be compared: a value that holds a function has no equality` at 8:7 |
| YEV3057: a value that holds a function has no equality either | `./target/debug/yev run tests/conformance/cases/struct_holding_a_function_cannot_be_compared.yev` | exit 1, `error[YEV3057]: `Holder` cannot be compared: a value that holds a function has no equality` at 12:7 |
| YEV-TYPE-15: a function type is not a key | `./target/debug/yev run tests/conformance/cases/function_cannot_be_a_key.yev` | exit 1, `error[YEV3054]: `(Int64) -> Int64` cannot be a key: a key's equality has to hold for the value itself, and its value cannot change` at 6:12 |
| A program cannot print a function | `./target/debug/yev run tests/conformance/cases/print_needs_a_printable_type.yev` | exit 1, `error[YEV3023]: `print` cannot write a value of type `(Int64) -> Int64`: a program prints a number, a `Bool` or a `String`` at 6:7 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
