# Phase 4, increment 6: `extension` with inherent methods

Scope of this file: part 09 §9.1 YEV-OBJ-11, YEV-OBJ-12 and YEV-OBJ-13 for a method a
type declares for itself. Each row names a requirement, the command that checks it, and
the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 211 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `211`; `142`; `70` |
| YEV-OBJ-11: a method is called on the value it extends, and its first parameter is that value | `./target/debug/yev run tests/conformance/cases/method_call.yev` | exit 0, prints `10`, `10`, `42` |
| YEV-OBJ-11: a method on a struct reads the struct's fields | `./target/debug/yev run tests/conformance/cases/method_call.yev` | exit 0, prints `42` for `Point(x: 2, y: 40).sum()` |
| YEV-OBJ-12: a call on a type with no such method is refused before the program runs | `./target/debug/yev run tests/conformance/cases/method_on_a_value_that_has_no_method.yev` | exit 1, `error[YEV3064]: `Int64` has no method `nope`` at 6:11 |
| A method call checks how many arguments it takes | `./target/debug/yev run tests/conformance/cases/method_arity_mismatch.yev` | exit 1, `error[YEV3059]: this call takes 0 but 1 was given` at 6:8 |
| A method call checks its argument types | `./target/debug/yev run tests/conformance/cases/method_argument_mismatch.yev` | exit 1, `error[YEV3016]: expected `Int64`, found `String`` at 6:16 |
| YEV-OBJ-11: the first parameter is the value the method is called on | `./target/debug/yev run tests/conformance/cases/method_receiver_type_mismatch.yev` | exit 1, `error[YEV3062]: the first parameter of `doubled` on `Int64` is the value the method is called on, so it is `Int64`, and this one is `String`` at 3:16 |
| YEV-OBJ-11: a method with no parameters has nothing to be called on | `./target/debug/yev run tests/conformance/cases/method_without_a_receiver.yev` | exit 1, `error[YEV3061]: `answer` needs a receiver: its first parameter is the value the method is called on, of type `Int64`` at 3:8 |
| YEV-OBJ-13: one type declares one method of a name | `./target/debug/yev run tests/conformance/cases/duplicate_method.yev` | exit 1, `error[YEV3063]: method `doubled` on `Int64` is declared more than once` at 4:8 |
| YEV-OBJ-11: an extension adds to a type the language has | `./target/debug/yev run tests/conformance/cases/extension_of_an_unknown_type.yev` | exit 1, `error[YEV3060]: `extension` adds methods to a type, and `Nope` is not one` at 2:11 |
| YEV-OBJ-12: a field the struct has is read before a method of the same name | `./target/debug/yev run tests/conformance/cases/field_wins_over_a_method_of_the_same_name.yev` | exit 0, prints `6`, the field's function, not the method's `100` |
| YEV-OBJ-10 is not built: the trait form of `extension` is refused rather than ignored | `./target/debug/yev run tests/conformance/cases/a_trait_implementation_is_not_built_yet.yev` | exit 1, `error[YEV1010]: `trait` is a reserved word in YEV, kept for a part of the language that has not been implemented yet; it cannot be used as a name` at 2:1 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| Every documented code is still raised, or marked retired | `cargo test --test diagnostics_doc every_documented_code_still_exists` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| The reserved-word list matches part 06 §6.2, `extension` included | `cargo test --test reserved_words` | `test result: ok. 1 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
