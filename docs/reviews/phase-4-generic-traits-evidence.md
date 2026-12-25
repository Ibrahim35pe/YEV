# Phase 4: generic traits, and the protocol they carry

| Requirement | Command | Result |
| --- | --- | --- |
| Part 10 §10.3: `Iterable<T>` is a trait with a type parameter, implemented for one element type, and a clause names that argument | `./target/debug/yev run tests/conformance/cases/a_generic_trait_is_implemented_for_one_element_type.yev` | exit 0, `7` |
| §10.3: a clause names the trait's arguments (`YEV3086`) | `./target/debug/yev run tests/conformance/cases/a_clause_names_the_traits_argument.yev` | exit 1, `error[YEV3086]: `Iterable` takes 1 type argument and this clause gives 0` at 6:37 |
| §10.3: an implementation writes the element type the trait declares (`YEV3066`) | `./target/debug/yev run tests/conformance/cases/an_implementation_of_a_generic_trait_writes_the_element_type.yev` | exit 1, `error[YEV3066]: `Iterable` declares `items` with one signature, and this implementation writes another` at 8:8 |
| §10.3: `Iterable<String>` does not satisfy `Iterable<Int64>` (`YEV3080`) | `./target/debug/yev run tests/conformance/cases/a_clause_for_another_element_type_is_refused.yev` | exit 1, `error[YEV3080]: `Words` does not satisfy `Iterable<Int64>`, and `total` needs it for `C`` at 13:7 |
| §10.3: a map is walked over its keys | `./target/debug/yev run tests/conformance/cases/a_map_is_walked_over_its_keys.yev` | exit 0, `a` then `b` |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
