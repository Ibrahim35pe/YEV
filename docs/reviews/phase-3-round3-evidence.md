# Phase 3, round 3: constructions checked against their context, and builtin type names

| Requirement | Command | Result |
| --- | --- | --- |
| A construction in a declaration has the declared type | `./target/debug/yev run tests/conformance/cases/construction_type_mismatch.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 11:12 |
| A construction passed as an argument has the parameter's type | `./target/debug/yev run tests/conformance/cases/construction_as_argument.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 14:12 |
| A construction returned from a function has the result's type | `./target/debug/yev run tests/conformance/cases/construction_as_return.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 11:12 |
| A construction assigned to a variable has the variable's type | `./target/debug/yev run tests/conformance/cases/construction_in_assignment.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 11:5 |
| A construction in a list has the list's element type | `./target/debug/yev run tests/conformance/cases/construction_in_a_list.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 10:23 |
| A construction compared with `==` has the other side's type | `./target/debug/yev run tests/conformance/cases/construction_in_equality.yev` | exit 1, `error[YEV3016]: expected `A`, found `B`` at 10:15 |
| Legitimate constructions still compile: inferred, nested, in a list, and an enum case chosen by the expected type | `./target/debug/yev run tests/conformance/cases/legitimate_constructions.yev` | exit 0, prints `1`, `2`, `4`, `2`, `2`, `3`, `4` |
| A builtin type name cannot name a declared type | `./target/debug/yev run tests/conformance/cases/builtin_type_name_collision.yev` | exit 1, `error[YEV3043]: `String` is a builtin, so it cannot also name a function, a type or a case` at 2:8 |
| The scope of `YEV3043` is stated: builtin functions and builtin type names | `grep -n "the builtin type names" docs/spec/09-object-model.md` | `docs/spec/09-object-model.md:39` |
| The suite as CI runs it | `cargo test` | 148 passed, 0 failed across the 11 test binaries |
| The whole check script | `bash tools/check.sh` | `All checks passed.` |
| The examples run | `bash tools/run-examples.sh` | `6 examples passed.` |
| The suite holds 170 programs, each with one expectation | `ls tests/conformance/cases/*.yev \| wc -l`; `ls tests/conformance/cases/*.err \| wc -l`; `ls tests/conformance/cases/*.out \| wc -l` | `170`; `112`; `59` |
