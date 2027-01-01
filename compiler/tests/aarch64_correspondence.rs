//! One source, two paths, one answer: every corpus program this target builds is run both ways -
//! through the interpreter and through the binary this repository's own assembler and linker write
//! for AArch64 - and the output and the status have to be the same.
//!
//! The other tests hold the emitted instructions to what the manual says they do. This one holds
//! the two paths to each other, which is the property the stage needs and cannot fake: a wrong
//! answer that both paths share is invisible here, and an answer only one path gives is caught.
//!
//! `yev run` stays interpretive (part 22:13, and the split recorded in
//! `docs/spec/OPEN-QUESTIONS.md`), so this is the correspondence that has to be measured rather
//! than a target flag on the command.

use std::process::Command;

use yev::target::Machine;

#[path = "common/mod.rs"]
mod common;

/// Where a runner for this target can be. The environment names one when the machine has it
/// somewhere unusual; otherwise the two places a Debian install puts it.
fn runner() -> String {
    if let Ok(named) = std::env::var("YEV_QEMU_AARCH64") {
        return named;
    }
    for candidate in ["/usr/bin/qemu-aarch64", "/usr/bin/qemu-aarch64-static"] {
        if std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    panic!(
        "this test runs an AArch64 program and needs a runner for one: set YEV_QEMU_AARCH64, or \
         install qemu-aarch64. It fails rather than skipping, because a chain nobody ran is a \
         chain nobody checked."
    );
}

/// A directory to run a program in, from the one helper the suite names its scratch with.
///
/// This file used to build `yev-correspondence-<pid>-<n>` itself and never remove it. Nothing caught
/// it because the directory is only made when a runner is configured, so a machine without one never
/// saw the entry and the leak outlived four sweeps that were counting temporary entries.
fn scratch() -> common::Scratch {
    common::scratch()
}

/// Assemble, link, write and run a program's emitted text, answering its status, its output and
/// what it said.
fn run_emitted(
    text: &str,
    name: &str,
    directory: &std::path::Path,
) -> (Option<i32>, String, String, bool) {
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let path = directory.join(format!("program-{name}"));
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    // Through the shared helper, which bounds the run: a program this back end should have refused
    // but did not runs forever, and a test that waits for it waits for the suite. A run the helper
    // had to kill has no exit code, and that is the named outcome the caller counts - neither a
    // difference nor a pass.
    let mut command = Command::new(runner()); // guard: a program a variable names
    command.arg(&path).current_dir(directory);
    let output = common::output_within(&mut command);
    // The helper panics when it has to kill a run for the deadline, so a return means the process
    // finished. A finished process with no exit code was killed by a signal, which is a crash: the
    // defect this test exists to find, and not the same thing as a run that never came back. The
    // two were one bucket until a run that segfaulted was reported as "did not finish", which sent
    // the reader looking for a hang in a program that had already died.
    let crashed = common::ended_by_a_signal(&output.status);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
        crashed,
    )
}

/// The one pair of codes a program may stop with on the two paths and still be the same stop.
///
/// Part 16 §16.2 (`docs/spec/16-compiler-and-ir.md:271-272`) and the `YEV5021` row of
/// `docs/diagnostics.md:378`: a conversion the type cannot hold stops the run with `YEV5021` on a
/// target and with the sentence the interpreter stops with under `YEV4017`, "so a program that asks
/// for a conversion the type cannot hold answers the same both ways". The sentence is the same; the
/// code is the validator's on one path and the interpreter's on the other, and the pairing is his,
/// not this test's convenience. Every other code is compared exactly.
const ONE_PAIR_OF_CODES: [(&str, &str); 1] = [("YEV4017", "YEV5021")];

/// A headline split into its code and the sentence after it: `error[CODE]: sentence`.
fn headline_parts(headline: &str) -> Option<(&str, &str)> {
    let rest = headline.strip_prefix("error[")?;
    let (code, rest) = rest.split_once("]: ")?;
    Some((code, rest))
}

