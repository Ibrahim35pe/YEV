//! The lowering in YEV, held to `yev lower` case by case.
//!
//! `bootstrap/lower/lower.yev` reads the `yev ast` form of a file and writes the lowering form
//! `docs/bootstrap/lower.md` describes. It claims the cases whose whole tree it builds - literals,
//! names, arithmetic and a comparison, the five builtins `print`, `text_slice`, `text_byte`,
//! `text_length` and `range`, a map, a function the file declares, a `let`, an assignment, an `if`,
//! a `while` and a `for` over a range, a list or a map - seventy-eight of the corpus's 548, and says `uncovered` for every
//! other file rather than guessing at a form it does not build.
//!
//! Two tests: the first holds the claimed cases to `yev lower` byte for byte, and the second is what
//! keeps a case from being claimed by accident - it runs every case in the corpus and requires that
//! the program either answers the form the compiler answers or says `uncovered`.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 563;

/// The cases `yev lower` lowers at all, pinned: a case that starts or stops lowering without this
/// number moving is a change to what the lowering in YEV is measured against.
const LOWERING: usize = 157;

/// The cases whose expected answer is a refusal, with the refusal's own words.
///
/// A case that is not claimed has to answer `uncovered`, and until this list existed nothing said
/// *which* refusal or *which* case: a construct the walk cannot lower could be taught by accident and
/// the case would move from the refusal to a form with nothing recording that it had ever refused.
/// These are the refusals that are deliberate - the walk knows the construct and says so - and the
/// day one is taught, the diff is this list, not a silent change of answer.
///
/// The words are the whole answer, tree line included: a refusal names where it happened, and a
/// refusal that starts naming somewhere else is a different refusal.
///
/// The rule for joining this list: a case joins it when the refusal is intended, and a case that is
/// merely not yet lowered must not join it. A construct the walk has not been taught is supposed to
/// become a form, and pinning it would turn that into a two-line diff and hide the day it arrives.
const REFUSED: [(&str, &str); 1] = [(
    "a_break_ends_a_while_that_can_only_end_that_way.yev",
    "uncovered main tree line 2",
)];

