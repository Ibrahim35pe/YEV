# Phase 4: the optimisation hints

| Requirement | Command | Result |
| --- | --- | --- |
| §8.4: a hint written before a `fn` is accepted and the program means the same | `./target/debug/yev run tests/conformance/cases/a_hint_does_not_change_what_a_program_does.yev` | exit 0, `8` then `3` |
| §8.4: the same program without the hints prints the same | `./target/debug/yev run /tmp/pass7/h.yev` | exit 0, `8` then `3` |
| §8.4: each hint leaves the output alone, held by a test | `cargo test --test hints` | 1 passed, 0 failed |
| The whole suite | `cargo test` | 149 passed, 0 failed |
| Lints | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Formatting | `cargo fmt --all -- --check` | exit 0 |
| Examples | `bash tools/run-examples.sh` | `6 examples passed.` |
