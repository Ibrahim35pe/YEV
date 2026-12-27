# The conformance map: every rule, and the case that proves it

The conformance suite in `tests/conformance/cases/` is the contract a second
implementation would be checked against. This file is the index that keeps the
contract honest: every rule in part [06](../06-lexical-structure.md) §6.1 to §6.3,
every rule of part [07](../07-types-and-values.md), of part
[08](../08-functions-and-expressions.md) and of part
[09](../09-object-model.md), and every rule of part
[10](../10-control-flow-and-patterns.md) §10.2 and §10.3 names, on this page, at
least one positive check (something that must be accepted and produce a stated
result) and at least one negative check (something that must be rejected in a stated
way). A rule that no program can yet exercise is listed in the table at the end of
this page, with the place its gap is recorded.

A check is one of two things:

- `case: <name>` — a program in `tests/conformance/cases/`. On a positive side its
  expectation is `<name>.out` and the program must run and print exactly that; on a
  negative side its expectation is `<name>.err` and the program must be rejected with
  that code, position and message. A case whose file is `<name>.notutf8` is bytes
  rather than text, and exists because a source file that is not UTF-8 cannot be
  written as a text case.
- `test: <name>` — a test in `compiler/tests/` that checks a property of the
  compiler rather than the behaviour of one program. Used only where a rule is about
  the compiler's own vocabulary or its release policy, and where no single program
  could demonstrate it.

`compiler/tests/conformance_map.rs` reads this table and fails if a rule has no row,
if a row names a rule part 06 no longer states, if a case is named on the wrong side
of its own expectation (a positive side pointing at a rejected program, or the
reverse), if a named case or test does not exist, or if a side is empty. The table
is the claim; that test is what makes the claim checkable.

| Rule | What it requires | Positive check | Negative check |
| --- | --- | --- | --- |
| YEV-LEX-01 | Source files are UTF-8. | case: print_text | case: source_not_utf8 |
| YEV-LEX-02 | Keywords and names are case-sensitive. | case: case_sensitive | case: case_sensitive_negative |
| YEV-LEX-03 | Names may contain Unicode letters, under a normalization and confusable policy. | case: arabic_identifiers | case: emoji_is_not_a_letter |
| YEV-LEX-04 | Whitespace and line breaks change no meaning except inside literal text. | case: whitespace_free, case: text_keeps_whitespace | case: missing_separator |
| YEV-LEX-05 | Comments: `//`, `/* */`, `///`, `/** */`. | case: comments, case: doc_comments | case: unterminated_block_comment |
| YEV-LEX-06 | Text literals: double quotes, multi-line text, the escapes, controlled interpolation. | case: print_text, case: escapes, case: multiline_text | case: unknown_escape, case: unterminated_string, case: unterminated_multiline_text |
| YEV-LEX-07 | Numeric literals: decimal, binary, octal, hexadecimal, separators, type suffixes. | case: number_bases, case: float_forms, case: integer_bounds, case: literal_suffixes, case: exponent_forms, case: int64_minimum, case: negative_bounds, case: wide_integer_suffix, case: int128_below_int64, case: int128_maximum, case: uint128_above_int64 | case: number_trailing_dot, case: integer_too_large, case: int64_below_minimum, case: invalid_digit_in_base, case: base_prefix_without_digits, case: digit_separator_misuse, case: fraction_in_base, case: suffix_unknown_type, case: suffix_does_not_fit, case: float_suffix_does_not_fit, case: float_too_large, case: byte_is_not_numeric, case: based_literal_suffix_does_not_fit, case: exponent_does_not_fit, case: exponent_too_large, case: bad_exponent, case: int128_minimum, case: uint128_maximum, case: int8_upper_bound, case: int8_lower_bound, case: int16_upper_bound, case: int16_lower_bound, case: int32_upper_bound, case: int32_lower_bound, case: uint8_upper_bound, case: uint8_lower_bound, case: uint16_lower_bound, case: uint32_lower_bound, case: uint64_lower_bound, case: uint128_lower_bound, case: uint16_upper_bound, case: uint32_upper_bound, case: float16_upper_bound, case: float32_upper_bound, case: float16_negative_upper_bound, case: float32_negative_upper_bound, case: suffix_wrong_kind, case: suffix_without_name |
| YEV-LEX-08 | The reserved list is fixed before release 1.0. | test: the_reserved_list_matches_part_06_section_6_2 | case: reserved_word_as_name |
| YEV-LEX-09 | A new reserved word must not break a valid program. | case: reserved_word_neighbours | case: reserved_word_as_name |
| YEV-LEX-10 | `const` is for values computed at compile time. | case: const_binding | case: const_reassignment, case: const_not_a_literal |
| YEV-LEX-11 | `let` cannot be reassigned; `var` can. | case: var_reassignment | case: let_reassignment, case: parameter_is_bound_once |

