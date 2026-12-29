# The lowering, written down

The fourth item of phase 13 is the lowering and the back end written in YEV, and it is
held to Stage 0's the way the lexer is held to its tokens and the checker to its types:
both sides write the same lines and a test compares them a line at a time. This is the
form Stage 0 writes, so that there is something exact to be held to.

## What the IR carries

A module is its structs, its enums and its functions. A function carries its name, the
types of its parameters, the type it returns, its blocks, its scopes, and the names it
binds with their types. A block carries its number, its instructions, and - one entry
for each instruction - the source line it was written on, the source range it was
written from, and the scope it was written in.

The range is the addition this form needed: a line says where an instruction starts, not
where it ends, and a lowering that emits the right instruction at the wrong place on the
right line is exactly what a diff of two lowerings exists to show.

## What the form gained, in order

1. A source range per instruction, `spans` on a block, one for each instruction. Phase
   13. Held by `every_instruction_carries_a_span_inside_the_file` in
   `compiler/tests/lowering.rs`: every instruction has a span, and every span lies
   inside the file.
2. A list read by position, `at <list> <index>`. Phase 13. Held by `an_index_is_written`
   in `compiler/tests/bootstrap_lower.rs` and by the three corpus cases the claim test
   compares byte for byte: `list_index`, `list_position_out_of_range`,
   `a_position_at_the_length_is_past_the_last_value`.
3. A conversion, `convert <value> <type>`, written where the whole `x as T` is. The target is
   the type the tree prints on the cast's own line, already in the form's spelling. Phase 13.
   Held by `a_conversion_is_written` and by the seven `convert_*` cases, which cover widening,
   truncation both sides of zero, and the four that stop because the value is out of range.
4. A struct: the module line's count, one `struct <name> fields (<name>:<type>,...)` line per
   struct in declaration order, `build <type> (values)` where a call writes `call`, and
   `field <value> <slot>`, the slot being the field's place in that declaration. `subsequence`
   came with it, `subsequence <type> <list> <from> <to>`, the type from the table the way
   `map_get` takes its own. Phase 13. Held by `a_struct_is_written`, and by
   `pushing_a_struct_keeps_every_slot`, `a_type_that_asks_for_its_description_runs` and
   `a_subsequence_of_structs_copies_every_slot`. It was cheap for one reason: the layout is in
   the tree - `Item::Struct` prints its `Field` children in declaration order - so the lowering
   numbers the slots itself and needs no layout pass. The corpus is full of a shape the walk did
   not build; what made structs a small patch rather than a second wall is that the tree already
   carries the answer.
5. An enum's declaration line and a case built: `enum <name> cases (<case>:(<types>),...)` in
   declaration order, `case <enum> <case> (values)` for a case with fields, and the same with `()`
   for a case written as its bare name. Phase 13. Held by `an_enum_is_written`, whose three
   programs are an enum alone, a case with a field, and a bare case. This claims no corpus case:
   every case that declares an enum also contains a `match`, and a `match` is not built, so those
   files still come out `uncovered` - a correct header on a body the walk could not lower would be
   the wrong answer, and the claim test's second half is what keeps saying so.
6. A `match` whose every arm leaves by a `return`: the blocks are numbered tests first (1..N),
   then the bodies (N+1..2N), then the block that traps when no arm matched (2N+1); each test is
   `is_case v <case>` and a `branch`, a body starts with `case_field v <case> <slot>` per field the
   pattern binds, and the trap's text is the compiler's own. Everything it emits carries the range
   of the last thing lowered before it - the matched value for the first test, the previous arm's
   last statement for every test after. Phase 13. Held by `a_match_is_written`, whose three
   programs have one, two and three arms on purpose: every corpus case has three, so an off-by-one
   at one or two arms is invisible to all of them. An arm that falls through, a guarded arm and a
   wildcard arm are refused rather than written, except that a last arm that is a bare binding -
   which matches everything - writes its block as a plain `jump` to the body and binds the value
   itself as a local of the matched value's type.
7. A bare block, and a file: `open <path> create <true|false>` (`create(p)` is the same
   instruction with `true`), `read_text <handle>`, `write_text <handle> <text>` as a statement with
   its own `const unit`, and `release <handle> close true` at the end of the scope that owns the
   handle - last opened first, carrying the range of the last thing the scope lowered. A handle an
   inner block released is not the enclosing scope's to release, though its local stays declared.
   Phase 13. Held by `a_relative_path_is_written_in_the_directory_the_run_was_given` and
   `a_scope_releases_the_file_it_opened`, and by `a_block_that_returns_leaves_the_function` for the
   block itself. Refused rather than written: a handle bound from another name (a move) and a
   handle opened again into the same name (a reassignment) - both change the numbering or the
   number of releases, and neither is built.
