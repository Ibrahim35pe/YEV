# The conformance map: every rule, and the case that proves it

The conformance suite in `tests/conformance/cases/` is the contract a second
implementation would be checked against. This file is the index that keeps the
contract honest: every rule in part [06](../06-lexical-structure.md) §6.1 to §6.3
appears below with at least one positive case (a program that must run and print
the stated output) and one negative case (a program that must be rejected with the
stated diagnostic), or with the reason it has neither.

A case is named by its file in `tests/conformance/cases/` without the extension;
its expectation lives beside it in `<name>.out` or `<name>.err`. The test in
`compiler/tests/conformance_map.rs` reads this table and fails if a rule is
missing, if a rule that no longer exists is still listed, if a named case does not
exist, or if a side says `none` without saying why.

| Rule | What it requires | Positive case | Negative case |
| --- | --- | --- | --- |
| YEV-LEX-01 | Source files are UTF-8. | none: the encoding is a property of the file, not of a program, so no program text can demonstrate it; the reader takes every source file as UTF-8 (`std::fs::read_to_string` in `compiler/src/main.rs`), so a file that is not UTF-8 is refused before the lexer runs | none: a case is a text file by construction, so a file that is not UTF-8 cannot be written as one, and the refusal is a property of the reader rather than of any program |
| YEV-LEX-02 | Keywords and names are case-sensitive. | case_sensitive | case_sensitive_negative |
| YEV-LEX-03 | Names may contain Unicode letters, under a normalization and confusable policy. | arabic_identifiers | none: the normalization form and the confusable rule are Q-05 and are still open; the conservative reading (no normalization, no confusable error) is implemented and recorded in `docs/spec/OPEN-QUESTIONS.md` |
| YEV-LEX-04 | Whitespace and line breaks change no meaning except inside literal text. | whitespace_free | text_keeps_whitespace |
| YEV-LEX-05 | Comments: `//`, `/* */`, `///`, `/** */`. | comments, doc_comments | unterminated_block_comment |
| YEV-LEX-06 | Text literals: double quotes, multi-line text, the escapes, controlled interpolation. | print_text, escapes, multiline_text | unknown_escape, unterminated_string, unterminated_multiline_text |
| YEV-LEX-07 | Numeric literals: decimal, binary, octal, hexadecimal, separators, type suffixes. | number_bases, float_forms, integer_bounds, literal_suffixes | number_trailing_dot, integer_too_large, invalid_digit_in_base, base_prefix_without_digits, digit_separator_misuse, fraction_in_base, suffix_unknown_type, suffix_does_not_fit, suffix_wrong_kind, suffix_without_name |
| YEV-LEX-08 | The reserved list is fixed before release 1.0. | none: this is a release policy rather than a property of a program, and the list it fixes is the table in part 06 §6.2, which the compiler now enforces word for word | none: no program can demonstrate a release policy, and the enforcement side is already covered by YEV-LEX-09's cases |
| YEV-LEX-09 | A new reserved word must not break a valid program. | reserved_word_neighbours | reserved_word_as_name |
| YEV-LEX-10 | `const` is for values computed at compile time. | none: `const` is not implemented yet, which Phase 2 delivers; until then it is a reserved word, and `reserved_word_as_name` pins the rejection | none: no program can show what `const` computes while the word is not implemented, and the rejection of the word is what the suite can pin today |
| YEV-LEX-11 | `let` cannot be reassigned; `var` can. | var_reassignment | let_reassignment |

## What this table does not claim

Two requirements of part 06 are only partly met, and the table says so rather
than implying coverage that does not exist:

- **Controlled interpolation** (part of YEV-LEX-06) is not implemented. Part 06
  §6.4 records it as a gap, and Phase 1's evidence names it as deliberately not
  built.
- **The normalization and confusable policy** (YEV-LEX-03) is Q-05 and is still
  open. The compiler implements the conservative reading: it normalizes nothing
  and reports nothing, which is why the negative side of that rule has no case.

A case may also exist for behaviour outside part 06, such as arithmetic or
recursion. Those cases are not listed here because they answer to other parts of
the specification, and this table is only the part-06 contract.
