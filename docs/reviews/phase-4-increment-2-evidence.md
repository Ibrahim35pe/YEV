# Phase 4, increment 2: `Array<T, N>`, `Vector<T>` and position reads

Scope of this file: part 07 §7.2 for `Array<T, N>`, `Vector<T>` and `value[i]`, and
part 09 §9.1 for the scope of `YEV3043`. Each row names a requirement, the command
that checks it, and the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 179 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `179`; `118`; `62` |
| §7.2: an `Array<T, N>` is built from its context, counted, walked, read and compared | `./target/debug/yev run tests/conformance/cases/array_literal_and_len.yev` | exit 0, prints `3`, `10`, `30`, `10`, `20`, `30`, `true` |
| §7.2: `Vector<T>` and `List<T>` are one type with two spellings | `./target/debug/yev run tests/conformance/cases/vector_is_a_list.yev` | exit 0, prints `2`, `5` |
| §7.2: a list is read by position, with a computed position | `./target/debug/yev run tests/conformance/cases/list_index.yev` | exit 0, prints `2`, `3` |
| §7.2: a position past an array's length is refused when the program is compiled | `./target/debug/yev run tests/conformance/cases/array_position_out_of_range.yev` | exit 1, `error[YEV3049]: ```Array<Int64, 2>``` has 2 values, and this reads position 2` at 3:13 |
| §7.2: an array literal gives exactly the array's length | `./target/debug/yev run tests/conformance/cases/array_length_mismatch.yev` | exit 1, `error[YEV3051]: this array holds 3 values, and this gives 2` at 2:30 |
| §7.2: `Array` names its length | `./target/debug/yev run tests/conformance/cases/array_needs_a_length.yev` | exit 1, `error[YEV3052]: ```Array``` needs a length: write ```Array<T, N>``` with a whole number of values` at 2:12 |
| §7.2: an array holds at least one value | `./target/debug/yev run tests/conformance/cases/array_length_zero.yev` | exit 1, `error[YEV2005]: expected a length of at least one for ```Array<T, N>```, found integer ```0`` at 2:25 |
| §7.2: only a list, a vector or an array is read by position | `./target/debug/yev run tests/conformance/cases/index_of_a_number.yev` | exit 1, `error[YEV3053]: ```Int64``` cannot be read by position` at 3:14 |
| §7.2: a computed position past the end is refused when the program runs | `./target/debug/yev run tests/conformance/cases/list_position_out_of_range.yev` | exit 1, `error[YEV4026]: this list has 2 values, and this reads position 5` at 4:7 |
| §7.2: a `for` loop walks an array | `./target/debug/yev run tests/conformance/cases/array_literal_and_len.yev` | exit 0, prints `10`, `20`, `30` from the loop |
| `len` counts an array's values | `./target/debug/yev run tests/conformance/cases/array_literal_and_len.yev` | exit 0, prints `3` first |
| §9.1: a builtin type name cannot name a function, a type or a case | `./target/debug/yev run tests/conformance/cases/builtin_type_name_collision.yev` | exit 1, `error[YEV3043]` at 2:8 |
| §9.1 states the scope of `YEV3043` for both sets of names, functions included | `grep -n "which a function, a type or" docs/spec/09-object-model.md` | `docs/spec/09-object-model.md:40` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
