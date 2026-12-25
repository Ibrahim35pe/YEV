# Phase 4: `where` on dictionaries

| Requirement | Command | Result |
| --- | --- | --- |
| §7.4 YEV-TYPE-18: a clause grants the trait's methods on a `T` | `./target/debug/yev run tests/conformance/cases/a_where_clause_grants_the_trait_method.yev` | exit 0, `an Int64` |
| §7.4 YEV-TYPE-18: a `T` with no clause has no methods (`YEV3064`) | `./target/debug/yev run tests/conformance/cases/a_type_parameter_without_a_clause_has_no_method.yev` | exit 1, `error[YEV3064]: `T` has no method `show`` at 7:18 |
| §7.4 YEV-TYPE-18: a clause grants nothing else | `./target/debug/yev run tests/conformance/cases/a_where_clause_does_not_grant_arithmetic.yev` | exit 1, `error[YEV3020]: `+` cannot be applied to `T` and `Int64`` at 6:11 |
| §7.4 YEV-TYPE-18: the call site discharges the clause (`YEV3080`) | `./target/debug/yev run tests/conformance/cases/a_where_clause_no_type_satisfies_is_refused.yev` | exit 1, `error[YEV3080]: `String` does not satisfy `Show`, and `render` needs it for `T`` at 12:7 |
| §7.4 YEV-TYPE-18: a nested generic call propagates the dictionary | `./target/debug/yev run tests/conformance/cases/a_generic_function_passes_its_clause_on.yev` | exit 0, `an Int64` |
| §7.4 YEV-TYPE-18: two types through one generic function | `./target/debug/yev run tests/conformance/cases/two_types_through_one_generic_function.yev` | exit 0, `an Int64` and `a String` |
| §7.4 YEV-TYPE-18: declaration order decides nothing | `./target/debug/yev run tests/conformance/cases/an_implementation_written_after_the_call_site_counts.yev` | exit 0, `an Int64` |
| §7.4 YEV-TYPE-18: a clause names a declared parameter (`YEV3081`) | `./target/debug/yev run tests/conformance/cases/a_where_clause_on_an_undeclared_parameter_is_refused.yev` | exit 1, `error[YEV3081]: `U` is not a type parameter of `render`, so `where` cannot constrain it` at 5:40 |
| §7.4 YEV-TYPE-18: a clause names a trait (`YEV3082`) | `./target/debug/yev run tests/conformance/cases/a_where_clause_names_a_trait.yev` | exit 1, `error[YEV3082]: `Nope` is not a trait the file declares, and a `where` clause names one` at 2:43 |
| §7.4 YEV-TYPE-18: one clause per parameter (`YEV3083`) | `./target/debug/yev run tests/conformance/cases/a_parameter_has_one_where_clause.yev` | exit 1, `error[YEV3083]: `T` already has a `where` clause, and a parameter is constrained by one trait` at 8:49 |
| §7.4 YEV-TYPE-18: a method is dispatched per type, not per spelling | `./target/debug/yev run tests/conformance/cases/an_extension_on_a_builtin_alias_is_the_builtin_type.yev` | exit 0, `an Int` |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