## What the checks do not cover yet

The table is complete, and two of its entries are narrower than the rule they sit
beside. Saying so is part of keeping it honest:

- **Controlled interpolation** (part of YEV-LEX-06) is not implemented. Part 06 §6.4
  records the gap and Phase 1's evidence names it as deliberately not built, so the
  YEV-LEX-06 row checks the rest of the text surface.
- **The normalization and confusable policy** (YEV-LEX-03) is Q-05 and is still open.
  The negative check proves what the compiler does decide, that a character which is
  not a letter cannot be part of a name; it does not prove a normalization rule,
  because there is no rule to prove yet.
- **`const` with a computed value** (YEV-LEX-10) is checked as far as this phase goes:
  a `const` binds a literal, cannot be assigned to, and rejects anything else
  (`YEV3013`). The constant-expression evaluator arrives with the type system.
- **`sealed` hierarchies** (part of YEV-TYPE-06) are not implemented, so the
  YEV-TYPE-06 row checks the `enum` and the `match` the rule also requires. Part 09
  §9.1 records the gap.
- **Generators and transformation chains** (part of YEV-FLOW-05) are not implemented.
  The row checks the part that is: a `Range` is walked one number at a time and is not
  a `List`, proven by a loop that leaves a range of a hundred million numbers after
  three turns. Part 10 §10.4 records the gap.

A case may also exist for behaviour the numbered rules do not name, such as a tuple
position, an array's length or recursion. Those cases answer to the prose of the part
that describes them, and they are not listed in a table here: the tables below are the
contract this page holds itself to.

## The rules of part 07, and their checks

| Rule | Requirement | Positive checks | Negative checks |
| --- | --- | --- | --- |
| YEV-TYPE-02 | `Int` and `UInt` are the platform's own width, and a whole number without a type takes it | case: typed_declarations | case: integer_too_large |
| YEV-TYPE-03 | `null` is the default value of no type | case: optional_type_syntax | case: none_needs_a_type |
| YEV-TYPE-04 | `?T` and `Option<T>` say a value may be absent; `Result<T, E>` says a value or a failure | case: result_construction | case: print_an_optional |
| YEV-TYPE-05 | A `?T` is not used as a `T` without a check or a fallback | case: optional_narrowing | case: print_an_optional |
| YEV-TYPE-08 | A conversion that can lose data is explicit, and a fallible one exists | case: convert_a_whole_number, case: convert_a_whole_number_fallible | case: convert_a_fraction_out_of_range |
| YEV-TYPE-09 | A type may be inferred from the initializer, and never across an interface | case: typed_declarations | case: type_mismatch |
| YEV-TYPE-10 | Equality between incompatible types is not allowed without a comparison protocol | case: null_and_equality | case: equality_across_types |
| YEV-TYPE-06 | `enum` with data-carrying cases, `sealed` hierarchies, and `match` | case: enum_and_match, case: destructuring_a_case_field | case: match_unknown_case, case: enum_duplicate_case |
| YEV-TYPE-13 | Equality is structural, same-type, and total except for a float's `NaN` | case: structural_equality | case: equality_across_types |
| YEV-TYPE-20 | A float holds finite values only: no infinity and no `NaN`, and a computation that would produce one stops the run | case: float_forms | case: a_float_division_by_zero_stops, case: a_float_that_leaves_its_range_stops |
| YEV-TYPE-14 | Ordering is defined for two numbers of one type and nowhere else yet | case: number_ordering | case: string_ordering |
| YEV-TYPE-15 | A container key is a type whose equality is reflexive and whose value cannot change | case: map_key_types | case: float_cannot_be_a_key, case: list_cannot_be_a_key, case: set_of_floats |
| YEV-TYPE-16 | A type parameter stands for one type at a time | case: generic_identity, case: generic_first | case: generic_parameter_in_no_parameter |
| YEV-TYPE-17 | A call infers its type arguments | case: generic_identity, case: generic_first | case: generic_arguments_disagree, case: generic_parameter_in_no_parameter |
| YEV-TYPE-18 | `where` constrains a parameter to a trait | case: a_where_clause_grants_the_trait_method, case: a_generic_function_passes_its_clause_on, case: two_types_through_one_generic_function, case: an_implementation_written_after_the_call_site_counts, case: an_extension_on_a_builtin_alias_is_the_builtin_type | case: a_where_clause_no_type_satisfies_is_refused, case: a_type_parameter_without_a_clause_has_no_method, case: a_where_clause_does_not_grant_arithmetic, case: a_where_clause_on_an_undeclared_parameter_is_refused, case: a_where_clause_names_a_trait, case: a_parameter_has_one_where_clause |
| YEV-TYPE-19 | A generic body is checked once, against the parameter | case: generic_identity | case: generic_body_is_rigid |
| YEV-TYPE-07 | The analyser verifies that a `match` is exhaustive | case: enum_and_match | case: match_not_exhaustive |
| YEV-TYPE-23 | A collection is a value: nothing changes one in place, and growing a list answers a new list | case: list_is_a_value | case: list_held_by_let_cannot_be_rebound |
| YEV-TYPE-24 | A `Range` is a value with two bounds, walked as often as a program walks it | case: a_range_is_a_value, case: a_range_a_loop_was_given_does_not_change | case: a_range_held_by_let_cannot_be_rebound |