8. An optional: `some <value>`, `none <type>` where the type is the place's and the range is the
   place's too (the compiler emits it from the coercion, unstamped, the way it does an empty list),
   and `a ?? b` as `is_some` on the left, a `branch`, `unwrap` in the some-branch, the right's own
   instructions and a `copy` in the none-branch, and a `phi` at the join whose type the table has
   at the fallback's range. Phase 13. Held by `an_optional_is_written` and by `optional_fallback`,
   `a_key_written_twice_keeps_its_place` and `an_empty_option_of_a_handle_holds_no_handle`,
`a_loop_that_cannot_leave_still_stops_at_the_depth_limit`,
`a_loop_that_cannot_leave_still_stops_on_a_division`,
`a_loop_that_cannot_leave_still_stops_on_an_overflow`, `float_arithmetic_and_comparisons`.
   The ranges are the left value's tail, not its own: `is_some`/`unwrap` carry what the left
   lowered last, which is why a `get(m, k) ?? 0` carries the key's range rather than the call's.
9. A boolean literal, `const bool <true|false>`. Phase 13. Held by `a_boolean_is_written` and by
   the four cases it unlocked. It was missing outright: the walk had no `Expr::Bool` branch, so any
   program with a `true` or a `false` was refused - and every case that had one also had a shape the
   walk could not write, so the corpus never showed it. The fixed point found it because lower.yev's
   own source is full of them.
10. The span an empty loop body's back edge carries: the condition's, because it is the last thing
   lowered before the edge. The tree says whether the body is empty by what follows the condition -
   a statement at the body's own depth, or nothing - and the body is walked at the loop's depth plus
   one, which is the detail that was wrong twice. Phase 13. Held by
   `an_empty_loop_body_takes_the_conditions_range`, whose two programs are an empty loop and a loop
   with a body, so the detector cannot pass by rewriting the wrong loop's span.
11. A list grown by a value, `append <list> <value>`, and a `print` of several values as one
   instruction with an operand each. Phase 13. Held by `list_is_a_value`, which prints three
   values including one read from a position, and by `push_answers_a_new_list`.
12. The range an empty list literal takes. A list of no values has no element type to read, so the
   place it is written in says what it holds and the instruction keeps that place's range, not the
   brackets' own - the compiler emits it from the coercion and never stamps it. Phase 13. Held by
   `push_answers_a_new_list`, whose `var counted: List<Int64> = [];` writes the statement's range.
13. The form's spelling of a type an annotation wrote, and of a type a signature names. A function's
   parameters and its result are written in the form's spelling too - `List<String>` is `[String]`
   in the header and in the parameter's own local. Phase 13. Held by `a_signature_is_written`. No
   corpus case had a generic in a signature until the fixed point found this: every claimed
   function took `Int64`, `Bool`, `String` or nothing, so the walk wrote the checker's spelling in
   the one place it was not converted, and the fixed point stopped on lower.yev's first function. A `let` with an annotation writes the
   type in the form's spelling - `List<Int64>` is `[Int64]` and `Option<Int64>` or `Int64?` is
   `?Int64` - because `yir::Type::written` is the only home of that spelling. Phase 13.
   Held by the claim test: `list_index` writes `[Int64]` for its annotated local.
14. An `if` that assigns a name: the value the name holds on the way in is copied before the branch
   when there is no `else`, each arm copies the value its last statement left the name holding, and
   a `phi` at the join takes one from each arm - or, with no `else`, the copy taken before the
   branch. The name is declared again where the `if` is, at the value it holds on the way in, and
   again at the join. The names carried are the ones the arms assign, read from the range `Then` and
   `Else` carry rather than from indentation, which the statement after an `if` in a loop body
   shares with the arm. Phase 13. Held by `an_if_carry_is_written`, five programs: both arms
   assigning, one arm assigning with an `else`, the same without one (the pair is the guard on
   `has_else`), the same `if` inside a `while`, and two names carried where a third name in the
   loop is not.
