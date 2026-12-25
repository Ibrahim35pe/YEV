# Phase 4, increment 1: the equality rules and tuples

Scope of this file: part 07 §7.2 for `Tuple`, §7.9 as a new normative section, and
the part-07 rules YEV-TYPE-13, YEV-TYPE-14 and YEV-TYPE-15. Each row names a
requirement, the command that checks it, and the result of that command on this
commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries: 108 unit tests, 0 in the binary, 1 `bound_table`, 10 `cli`, 2 `conformance`, 5 `conformance_map`, 6 `diagnostics_doc`, 3 `examples`, 2 `reserved_words`, 10 `types_and_patterns`, 1 doc-test |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 162 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `162`; `105`; `58` |
| §7.2: a tuple is built, annotated, read by position, nested, passed and returned | `./target/debug/yev run tests/conformance/cases/tuple_literal_and_elements.yev` | exit 0, prints `1`, `two`, `7`, `seven`, `2`, `5`, `4` |
| §7.2: a position the tuple does not have is refused | `./target/debug/yev run tests/conformance/cases/tuple_position_out_of_range.yev` | exit 1, `error[YEV3049]: ```(Int64, Int64)``` has 2 values, and this reads position 2` at 3:12 |
| §7.2: a tuple annotation gives each element its type | `./target/debug/yev run tests/conformance/cases/tuple_type_mismatch.yev` | exit 1, `error[YEV3016]: expected ```String```, found ```Int64`` at 2:33 |
| §7.2: `print` still writes a number, a `Bool` or a `String` | `./target/debug/yev run tests/conformance/cases/print_a_tuple.yev` | exit 1, `error[YEV3023]: ```print``` cannot write a value of type ```(Int64, Int64)```: a program prints a number, a ```Bool``` or a ```String`` at 3:7 |
| The interpreter refuses a tuple position without the checker | `cargo test --test types_and_patterns a_tuple_position_that_does_not_exist_is_refused_at_run_time` | `test result: ok. 1 passed` |
| YEV-TYPE-13: equality is structural over tuples, structs, enums and lists | `./target/debug/yev run tests/conformance/cases/structural_equality.yev` | exit 0, prints `true`, `false`, `true`, `false`, `true`, `false`, `true`, `false` |
| YEV-TYPE-13: equality across two types is refused, never answered `false` | `./target/debug/yev run tests/conformance/cases/equality_across_types.yev` | exit 1, `error[YEV3016]: expected `Int64`, found `String`` at 2:12 |
| YEV-TYPE-14: numbers of one type are ordered | `./target/debug/yev run tests/conformance/cases/number_ordering.yev` | exit 0, prints `true`, `false`, `true`, `true`, `false`, `true` |
| YEV-TYPE-14: text has equality and no ordering | `./target/debug/yev run tests/conformance/cases/string_ordering.yev` | exit 1, `error[YEV3020]: ```<``` cannot be applied to ```String``` and ```String`` |
| §7.9 states equality, ordering and hashing for every type the language has | `grep -n "YEV-TYPE-1[345]" docs/spec/07-types-and-values.md` | three lines, each naming one rule |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
| Every case the map names exists on the side it is named | `cargo test --test conformance_map every_named_case_exists_on_the_side_it_is_named` | `test result: ok. 1 passed` |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
