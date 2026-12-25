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
| The requirement-to-case map of part 06 holds. | `cargo test --test conformance_map` | `test result: ok. 4 passed`. |
| Documented diagnostic codes, checked against the compiler. | `cargo test --test diagnostics_doc` | `test result: ok. 6 passed`. |
| Negating a type's lowest value, at each width. | `cargo run -- run tests/conformance/cases/int8_negation_overflow.yev` | `error[YEV4017]: the value `128` is outside the range of `Int8`, which holds -128 to 127` at 3:7. |
| The same for `Int16`. | `cargo run -- run tests/conformance/cases/int16_negation_overflow.yev` | `error[YEV4017]: the value `32768` is outside the range of `Int16`, which holds -32768 to 32767` at 3:7. |
| The same for `Int32`. | `cargo run -- run tests/conformance/cases/int32_negation_overflow.yev` | `error[YEV4017]: the value `2147483648` is outside the range of `Int32`, which holds -2147483648 to 2147483647` at 3:7. |
| The same for `Int64`. | `cargo run -- run tests/conformance/cases/int64_negation_overflow.yev` | `error[YEV4017]: the value `9223372036854775808` is outside the range of `Int64`, which holds -9223372036854775808 to 9223372036854775807` at 3:7. |
| Text has no ordering. | `cargo run -- run tests/conformance/cases/string_ordering.yev` | `error[YEV3020]: `<` cannot be applied to `String` and `String`` at 2:7. |
| A whole number converted to a narrower whole type wraps. | `cargo run -- run tests/conformance/cases/convert_a_whole_number.yev` | prints `44`. |
| A number with a fractional part converted to a whole type is refused when it does not fit. | `cargo run -- run tests/conformance/cases/convert_a_fraction_out_of_range.yev` | `error[YEV4017]: the value `1000000000000000000000000000000` is outside the range of `Int64`, which holds -9223372036854775808 to 9223372036854775807` at 2:7. |
| A whole number converted to a float type that cannot hold it. | `cargo run -- run tests/conformance/cases/convert_to_a_float_out_of_range.yev` | `error[YEV4017]: the value `100000` is outside the range of `Float16`, which holds -6.5504e4 to 6.5504e4` at 2:7. |
| The fallible conversion gives `none` instead of refusing. | `cargo run -- run tests/conformance/cases/convert_a_fraction_fallible.yev` | prints `0`, then `0`. |
| The fallible conversion asks a stricter question than `as`. | `cargo run -- run tests/conformance/cases/convert_a_whole_number_fallible.yev` | prints `9`, then `44`. |
| A float width is range-checked only. | `cargo run -- run tests/conformance/cases/float32_precision.yev` | prints `16777217`. |
| `?T` and `Option<T>` are both written in source. | `cargo run -- run tests/conformance/cases/optional_type_syntax.yev` | prints `3`. |
| A literal takes the type of the number beside it, on either side. | `cargo run -- run tests/conformance/cases/literal_either_side.yev` | prints `6 6`, then `4`. |
| Equality needs one type on both sides. | `cargo run -- run tests/conformance/cases/equality_across_types.yev` | `error[YEV3016]: expected `Int64`, found `String`` at 2:12. |
| Every rule of part 07 has a row in the map, or a stated gap. | `cargo test --test conformance_map` | `test result: ok. 4 passed`. |
| Formatting. | `cargo fmt --all --check` | exit 0. |
| Linting. | `cargo clippy --all-targets -- -D warnings` | exit 0. |
| The suite as CI runs it. | `cargo test` | `136 passed; 0 failed` in the test binaries, and 1 doc-test passed. |

## Not built in this phase

| Item | Where it is recorded |
| --- | --- |
| `Decimal` and its exact arithmetic. | `YEV3026`; part 07 §7.8. |
| `Char`, `StringView`, `Byte`, `Bytes`, `Buffer`. | Part 07 §7.1 and §7.8. |
| The composite types, generics and constraints, sum types and `match`. | Part 07 §7.2, §7.4, §7.5; Phases 3 and 4. |
| The advanced type engine. | Part 07 §7.7; Phase 17. |
| `Int128`'s lowest value and `UInt128` above a signed 128-bit maximum. | Part 06 §6.1; the back end. |
| A constant-expression evaluator for `const`. | Part 06 §6.3. |
| Rounding a float result to its type's precision. A `Float16` or `Float32` value is range-checked only, so `16777217.0` is a `Float32` here. | Part 07 §7.8; the back end. |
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
