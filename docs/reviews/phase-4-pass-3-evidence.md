# Phase 4: the pass, round three

| Requirement | Command | Result |
| --- | --- | --- |
| §7.4 YEV-TYPE-18: a call in a loop passes its dictionary each time round | `./target/debug/yev run tests/conformance/cases/a_clause_is_discharged_on_every_call_in_a_loop.yev` | exit 0, `an Int64` three times |
| §7.4 YEV-TYPE-18: two parameters, two clauses | `./target/debug/yev run tests/conformance/cases/two_parameters_with_two_clauses.yev` | exit 0, `nhi` |
| §7.4 YEV-TYPE-18: a recursive call re-passes the dictionary | `./target/debug/yev run /tmp/pass3/q2.yev` | exit 0, `n` |
| §7.4 YEV-TYPE-18: a clause that grants a method returning `Self` | `./target/debug/yev run /tmp/pass3/p4.yev` | exit 0, `n` |
| §7.4 YEV-TYPE-18: a clause the body never uses | `./target/debug/yev run /tmp/pass3/p1.yev` | exit 0, `no call` |
| §7.4 YEV-TYPE-17: a generic function with a clause is not a value | `./target/debug/yev run /tmp/pass3/p6.yev` | exit 1, `error[YEV3079]: `render` has a type parameter, so it is not a value: its type comes from a call, and a value has one type` at 4:9 |
| §7.4 YEV-TYPE-16: a type parameter cannot name a type the language has | `./target/debug/yev run tests/conformance/cases/a_type_parameter_cannot_be_a_type_the_language_has.yev` | exit 1, `error[YEV3084]: `Int64` is a type the language already has, so it cannot name a type parameter` at 6:11 |
| §7.4 YEV-TYPE-16: a type parameter is declared once | `./target/debug/yev run tests/conformance/cases/a_type_parameter_is_declared_once.yev` | exit 1, `error[YEV3085]: `T` is declared twice as a type parameter of `pick`, and one name binds one type` at 2:12 |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
