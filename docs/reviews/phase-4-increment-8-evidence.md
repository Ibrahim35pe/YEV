# Phase 4, increment 8: the copy of a range

Scope of this file: part 07 §7.2 for `subsequence`, the copy of a range of a sequence,
which is a copy and not a view. Each row names a requirement, the command that checks
it, and the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 224 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `224`; `152`; `73` |
| §7.2: `subsequence` copies the values from one position up to another | `./target/debug/yev run tests/conformance/cases/subsequence_copies_a_range.yev` | exit 0, prints `20`, `30` for `subsequence([10, 20, 30, 40], 1, 3)` |
| §7.2: an empty range is not an error and answers an empty list | `./target/debug/yev run tests/conformance/cases/subsequence_copies_a_range.yev` | exit 0, prints `0` for `len(subsequence(items, 2, 2))` |
| §7.2: the whole sequence copies to a list of the same length | `./target/debug/yev run tests/conformance/cases/subsequence_copies_a_range.yev` | exit 0, prints `4` for `len(subsequence(items, 0, 4))` |
| §7.2: a range of an array copies too, into a list | `./target/debug/yev run tests/conformance/cases/subsequence_copies_a_range.yev` | exit 0, prints `1`, `2` for `subsequence(fixed, 0, 2)` where `fixed` is `Array<Int64, 3>` |
| §7.2: the copy owns its values, so the sequence it came from is unchanged | `./target/debug/yev run tests/conformance/cases/subsequence_copies_a_range.yev` | exit 0, prints `4` for `len(items)` after three copies |
| §7.2: a range that ends past the sequence is refused | `./target/debug/yev run tests/conformance/cases/subsequence_out_of_range.yev` | exit 1, `error[YEV4032]: `subsequence` takes positions from 0 to 3, and this sequence has 2 values` at 3:15 |
| §7.2: a range that starts after it ends is refused | `./target/debug/yev run tests/conformance/cases/subsequence_backwards_range.yev` | exit 1, `error[YEV4032]: `subsequence` takes positions from 2 to 1, and this sequence has 2 values` at 3:15 |
| YEV3072: `subsequence` copies a range of a list, a vector or an array | `./target/debug/yev run tests/conformance/cases/subsequence_of_a_non_sequence.yev` | exit 1, `error[YEV3072]: `subsequence` copies a range of a `List`, a `Vector` or an `Array`, and `Int64` is not one` at 2:7 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| Every documented code is still raised, or marked retired | `cargo test --test diagnostics_doc every_documented_code_still_exists` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| The reserved-word list matches part 06 §6.2 | `cargo test --test reserved_words` | `test result: ok. 2 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
