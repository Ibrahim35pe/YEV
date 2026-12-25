# Phase 4: overloading

| Requirement | Command | Result |
| --- | --- | --- |
| §8.4: a name may hold more than one declaration when they take different numbers of arguments, and the call chooses by arity | `./target/debug/yev run tests/conformance/cases/an_overload_set_is_told_apart_by_arity.yev` | exit 0, `9` then `12` |
| §8.4: an ambiguous set is refused where the second declaration is written (`YEV3090`) | `./target/debug/yev run tests/conformance/cases/an_ambiguous_overload_set_is_refused.yev` | exit 1, `error[YEV3090]: `twice` is declared more than once taking 1 argument, and the set has no one answer` at 4:4 |
| §8.4: an overloaded name is not a value (`YEV3091`) | `./target/debug/yev run tests/conformance/cases/an_overloaded_name_is_not_a_value.yev` | exit 1, `error[YEV3091]: `twice` is declared more than once, so it is not a value: a value has one type, and the name alone does not say which declaration` at 4:9 |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
