# Phase 4, increment 9: generic functions

Scope of this file: part 07 §7.4 for `fn name<T>(...)`, the inference a call performs,
and the rigid check of a generic body. Each row names a requirement, the command that
checks it, and the result of that command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 229 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `229`; `155`; `75` |
| YEV-TYPE-16: a type parameter stands for one type at a time | `./target/debug/yev run tests/conformance/cases/generic_identity.yev` | exit 0, prints `5` and `a` |
| YEV-TYPE-17: a call infers its type arguments from its arguments | `./target/debug/yev run tests/conformance/cases/generic_identity.yev` | exit 0, prints `5` for `identity(5)` and `a` for `identity("a")` |
| YEV-TYPE-17: a parameter inside a composite type is inferred from that composite | `./target/debug/yev run tests/conformance/cases/generic_first.yev` | exit 0, prints `7` for `first([7, 8]) ?? 0` |
| YEV-TYPE-19: a generic body may do only what holds for every type the parameter may stand for | `./target/debug/yev run tests/conformance/cases/generic_body_is_rigid.yev` | exit 1, `error[YEV3020]: `+` cannot be applied to `T` and `Int64`` at 3:12 |
| YEV-TYPE-17: two arguments that settle one parameter on two types are refused | `./target/debug/yev run tests/conformance/cases/generic_arguments_disagree.yev` | exit 1, `error[YEV3074]: `T` in `same` is `Int64` in one argument and `String` in another` at 5:15 |
| YEV-TYPE-17: a parameter no argument can settle is refused where it is declared | `./target/debug/yev run tests/conformance/cases/generic_parameter_in_no_parameter.yev` | exit 1, `error[YEV3073]: `T` appears in no parameter of `nowhere`, so a call has nothing to infer it from` at 2:12 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| Every documented code is still raised, or marked retired | `cargo test --test diagnostics_doc every_documented_code_still_exists` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| The reserved-word list matches part 06 §6.2 | `cargo test --test reserved_words` | `test result: ok. 2 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
