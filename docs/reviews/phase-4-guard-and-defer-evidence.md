# Phase 4: `guard` and `defer`

| Requirement | Command | Result |
| --- | --- | --- |
| §10.1: `guard` runs its `else` when the condition does not hold, and the `else` leaves the function | `./target/debug/yev run tests/conformance/cases/a_guard_leaves_the_function_when_it_fails.yev` | exit 0, `4` then `0` |
| §10.1: a `guard` whose `else` falls through is refused (`YEV3092`) | `./target/debug/yev run tests/conformance/cases/a_guard_whose_else_falls_through_is_refused.yev` | exit 1, `error[YEV3092]: the `else` of a `guard` has to leave the function, with `return`, `break` or `continue`` at 4:9 |
| §10.1: `defer` runs when the enclosing scope exits, the last one written first | `./target/debug/yev run tests/conformance/cases/defer_runs_when_the_scope_exits.yev` | exit 0, `body`, `first`, `second`, `1` |
| The whole suite | `cargo test` | 148 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
