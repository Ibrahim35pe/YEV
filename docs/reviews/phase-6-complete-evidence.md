# Phase 6 complete: errors and contracts

Each row names what part 12 §12.8 requires, the command that checks it, and what the
command printed.

| Requirement | Command | Result |
| --- | --- | --- |
| The workspace builds with no warnings | `cargo build --all-targets` | `Finished \`dev\` profile`, no `warning:` line |
| The lints are clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no output |
| Every test target passes | `cargo test` | 108 lib, 10 cli, 10 types_and_patterns, 7 conformance_map, 6 diagnostics_doc, 4 resources, 3 examples, 2 conformance, 2 reserved_words, 2 unsafe_justification, 1 bound_table, 1 hints, 1 doc test |
| Every example runs | `bash tools/run-examples.sh` | `6 examples passed.` |
| A panic reports the position and the calls that led there | `cargo test --test conformance` with `a_panic_reports_the_calls_that_led_to_it.err` | `test result: ok. 2 passed`, the case among the programs the suite ran |
| An assertion stops the run, and one that holds does not | `cargo test --test conformance` with `an_assertion_stops_the_run.err`, `an_assertion_that_holds_does_nothing.out` | `test result: ok. 2 passed` |
| A call that ends the run leaves the function | `cargo test --test conformance` with `a_panicking_arm_leaves_the_function.out`, `a_block_that_returns_leaves_the_function.out` | `test result: ok. 2 passed` |
| `?` propagates a `Result`'s error and needs one | `cargo test --test conformance` with `a_result_is_propagated_with_the_question_mark.out`, `a_question_mark_needs_a_result.err`, `a_question_mark_needs_a_result_returning_function.err`, `a_question_mark_needs_the_same_error_type.err` | `test result: ok. 2 passed` |
| `requires` is checked when the function is called | `cargo test --test conformance` with `a_precondition_is_checked_when_the_function_is_called.err` | `test result: ok. 2 passed` |
| `ensures` is checked when it returns, with `result` | `cargo test --test conformance` with `a_postcondition_is_checked_when_it_returns.err`, `a_contract_that_holds_lets_the_call_run.out` | `test result: ok. 2 passed` |
| The conformance suite is green | `cargo test --test conformance` | `test result: ok. 2 passed; 0 failed` |
