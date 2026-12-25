# Phase 5 complete: memory and ownership

Each row names what part 11 §11.5 requires, the command that checks it, and what the
command printed.

| Requirement | Command | Result |
| --- | --- | --- |
| The workspace builds with no warnings | `cargo build --all-targets` | `Finished \`dev\` profile`, no `warning:` line |
| The lints are clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no output |
| Every test target passes | `cargo test` | 108 lib, 10 cli, 10 types_and_patterns, 7 conformance_map, 6 diagnostics_doc, 4 resources, 3 examples, 2 conformance, 2 reserved_words, 2 unsafe_justification, 1 bound_table, 1 hints, 1 doc test: 157 passed, 0 failed |
| Every example runs | `bash tools/run-examples.sh` | `6 examples passed.` |
| YEV-MEM-05: a scope releases what it opened, and the release flushes | `cargo test --test resources` | `4 passed`, the four tests named in `compiler/tests/resources.rs` |
| YEV-MEM-02: a moved name cannot be used | `cargo test --test conformance` with `tests/conformance/cases/a_moved_handle_cannot_be_used.err` in the tree | `test result: ok. 2 passed`, the case among the programs the suite ran |
| YEV-MEM-02: a move into a loop body is refused | `cargo test --test conformance` with `a_handle_is_not_moved_into_a_while_body.err`, `..._a_for_body.err`, `..._a_loop_body.err` | `test result: ok. 2 passed`, the three cases among the programs the suite ran |
| YEV-MEM-03: an exclusive borrow is not taken beside another borrow of the same handle | `cargo test --test conformance` with `an_exclusive_borrow_is_not_taken_beside_another.err` | `test result: ok. 2 passed` |
| YEV-MEM-03: shared borrows beside each other, and an exclusive borrow of another handle, are allowed | `cargo test --test conformance` with `two_shared_borrows_are_allowed.out` and `an_exclusive_borrow_beside_a_shared_one_of_another_handle.out` | `test result: ok. 2 passed` |
| YEV-MEM-04: a borrow that would outlive its call is refused | `cargo test --test conformance` with `a_borrow_is_not_bound_to_a_name.err` and `a_borrow_of_a_borrow_is_refused.err` | `test result: ok. 2 passed` |
| YEV-MEM-09: every `unsafe` construct carries a justification | `cargo test --test unsafe_justification` | `2 passed` |
| The conformance suite is green | `cargo test --test conformance` | `test result: ok. 2 passed; 0 failed`, 314 programs |
