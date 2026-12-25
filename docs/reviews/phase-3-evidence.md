# Phase 3 evidence

Phase 3: part 07 §7.2 and §7.5, part 09 §9.1 for `struct`, `record` and `enum`,
part 10 §10.2 and §10.3. Each row names a requirement, the command that checks it, and
the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change (ROADMAP, "How a phase is finished", 1) | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean (2) | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes (3) | `cargo test` | 147 passed, 0 failed, across 11 test binaries: 108 unit tests, 0 in the binary, 1 `bound_table`, 10 `cli`, 2 `conformance`, 5 `conformance_map`, 6 `diagnostics_doc`, 3 `examples`, 2 `reserved_words`, 9 `types_and_patterns`, 1 doc-test |
| Every example runs and prints its expected output (4) | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script CI runs | `bash tools/check.sh` | `All checks passed.` |
| The conformance suite holds 156 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `156`; `102`; `55` |
| YEV-TYPE-06: an `enum` whose cases carry data, with `match` | `./target/debug/yev run tests/conformance/cases/enum_and_match.yev` | exit 0, prints `12`, `25`, `0` |
| YEV-TYPE-06: a case's data is extracted by a pattern | `./target/debug/yev run tests/conformance/cases/destructuring_a_case_field.yev` | exit 0, prints `8`, `9` |
| YEV-TYPE-06: a pattern naming a case the enum does not declare is refused | `./target/debug/yev run tests/conformance/cases/match_unknown_case.yev` | exit 1, `error[YEV3037]: `Triangle` is not a case of `Shape` |
| YEV-TYPE-06: an enum that declares one case twice is refused | `./target/debug/yev run tests/conformance/cases/enum_duplicate_case.yev` | exit 1, `error[YEV3031]: case `On` appears twice in `Flag` |
| YEV-TYPE-07: the analyser verifies a `match` is exhaustive | `./target/debug/yev run tests/conformance/cases/enum_and_match.yev` | exit 0, prints `12`, `25`, `0` |
| YEV-TYPE-07: a match that leaves a case out is refused, and the case is named | `./target/debug/yev run tests/conformance/cases/match_not_exhaustive.yev` | exit 1, `error[YEV3039]: this `match` does not cover `Shape`: it has no arm for Square` |
| YEV-FLOW-01: an enum match covering every case is accepted | `./target/debug/yev run tests/conformance/cases/enum_case_without_fields.yev` | exit 0, prints `1`, `3` |
| YEV-FLOW-01: a guarded arm covers nothing, so the case still needs an unguarded arm | `./target/debug/yev run tests/conformance/cases/match_guard.yev` | exit 0, prints `100`, `10`, `1000` |
| YEV-FLOW-02: guards choose an arm | `./target/debug/yev run tests/conformance/cases/match_guard.yev` | exit 0, prints `100`, `10`, `1000` |
| YEV-FLOW-02: a bare name that is not a case binds the value | `./target/debug/yev run tests/conformance/cases/match_binding_and_wildcard.yev` | exit 0, prints `1`, `0` |
| YEV-FLOW-02: a pattern that names a different number of fields than the case carries is refused | `./target/debug/yev run tests/conformance/cases/match_pattern_arity.yev` | exit 1, `error[YEV3038]: case `Circle` carries 1 field, and this pattern names 2` |
| YEV-FLOW-03: an unreachable arm is rejected | `./target/debug/yev run tests/conformance/cases/match_unreachable_arm.yev` | exit 1, `error[YEV3036]: this arm can never run: an earlier arm already matches every value it could` |
| YEV-FLOW-03: a duplicate pattern warns and the program runs | `./target/debug/yev run tests/conformance/cases/match_duplicate_pattern.yev` | exit 0, `warning[YEV3047]: case `On` is matched twice in this `match`; only a guard tells the two arms apart`, then prints `1`, `2`, `3` |
| YEV-FLOW-03: the warning is reported by the compiler, not by the interpreter | `cargo test --test types_and_patterns a_duplicate_pattern_warns` | `test result: ok. 1 passed` |
| YEV-FLOW-03: a program with no duplicate pattern warns about nothing | `cargo test --test types_and_patterns a_match_without_a_duplicate_pattern_warns_about_nothing` | `test result: ok. 1 passed` |
| YEV-FLOW-05: a range is walked lazily and never built as a list | `./target/debug/yev run tests/conformance/cases/range_is_lazy.yev` | exit 0, prints `3`, from a loop over `range(0, 100000000)` that breaks after three turns |
| YEV-FLOW-05: a range is not a list | `cargo test --test types_and_patterns a_range_is_not_a_list` | `test result: ok. 1 passed` |
| §7.2: a list holds values of one type, and `len` counts them | `./target/debug/yev run tests/conformance/cases/list_literal.yev` | exit 0, prints `3`, `1` |
| §7.2: a list's element type is enforced | `./target/debug/yev run tests/conformance/cases/list_type_mismatch.yev` | exit 1, `error[YEV3016]: expected `Int64`, found `String` |
| §10.3: `for` walks a list | `./target/debug/yev run tests/conformance/cases/for_over_list.yev` | exit 0, prints `15` |
| §10.3: `for` walks a range | `./target/debug/yev run tests/conformance/cases/for_over_range.yev` | exit 0, prints `10` |
| §10.3: `for` refuses a value it cannot walk | `./target/debug/yev run tests/conformance/cases/for_over_a_number.yev` | exit 1, `error[YEV3035]: `Int64` is not something a `for` loop can walk: it walks a `List<T>` and a `Range` |
| §10.3: `loop`, `break` and `continue` | `./target/debug/yev run tests/conformance/cases/loop_break_continue.yev` | exit 0, prints `3`, `5` |
| §10.3: `break` outside a loop is refused | `./target/debug/yev run tests/conformance/cases/break_outside_loop.yev` | exit 1, `error[YEV3033]: `break` and `continue` leave a loop, and this is not inside one` |
| §9.1: a `struct` is built by field name or in order, and its fields are read with `.` | `./target/debug/yev run tests/conformance/cases/struct_declaration_and_fields.yev` | exit 0, prints `7`, `30`, `4` |
| §9.1: a `record` is declared and used the same way | `./target/debug/yev run tests/conformance/cases/record_declaration.yev` | exit 0, prints `30`, `180` |
| §9.1: a construction that leaves a field unfilled is refused | `./target/debug/yev run tests/conformance/cases/struct_missing_field.yev` | exit 1, `error[YEV3042]: `Point` has a field `y`, and this does not fill it` |
| §9.1: a construction that names a field the type does not have is refused | `./target/debug/yev run tests/conformance/cases/struct_unknown_field.yev` | exit 1, `error[YEV3046]: `Point` has no field `z` |
| §9.1: a construction in order gives one value per field | `./target/debug/yev run tests/conformance/cases/struct_wrong_value_count.yev` | exit 1, `error[YEV3044]: `Point` takes 2 values, and this gives 1` |
| §9.1: a field read from a value that has none is refused | `./target/debug/yev run tests/conformance/cases/field_of_a_number.yev` | exit 1, `error[YEV3045]: `Int64` has no fields` |
| A type declared twice is refused | `./target/debug/yev run tests/conformance/cases/type_declared_twice.yev` | exit 1, `error[YEV3030]: type `Point` is declared more than once` |
| A field declared twice is refused | `./target/debug/yev run tests/conformance/cases/struct_duplicate_field.yev` | exit 1, `error[YEV3032]: field `x` appears twice in `Point` |
| One pattern binding a name twice is refused | `./target/debug/yev run tests/conformance/cases/pattern_binds_twice.yev` | exit 1, `error[YEV3034]: `value` is bound twice in one pattern` |
| A case two enums declare needs its type from somewhere | `./target/debug/yev run tests/conformance/cases/ambiguous_case.yev` | exit 1, `error[YEV3041]: `Shared` is a case of more than one enum, so the type it builds has to come from somewhere: write it, as in `let x: First = ...` |
| `len` of a value that is not a list is refused | `./target/debug/yev run tests/conformance/cases/len_of_a_number.yev` | exit 1, `error[YEV3040]: `len` counts the values in a `List`, and `Int64` is not one` |
| A `when` that is followed by something other than a pattern is refused | `./target/debug/yev run tests/conformance/cases/expected_a_pattern.yev` | exit 1, `error[YEV2008]: expected a pattern, found integer `1` |
| A pattern that names a case against a value that is not an enum is refused | `./target/debug/yev run tests/conformance/cases/match_on_a_number.yev` | exit 1, `error[YEV3037]: `Circle` is not a case of `Int64` |
| The interpreter refuses `break` outside a loop without the checker | `cargo test --test types_and_patterns a_break_outside_a_loop_is_refused_at_run_time` | `test result: ok. 1 passed` |
| The interpreter refuses a `for` loop over a number without the checker | `cargo test --test types_and_patterns a_for_loop_over_a_number_is_refused_at_run_time` | `test result: ok. 1 passed` |
| The interpreter refuses `len` of a number without the checker | `cargo test --test types_and_patterns len_of_a_number_is_refused_at_run_time` | `test result: ok. 1 passed` |
| The interpreter refuses a range bound that is not a number | `cargo test --test types_and_patterns a_range_bound_that_is_not_a_number_is_refused_at_run_time` | `test result: ok. 1 passed` |
| The interpreter refuses a field of a value that has none | `cargo test --test types_and_patterns a_field_of_a_value_that_has_none_is_refused_at_run_time` | `test result: ok. 1 passed` |
| The interpreter refuses a match that takes no arm | `cargo test --test types_and_patterns a_match_that_takes_no_arm_is_refused_at_run_time` | `test result: ok. 1 passed` |
| Every code the compiler raises is in `docs/diagnostics.md` | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| Every rule of part 07 has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
| Every rule of part 10 §10.2 and §10.3 has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_10` | `test result: ok. 1 passed` |
| Every case the map names exists, on the side it is named | `cargo test --test conformance_map every_named_case_exists_on_the_side_it_is_named` | `test result: ok. 1 passed` |
| The reserved word list still matches part 06 §6.2 | `cargo test --test reserved_words` | `test result: ok. 2 passed` |

## Round 2: the review's defects

| Requirement | Command | Result |
| --- | --- | --- |
| 1. A case whose name is a builtin is refused | `./target/debug/yev run tests/conformance/cases/builtin_case_collision.yev` | exit 1, `error[YEV3043]: `print` is a builtin, so it cannot also name a function, a type or a case` at 3:5 |
| 1. A struct whose name is a builtin is refused | `./target/debug/yev run tests/conformance/cases/builtin_struct_collision.yev` | exit 1, `error[YEV3043]: `len` is a builtin, so it cannot also name a function, a type or a case` at 2:8 |
| 1. A function whose name is a builtin is refused | `./target/debug/yev run tests/conformance/cases/builtin_function_collision.yev` | exit 1, `error[YEV3043]: `range` is a builtin, so it cannot also name a function, a type or a case` at 2:4 |
| 1. The rule is stated in the specification | `grep -n "A builtin's name is taken" docs/spec/09-object-model.md` | `docs/spec/09-object-model.md:33` |
| 2. A field-less case two enums share is settled by the annotation, the parameter, the result and the list's element type | `./target/debug/yev run tests/conformance/cases/field_less_case_annotation.yev` | exit 0, prints `1`, `1`, `1`, `1` |
| 3. A function whose body ends in a `loop` returns | `./target/debug/yev run tests/conformance/cases/function_ending_in_loop.yev` | exit 0, prints `1` |
| 4. A match whose arms cover every case leaves the function with a guarded arm present | `./target/debug/yev run tests/conformance/cases/match_last_arm_guarded.yev` | exit 0, `warning[YEV3047]: case `On` is matched twice in this `match`; only a guard tells the two arms apart`, then prints `1`, `2`, `3` |
| 5. The roadmap says a diagnostic needs a conformance case or a test | `grep -n "conformance case or a test" ROADMAP.md` | `ROADMAP.md:220` |
| 6. A field given twice in a construction is reported as the duplicate | `./target/debug/yev run tests/conformance/cases/struct_field_given_twice.yev` | exit 1, `error[YEV3048]: `Point` is given the field `x` more than once` at 7:25 |
| 7. Part 10 §10.2 names the pair that warns | `grep -n "The pair that is a duplicate pattern" docs/spec/10-control-flow-and-patterns.md` | `docs/spec/10-control-flow-and-patterns.md:28` |
| 8. `YEV3043` is assigned, and the remaining hole is documented | `grep -rn "YEV3043" compiler/src/ docs/diagnostics.md`; `grep -n "YEV3018" docs/diagnostics.md` | `compiler/src/resolver.rs:81` and `docs/diagnostics.md:147`; `docs/diagnostics.md:183` |
| The checks still pass after the round | `bash tools/check.sh` | `All checks passed.` |
| The examples still run | `bash tools/run-examples.sh` | `6 examples passed.` |