15. The block a walk writes into, and the next block it may open, carried in the walk's own state
   rather than read back from the instructions written so far. A loop body is walked with no
   instructions in front of it, so a block number read from that text is the number the text would
   have had if the loop were not there: the `if` inside `sl`'s loop numbered its arms `b1` and `b2`
   where the compiler numbers them `b4` and `b5`, and every `phi` that named the back edge named
   the wrong block. Phase 13. Held by `an_if_carry_is_written`'s fourth and fifth programs. The
   same field answers where a `break` leaves from and where the statement after a loop is written.
16. Where a declaration line lands, and which block a `phi` names. A construct writes the
   declarations for the names it carries when it closes, not when it opens, so a construct nested in
   an arm or a body closes first and its declarations come first: in a `while` inside an `if`, the
   loop's header and exit declarations, then the `if`'s incoming declarations, then the `if`'s join
   phis. The values are numbered when the construct is walked, which is why the values match even
   when the lines move. And a `phi` names the block its arm or body actually ended in: a loop inside
   an `if` leaves through the loop's exit block, not through the `if`'s arm block, and a loop is
   entered from the block the walk is in - the state's `block`, not `header - 1`, which is the same
   number only when the loop is the first thing in its function to open a block. A `for` keeps
   `header - 1` because it writes a preheader block of its own and is entered from it. Phase 13.
   Held by `a_loop_carry_is_written`, four programs that differ only in where the second assignment
   sits, and by `an_if_carry_is_written`.
17. A call to `int_text`, one instruction `int_text <value>` carrying the call's range. Phase 13.
   Held by `an_int_text_is_written`. No corpus case calls it and the lowering's own `span_text`
   does, which is where the fixed point stopped after the loop carry went in - the stop was a
   missing builtin, not text concatenation: `+` over `String` was already written, and the
   concatenation case answers once `int_text` does.
18. A call to `float_parse` or to `float_text`, one instruction each carrying the call's range - the
   two builtins that turn text into a float and back. Phase 13. Held by
   `a_float_builtin_is_written`. Found the same way `int_text` was, by diffing every name lower.yev
   calls against the names `builtin_name` answers rather than by a run: no corpus case calls either,
   and the lowering's own `Expr::Float` calls both, so the fixed point would have stopped in its own
   float handling.

## The form

`yev lower <file>` prints it: a line for the module with the counts it declares, a line
a struct and a line an enum, then a header a function naming its parameters and its
result, the names it binds with their types, and for each block a header with the range
it covers and then its instructions. Every instruction line ends with the range it was
emitted from, in bytes; the terminator is the last instruction of its block, printed the
way any other is.

A block's range is the smallest range around the instructions in it, because a block has
no range of its own in the IR - that is derived, and it is the only fact on the page
that is.

The range is the expression's own. `lower_expression` stamps the instruction it emitted
with the range of the expression it lowered, so `let a = 1; print(a + 2);` writes the sum
at 17..22, where `a + 2` is, rather than at 21..22, where the `2` is. A name read emits
nothing and answers a value an earlier instruction made, so it is not stamped: doing so
would move the range of the instruction that made the value to the place the name is
read, which is the same defect with the operands swapped.

What that leaves: an instruction the lowering invents - the iterator protocol a `for`
runs, a phi, a copy that carries a value into a block - has no expression of its own, so
it keeps the range of the construct that invented it. That is why the `- 1` a `for` over
a range emits names the whole statement. The guard
`a_binary_instruction_is_written_where_its_expression_is` says what holds: a `bin` whose
operands are written in different places is never written where its right operand is. It
failed 92 times in 44 of the 141 lowered cases before this fix and passes after it.

### Two spans, and their names

Two spans travel through a lowering and they are not the same number, so the rest of this
document names them apart:

- **The instruction's range** is where the instruction was written: the last field of its
  line. `lower_expression` sets it with `stamp(value, expression.span())`, the range of the
  expression that emitted the instruction, and a name read is not stamped because it emits
  nothing.
- **The tail** is what a walk hands to whatever encloses it: the span of the last thing the
  sub-walk looked at. No instruction of the expression's own carries it. In
  `bootstrap/lower/lower.yev` a walk returns it in the same tuple as the value it answered,
  and a call's tail is its last argument's range rather than the call's.

The rule that ties them: a construct that synthesises an instruction stamps it from the
tail. `walk_for` writes `range_from` and `range_to` with `bounds_span`, the span of the
`range(0, 3)` the loop was given, and that span is the `range(0, 3)` call's tail; the call's
own instruction keeps the call's range, which is the instruction's range. Read together with
the paragraph above, that is the whole of it: an expression's instruction says where the
expression is, and its tail says what it leaves for its parent.

