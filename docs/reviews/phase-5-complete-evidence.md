# Phase 5 complete: memory and ownership

| Requirement | Command | Result |
| --- | --- | --- |
| The workspace builds with no warnings | `cargo build --all-targets` | `Finished \`dev\` profile` with no `warning:` lines |
| The lints are clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no output |
| Every test passes | `cargo test` | `test result: ok` for every target: 108 lib, 10 cli, 10 types_and_patterns, 7 conformance_map, 7 diagnostics_doc, 6 conformance_map cases, 4 resources, 3 examples, 2 conformance, 2 reserved_words, 1 bound_table, 1 hints, 1 unsafe_justification |
| Every example runs | `bash tools/run-examples.sh` | `6 examples passed.` |
| YEV-MEM-05: a scope releases what it opened | `cargo test --test resources` | `4 passed`, including `a_scope_that_ends_releases_what_it_opened`, `the_release_flushes_what_the_scope_wrote`, `a_file_opened_at_the_top_level_is_released_when_the_program_ends`, `a_handle_moved_into_an_inner_scope_is_released_there` |
| YEV-MEM-02: a moved name cannot be used | `cargo test --test conformance -- a_moved_handle_cannot_be_used` | `1 passed` |
| YEV-MEM-02: a move into a loop body is refused | `cargo test --test conformance -- a_handle_is_not_moved_into` | `3 passed` |
| YEV-MEM-03: an exclusive borrow is not taken beside another | `cargo test --test conformance -- an_exclusive_borrow` | `2 passed` |
| YEV-MEM-04: a borrow that would outlive its call is refused | `cargo test --test conformance -- a_borrow_is_not_bound_to_a_name` | `1 passed` |
| YEV-MEM-09: every `unsafe` carries a justification | `cargo test --test unsafe_justification` | `2 passed` |
| The conformance suite is green | `cargo test --test conformance` | `test result: ok. 2 passed`, 310 programs |