/// The cases the lowering in YEV claims, pinned. Every one of them is compared with `yev lower`.
const CLAIMED: [&str; 97] = [
    "a_block_that_returns_leaves_the_function.yev",
    "a_divisor_that_propagation_makes_zero.yev",
    "a_float_division_by_zero_stops.yev",
    "a_float_that_leaves_its_range_stops.yev",
    "a_join_of_two_texts_keeps_both_in_order.yev",
    "a_key_written_twice_keeps_its_place.yev",
    "a_list_comparison_reads_every_element.yev",
    "a_loop_that_cannot_leave_still_stops_at_the_depth_limit.yev",
    "a_loop_that_cannot_leave_still_stops_on_a_division.yev",
    "a_loop_that_cannot_leave_still_stops_on_an_overflow.yev",
    "a_loop_that_never_ends_is_stopped.yev",
    "a_map_and_a_set_are_compared_by_what_they_hold.yev",
    "a_map_is_walked_over_its_keys.yev",
    "a_negative_float_division_by_zero_stops.yev",
    "a_negative_float_is_the_number_it_writes.yev",
    "a_parameter_change_declares_a_var.yev",
    "a_position_at_the_length_is_past_the_last_value.yev",
    "a_pub_declaration_is_callable_in_its_own_module.yev",
    "a_range_a_loop_was_given_does_not_change.yev",
    "a_range_is_a_value.yev",
    "a_recursion_at_the_depth_the_language_allows_answers.yev",
    "a_relative_path_is_written_in_the_directory_the_run_was_given.yev",
    "a_remainder_at_the_edge_of_the_range.yev",
    "a_remainder_by_zero_stops.yev",
    "a_remainder_takes_the_dividend_sign.yev",
    "a_scope_releases_the_file_it_opened.yev",
    "a_statement_after_a_return_never_runs.yev",
    "a_struct_built_positionally_compares_every_field.yev",
    "a_struct_inside_a_struct_keeps_every_slot.yev",
    "a_subsequence_of_structs_copies_every_slot.yev",
    "a_sum_that_propagation_makes_overflow.yev",
    "a_text_built_a_piece_at_a_time_in_a_loop.yev",
    "a_type_that_asks_for_its_description_runs.yev",
    "a_zero_over_zero_stops.yev",
    "an_empty_list_assigned_to_a_name_keeps_the_statement_range.yev",
    "an_empty_option_of_a_handle_holds_no_handle.yev",
    "an_enum_comparison_reads_its_case.yev",
    "an_if_at_the_end_of_a_function_carries_only_its_own_names.yev",
    "an_index_that_propagation_puts_past_the_end.yev",
    "an_optional_comparison_reads_the_tag_and_the_value.yev",
    "an_overflowing_division_stops.yev",
    "an_overload_set_is_told_apart_by_arity.yev",
    "arabic_identifiers.yev",
    "booleans.yev",
    "case_sensitive.yev",
    "comments.yev",
    "const_binding.yev",
    "convert_a_fraction_out_of_range.yev",
    "convert_a_fraction_truncates.yev",
    "convert_a_negative_fraction_below_the_range_stops.yev",
    "convert_a_negative_value_computed_at_run_time_stops.yev",
    "convert_a_value_at_run_time_truncates.yev",
    "convert_a_whole_number_at_run_time_widens.yev",
    "convert_the_top_of_int64_is_out_of_range.yev",
    "destructuring_a_case_field.yev",
    "division_by_zero.yev",
    "doc_comments.yev",
    "enum_and_match.yev",
    "enum_case_without_fields.yev",
    "escapes.yev",
    "exponent_forms.yev",
    "float_arithmetic_and_comparisons.yev",
    "float_forms.yev",
    "for_over_list.yev",
    "for_over_range.yev",
    "list_index.yev",
    "list_is_a_value.yev",
    "list_literal.yev",
    "list_position_out_of_range.yev",
    "match_binding_and_wildcard.yev",
    "multiline_text.yev",
    "number_bases.yev",
    "number_ordering.yev",
    "optional_fallback.yev",
    "precedence.yev",
    "print_text.yev",
    "push_answers_a_new_list.yev",
    "pushing_a_struct_keeps_every_slot.yev",
    "recursion_before_declaration.yev",
    "reserved_word_neighbours.yev",
    "runaway_recursion.yev",
    "text_byte_past_the_end.yev",
    "text_byte_reads_one_byte.yev",
    "text_equality_after_a_choice.yev",
    "text_equality_reads_every_byte.yev",
    "text_equality_through_a_parameter.yev",
    "text_keeps_whitespace.yev",
    "text_length_counts_bytes.yev",
    "text_slice_inside_a_character.yev",
    "text_slice_inside_a_four_byte_character.yev",
    "text_slice_inside_a_three_byte_character.yev",
    "text_slice_is_a_range_of_bytes.yev",
    "text_slice_past_the_end.yev",
    "text_slice_starts_inside_a_character.yev",
    "text_slice_that_ends_before_it_starts.yev",
    "var_reassignment.yev",
    "whitespace_free.yev",
];

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases")
}

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

fn program() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/lower/lower.yev"),
    )
    .expect("the lowering is there")
}