`a_binary_instruction_is_written_where_its_expression_is` and the claim test's byte-for-byte
comparison of 48 cases are what hold both: a moved instruction range fails the first, and a
moved tail fails the second where a `for` synthesises its bounds.

## What the fixed point needs

The fixed point is this program lowering itself, so the inventory that matters is the program's own
source: `yev ast bootstrap/lower/lower.yev` is 11,778 tree lines and 58 functions, and it is made
of `Expr::Var` 2614, `Expr::Binary` 1807, `Expr::Int` 1085, `Expr::Call` 1051, `Expr::Str` 744,
`Expr::Index` 616, `Stmt::Let` 504, `Stmt::Assign` 370, `Stmt::If` 252, `Stmt::Return` 208,
`Expr::Bool` 110, `Stmt::While` 79, `Expr::Unary` 31, `Expr::List` 12 and one `Expr::Fallback`.

So the language needs no construct before it can build itself that the walk does not already build,
with one exception: `??`, once. What it is blocked on is not a construct but two builtins and a
scale:

- `open` and `read_text` - the program opens its three inputs and reads them. The corpus holds
  this: ten of the 141 cases that lower use a file, and none of them is claimed.
- `??` - six of the 141 use it, none claimed.
- Depth. Measured statically, `lower.yev` nests statements 14 deep and expressions 20 deep. The
  deepest of the 141 cases the walk has ever lowered nests statements 6 deep and expressions 7 -
  and the deepest case in the whole corpus, which does not lower, is 19. So the walk has never run
  at the depth its own source needs, and the back end's memory ceiling is untested there. That is
  the one number the corpus cannot supply, and it is why the fixed-point attempt is a measurement
  before it is a milestone.

## The lowering in YEV, as far as it goes

`bootstrap/lower/lower.yev` reads the `yev ast` form and writes the form above. It builds a program
of literals, names, arithmetic and a comparison; a call to one of five builtins - `print`,
`text_slice`, `text_byte`, `text_length`, `range` - or to a function the file declares; a `let`, an
assignment, an `if`, a `while` and a `for` over a range, a list or a map. It says `uncovered` for a file whose
tree is anything else rather than guessing at a form it does not build.

It claims 81 of the 141 cases that lower: `arabic_identifiers`, `case_sensitive`, `comments`,
`const_binding`, `division_by_zero`, `doc_comments`, `escapes`, `multiline_text`, `number_bases`,
`precedence`, `print_text`, `reserved_word_neighbours`, `text_byte_past_the_end`,
`text_byte_reads_one_byte`, `text_equality_reads_every_byte`, `text_keeps_whitespace`,
`text_length_counts_bytes`, `text_slice_inside_a_character`, `text_slice_is_a_range_of_bytes`,
`text_slice_past_the_end`, `text_slice_that_ends_before_it_starts`,
`a_remainder_at_the_edge_of_the_range`, `an_overflowing_division_stops`,
`a_float_division_by_zero_stops`, `a_float_that_leaves_its_range_stops`, `a_zero_over_zero_stops`,
`exponent_forms`, `float_forms`, `number_ordering`, `a_negative_float_division_by_zero_stops`, `a_negative_float_is_the_number_it_writes`,
`a_pub_declaration_is_callable_in_its_own_module`, `a_statement_after_a_return_never_runs`,
`runaway_recursion`, `text_equality_through_a_parameter`, `a_recursion_at_the_depth_the_language_allows_answers`,
`text_equality_after_a_choice`, `whitespace_free`, `a_parameter_change_declares_a_var`,
`var_reassignment`, `a_range_is_a_value`, `a_map_is_walked_over_its_keys`, `list_literal`,
`a_map_and_a_set_are_compared_by_what_they_hold`, `a_range_a_loop_was_given_does_not_change`,
`for_over_list`, `for_over_range`, `list_index`,
`list_position_out_of_range`, `a_position_at_the_length_is_past_the_last_value`,
`list_is_a_value`, `push_answers_a_new_list`, `convert_a_fraction_out_of_range`,
`convert_a_fraction_truncates`, `convert_a_negative_fraction_below_the_range_stops`,
`convert_a_negative_value_computed_at_run_time_stops`, `convert_a_value_at_run_time_truncates`,
`convert_a_whole_number_at_run_time_widens`, `convert_the_top_of_int64_is_out_of_range`,
`a_subsequence_of_structs_copies_every_slot`, `a_sum_that_propagation_makes_overflow`,
`a_divisor_that_propagation_makes_zero`, `an_index_that_propagation_puts_past_the_end`,
`a_type_that_asks_for_its_description_runs`,
`pushing_a_struct_keeps_every_slot`, `destructuring_a_case_field`, `enum_and_match`,
`enum_case_without_fields`, `match_binding_and_wildcard`, `a_block_that_returns_leaves_the_function`,
`a_relative_path_is_written_in_the_directory_the_run_was_given`,
`a_scope_releases_the_file_it_opened`, `optional_fallback`, `a_key_written_twice_keeps_its_place`,
`an_empty_option_of_a_handle_holds_no_handle`,
`a_loop_that_cannot_leave_still_stops_at_the_depth_limit`,
`a_loop_that_cannot_leave_still_stops_on_a_division`,
`a_loop_that_cannot_leave_still_stops_on_an_overflow`, `float_arithmetic_and_comparisons`.
`compiler/tests/bootstrap_lower.rs` holds it to `yev lower` byte for byte on those, and a second test
runs every case in the corpus and requires that the program either answers exactly the form the
compiler answers or says `uncovered` - so a case cannot be claimed by accident.

