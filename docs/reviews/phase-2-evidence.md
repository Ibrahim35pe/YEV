# Phase 2: the requirement, the command, the result

| Requirement | Command | Result |
| --- | --- | --- |
| A program is type-checked before it runs. | `cargo run -- run tests/conformance/cases/type_mismatch.yev` | `error[YEV3016]: expected `Int32`, found `String`` at 2:20. |
| A type error names the expected type and the type found. | `cargo run -- run tests/conformance/cases/add_text_and_number.yev` | `error[YEV3016]: expected `String`, found `Int64`` at 2:13. |
| A negative case for each diagnostic this phase adds. | `cargo test --test conformance` | `test result: ok. 2 passed`. 103 programs in `tests/conformance/cases/`. |
| Text is not a number, and no conversion is implicit. | `cargo run -- run tests/conformance/cases/text_is_not_a_number.yev` | `error[YEV3016]: expected `Int64`, found `String`` at 2:20. |
| A fixed width holds while the program runs. | `cargo run -- run tests/conformance/cases/int8_overflow.yev` | `error[YEV4017]: the value `128` is outside the range of `Int8`, which holds -128 to 127` at 3:7. |
| A declaration states a type, or takes it from the value. | `cargo run -- run tests/conformance/cases/typed_declarations.yev` | prints `7 8 0.5 yev!`. |
| A parameter and a result state their types. | `cargo run -- run tests/conformance/cases/function_types.yev` | prints `42`. |
| `?T` and `Option<T>`, with the fallback `??`. | `cargo run -- run tests/conformance/cases/optional_fallback.yev` | prints `3 0`. |
| `if (x != none)` narrows the optional to its inner type. | `cargo run -- run tests/conformance/cases/optional_narrowing.yev` | prints `5`. |
| `Result<T, E>` with `ok` and `err`. | `cargo run -- run tests/conformance/cases/result_construction.yev` | prints `3 0`. |
| An explicit conversion, and the fallible form. | `cargo run -- run tests/conformance/cases/numeric_conversion.yev` | prints `44 200`. |
| `let` binds once. | `cargo run -- run tests/conformance/cases/let_reassignment.yev` | `error[YEV3010]` at 3:1. |
| A parameter is bound once by the call. | `cargo run -- run tests/conformance/cases/parameter_is_bound_once.yev` | `error[YEV3011]` at 3:5. |
| There is no `null`: absence is `none`. | `cargo run -- run tests/conformance/cases/null_and_equality.yev` | prints `0`, `true`, `false`, `ab`. |
| Q-03 is recorded as closed. | `sed -n '/## Q-03/,/## Q-04/p' docs/spec/OPEN-QUESTIONS.md` | the section says YEV has no `null`, and names the cases that pin it. |
| The six examples run to their expected output. | `bash tools/run-examples.sh` | `6 examples passed.` |
| The bound table in part 06 §6.1 holds against the case files. | `cargo test --test bound_table` | `test result: ok. 1 passed`. |
| The requirement-to-case map of part 06 holds. | `cargo test --test conformance_map` | `test result: ok. 3 passed`. |
| Documented diagnostic codes, checked against the compiler. | `cargo test --test diagnostics_doc` | `test result: ok. 6 passed`. |
| Formatting. | `cargo fmt --all --check` | exit 0. |
| Linting. | `cargo clippy --all-targets -- -D warnings` | exit 0. |
| The suite as CI runs it. | `cargo test` | `136 passed; 0 failed` across the test binaries. |

## Not built in this phase

| Item | Where it is recorded |
| --- | --- |
| `Decimal` and its exact arithmetic. | `YEV3026`; part 07 §7.8. |
| `Char`, `StringView`, `Byte`, `Bytes`, `Buffer`. | Part 07 §7.1 and §7.8. |
| The composite types, generics and constraints, sum types and `match`. | Part 07 §7.2, §7.4, §7.5; Phases 3 and 4. |
| The advanced type engine. | Part 07 §7.7; Phase 17. |
| `Int128`'s lowest value and `UInt128` above a signed 128-bit maximum. | Part 06 §6.1; the back end. |
| A constant-expression evaluator for `const`. | Part 06 §6.3. |
| The diagnostics this phase did not add cases for, which the compiler raised before it. | `docs/diagnostics.md`; their cases arrive with the parts that own them. |

## Reproduction

```console
$ git clone https://github.com/Ibrahim35pe/YEV && cd YEV
$ cargo test
$ cargo clippy --all-targets -- -D warnings
$ cargo fmt --all --check
$ cargo run -- --version
$ ls tests/conformance/cases | wc -l
$ bash tools/run-examples.sh
```
