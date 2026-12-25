# Phase 4: anonymous functions

| Requirement | Command | Result |
| --- | --- | --- |
| §8.5: an anonymous function is a value of the function type of its signature | `./target/debug/yev run tests/conformance/cases/a_closure_is_a_function_value.yev` | exit 0, `12` |
| §8.5: a name read from outside is captured as a copy taken where it is written | `./target/debug/yev run tests/conformance/cases/a_closure_captures_a_copy.yev` | exit 0, `3` then `11` |
| §8.5: a body that can reach its end without a `return` is refused (`YEV3024`) | `./target/debug/yev run /tmp/pass5/c2.yev` | exit 1, `error[YEV3024]: `an anonymous function` declares `-> Int64` but can reach its end without a `return`` |
| §8.5: a parameter declared twice is refused (`YEV3089`) | `./target/debug/yev run /tmp/pass5/c3.yev` | exit 1, `error[YEV3089]: `x` is declared twice as a parameter of one function` |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