The number is a measurement of the program, not of the subset it was written for. Nine were found
when the program was written for four, five more when `Expr::Binary` was added, seven when the
three text builtins were, one when a `for` over a range was, one when a `for` over a map was, two
when the lowering began to read the type table, three when a `for` began to carry the names
its body assigns, four when a list began to be read by position, two when `push` and a
`print` of several values were, seven when `as` was - five of them found by the second
test rather than by me, three when a struct was, four when a `match` was, three when a bare block and a file were, three when an optional was, four when a boolean literal was, and one when an empty loop body was. Every time the second test found cases the author had not thought
of, which
is the same shape as the checker's corpus guard: a list of cases cannot catch what it does not name.

What that means for this number, in the terms it deserves: until `list_index` was claimed, no
claimed case annotated a local with a generic type, so the annotation path was never exercised by
the claim test - and it was wrong. `written_type` wrote the checker's spelling (`List<Int64>`)
where the form writes `[Int64]`, and fifty claimed cases passed without touching it. The 81 is a
floor on what is right rather than a certificate: a path the corpus does not walk is a path the
claim says nothing about, however large the count is.

### The type table a lowering reads

An instruction whose form depends on a type - `map_get 3f496e743634`, `list 5b496e7436345d` - carries
the type in its own text, and the tree prints where an expression is but not what type it is. `yev
typetable <file>` writes the third input: one line an expression,

    type 44..55 3f496e743634      <- `get(m, "a")`, which lowers to `map_get 3f496e743634`

in the shape the check form already writes its arithmetic types in, and in the spelling a local line
writes: `yir::Type::written`, so a list is `[Int64]` here and in the form. The check form's own lines
keep the checker's `Display`, which names the same type `List<Int64>` - that is what the bootstrap
comparison is pinned to, and it is a diagnostic's spelling, not the form's. One spelling where it
matters: the table and the form it feeds. A type the IR has no spelling for has no line at all, so a
lowering that reads this table refuses rather than inventing one.

The key is the expression's range. Over the corpus's 289 compiling cases a range names one
expression, with one exception that is pinned rather than assumed: four cases use `@derive`, and the
function a derive writes is generated source whose ranges are the template's, so the derived body
records a range the declaration already recorded. `compiler/tests/types_table.rs` holds both halves -
those four cases and their counts, and the requirement that every other case has none - so a
hand-written collision fails there instead of reaching a lowering.

**The table is asked first, always.** The table is the checker's answer and the lowering's own
`type_of` is a guess from the shape of an expression, so every place that needs a type asks the table
at the expression's range and falls back to `type_of` only when the table has no line for it - and
refuses, saying `uncovered`, when neither answers. The order is the rule, not the order the code
happens to run in: the next node added will reach for `type_of` first, because it is the function
that is already there.

The same shape of text appears twice in `compiler/src/check_form.rs`, once in the check form's
printer and once in this table's: a change meant for one that matches both moves the check form's
lines, and the only thing that noticed was `bootstrap_check`'s pin on the number of cases that carry
a type. A replace in a file with two loops of the same shape is a change to two things until the
diff says otherwise.

