# Phase 4: the builtin `Iterable<T>` implementations

| Requirement | Command | Result |
| --- | --- | --- |
| §10.3: the collection types answer `items` | `./target/debug/yev run tests/conformance/cases/a_collection_answers_the_iterable_protocol.yev` | exit 0, `1`, `2`, `3`, `4` |
| §10.3: a collection satisfies `Iterable<T>` for its own element type | `./target/debug/yev run tests/conformance/cases/a_collection_satisfies_an_iterable_clause.yev` | exit 0, `6`, `9`, `13` |
| §10.3: a declared type is walked through its own `items` | `./target/debug/yev run tests/conformance/cases/a_declared_type_is_walked_through_its_items.yev` | exit 0, `7` |
| §10.3: a `for` over a parameter with no clause is refused (`YEV3087`) | `./target/debug/yev run tests/conformance/cases/a_parameter_without_the_iterable_clause_is_not_walkable.yev` | exit 1, `error[YEV3087]: `C` has no `where` clause granting `Iterable<T>`, so a `for` loop cannot walk it` at 8:15 |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
