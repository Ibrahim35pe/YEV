# Phase 4 complete

| Requirement | Command | Exact result |
| --- | --- | --- |
| Acceptance: a generic function with a constraint compiles | `./target/debug/yev run tests/conformance/cases/a_collection_satisfies_an_iterable_clause.yev` | exit 0, `6`, `9`, `13` |
| Acceptance: and rejects a type that does not satisfy it, with the constraint named | `./target/debug/yev run tests/conformance/cases/a_clause_for_another_element_type_is_refused.yev` | exit 1, `error[YEV3080]: `Words` does not satisfy `Iterable<Int64>`, and `total` needs it for `C`` at 13:7 |
| Acceptance: an ambiguous overload set is rejected | `./target/debug/yev run tests/conformance/cases/an_ambiguous_overload_set_is_refused.yev` | exit 1, `error[YEV3090]: `twice` is declared more than once taking 1 argument, and the set has no one answer` at 4:4 |
| Acceptance: a program with a hint and the same program without it produce identical output | `cargo test --test hints` | 1 passed, 0 failed |
| Acceptance: a closure captures a value under the ownership rule and the test proves the rule is enforced | `./target/debug/yev run tests/conformance/cases/a_closure_captures_a_copy.yev` | exit 0, `3` then `11` |
| §7.4 YEV-TYPE-18: a call whose `where` clause no type satisfies names the type, the trait, the function and the parameter | `./target/debug/yev run tests/conformance/cases/a_where_clause_no_type_satisfies_is_refused.yev` | exit 1, `error[YEV3080]: `String` does not satisfy `Show`, and `render` needs it for `T`` at 12:7 |
| §10.3: `Iterable<T>` is a trait with a type parameter, implemented for one element type | `./target/debug/yev run tests/conformance/cases/a_generic_trait_is_implemented_for_one_element_type.yev` | exit 0, `7` |
| §10.3: the collections implement it and `for` walks through it | `./target/debug/yev run tests/conformance/cases/a_declared_type_is_walked_through_its_items.yev` | exit 0, `7` |
| §7.2: `push` answers a new list and changes neither | `./target/debug/yev run tests/conformance/cases/push_answers_a_new_list.yev` | exit 0, `2`, `3`, `2` |
| §10.4: a chain is eager and `map` is written in the language | `./target/debug/yev run tests/conformance/cases/a_map_written_in_yev_runs_once_per_element.yev` | exit 0, `1`, `2`, `3`, `3` |
| §10.1: `guard` leaves the function when it fails | `./target/debug/yev run tests/conformance/cases/a_guard_leaves_the_function_when_it_fails.yev` | exit 0, `4` then `0` |
| §10.1: `defer` runs when the scope exits, last written first | `./target/debug/yev run tests/conformance/cases/defer_runs_when_the_scope_exits.yev` | exit 0, `body`, `first`, `second`, `1` |
| §8.4: an overload set is told apart by arity | `./target/debug/yev run tests/conformance/cases/an_overload_set_is_told_apart_by_arity.yev` | exit 0, `9` then `12` |
| Pass finding: a guard narrows at run time | `./target/debug/yev run tests/conformance/cases/a_guard_narrows_what_it_settled.yev` | exit 0, `7` then `0` |
| Pass finding: a `while` is a loop | `./target/debug/yev run tests/conformance/cases/break_and_continue_are_at_home_in_a_while.yev` | exit 0, `8` |
| The whole suite | `cargo test` | 149 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
| The conformance suite | `ls tests/conformance/cases/*.yev \| wc -l` | 273 |