## The rules of part 08, and their checks

| Rule | Requirement | Positive check | Negative check |
| --- | --- | --- | --- |
| YEV-FN-01 | A function that returns a value declares or infers its return type | case: function_types | case: missing_return |
| YEV-FN-02 | A parameter is bound once by the call and is not assigned to | case: a_parameter_change_declares_a_var | case: parameter_is_bound_once |
| YEV-FN-03 | A function returns one value: `Unit`, a value, a tuple, a `Result` or an `Option` | case: tuple_literal_and_elements | case: two_values_need_a_tuple |
| YEV-FN-05 | An optimisation hint does not change what a program does, and is written only before a `fn` | case: a_hint_does_not_change_what_a_program_does | case: a_hint_needs_a_function |

## The rules of part 09, and their checks

| Rule | Requirement | Positive check | Negative check |
| --- | --- | --- | --- |
| YEV-OBJ-09 | A `trait` declares methods, each with a name, a receiver and a signature, and no storage | case: trait_method_call | case: method_without_a_receiver |
| YEV-OBJ-10 | A type satisfies a trait only through a declared implementation | case: trait_method_call | case: a_method_of_the_same_name_is_not_an_implementation |
| YEV-OBJ-11 | `extension Type { ... }` adds inherent methods, called on a value of the type | case: method_call | case: method_receiver_type_mismatch |
| YEV-OBJ-12 | A call resolves to the type's own method, then a trait's, and two traits with one name is refused | case: inherent_method_wins_over_a_trait_method, case: an_implementation_written_after_the_call_site_counts | case: two_traits_with_one_method_name, case: method_on_a_value_that_has_no_method |
| YEV-OBJ-13 | An implementation is checked where it is written | case: an_implementation_written_after_the_call_site_counts | case: trait_method_missing, case: trait_method_wrong_signature, case: duplicate_trait_implementation, case: duplicate_method |

## The rules of part 12, and their checks

| Rule | Requirement | Positive check | Negative check |
| --- | --- | --- | --- |
| YEV-ERR-05 | An assertion is a check for a programming defect: it stops the run when it does not hold, and it is not how input is validated | case: an_assertion_that_holds_does_nothing | case: an_assertion_stops_the_run |
| YEV-ERR-06 | A property is never presented as verified: a contract is checked when the function runs | case: a_contract_that_holds_lets_the_call_run | case: a_precondition_is_checked_when_the_function_is_called, case: a_postcondition_is_checked_when_it_returns |

## The rules of part 10, and their checks

| Rule | Requirement | Positive checks | Negative checks |
| --- | --- | --- | --- |
| YEV-FLOW-01 | The compiler verifies that a `match` covers every case of an enum and of a closed type | case: enum_and_match, case: match_guard | case: match_not_exhaustive |
| YEV-FLOW-02 | Matching supports conditions, guards and value extraction | case: match_guard, case: destructuring_a_case_field, case: match_binding_and_wildcard | case: match_pattern_arity, case: match_unknown_case |
| YEV-FLOW-03 | Unreachable branches are rejected, and duplicate patterns warn | case: match_duplicate_pattern | case: match_unreachable_arm |
| YEV-FLOW-05 | Lazy sequences, so a transformation chain builds no intermediate collection | case: range_is_lazy | test: a_range_is_not_a_list |
| YEV-FLOW-04 | Every iterable type implements the `Iterable` and `Iterator` protocols | case: a_generic_trait_is_implemented_for_one_element_type, case: a_map_is_walked_over_its_keys, case: a_collection_answers_the_iterable_protocol, case: a_collection_satisfies_an_iterable_clause, case: a_declared_type_is_walked_through_its_items | case: a_clause_names_the_traits_argument, case: an_implementation_of_a_generic_trait_writes_the_element_type, case: a_clause_for_another_element_type_is_refused, case: a_parameter_without_the_iterable_clause_is_not_walkable |

