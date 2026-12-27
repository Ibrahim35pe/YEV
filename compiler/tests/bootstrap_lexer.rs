//! The lexer in YEV, held to Stage 0's token stream over the corpus (docs/bootstrap/tokens.md).
//!
//! The comparison's unit is a token, not a line of this test's own: the program writes the written
//! form itself - the kind, its payload where it has one, and the span - and this holds its output to
//! `yev tokens`' output for the same case, line for line. A disagreement is therefore a real one,
//! and the test has no opinion about how a line is spelled.
//!
//! What the scan writes so far: keywords, identifiers, the operators and the punctuation, `Str` for
//! a text literal in either of the two forms the language has, and `Eof`. A number is not written:
//! its written form carries its value, and a float's value is the nearest `Float64`'s and not the
//! source's digits, which needs `float_parse` in the compiled path - the module refuses it by name
//! today (`YEV5028`). So the scan stops at a number rather than write a kind the written form does
//! not have, and the cases this holds are the ones whose stream carries no number. Those are named
//! below: a case that gains a number is a case this stops holding, and the name leaving the list is
//! how that gets noticed.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

const SCAN: &str = include_str!("../../bootstrap/lexer/scan.yev");

/// The cases this holds, by name: the ones whose stream carries no number, which is every case
/// Stage 0 lexes except the ones with a number in them. A count would have to be reverse-engineered
/// when it moves; the names say which case changed, and a case that gains a number, appears or
/// disappears is named here rather than counted.
const COVERED: [&str; 89] = [
    "a_borrow_is_not_bound_to_a_name.yev",
    "a_borrow_reads_a_handle_without_moving_it.yev",
    "a_call_that_may_suspend_inside_a_block_is_refused.yev",
    "a_cancelled_group_leaves_no_live_member.yev",
    "a_cancelled_group_takes_a_member_and_stops_it.yev",
    "a_cancelled_task_stops_between_its_statements.yev",
    "a_child_that_awaits_its_parent_cannot_finish.yev",
    "a_closure_that_may_suspend_called_through_a_value.yev",
    "a_file_inside_a_result_does_not_cross_into_a_task.yev",
    "a_group_cannot_be_compared.yev",
    "a_group_counts_its_live_members.yev",
    "a_group_is_not_a_field.yev",
    "a_group_is_not_a_parameter.yev",
    "a_group_is_not_a_return_type.yev",
    "a_group_is_not_an_element.yev",
    "a_group_is_not_captured_by_an_anonymous_function.yev",
    "a_group_whose_members_wait_cannot_finish.yev",
    "a_handle_is_not_moved_into_a_loop_body.yev",
    "a_handle_moves_into_the_scope_that_binds_it.yev",
    "a_lambda_that_panics_reports_its_own_frame.yev",
    "a_loop_that_never_ends_is_stopped.yev",
    "a_may_suspend_function_called_through_a_binding.yev",
    "a_moved_handle_cannot_be_used.yev",
    "a_name_bound_again_after_a_move.yev",
    "a_panic_through_a_value_names_the_call.yev",
    "a_parameter_has_one_where_clause.yev",
    "a_parent_does_not_finish_before_the_child_it_spawned.yev",
    "a_question_mark_needs_a_result.yev",
    "a_question_mark_needs_a_result_returning_function.yev",
    "a_queue_where_every_task_waits_cannot_finish.yev",
    "a_relative_path_is_written_in_the_directory_the_run_was_given.yev",
    "a_resource_has_no_equality.yev",
    "a_resource_is_not_assigned_to_an_outer_name.yev",
    "a_resource_is_not_printed.yev",
    "a_resource_is_not_stored_in_a_container.yev",
    "a_resource_is_reassigned_in_its_own_scope.yev",
    "a_return_before_an_await_ends_the_body.yev",
    "a_return_ends_a_task_body.yev",
    "a_ring_of_three_tasks_that_wait_cannot_finish.yev",
    "a_scope_releases_the_file_it_opened.yev",
    "a_shadowing_binding_does_not_revive_a_moved_name.yev",
    "a_spawned_task_runs_before_the_run_ends.yev",
    "a_task_awaits_another_and_the_queue_carries_on.yev",
    "a_task_body_does_not_answer_a_file.yev",
    "a_task_body_does_not_read_a_file_the_program_opened.yev",
    "a_task_body_does_not_read_the_programs_group.yev",
    "a_task_opens_its_own_file.yev",
    "a_task_that_fails_names_itself_and_its_parent.yev",
    "a_task_type_does_not_hold_a_file.yev",
    "a_trait_implemented_for_text.yev",
    "a_type_parameter_cannot_be_a_type_the_language_has.yev",
    "a_type_parameter_without_a_clause_has_no_method.yev",
    "a_wait_inside_a_loop_inside_an_if_is_refused.yev",
    "a_where_clause_names_a_trait.yev",
    "a_where_clause_no_type_satisfies_is_refused.yev",
    "a_where_clause_on_an_undeclared_parameter_is_refused.yev",
    "an_empty_option_of_a_handle_holds_no_handle.yev",
    "an_exclusive_borrow_is_not_taken_beside_another.yev",
    "an_exclusive_borrow_writes_through_the_handle.yev",
    "an_implementation_of_a_generic_trait_writes_the_element_type.yev",
    "await_as_the_last_statement_still_waits.yev",
    "await_inside_a_called_function.yev",
    "await_inside_a_defer_block.yev",
    "await_of_a_finished_task_does_not_suspend.yev",
    "await_of_a_task_that_waits_back_is_refused.yev",
    "await_outside_a_task_body.yev",
    "cancel_stops_a_task_that_has_not_started.yev",
    "convert_text.yev",
    "defer_at_the_top_of_a_program_runs.yev",
    "err_of_a_file_is_refused.yev",
    "escapes.yev",
    "multiline_text.yev",
    "none_needs_a_type.yev",
    "ok_of_a_file_is_refused.yev",
    "option_type_arguments.yev",
    "print_text.yev",
    "set_literal_and_membership.yev",
    "some_of_a_file_is_refused.yev",
    "spawn_puts_a_task_on_the_queue_and_join_drains_it.yev",
    "string_ordering.yev",
    "text_equality_reads_every_byte.yev",
    "text_equality_through_a_parameter.yev",
    "text_is_not_a_number.yev",
    "text_keeps_whitespace.yev",
    "text_length_counts_bytes.yev",
    "the_defers_of_a_stopped_task_run_last_in_first_out.yev",
    "two_shared_borrows_are_allowed.yev",
    "type_mismatch.yev",
    "undefined_variable.yev",
];

fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    paths.sort();
    paths
}

/// What `yev tokens` writes for a case, or the code it refused with.
fn tokens(path: &Path) -> Result<Vec<String>, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("tokens")
        .arg(path)
        .output()
        .expect("the compiler runs");
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| line.to_string())
        .collect())
}

/// Whether the written form carries a number, which the scan does not write yet.
fn has_a_number(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        line.starts_with("Int ")
            || line.starts_with("IntTyped ")
            || line.starts_with("Float ")
            || line.starts_with("FloatTyped ")
    })
}

/// Whether a stream the scan wrote carries a line for a number, in any spelling: the four kinds the
/// written form has, and `Number`, which is not one of them and is what the scan used to write.
fn writes_a_number(lines: &str) -> Option<String> {
    lines
        .lines()
        .find(|line| {
            ["Int ", "IntTyped ", "Float ", "FloatTyped ", "Number "]
                .iter()
                .any(|kind| line.starts_with(kind))
        })
        .map(|line| line.to_string())
}

#[test]
fn the_scan_writes_the_written_form_of_every_case_it_covers() {
    let directory = std::env::temp_dir().join("yev-bootstrap-lexer");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory");
    let case = directory.join("case.yev");
    // The scan reads one path, so it is built once for this file and every case is written there.
    let program = directory.join("scan.yev");
    std::fs::write(
        &program,
        SCAN.replace("/yev/lexer/case.yev", &case.display().to_string()),
    )
    .expect("the scan is written");
    let binary = directory.join("scan");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the scan builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut covered: Vec<String> = Vec::new();
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Ok(expected) = tokens(&path) else {
            // A case Stage 0 refuses writes no stream. The scan refuses some of the same cases and
            // stops on others it cannot write yet, with a panic of its own, so holding all
            // twenty-three would mean claiming every refusal Stage 0 makes; the two refusals the
            // scan does make are held by inputs of their own below.
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        std::fs::write(&case, &text).expect("the case is copied");
        if has_a_number(&expected) {
            // A number's written form carries its value, which the scan cannot write yet, so it
            // stops: the code it stops with is `YEV4043`, and no token is written for the number.
            let stopped = common::output(&binary, None).expect("the scan runs");
            if stopped.status.success() {
                defects.push(format!("{name}: the scan ran past a number"));
                continue;
            }
            let stderr = String::from_utf8_lossy(&stopped.stderr).to_string();
            if !stderr.contains("YEV4043") {
                defects.push(format!(
                    "{name}: the scan stopped at a number with something other than `YEV4043`:                      {stderr:?}"
                ));
            }
            let written = String::from_utf8_lossy(&stopped.stdout).to_string();
            if let Some(line) = writes_a_number(&written) {
                defects.push(format!(
                    "{name}: the scan wrote {line:?} for a number it does not write"
                ));
            }
            continue;
        }
        covered.push(name.clone());
        let ran = common::output(&binary, None).expect("the scan runs");
        let written: Vec<String> = String::from_utf8_lossy(&ran.stdout)
            .lines()
            .map(|line| line.to_string())
            .collect();
        if written != expected {
            defects.push(format!(
                "{name}: the scan wrote {written:?}, Stage 0 wrote {expected:?}"
            ));
        }
    }
    // The two refusals the scan makes, held by inputs of their own because the corpus has no case
    // for either: a `$` with no name after it, and a number. Each is a stop, which is `YEV4043`,
    // and Stage 0's own code for the first is `YEV1024` - the code the comment in the scan names.
    for (source, stage_zero_code) in [("let x = $;\n", Some("YEV1024")), ("let x = 1;\n", None)] {
        std::fs::write(&case, source).expect("the case is written");
        let stopped = common::output(&binary, None).expect("the scan runs");
        assert!(
            !stopped.status.success(),
            "the scan stops on {source:?} rather than writing a token it cannot write"
        );
        let stderr = String::from_utf8_lossy(&stopped.stderr).to_string();
        assert!(
            stderr.contains("YEV4043"),
            "the scan stops on {source:?} with a panic, which is `YEV4043`: {stderr:?}"
        );
        // Stage 0 writes no stream at all, because it collects the tokens before printing any. The
        // scan streams, so what it wrote before the stop is already out; what it must not do is
        // write a token for the construct it stopped at, and that is what this holds.
        let written = String::from_utf8_lossy(&stopped.stdout).to_string();
        assert!(
            !written.contains("MacroParam"),
            "no token is written for the refused `$`: {written:?}"
        );
        assert_eq!(
            writes_a_number(&written),
            None,
            "no token is written for the refused number: {written:?}"
        );
        if let Some(code) = stage_zero_code {
            let refusal = tokens(&case).expect_err("Stage 0 refuses the same input");
            assert!(
                refusal.contains(code),
                "Stage 0 refuses {source:?} with `{code}`, the code the scan's comment names for \
                 it: {refusal:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        defects.is_empty(),
        "{} cases disagree:\n{}",
        defects.len(),
        defects.join("\n")
    );
    assert_eq!(
        covered,
        COVERED.iter().map(|name| name.to_string()).collect::<Vec<String>>(),
        "the cases whose stream carries no number: a case that gains one, appears or disappears is \
         named here rather than counted"
    );
}

/// The words the scan treats as keywords, as `(word, kind name)` pairs, read out of the program.
fn scan_keywords() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for line in SCAN.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("if (run_is(bytes, start, end, \"") else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\")) { return \"") else {
            continue;
        };
        let Some((name, _)) = rest.split_once("\"; }") else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// The words Stage 0 treats as keywords, as `(word, kind name)` pairs, read out of the table.
fn stage_zero_keywords() -> Vec<(String, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/token.rs");
    let text = std::fs::read_to_string(&path).expect("the token table is readable");
    let start = text
        .find("pub fn keyword(word: &str) -> Option<TokenKind> {")
        .expect("the keyword table is where it was");
    let table = &text[start..];
    let mut pairs = Vec::new();
    for line in table.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some((word, rest)) = rest.split_once("\" => TokenKind::") else {
            continue;
        };
        let Some((name, _)) = rest.split_once(',') else {
            continue;
        };
        pairs.push((word.to_string(), name.to_string()));
    }
    pairs
}

/// A YEV function cannot ask a Rust one, so the scan carries its own copy of Stage 0's keyword
/// table - and a copy that nothing compares is how two tables drift. This holds the copy in
/// `scan.yev` to the table in `token.rs`, word for word and name for name: a word added, removed or
/// renamed in either place fails here, and the failure says which.
#[test]
fn the_scan_keyword_table_is_stage_zeros_keyword_table() {
    let mut ours = scan_keywords();
    let mut theirs = stage_zero_keywords();
    assert!(
        theirs.len() > 20,
        "the table read {} words out of token.rs, which is too few to be reading it",
        theirs.len()
    );
    ours.sort();
    theirs.sort();
    assert_eq!(
        ours, theirs,
        "the scan's keyword table and Stage 0's are not the same table"
    );
}
