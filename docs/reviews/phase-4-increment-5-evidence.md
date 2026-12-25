# Phase 4, increment 5: a call through a value

Scope of this file: part 07 §7.2 for a function value called through the expression
that holds it, a field of a struct, a position in a list or an array, or a
parenthesised expression. Each row names a requirement, the command that checks it,
and the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 201 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `201`; `134`; `68` |
| §7.2: a function held in a struct's field is called through the field | `./target/debug/yev run tests/conformance/cases/call_through_a_field.yev` | exit 0, prints `6` |
| §7.2: a function held at a position in a list is called through the position | `./target/debug/yev run tests/conformance/cases/call_through_a_position.yev` | exit 0, prints `10` and `15` |
| YEV3058: a field that does not hold a function cannot be called | `./target/debug/yev run tests/conformance/cases/call_a_field_that_is_not_a_function.yev` | exit 1, `error[YEV3058]: this call is on `Int64`, and only a function can be called` at 4:7 |
| YEV3059: a call through a value checks how many arguments it takes | `./target/debug/yev run tests/conformance/cases/call_through_a_value_arity_mismatch.yev` | exit 1, `error[YEV3059]: this call takes 1 but 2 were given` at 5:7 |
| YEV2009: a call through a value takes positional arguments, because a function type names no parameters | `./target/debug/yev run tests/conformance/cases/call_through_a_value_with_a_named_argument.yev` | exit 1, `error[YEV2009]: a call through a value takes its arguments in order: a function type has no parameter names to fill` at 5:11 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| Every documented code is still raised, or marked retired | `cargo test --test diagnostics_doc every_documented_code_still_exists` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