The arithmetic map the checker already kept stays: it answers a question the general table cannot,
because the type an expression has is not always the type its place wanted, and `literal_kinds`
answers the second. A general table sits beside them, it does not replace them.

### How a callee becomes an instruction

A call is an instruction named after its callee, with one operand per argument and the range of the
call. Read off real cases:

    print(1 + 2 * 3);            v4 bin + v0 v3 91..100
                                print (v4) 99..100          <- its own instruction, one operand
    print(text_byte("abc", 3)); v2 text_byte v0 v1 79..98
    print(text_length("yev"));  v1 text_length v0 99..117
    print(text_slice("é", 0, 1)); v3 text_slice v0 v1 v2 104..126

A callee's instruction is the table's business when the instruction carries a type: `get(m, k)` is
`map_get <type>` where the type is the call's own, and the call's own type is exactly what the tree
cannot say.

`print` is the one callee whose form is its own: it writes `print (v)` with the operand in
parentheses - one operand for each argument, comma separated, so `print(a, b, c)` writes
`print (v1,v2,v3)` - and is followed by the `const unit` every statement ends with. The text
builtins, `len` and `push` write their name and their operands like any other instruction, `len`
as `length` and `push` as `append <list> <value>`, and the value they answer is stamped with the
call's range like any other value. A callee that is not one of them is not built: the program says
`uncovered` rather than writing an instruction it cannot vouch for.

### How a float is written in the form, and why it is not how `print` writes one

The form writes a `Float64` the way Rust's `Debug` writes one: the shortest text that reads back as
the same value, with an exponent when the value is small or large enough for one, and a trailing
`.0` kept on an integral value.

    0.1                    0.1          1e-4                 0.0001
    1e15                   1000000000000000.0                 1e-5                 1e-5
    1e16                   1e16         5e-324               5e-324
    100.0                  100.0        1e308                1e308
    123456789012345678.0   1.2345678901234568e17

`print` does not write one that way, and that is not a defect in either. `compiler/src/float_text.rs`
is the language's rule for a value a program prints - the shortest decimal written out in full, no
exponent, no trailing `.0`, and `-0.0` as `0` - and it is what the interpreter and the back ends
answer. The form is a debugging view of the IR, and it answers the other question: what is this
value, exactly and briefly. A reader who unifies the two changes what a program prints, so they are
kept apart deliberately, and a lowering written in YEV has to reproduce the form's rule, not `print`'s.

