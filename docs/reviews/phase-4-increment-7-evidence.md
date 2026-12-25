# Phase 4, increment 7: `trait` with explicit implementations

Scope of this file: part 09 §9.1 YEV-OBJ-09, YEV-OBJ-10 and YEV-OBJ-13 for a trait, the
`extension Type: Trait` that implements it, and the resolution of a call to a trait's
method. Each row names a requirement, the command that checks it, and the result of that
command on this commit.

| Requirement | Command | Result |
| --- | --- | --- |
| `cargo fmt --check` reports no change | `cargo fmt --all -- --check` | exit 0, no output |
| `cargo clippy --all-targets -- -D warnings` is clean | `cargo clippy --all-targets -- -D warnings` | exit 0, no warnings |
| `cargo test` passes | `cargo test` | 148 passed, 0 failed, across 11 test binaries |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The suite holds 220 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `220`; `149`; `72` |
| YEV-OBJ-09: a trait declares method signatures, with `Self` for the implementing type | `./target/debug/yev run tests/conformance/cases/trait_method_call.yev` | exit 0, prints `point` and `a point` |
| YEV-OBJ-10: a type implements a trait's methods, and a call on the value reaches them | `./target/debug/yev run tests/conformance/cases/trait_method_call.yev` | exit 0, prints `point` for `p.show()` |
| YEV-OBJ-12: a method the type declares itself wins over a trait's method of the same name | `./target/debug/yev run tests/conformance/cases/inherent_method_wins_over_a_trait_method.yev` | exit 0, prints `own` |
| YEV-OBJ-10: an implementation gives every method the trait declares | `./target/debug/yev run tests/conformance/cases/trait_method_missing.yev` | exit 1, `error[YEV3065]: `Show` declares `label`, and `P` does not implement it` at 9:14 |
| YEV-OBJ-10: the signature is the trait's, with `Self` standing for the type | `./target/debug/yev run tests/conformance/cases/trait_method_wrong_signature.yev` | exit 1, `error[YEV3066]: `Show` declares `show` with one signature, and this implementation writes another` at 9:8 |
| YEV-OBJ-13: one type implements a trait once | `./target/debug/yev run tests/conformance/cases/duplicate_trait_implementation.yev` | exit 1, `error[YEV3067]: `P` already implements `Show`, and one type implements a trait once` at 12:14 |
| YEV-OBJ-10: an implementation adds nothing the trait does not declare | `./target/debug/yev run tests/conformance/cases/method_not_in_the_trait.yev` | exit 1, `error[YEV3068]: `Show` does not declare `extra`, so `P` cannot implement it` at 10:8 |
| YEV-OBJ-12: two traits that give a type one method name, with none of the type's own, is refused | `./target/debug/yev run tests/conformance/cases/two_traits_with_one_method_name.yev` | exit 1, `error[YEV3069]: `show` on `P` comes from Describe and Show, and the call has no one answer` at 13:14 |
| YEV-OBJ-10: an implementation names a trait the file declares | `./target/debug/yev run tests/conformance/cases/extension_of_an_unknown_trait.yev` | exit 1, `error[YEV3070]: `Nope` is not a trait the file declares, and `extension P: Nope` implements one` at 8:14 |
| YEV-OBJ-09: a trait is declared once | `./target/debug/yev run tests/conformance/cases/trait_declared_twice.yev` | exit 1, `error[YEV3071]: trait `Show` is declared more than once` at 6:7 |
| An `extension Type: Trait` names the trait it implements | `./target/debug/yev run tests/conformance/cases/an_extension_trait_form_names_the_trait.yev` | exit 1, `error[YEV2013]: an `extension Type: Trait` names the trait it implements` at 4:14 |
| Every code the compiler raises is documented | `cargo test --test diagnostics_doc every_code_the_compiler_raises_is_documented` | `test result: ok. 1 passed` |
| Every documented code is still raised, or marked retired | `cargo test --test diagnostics_doc every_documented_code_still_exists` | `test result: ok. 1 passed` |
| One condition carries one code and one message | `cargo test --test diagnostics_doc one_condition_gets_one_code` | `test result: ok. 1 passed` |
| A message carries one code, or a pair the document lists | `cargo test --test diagnostics_doc one_message_gets_one_code_except_the_listed_groups` | `test result: ok. 1 passed` |
| The reserved-word list matches part 06 §6.2, `trait` included | `cargo test --test reserved_words` | `test result: ok. 2 passed` |
| Every part-07 rule has a map row or a stated gap | `cargo test --test conformance_map the_map_names_every_rule_of_part_07` | `test result: ok. 1 passed` |
