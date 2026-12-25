# Phase 4, increment 3: `Map<K, V>` and `Set<T>`

Scope of this file: part 07 §7.2 for `Map<K, V>` and `Set<T>` with `get`, `has`,
`keys` and `values`, and §7.9 for the key rule YEV-TYPE-15, which is now enforced.
Each row names a requirement, the command that checks it, and the result of that
command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 187 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `187`; `123`; `65` |
| §7.2: a map is built from pairs, counted, looked up, asked, and compared by content whatever order it was written in | `./target/debug/yev run tests/conformance/cases/map_literal_and_lookup.yev` | exit 0, prints `2`, `true`, `false`, `31`, `-1`, `2`, `2`, `true` |
| §7.2: a missing key is ordinary, so `get` answers a `?V` and `??` supplies the fallback | `./target/debug/yev run tests/conformance/cases/map_literal_and_lookup.yev` | exit 0, prints `-1` for `get(ages, "bob") ?? -1` |
| §7.2: a set keeps each distinct value once and a `for` loop walks it | `./target/debug/yev run tests/conformance/cases/set_literal_and_membership.yev` | exit 0, prints `2`, `true`, `false`, `a`, `b` |
| §7.2: `keys` and `values` read a map's two sides | `./target/debug/yev run tests/conformance/cases/map_literal_and_lookup.yev` | exit 0, prints `2` and `2` for the two lengths |
| YEV-TYPE-15: a whole number, text, a tuple and a struct are keys | `./target/debug/yev run tests/conformance/cases/map_key_types.yev` | exit 0, prints `2`, `true`, `pair` |
| YEV-TYPE-15: a float is refused as a key | `./target/debug/yev run tests/conformance/cases/float_cannot_be_a_key.yev` | exit 1, `error[YEV3054]: `Float64` cannot be a key: a key's equality has to hold for the value itself, and its value cannot change` at 2:15 |
| YEV-TYPE-15: a list is refused as a key | `./target/debug/yev run tests/conformance/cases/list_cannot_be_a_key.yev` | exit 1, `error[YEV3054]: `List<Int64>` cannot be a key: ...` at 2:15 |
| YEV-TYPE-15: the same rule holds for a set's element type | `./target/debug/yev run tests/conformance/cases/set_of_floats.yev` | exit 1, `error[YEV3054]: `Float64` cannot be a key: ...` at 2:16 |
| `get` takes a map | `./target/debug/yev run tests/conformance/cases/get_needs_a_map.yev` | exit 1, `error[YEV3055]: `get` needs a map, and `Int64` is not one` at 2:7 |
| `has` takes a map or a set | `./target/debug/yev run tests/conformance/cases/has_needs_a_container.yev` | exit 1, `error[YEV3055]: `has` needs a map or a set, and `List<Int64>` is not one` at 3:7 |
| The hash a container uses agrees with equality: a key written in a different order still finds its entry | `./target/debug/yev run tests/conformance/cases/map_literal_and_lookup.yev` | exit 0, prints `true` for `ages == same`, where `same` lists the entries in the other order |
| An array is a real array at run time, not a list the checker calls an array | `./target/debug/yev run tests/conformance/cases/array_literal_and_len.yev` | exit 0, prints `3`, `10`, `30`, `10`, `20`, `30`, `true` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