Infinity and NaN cannot reach the form from a literal, so the form has no text of its own for either.
`1e400` in a source file is refused by the lexer (`YEV1003`, "not a number this compiler can
represent"), and `float_parse` answers `none` for `1e400`, `nan` and `-inf` alike - a literal cannot
parse to either value. A runtime value cannot be one either, because a division by zero stops rather
than answering an infinity. What the form would write for them is therefore a question no source file
can ask, and the float rule above is complete for what one can write.

### Instructions with no source text of their own

Some instructions the lowering writes are not written anywhere in the source. Each takes a range
from something else, and the sentence above ("the range it was emitted from") is what each of these
is measured against, so the exceptions are here in one place rather than in a comment where each was
found.

| instruction | what it is | the range it takes | why |
| --- | --- | --- | --- |
| `param` | a function's parameter | `0..0` | the parameter is named in the header, not in the body; the form has no span for it |
| `phi` | a value carried to a join | the construct that made the join - a `for` over `[1, 2]` writes `phi .. 15..169`, the statement | the join is the construct's, not any expression's |
| `jump` | the end of a block that falls through | the construct that ends it - the same `for` writes `jump b1 0..33` | same |
| `branch` | a test and two edges | the construct that branches - `branch v12 b2 b3 15..169` | same |
| `length`, `- 1`, the index arithmetic | the iterator protocol of a `for` | the statement that runs the loop | the protocol is the statement's, not the source's |
| `range_from`, `range_to` | the two bounds of a range, read out of the value | the last expression of the loop head's subtree - `for (i in range(0, 3))` writes both at `19..20`, where the `3` is | the compiler writes them where it was looking last, which is the end of the value it read, not the head |
| `at` | the element a list holds at the step's index | where the loop's item is written - `for (item in [1, 2])` writes it at `5..9`, the `item` | the item is what that element is, and the tree prints the name in text and the statement's range, so the name's range is read from the source |
| `const unit` | the value a statement answers | the statement's range - `v1 const unit 73..86` | the statement is what answers it |
| the zero of a negation | `-x` as `0 - x` | the operand's range - `v6 const int 0 199..200` | the zero is the operand's value, written where the operand is |

A range in that table that is decided by something other than the sentence on line 32 is the
exception written down, and a fourth kind of synthesised instruction belongs in the same table rather
than in a comment.

### How an assignment is written

Outside a loop an assignment emits nothing. The name holds the value the right-hand side produced,
and every later read of the name answers that value:

    var i = 0;
    i = 5;
    print(i);        v1 const int 5 15..16
                     print (v1) 18..26

A `var` is a `let` to this lowering: `Stmt::Let kind var name ..` has the same shape as
`Stmt::Let kind let`, and the local line is written the same way. Inside a loop the same assignment is
a different thing - the loop carries the name - and that is not built yet.

### How an `if` is written

`if (cond) { .. } else { .. }` is a branch, a block for each arm, and a block the arms join in. The
blocks are numbered from the count of the ones already open, so an `if` inside an arm numbers its own
after its parent's.

    block 0 8..21
      v2 bin == v0 v1 15..21
      branch v2 b1 b2 20..21      <- the branch carries the range of the last expression lowered
    block 1 27..35                <- the `then` arm
      print (v3) 27..35
      jump b2 27..35              <- the jump carries the range of the arm's last statement
    block 2 39..47                <- with no `else`, the join is the arm's own block number + 1
      return 39..47

- an `if` with no `else` branches to the join directly, so the join takes the `else` block's number;
- an arm that ends with a `return` has already left, and no `jump` is written after it;
- the last statement of the arm that runs last is what the construct leaves behind: `main`'s implicit
  `return` carries that range, not the range of the `if`.

### How a `for` is written

`for (item in <range>) { .. }` is not a construct of its own: the compiler writes the loop a `while`
has - the preheader, the header, the body, the exit - with a counter one behind the item and the item
bound at the top of the body.

    for (i in range(0, 3)) { print(i); }
      block 0 0..40                  <- the preheader: the range, its two bounds, the counter
        v2 range v0 v1 10..21
        v3 range_from v2 19..20      <- the bounds, at the range the compiler was looking at last
        v4 range_to v2 19..20
        v5 const int 1 0..40
        v6 bin - v3 v5 0..40         <- the counter starts one behind the first item
        v7 copy v6 0..40
        jump b1 0..40
      block 1 0..40                  <- the header: the counter named again, the test, the two edges
        v8 phi 496e743634 (b0:v7,b2:v16) 0..40
        v9 const int 1 0..40
        v10 bin + v8 v9 0..40
        v11 bin < v10 v4 0..40
        v12 copy v8 0..40
        branch v11 b2 b3 0..40
      block 2 0..40                  <- the body: the step, the item, the statements, the edge back
        v13 const int 1 0..40
        v14 bin + v8 v13 0..40
        print (v14) 29..37
        v15 const unit 29..37
        v16 copy v14 29..37
        jump b1 29..37
      block 3 29..37
        v17 phi 496e743634 (b1:v12) 29..37
        return 29..37

- the loop is named `#for<k>`, and `k` counts the loops the function has written so far, so two loops
  in one function are `#for0` and `#for1`; `#for0.from`, `#for0.to` and `#for0.index` each get a
  `local` line of their own, at the value they are bound to;
- the counter is the only name the loop carries: the header's `phi` takes the preheader's `copy` and
  the body's, and the exit's takes the header's;
- the counter's next value is the item just computed, so the body's `copy` names the item's value;
- the loop head's value is read once, before the counter starts, so a range walked twice is walked
  from the same value both times (`a_range_is_a_value`);
- what the loop leaves behind is the last statement of its body, which is the range `main`'s implicit
  `return` carries;
- a name the body assigns is carried the way a `while` carries one - the counter is the first name
  carried and the body's own names follow it, in the order the body first assigns them - so a `for`
  whose body adds into a `var` writes a `phi` for the counter and one for that name.

A list is walked by another protocol, and the blocks and markers are the same; what differs is the
preheader and the item:

    for (i in [1, 2]) { print(i); }
      local 23666f72302e6974656d73 5b496e7436345d v3   <- `#for0.items`, the value the loop was given
      local 23666f72302e636f756e74 496e743634 v4       <- `#for0.count`, read before the first turn
      block 0 8..46
        v3 list 5b496e7436345d (v1,v2) 21..27
        v4 length v3 11..46                            <- the count, at the statement's range
        v5 const int -1 11..46                         <- the counter starts at -1, not at a bound
        v6 copy v5 11..46
        jump b1 11..46
      block 2 ...
        v12 bin + v7 v11 11..46                        <- the step
        v13 at v3 v12 16..17                           <- the item, at the name's own range
        print (v13) 35..43

- the test is `bin < v<step> v<count>`, and the item is `at v<items> v<step>`;
- the item's type is the list's element type, so a text list binds a `String`;
- the item's range is the one range in the form that is read from the source rather than from the
  tree: the tree prints the item's name in text and gives the statement's range, so the program
  reads the name's own range out of the loop head - past `for`, the spaces and the `(`.

A map is walked over its keys, which are read out into a list before the loop starts:

    let m: Map<String, Int64> = ["a": 1, "b": 2];
    for (k in m) { print(k); }
      local 6d 4d61703c537472696e672c20496e7436343e v4   <- the type the `let` wrote
      v4 map 4d61703c... (v0,v2) (v1,v3) 28..44            <- the keys, then the values
      v5 map_keys v4 56..57                                <- the keys, at the map's own range
      local 23666f72302e6974656d73 5b537472696e675d v5    <- the list the loop walks
      v6 length v5 46..76

- the map's type is the one the `let` wrote, and the tree prints an annotation without the space a
  generic type is written with, so the program puts it back (`Map<String,Int64>` is written
  `Map<String, Int64>`);
- `#for0.items` is the key list, its type is `[<key type>]`, and the item is a key;
- the rest is the list's protocol.

A `for` over a set is a named follow-on, not a limitation of this shape: a set literal is a list
written under a `Set` type, so the form writes a `set` instruction for it, and that is not built -
a file with one is not answered at all.

### How a function is written

A function is a header, its locals, and block 0. Value numbers, locals and the block restart at each
function, and the module line counts the functions, with a set of top-level statements counting as
`main`.

    fn 7477696365 params (Int64) result Int64      <- the types in the spelling the source used
      local 6e 496e743634 v0                       <- the name and the type in hex
      block 0 0..45
        v0 param 0 0..0                            <- a parameter, at 0..0
        v1 const int 2 43..44
        v2 bin * v0 v1 39..44
        return v2 32..45                           <- a return with a value

- a parameter is `v<k> param <index> 0..0` and also a `local` line with its type;
- `return` is one rule with a case: `return v<k> <statement range>` when it has a value,
  `return <statement range>` when it has not, and `main`'s implicit return is the second case;
- a statement after a `return` cannot run and is not lowered, so the body ends at the return;
- a call to a function the file declares is
  `v<k> call <hex> (v0,v1) offset <call start> line <line> <call span>`, where `line` is the source
  line of the offset: lines count from 1 and a `\r\n` is one line ending. The line is a property of
  the source, not of the tree, so the program reads both - which is also what the compiler itself
  has when it lowers its own source;
- a call to a name the file does not declare and this lowering does not build (`assert`, `panic`,
  `len`, ...) is not built: the program says `uncovered`.

### How a comparison is written

The IR has `<` and `<=` and no `>` or `>=`. A comparison written the other way round is the mirrored
one with its operands swapped, and it keeps the range of the whole expression:

    print(3 > 2);   v14 bin < v13 v12 116..121     (3 at v12, 2 at v13)

The operands go on the mirrored instruction the other way round: the right operand becomes the first
operand of `<` and the left operand the second. `a_remainder_at_the_edge_of_the_range` and
`number_ordering` are the cases that say so, and
`the_form_writes_no_comparison_the_ir_does_not_have` in `compiler/tests/lower_form.rs` is the guard -
it fails on any `bin >` or `bin >=` in the form over the whole corpus, because a widening that wrote
one would still agree with itself on every case that has no `>`.

`==` and `!=` are written as they are.

### How a negation is written

`-x` is not an instruction of its own: it is a zero of the operand's type and a subtraction from it.

    print(1 - -1);     v5 const int 1 199..200
                       v6 const int 0 199..200     <- the zero, at the operand's range
                       v7 bin - v6 v5 198..200     <- the subtraction, at the `-`'s range

The zero has the operand's type: `const int 0` for an `Int64`, `const float 0.0` for a `Float64`,
and the type of a name is the type it was bound with. A negated operand of any other type - a text,
say - is not built.