/// What `yev <command>` writes for a case, or nothing when it refuses it.
fn run(command: &str, path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(command)
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

/// The lowering in YEV, built with the path of the file it reads written into it.
///
/// The directory is named by the helper, not by the caller. `common::scratch` wipes the directory it
/// answers, so two callers sharing one name wipe each other's tree between the write and the run:
/// measured on this file at `--test-threads=5`, eight of twenty runs compared a case against another
/// case's tree. Taking the name away is the whole of the fix - there is then nothing to share, and
/// nothing a caller can get wrong.
fn built() -> (common::Scratch, PathBuf, PathBuf, PathBuf) {
    let directory = common::scratch();
    let tree = directory.join("tree.txt");
    let source = directory.join("source.txt");
    let program_path = directory.join("lower.yev");
    // The third input sits beside the other two, in this test's own directory.
    let types = source.with_file_name("types.txt");
    std::fs::write(
        &program_path,
        program()
            .replace("/yev/lower/tree.txt", &tree.display().to_string())
            .replace("/yev/lower/source.txt", &source.display().to_string())
            .replace("/yev/lower/types.txt", &types.display().to_string()),
    )
    .expect("the lowering is written");
    let binary = directory.join("lower");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the lowering builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    // The directory travels with the paths: it holds the program, the binary and the two files the
    // lowering writes, so dropping it here would delete all four before the caller used them.
    (directory, tree, source, binary)
}

/// What the lowering in YEV writes for a case, with the tree of that case in front of it.
fn lowered(tree: &Path, source: &Path, binary: &Path, path: &Path) -> String {
    let ast = run("ast", path).expect("a case the lowering is run on parses");
    std::fs::write(tree, ast).expect("the tree is written");
    std::fs::copy(path, source).expect("the source is written");
    // The types, for the cases the checker accepts: a case it refuses has no table, and the
    // lowering then answers from the tree alone or says `uncovered`.
    let types = source.with_file_name("types.txt");
    let table = run("typetable", path).unwrap_or_default();
    std::fs::write(types, table).expect("the table is written");
    let run = common::output(binary, None).expect("the lowering runs");
    String::from_utf8_lossy(&run.stdout).to_string()
}

/// Two tests asking for the lowering get two directories, which is the property the fix rests on.
///
/// This does not measure the race - a race is timing, and timing in a test is a test that measures
/// the box. It measures the thing the race needed: that no two callers share a directory, because
/// `common::scratch` wipes the directory it answers, so a shared name is one test wiping another's
/// tree between the write and the run.
#[test]
fn two_tests_get_two_directories() {
    let one = built();
    let other = built();
    assert_ne!(one.1, other.1, "two callers share one tree file");
    assert_ne!(one.3, other.3, "two callers share one binary");
    // The second call wipes only its own directory: the first caller's built lowering is still
    // there, which is what a shared name would have taken away between the first caller's write and
    // its run. The tree and source files are outputs of the lowering, so they exist only after it
    // has run, and the binary is the one thing `built` itself leaves behind.
    assert!(
        one.3.exists(),
        "the second call wiped the first caller's build: {}",
        one.3.display()
    );
}

#[test]
fn the_lowering_in_yev_answers_the_cases_it_claims() {
    let (_directory, tree, source, binary) = built();
    let mut defects: Vec<String> = Vec::new();
    let mut answered = 0usize;
    for name in CLAIMED {
        let path = directory().join(name);
        let Some(want) = run("lower", &path) else {
            defects.push(format!("{name}: the compiler does not lower it"));
            continue;
        };
        let got = lowered(&tree, &source, &binary, &path);
        if difference(&got, &want).is_none() {
            answered += 1;
        } else {
            defects.push(format!(
                "{name}:\n  the lowering in YEV wrote:\n{}\n  and `yev lower` wrote:\n{}",
                got.replace('\n', "\n  "),
                want.replace('\n', "\n  ")
            ));
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert_eq!(answered, CLAIMED.len(), "every claimed case is answered");
}

#[test]
fn the_lowering_in_yev_claims_nothing_it_does_not_answer() {
    let (_directory, tree, source, binary) = built();
    let mut lowering = 0usize;
    let mut claimed: Vec<String> = Vec::new();
    for path in cases() {
        let Some(want) = run("lower", &path) else {
            continue;
        };
        lowering += 1;
        let got = lowered(&tree, &source, &binary, &path);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        if difference(&got, &want).is_none() {
            claimed.push(name);
        } else {
            // A refusal names where it happened - the function and the tree line - so the test
            // holds it to the word and to nothing after it being a form.
            assert!(
                got.starts_with("uncovered"),
                "{name}: the lowering in YEV answered a form it does not build: {got}"
            );
            // A refusal that is deliberate is held to its words: teaching the construct must move
            // this list rather than change the answer quietly.
            if let Some((_, expected)) = REFUSED.iter().find(|(case, _)| *case == name) {
                assert_eq!(
                    got.trim(),
                    *expected,
                    "{name}: the refusal is not the one this corpus records"
                );
            }
        }
    }
    assert_eq!(lowering, LOWERING, "the corpus lowers");
    assert_eq!(claimed, CLAIMED, "the cases the lowering in YEV answers");
    assert_eq!(CASES, cases().len(), "the corpus is the corpus");
}

/// How two forms differ, or nothing when they are the same.
///
/// The comparison is a function so that it can be tested on a form written here: a harness that
/// compares two texts and always answers "the same" would pass every case and say nothing.
fn difference(got: &str, want: &str) -> Option<String> {
    if got == want {
        return None;
    }
    let mut line = 1usize;
    let mut left = got.lines();
    let mut right = want.lines();
    loop {
        match (left.next(), right.next()) {
            (None, None) => {
                return Some("the forms are the same text with different line endings".to_string())
            }
            (a, b) if a == b => line += 1,
            (a, b) => {
                return Some(format!(
                    "line {line}: the lowering in YEV wrote {:?} and `yev lower` wrote {:?}",
                    a.unwrap_or("<nothing>"),
                    b.unwrap_or("<nothing>")
                ))
            }
        }
    }
}

/// The harness notices a form that differs by one byte. Written here rather than taken from a case,
/// because the thing being tested is the comparison, not the compiler.
#[test]
fn the_harness_reports_a_form_that_differs_by_one_byte() {
    let want = "module structs 0 enums 0 functions 1\n  block 0 8..23\n    v0 const int 1 8..9\n";
    assert!(
        difference(want, want).is_none(),
        "the same form is the same form"
    );
    let one_byte = want.replace("8..9", "8..8");
    let found = difference(&one_byte, want).expect("a form that differs by one byte is a mismatch");
    assert!(found.contains("line 3"), "{found}");
    let missing = want.lines().take(2).collect::<Vec<_>>().join("\n");
    assert!(
        difference(&missing, want).is_some(),
        "a form that stops early is a mismatch"
    );
    let longer = format!("{want}    v1 const unit 0..0\n");
    assert!(
        difference(&longer, want).is_some(),
        "a form with an extra line is a mismatch"
    );
}

/// The harness notices a tree and a source that do not belong together: the source is read, so a
/// case run with another case's source is a run against another program.
#[test]
fn the_harness_reports_a_source_from_another_case() {
    let (_directory, tree, source, binary) = built();
    // A case whose form names a line - a call to a function the file declares - because that is
    // where the source is read at all.
    let first = directory().join("runaway_recursion.yev");
    let second = directory().join(CLAIMED[0]);
    let Some(want) = run("lower", &first) else {
        panic!("the first claimed case lowers");
    };
    let own = lowered(&tree, &source, &binary, &first);
    assert!(
        difference(&own, &want).is_none(),
        "a case against its own source answers its form"
    );
    // The tree of the first case, the source of the second.
    let ast = run("ast", &first).expect("the first case parses");
    std::fs::write(&tree, ast).expect("the tree is written");
    std::fs::copy(&second, &source).expect("the other source is written");
    let run_out = common::output(&binary, None).expect("the lowering runs");
    let got = String::from_utf8_lossy(&run_out.stdout).to_string();
    assert!(
        difference(&got, &want).is_some(),
        "a case run against another case's source must not answer the same form"
    );
}

/// A `while`, written here because no case in the corpus has one this lowering builds yet: the loops
/// there carry more than a name or use a `break`. Two programs, because they are two forms - one whose
/// body assigns nothing, one that carries a name through a `phi`, one that carries two, and one that
/// leaves through a `break`.
/// A `for` over a range, written here for the shapes the corpus does not have: the loop head's own
/// `range(..)`, and two loops in one function, which is where `#for1` and the second loop's blocks
/// come from.
#[test]
fn a_for_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "for (i in range(0, 2)) {\n  print(i);\n}\n",
        "for (i in range(0, 2)) {\n  print(1);\n}\nfor (j in range(0, 2)) {\n  print(j);\n}\n",
        // A list: the loop walks the value once, counts it, and reads the item out at the step's
        // index - written where the item's name is, which the tree does not print.
        "for (i in [1, 2]) {\n  print(i);\n}\n",
        "let xs = [1, 2];\nfor (i in xs) {\n  print(i);\n}\n",
        "for (s in [\"a\", \"bb\"]) {\n  print(s);\n}\n",
        // A map is walked over its keys, read out into a list before the loop starts.
        "let m: Map<String, Int64> = [\"a\": 1, \"b\": 2];\nfor (k in m) {\n  print(k);\n}\n",
        // A body that assigns: the name it assigns is carried through the loop the way a `while`
        // carries one, and the loop's own counter is the first name carried.
        "var t = 0;\nfor (i in range(0, 2)) {\n  t = t + i;\n}\nprint(t);\n",
        "var t = 0;\nvar u = 1;\nfor (i in [1, 2]) {\n  t = t + i;\n  u = u * i;\n}\nprint(t);\n",
    ];
    for program in programs {
        let path = source.with_file_name("for.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_match_is_written() {
    let (_directory, tree, source, binary) = built();
    // One, two and three arms on purpose: the blocks are numbered tests first, then the bodies,
    // then the trap, and every corpus case has three arms - an off-by-one at one or two arms is
    // invisible to all of them.
    let programs = [
        "enum S {\n    A,\n    B,\n}\n\nfn f(s: S) -> Int64 {\n    match s {\n        when A { return 1; }\n        when B { return 2; }\n    }\n}\n\nprint(f(A));\n",
        "enum S {\n    A(x: Int64),\n    B,\n    C,\n}\n\nfn f(s: S) -> Int64 {\n    match s {\n        when A(x) { return x; }\n        when B { return 2; }\n        when C { return 3; }\n    }\n}\n\nprint(f(A(7)));\n",
        "enum S {\n    A,\n}\n\nfn f(s: S) -> Int64 {\n    match s {\n        when A { return 1; }\n    }\n}\n\nprint(f(A));\n",
    ];
    for program in programs {
        let path = source.with_file_name("match.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn an_enum_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // The module line counts it and one line names its cases in declaration order, each with
        // its field types - a case with no field is `()`.
        "enum Shape {\n    Circle(radius: Int64),\n    Dot,\n}\n\nprint(1);\n",
        // A call whose callee names a case builds one: `case <enum> <case> (values)`, and the case
        // does not carry its enum, so the declaration is what says which one it belongs to.
        "enum Shape {\n    Circle(radius: Int64),\n    Dot,\n}\n\nfn take(s: Shape) -> Int64 {\n    return 1;\n}\n\nprint(take(Circle(2)));\n",
        "enum Shape {\n    Circle(radius: Int64),\n    Dot,\n}\n\nfn take(s: Shape) -> Int64 {\n    return 2;\n}\n\nprint(take(Dot));\n",
    ];
    for program in programs {
        let path = source.with_file_name("enum.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_struct_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // The module line counts it, its own line names its fields in declaration order, a
        // construction is `build` and a field read is `field <value> <slot>`.
        "struct P {\n    x: Int64,\n    y: Int64,\n}\n\nprint(P(1, 2).y);\n",
        // The slot is the field's place in the declaration, not its name's: the second field of
        // two is slot 1 whether it is called `y` or anything else.
        "struct P {\n    y: Int64,\n    x: Int64,\n}\n\nprint(P(1, 2).x);\n",
    ];
    for program in programs {
        let path = source.with_file_name("struct.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn an_empty_loop_body_takes_the_conditions_range() {
    let (_directory, tree, source, binary) = built();
    // The detection is the part that was wrong twice: a loop whose body is empty is told apart from
    // one whose body is a single statement by what follows the condition in the tree, and both
    // shapes are compared here so the detector cannot pass by rewriting the wrong loop's span.
    let programs = [
        "while (true) {\n}\nprint(1);\n",
        "var i = 0;\nwhile (i < 2) {\n    print(i);\n    i = i + 1;\n}\n",
    ];
    for program in programs {
        let path = source.with_file_name("empty-body.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_boolean_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // A boolean literal is a constant and the tree prints its value itself.
        "let b = true;\nprint(b);\n",
        "let b = false;\nprint(b);\n",
        "fn f(c: Bool) -> Int64 {\n    if (c) { return 1; }\n    return 0;\n}\n\nprint(f(true), f(false));\n",
    ];
    for program in programs {
        let path = source.with_file_name("boolean.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_signature_is_written() {
    let (_directory, tree, source, binary) = built();
    // A signature names its types the way a `let` annotation does, so a generic in one is written
    // in the form's spelling - `List<String>` is `[String]`, in the header and in the parameter's
    // own local. No corpus case had a generic in a signature until the fixed point found this.
    let programs = [
        "fn keep(xs: List<String>) -> List<String> {\n    return xs;\n}\n\nprint(len(keep([\"a\"])));\n",
        "fn first(xs: List<Int64>) -> Int64 {\n    return xs[0];\n}\n\nprint(first([4, 5]));\n",
    ];
    for program in programs {
        let path = source.with_file_name("signature.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn an_optional_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // `some` is one instruction; `none` carries the place's type and keeps the place's range.
        "let present: ?Int64 = some(3);\nlet absent: ?Int64 = none;\nprint(present ?? 1, absent ?? 2);\n",
        // `??` is `is_some`, a branch, `unwrap` on the some side and the right value copied on the
        // other, joined by a phi.
        "let present: ?Int64 = some(3);\nprint(present ?? 0);\n",
        "let absent: ?Int64 = none;\nprint(absent ?? 7);\n",
    ];
    for program in programs {
        let path = source.with_file_name("optional.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_conversion_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // A whole number widened to a fraction, and a fraction cut towards zero: `convert <value>
        // <type>`, written where the whole `x as T` is.
        "let whole = [7];\nprint(whole[0] as Float64);\n",
        "let values = [2.7, -2.7];\nprint(values[1] as Int64);\n",
    ];
    for program in programs {
        let path = source.with_file_name("convert.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_push_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // `push` is a value operation: `append <list> <value>`, and neither name it is given
        // changes.
        "let xs = [1, 2];\nlet ys = push(xs, 3);\nprint(len(ys));\n",
        // A list of no values says what it holds in the place it is written in, and keeps that
        // place's range rather than the brackets' own.
        "var counted: List<Int64> = [];\nfor (n in [4, 5]) {\n  counted = push(counted, n);\n}\nprint(len(counted));\n",
    ];
    for program in programs {
        let path = source.with_file_name("push.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn an_index_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        // A position written as a constant and a position read from a name: `at <list> <index>`,
        // written where the whole `items[i]` is rather than where the position is.
        "let items: List<Int64> = [1, 2, 3];\nprint(items[1]);\n",
        "let items: List<Int64> = [1, 2, 3];\nvar last = 2;\nprint(items[last]);\n",
        // A position equal to the length is past the last value, and the form writes the read
        // anyway: the fault is the runtime's answer, not the lowering's refusal.
        "var xs = [10, 20, 30];\nprint(xs[len(xs)]);\n",
    ];
    for program in programs {
        let path = source.with_file_name("index.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

/// An `if` that assigns a name: the compiler copies the value the name holds on the way in, each
/// arm's value at the end of that arm, and writes a `phi` at the join. Written here because no case
/// in the corpus assigns inside an `if`. The shapes are separate on purpose - both arms assigning,
/// one arm assigning with an `else`, one arm assigning without one, and the same `if` inside a
/// `while`, where the block numbers come from the blocks already open and the loop's back edge
/// leaves from the `if`'s join rather than from the loop's own body block.
#[test]
fn an_if_carry_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "var x = 0;\nif (1 < 2) {\n  x = 1;\n} else {\n  x = 2;\n}\nprint(x);\n",
        // One arm assigns, with an `else`: the `phi` takes the then arm's copy and the value the
        // else arm's body left the name holding.
        "var x = 0;\nif (1 < 2) {\n  x = 1;\n} else {\n  print(2);\n}\nprint(x);\n",
        // One arm assigns, with no `else`: the value the name holds on the way in is copied before
        // the branch, and the `phi` takes that copy on the false path. The pair with the program
        // above is the guard on `has_else`: a reading that takes the two for one form writes one of
        // them wrong, and it writes it wrong here.
        "var x = 0;\nif (1 < 2) {\n  x = 1;\n}\nprint(x);\n",
        // The same `if` inside a `while`: its blocks are numbered after the loop's three, and the
        // loop's back edge leaves from the join. A walk that numbers blocks by what it has written
        // so far - empty, in a loop body - collides with the loop's own blocks here.
        "var x = 0;\nvar i = 0;\nwhile (i < 3) {\n  if (i < 2) {\n    x = x + 1;\n  }\n  i = i + 1;\n}\nprint(x);\n",
        // Two names carried by one `if`, and a name the `if` does not assign: only the assigned
        // names are carried, so a scan that reaches past the arms carries `i` as well and the form
        // gains a local the compiler does not write.
        "var x = 0;\nvar y = 1;\nvar i = 0;\nwhile (i < 2) {\n  if (i < 1) {\n    x = 1;\n    y = 2;\n  }\n  i = i + 1;\n}\nprint(x, y);\n",
    ];
    for program in programs {
        let path = source.with_file_name("ifcarry.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

/// A name a loop carries, and where its declaration lines land.
///
/// The loop's carried names are declared at its header, and a construct nested in the loop closes
/// before the loop does - so a `phi`'s incoming names the block the arm or body actually ended in,
/// and the declarations are written in the order the constructs close rather than the order they
/// are walked. Every one of these programs differs from the others only in where the second
/// assignment sits, which is what makes a wrong bound visible: the first carries a name the loop
/// assigns, the second a name assigned after the loop, the third a loop inside an `if` with the
/// assignment after the loop, the fourth an `if` inside a loop with the assignment after the `if`.
#[test]
fn a_loop_carry_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "fn f() -> Int64 {\n    var x = 0;\n    var y = 0;\n    var i = 0;\n    while (i < 3) {\n        x = x + 1;\n        i = i + 1;\n    }\n    y = x + 1;\n    return y;\n}\n\nprint(f());\n",
        "fn f(c: Bool) -> Int64 {\n    var x = 0;\n    var y = 0;\n    var i = 0;\n    if (c) {\n        while (i < 3) {\n            x = x + 1;\n            i = i + 1;\n        }\n        y = x + 1;\n    }\n    return y;\n}\n\nprint(f(true), f(false));\n",
        "fn f(c: Bool) -> Int64 {\n    var x = 0;\n    var y = 0;\n    var i = 0;\n    while (i < 3) {\n        if (c) {\n            x = x + 1;\n        }\n        y = y + 1;\n        i = i + 1;\n    }\n    return y;\n}\n\nprint(f(true), f(false));\n",
        // Two loops in one function: the second is entered from the block the first left through,
        // which is not `header - 1` once the first loop has opened blocks.
        "fn f() -> Int64 {\n    var x = 0;\n    var i = 0;\n    while (i < 2) {\n        x = x + 1;\n        i = i + 1;\n    }\n    var j = 0;\n    while (j < 2) {\n        x = x + 2;\n        j = j + 1;\n    }\n    return x;\n}\n\nprint(f());\n",
    ];
    for program in programs {
        let path = source.with_file_name("loopcarry.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

/// A call to `int_text`, the builtin that writes a number as text. Written here because the corpus
/// has no case that calls it, and the lowering's own `span_text` does - which is where the fixed
/// point stopped on it. A builtin is one instruction, `int_text <value>`, and its range is the
/// call's, not the argument's.
#[test]
fn an_int_text_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "print(int_text(7));\n",
        "fn f(start: Int64) -> String {\n    return int_text(start);\n}\n\nprint(f(1));\n",
        // A number written into text and joined to a literal, which is the shape the lowering's own
        // `span_text` has.
        "fn f(start: Int64, end: Int64) -> String {\n    return int_text(start) + \"..\" + int_text(end);\n}\n\nprint(f(1, 2));\n",
    ];
    for program in programs {
        let path = source.with_file_name("inttext.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

/// A call to `float_parse` and a call to `float_text`, the two builtins that turn text into a float
/// and a float into text. Written here because no corpus case calls either, and the lowering's own
/// `Expr::Float` does - which is where the fixed point would have stopped next. Both are one
/// instruction carrying the call's range.
#[test]
fn a_float_builtin_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "fn f(t: String) -> Float64 {\n    let n:? Float64 = float_parse(t);\n    return 1.5;\n}\n\nprint(f(\"2.5\"));\n",
        "fn f(n: Float64) -> String {\n    return float_text(n);\n}\n\nprint(f(1.5));\n",
        // The pair as the lowering's own `Expr::Float` uses them: parse the payload, write it back.
        "fn f(payload: String) -> String {\n    let parsed:? Float64 = float_parse(payload);\n    return float_text(1.5);\n}\n\nprint(f(\"1.5\"));\n",
    ];
    for program in programs {
        let path = source.with_file_name("floatbuiltin.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

#[test]
fn a_while_is_written() {
    let (_directory, tree, source, binary) = built();
    let programs = [
        "var i = 0;\nwhile (i < 3) {\n  print(1);\n}\nprint(2);\n",
        "var i = 0;\nwhile (i < 3) {\n  i = i + 1;\n}\nprint(i);\n",
        "var i = 0;\nvar j = 1;\nwhile (i < 3) {\n  i = i + 1;\n  j = j + i;\n}\nprint(j);\n",
        "var i = 0;\nwhile (i < 3) {\n  i = i + 1;\n  break;\n}\nprint(i);\n",
        // A loop the program ends with: what it leaves behind is its body's last statement, which is
        // the range main's implicit return carries.
        "var i = 0;\nwhile (i < 3) {\n  print(1);\n}\n",
        "var i = 0;\nwhile (i < 3) {\n  i = i + 1;\n  break;\n}\n",
    ];
    for program in programs {
        let path = source.with_file_name("while.yev");
        std::fs::write(&path, program).expect("the program is written");
        let got = lowered(&tree, &source, &binary, &path);
        let want = run("lower", &path).expect("the compiler lowers it");
        assert!(
            difference(&got, &want).is_none(),
            "{program:?}: {}",
            difference(&got, &want).unwrap_or_default()
        );
    }
}

/// A name an arm declares is not a name the `if` carries.
///
/// `carried_names` scans a whole arm for `Stmt::Assign`, nested blocks included, and took every name
/// it found for a name the arm carries. A name the arm declares with `var` was therefore carried:
/// the walk looked for a binding for it on the way in, found none, and refused the whole function -
/// which is how the lowering of its own tree stopped, at the function `walk_expr`. The case is here
/// rather than in the conformance corpus because it is a guard over the lowering in YEV and not over
/// the language: it would have refused before this rule and lowers now.
#[test]
fn an_arm_that_declares_a_name_does_not_carry_it() {
    let (_directory, tree, source, binary) = built();
    let directory = tree.parent().expect("a directory").to_path_buf();
    let case = directory.join("declared.yev");
    std::fs::write(
        &case,
        "fn label(w: List<String>) -> String {\n    var out: String = \"\";\n    if (w[0] == \"a\") {\n        var kind: String = \"int\";\n        if (w[1] == \"b\") {\n            kind = \"str\";\n        }\n        out = kind;\n    }\n    return out;\n}\n\nvar names: List<String> = [\"a\", \"b\"];\nprint(label(names));\nprint(label([\"a\", \"c\"]));\nprint(label([\"z\", \"q\"]));\n",
    )
    .expect("the case is written");
    let want = run("lower", &case).expect("the compiler lowers it");
    let got = lowered(&tree, &source, &binary, &case);
    assert_eq!(
        got, want,
        "the lowering in YEV answers the case the way `yev lower` does"
    );
}

/// A short-circuit is lowered as one, wherever it appears.
///
/// `a && b` branches on `a`, evaluates `b` in a block of its own only when `a` did not decide the
/// answer, and joins the two with a `phi Bool`. The walk emitted one `bin &&` over both operands,
/// which evaluates the right side whether or not the left decided it - a different program on a
/// right side that traps, not a different spelling of the same one. The two positions below are the
/// ones that diverged: a condition on an `if` and a condition on a `while`, both of which the walk
/// now emits the same way `yev lower` does, byte for byte.
#[test]
fn a_condition_that_short_circuits_is_lowered_as_one() {
    let (_directory, tree, source, binary) = built();
    let directory = tree.parent().expect("a directory").to_path_buf();
    for (name, text) in [
        (
            "in-an-if",
            "fn f(t: String) -> Int64 {\n    var i: Int64 = 0;\n    if (i < text_length(t) && text_byte(t, i) == 32) {\n        i = 1;\n    }\n    return i;\n}\n\nprint(f(\"  x\"));\n",
        ),
        (
            "in-a-while",
            "fn f(t: String) -> Int64 {\n    var i: Int64 = 0;\n    while (i < text_length(t) && text_byte(t, i) == 32) {\n        i = i + 1;\n    }\n    return i;\n}\n\nprint(f(\"  x\"));\n",
        ),
        (
            "nested",
            "fn f(a: Bool, b: Bool, c: Bool) -> Int64 {\n    if (a && b || c) {\n        return 1;\n    }\n    return 0;\n}\n\nprint(f(true, false, true));\n",
        ),
    ] {
        let case = directory.join(format!("{name}.yev"));
        std::fs::write(&case, text).expect("the case is written");
        let want = run("lower", &case).expect("the compiler lowers it");
        let got = lowered(&tree, &source, &binary, &case);
        assert_eq!(
            got, want,
            "the lowering in YEV answers the case in {name} the way `yev lower` does"
        );
        // The form comparison proves the two agree; it does not prove the form is the
        // short-circuiting one, because both could be wrong together. A `phi Bool` at the join and
        // no `bin &&` anywhere is what a short-circuit looks like, and a simplification back to one
        // instruction fails here rather than at run time on someone's data.
        assert!(
            got.contains("phi 426f6f6c"),
            "the case in {name} joins its two answers with a `phi Bool`: {got}"
        );
        assert!(
            !got.contains("bin &&") && !got.contains("bin ||"),
            "the case in {name} branches rather than combining both sides: {got}"
        );
    }
}