## The rules of part 07 that no program can yet exercise

| Rule | Requirement | Where the gap is recorded |
| --- | --- | --- |
| YEV-TYPE-01 | Indexing text states its unit | Q-04 in `docs/spec/OPEN-QUESTIONS.md`; part 07 §7.8 |
| YEV-TYPE-11 | Unit types with dimensions, currencies or distinguished identifiers | Part 07 §7.8; Phase 4 |
| YEV-TYPE-12 | Capability and permission state in the type system | Part 07 §7.8; Phase 17 |
| YEV-TYPE-21 | The interpreter needs no type at run time | Part 07 §7.4; the build follows the text |
| YEV-TYPE-22 | A diagnostic names a type parameter beside its function | Part 07 §7.4; the build follows the text |
| YEV-TYPE-25 | A generic function may call itself with the same type arguments, with no bound and no termination proof | Part 07 §7.4; the build follows the text |

## The rules of part 08 that no program can yet exercise

| Rule | Requirement | Where the gap is recorded |
| --- | --- | --- |
| YEV-FN-04 | Operator overloading is constrained so that it cannot change the meaning of a fundamental operator | Part 08 §8.4; `ROADMAP.md` defers it by name to a later phase, because it needs the type engine's §7.7 |

## The rules of part 09 that no program can yet exercise

| Rule | Requirement | Where the gap is recorded |
| --- | --- | --- |
| YEV-OBJ-01 | `union` requires explicit safety controls | Part 09 §9.1; `ROADMAP.md` defers it by name |
| YEV-OBJ-02 | Class inheritance is single, and behaviour is composed with traits | Part 09 §9.4; no class exists yet |
| YEV-OBJ-03 | Composition is the default pattern for new behaviour | Part 09 §9.4; no class exists yet |
| YEV-OBJ-04 | A class may be `final`, `abstract` or `sealed` | Part 09 §9.4; `sealed` is refused with `YEV1025` (case: sealed_needs_the_module_system), and the other two wait for a class |
| YEV-OBJ-05 | Visibility is explicit, and fields are private by default | Part 09 §9.4; one file is one unit, so there is nothing to hide from |
| YEV-OBJ-06 | Constructors, initialisers and destructors, limited under RAII | Part 09 §9.4; the RAII work is Phase 5 of `ROADMAP.md` |
| YEV-OBJ-07 | Annotations and attributes describe declarations | Part 09 §9.4; `ROADMAP.md` defers it by name |
| YEV-OBJ-08 | A type that validates its data is not constructible in an invalid state | Part 09 §9.4; validation needs an initialiser, which YEV-OBJ-06 brings |
| YEV-OBJ-14 | A `sealed` trait is implemented only in the unit that declares it | Part 09 §9.1; `sealed` is refused with `YEV1025` (case: sealed_needs_the_module_system), because one file is one unit and no case could tell sealed from unsealed |

## The rules of part 12 that no program can yet exercise

| Rule | Requirement | Where the gap is recorded |
| --- | --- | --- |
| YEV-ERR-01 | Four kinds of failure are distinguished: a recoverable error, an absence, a programming defect, a fatal operational failure | Part 12 §12.8: `Result`, `Option` and `panic` carry the first three, and the fourth needs a runtime with operational failures to report, which this bootstrap does not have |
| YEV-ERR-02 | A failure is not turned into a general exception or a `null` | Part 12 §12.7: there is no exception and no `null` to turn anything into, so a program cannot exercise the rule; the types say so instead |
| YEV-ERR-03 | Interfaces use `Result` for an expected error, `Option` for absence, and `throws` where the flow suits it | Part 12 §12.8: `Result` and `Option` exist, `throws` waits for Q-02, and an interface waits for the module system Phase 7 builds |
| YEV-ERR-04 | A function declares that it throws | Part 12 §12.8: nothing throws yet, so there is nothing to declare |

## The rules of part 10 that no program can yet exercise

No rule of part 10 is in this position: YEV-FLOW-04, the last one that was, has checks
in the table above.

| Rule | Requirement | Where the gap is recorded |
| --- | --- | --- |