/// The programs this arm refuses, by name, in the corpus's order. A set and not a count: a count
/// passes a swap, where one case starts being refused for a new reason while another starts being
/// built, and the pair leaves the number identical. Measured on the tree this list was written on.
const REFUSED_BY_THE_ARM: [&str; 59] = [
    "a_call_through_a_parenthesised_value",
    "a_closure_captures_a_copy",
    "a_closure_is_a_function_value",
    "a_file_that_is_not_there_is_none",
    "a_key_written_twice_keeps_its_place",
    "a_lambda_in_a_block_in_a_lambda_reads_outside_both",
    "a_lambda_that_panics_reports_its_own_frame",
    "a_lambda_three_bodies_deep_reads_a_name_outside_all",
    "a_lambda_two_bodies_deep_reads_a_name_outside_both",
    "a_lambda_written_in_a_loop_captures_that_turn",
    "a_loop_that_never_ends_is_stopped",
    "a_map_and_a_set_are_compared_by_what_they_hold",
    "a_map_is_walked_over_its_keys",
    "a_panic_through_a_value_names_the_call",
    "a_panicking_arm_leaves_the_function",
    "a_range_a_loop_was_given_does_not_change",
    "a_range_is_a_value",
    "a_return_before_an_await_ends_the_body",
    "a_return_ends_a_task_body",
    "a_spawned_task_runs_before_the_run_ends",
    "a_statement_after_a_match_that_ends_never_runs",
    "a_subsequence_of_structs_copies_every_slot",
    "a_task_opens_its_own_file",
    "a_task_that_fails_names_itself_and_its_parent",
    "a_type_that_asks_for_its_description_runs",
    "an_anonymous_function_changes_its_own_names",
    "an_empty_bracket_is_a_map_of_no_entries",
    "an_optional_of_a_function_type",
    "call_through_a_position",
    "destructuring_a_case_field",
    "enum_and_match",
    "enum_case_without_fields",
    "for_over_range",
    "function_values",
    "list_is_a_value",
    "loop_break_continue",
    "map_literal_and_lookup",
    "match_binding_and_wildcard",
    "match_duplicate_pattern",
    "match_guard",
    "match_last_arm_guarded",
    "optional_fallback",
    "push_answers_a_new_list",
    "pushing_a_struct_keeps_every_slot",
    "range_is_lazy",
    "set_literal_and_membership",
    "spawn_puts_a_task_on_the_queue_and_join_drains_it",
    "subsequence_backwards_range",
    "subsequence_out_of_range",
    "text_byte_past_the_end",
    "text_byte_reads_one_byte",
    "text_length_counts_bytes",
    "text_slice_inside_a_character",
    "text_slice_is_a_range_of_bytes",
    "text_slice_past_the_end",
    "text_slice_that_ends_before_it_starts",
    "the_body_between_reads_nothing_the_inner_one_reads",
    "tuple_literal_and_elements",
    "two_positions_in_a_row",
];

/// Every corpus program the target builds answers what the interpreter answers, and the counts of
/// what each path refuses are pinned here so a floor cannot pass for a set: a case that moves from
/// "the back end refuses it" to "it builds" changes a number in this test, and so does one that
/// moves the other way.
#[test]
fn every_corpus_program_the_target_builds_answers_what_the_interpreter_answers() {
    let mut refused_by_checker = 0usize;
    let mut refused_by_lowering = 0usize;
    let mut refused_by_the_arm: Vec<String> = Vec::new();
    let mut compared = 0usize;
    let mut differ: Vec<String> = Vec::new();
    let mut crashed_programs: Vec<String> = Vec::new();
    let mut not_a_program = 0usize;
    let mut stopped_compared = 0usize;
    let mut total = 0usize;
    // A range lets the corpus be measured in pieces when one run does not finish inside the
    // tool's budget: `YEV_CORRESPONDENCE_RANGE=0,140`. The counts are printed either way, and the
    // pins below are only checked when the whole corpus was walked, because a range cannot check
    // a total it did not see.
    let cases = common::corpus();
    let whole = std::env::var("YEV_CORRESPONDENCE_RANGE").is_err();
    let (first, last) = match std::env::var("YEV_CORRESPONDENCE_RANGE") {
        Ok(range) => {
            let (first, last) = range.split_once(',').expect("a range is `first,last`");
            (
                first.parse::<usize>().expect("a number"),
                last.parse::<usize>().expect("a number"),
            )
        }
        Err(_) => (0, cases.len()),
    };
    for case in cases.iter().take(last).skip(first) {
        total += 1;
        let text = match std::fs::read_to_string(case) {
            Ok(text) => text,
            // The `.notutf8` file is one of the reader's answers, and not a program.
            Err(_) => {
                not_a_program += 1;
                continue;
            }
        };
        let name = case
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "case".to_string());
        let source = yev::Source::new(format!("{name}.yev"), &text);
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(_) => {
                refused_by_checker += 1;
                continue;
            }
        };
        let module = match yev::lower_optimised(&compiled) {
            Ok(module) => module,
            Err(_) => {
                refused_by_lowering += 1;
                continue;
            }
        };
        let emitted = match yev::native_arm64::assembly(&module) {
            Ok(text) => text,
            Err(_) => {
                refused_by_the_arm.push(name);
                continue;
            }
        };
        // Two directories, one for each path: a program that writes a file and reads it back has to
        // read what it wrote, not what the other path left. They shared one directory until now, and
        // the corpus's writing cases ran the interpreter first - so the target could answer by reading
        // the interpreter's bytes, which is a comparison that can be true for the wrong reason.
        let interpreted_directory = scratch();
        let target_directory = scratch();
        let interpreted = {
            let mut output = Vec::new();
            let result = yev::run_in(&source, &interpreted_directory, &mut output);
            let headline = result.as_ref().err().map(|raised| {
                // The interpreter's report begins with its headline and then names where it was
                // raised and the calls in progress. The target writes the headline alone, because
                // it carries no line table - so the headline is the part both paths write, and
                // comparing it is the honest limit rather than a reason to compare nothing.
                let message = raised
                    .message
                    .split_once(" (at ")
                    .map(|(before, _)| before)
                    .unwrap_or(raised.message.as_str());
                format!("error[{}]: {message}\n", raised.code)
            });
            (
                result.as_ref().err().map(|_| 1).or(Some(0)),
                String::from_utf8(output).expect("the interpreter writes text"),
                headline,
            )
        };
        // No removal here: each `scratch` answers a guard that removes its own directory when it
        // drops, at the end of this iteration.
        let (status, written, said, crashed) = run_emitted(&emitted, &name, &target_directory);
        if crashed {
            crashed_programs.push(name);
            continue;
        }
        compared += 1;
        if interpreted.0 != Some(0) {
            stopped_compared += 1;
        }
        let interpreter_stopped = interpreted.0 != Some(0);
        let emitted_stopped = status != Some(0);
        // What the target says is compared whole, not by its first line: the interpreter's report
        // carries the place it was raised and the calls in progress and the target carries neither,
        // so the expected text here is the one line both paths can write - and a target that wrote
        // that line and then something of its own would pass a comparison that read only the first
        // line. Measured on tree `a23bcbe` before this became a guard: over the 88 compared cases,
        // 23 of them stopping, the target wrote exactly that line and nothing else, and wrote
        // nothing at all when it exited 0.
        //
        // Both halves are watched. A second line after the division sentence - the length that
        // writes it moved with it - leaves the first line right and makes six cases differ; a byte
        // written to the error stream after the program's entry returns, which happens only when it
        // exits 0, leaves stdout and the status alone and makes the sixty-five cases that finish
        // differ. The comparison this replaced passed under both mutations.
        let headline_differs = match &interpreted.2 {
            Some(expected) => {
                if said == *expected {
                    false
                } else {
                    match (headline_parts(expected), headline_parts(&said)) {
                        (Some((want, want_rest)), Some((got, got_rest)))
                            if want != got
                                && ONE_PAIR_OF_CODES.iter().any(
                                    |(on_the_interpreter, on_the_target)| {
                                        *on_the_interpreter == want && *on_the_target == got
                                    },
                                ) =>
                        {
                            // The documented pair: the sentence has to be the same, the code is
                            // allowed to be the one his documents say each path uses.
                            want_rest != got_rest
                        }
                        _ => true,
                    }
                }
            }
            // A program that finished has nothing to report: anything on its error stream is a
            // sentence the interpreter did not write.
            None => !said.is_empty(),
        };
        if interpreter_stopped != emitted_stopped || interpreted.1 != written || headline_differs {
            differ.push(format!(
                "{name}: interpreter {:?} {:?} headline {:?}, target {status:?} {written:?} \
                 {said:?}",
                interpreted.0, interpreted.1, interpreted.2
            ));
        }
    }
    refused_by_the_arm.sort();
    let refused_names = refused_by_the_arm.clone();
    let refused_by_the_arm = refused_by_the_arm.len();
    eprintln!(
        "COUNTS total={total} checker={refused_by_checker} lowering={refused_by_lowering} \
         arm={refused_by_the_arm} compared={compared} not_a_program={not_a_program} \
         crashed={} stopped_compared={stopped_compared} differ={}",
        crashed_programs.len(),
        differ.len()
    );
    assert!(
        crashed_programs.is_empty(),
        "{} program(s) the target built were killed by a signal instead of stopping: {}",
        crashed_programs.len(),
        crashed_programs.join(", ")
    );
    if !whole {
        // A ranged run has not walked the corpus, so it cannot say which programs the arm refuses:
        // a range that covers half the cases refuses half the names, and comparing that set with the
        // pin would fail on every range while nothing had moved. The pins below are for the whole
        // walk, which is what the comment above `REFUSED_BY_THE_ARM` says and what a range is not.
        assert!(differ.is_empty(), "{}", differ.join("\n"));
        return;
    }
    // The names, not the count: a count passes a swap - one case wrongly refused while another
    // starts building leaves both numbers identical - so the set is the pin, and a refusal that
    // changes its reason shows up as a name that moved. Only the whole walk can say this: a range
    // refuses the names inside it and nothing else.
    let refused_names: Vec<String> = refused_names;
    assert_eq!(
        refused_names,
        REFUSED_BY_THE_ARM
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<String>>(),
        "the set of programs this arm refuses moved"
    );
    assert_eq!(
        (
            total,
            refused_by_checker
                + refused_by_lowering
                + refused_by_the_arm
                + compared
                + not_a_program
        ),
        (555, 555),
        "every case in the corpus is counted once: refused by the checker, refused by the \
         lowering, refused by the arm, compared, or not a program at all"
    );
    assert!(
        differ.is_empty(),
        "{} of {compared} programs the target builds answer something other than the \
         interpreter:\n{}",
        differ.len(),
        differ.join("\n")
    );
    assert!(
        differ.is_empty(),
        "{} of {compared} programs the target builds answer something other than the \
         interpreter:\n{}",
        differ.len(),
        differ.join("\n")
    );
    assert_eq!(
        (compared, refused_by_the_arm),
        (88, 59),
        "the number of programs this test compares moved, and so did the number the arm refuses"
    );
}
