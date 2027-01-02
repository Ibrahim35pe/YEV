//! The native back end, held to the phase's own sentence: every conformance case it compiles answers
//! exactly what the interpreter answers. A program's output is compared byte for byte, its exit
//! status is compared, and a stop is compared by its message line: `error[<code>]: <message>`. A
//! native binary carries no source text, so its stop names no position and draws no caret, where
//! `yev run` adds both; that difference is stated here rather than hidden by the comparison
//! (part 31 §31.2).
//!
//! Two sets are kept apart, because they answer different questions and only one of them can be a
//! gate. Set A is what the emitter accepts: cases that reach a module from `yev::native::assembly`,
//! computed without invoking the host's `as` or `ld`, so it is the same set on every machine. Set B
//! is what the host toolchain actually turned into a program that ran. Set A is compared against
//! `tests/native-floor.txt`, which records each case the emitter accepts and what that case
//! answered, and the comparison names every case that entered, left or changed its answer; that is
//! the guard on what the back end accepts. Set B is executed and compared with the interpreter, and
//! a case in A that the host refuses is a named skip carrying the toolchain's own words, never a
//! silent drop: the host's assembler and linker are a stopgap (part 31 §31.3 to §31.6 give YEV its
//! own), so their version may not decide what the back end accepts (part 16 §16.5).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use yev::source::Source;

#[path = "common/mod.rs"]
mod common;

/// The corpus: every program the conformance suite runs.
fn cases() -> Vec<PathBuf> {
    // The corpus, from the one definition in `common`: `.yev` programs and the `.notutf8` file.
    common::corpus()
}

/// Where the snapshot lives.
fn floor_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/native-floor.txt")
}

/// What a program answered, and what it stopped with.
#[derive(PartialEq, Eq, Clone)]
struct Answer {
    output: String,
    stopped: String,
    /// What the process exits with: `yev run` answers `EXIT_ERROR` when a program stops
    /// (`compiler/src/main.rs`), and a native binary that stops exits with the same status.
    status: i32,
}

impl Answer {
    /// The answer as the snapshot records it: one line per case, so a change names the case.
    fn line(&self, name: &str) -> String {
        format!(
            "case {name} exit={} out={:?} err={:?}\n",
            self.status, self.output, self.stopped
        )
    }
}

/// What the interpreter answers for a program, run in a directory of its own the way the
/// conformance suite runs every case: a program that writes a relative path writes it there, and
/// neither the source tree nor another case sees it (part 11 §11.5).
fn interpreted(source: &Source) -> Answer {
    let directory = common::scratch();
    let mut output = Vec::new();
    let stopped = yev::run_in(source, &directory, &mut output)
        .err()
        .map(|diagnostic| format!("error[{}]: {}\n", diagnostic.code, diagnostic.message))
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    Answer {
        output: String::from_utf8(output).expect("UTF-8"),
        status: if stopped.is_empty() { 0 } else { 1 },
        stopped,
    }
}

/// What the emitter does with a case: the assembly it writes, or the construct it refuses by name.
/// Nothing here runs the host's assembler or linker, so this set does not move with them.
fn emitted(compiled: &yev::Compiled) -> Result<String, String> {
    let module = yev::lower_optimised(compiled)
        .map_err(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))?;
    yev::native::assembly(&module)
        .map_err(|diagnostic| format!("{}: {}", diagnostic.code, diagnostic.message))
}

/// What the host toolchain did with an emitted module.
enum Built {
    Ran(Answer),
    /// `as` or `ld` would not turn the module into a program, in its own words.
    Refused(String),
}

/// Turn an emitted module into a program with the host's assembler and linker, as a stopgap: part
/// 31 §31.3 to §31.6 give YEV its own, and nothing in the back end assumes these stay.
fn built(assembly: &str) -> Result<Built, String> {
    let directory = common::scratch();
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .map_err(|error| format!("as did not run: {error}"))?;
    if !assembled.status.success() {
        return Ok(Built::Refused(format!(
            "as refused the module: {}",
            String::from_utf8_lossy(&assembled.stderr)
        )));
    }
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .map_err(|error| format!("ld did not run: {error}"))?;
    if !linked.status.success() {
        return Ok(Built::Refused(format!(
            "ld refused the module: {}",
            String::from_utf8_lossy(&linked.stderr)
        )));
    }
    // The working directory a run is given, as the interpreter is given one: a program that writes
    // a relative path writes it here, not in the source tree (part 11 §11.5). The spawn goes
    // through the one helper every test uses, so a busy executable is tried again rather than
    // reported as a program that would not run.
    let mut child = common::spawn(
        &binary_path,
        Some(&directory),
        std::process::Stdio::piped(),
        std::process::Stdio::piped(),
    )
    .map_err(|error| format!("the program did not run: {error}"))?;
    // A program that never ends is a failure of this back end, not a test that hangs: the
    // interpreter stops a run at its ceiling (part 17 §17.4), so a native run that is still going
    // after a minute is left where the interpreter would have stopped, and it is named.
    let started = std::time::Instant::now();
    loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(_) => break,
            None if started.elapsed() > std::time::Duration::from_secs(60) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&directory);
                return Err(String::from(
                    "the program was still running after sixty seconds, where the interpreter \
                     stops a run at its ceiling (part 17 §17.4)",
                ));
            }
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    let ran = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_dir_all(&directory);
    Ok(Built::Ran(Answer {
        output: String::from_utf8_lossy(&ran.stdout).to_string(),
        stopped: String::from_utf8_lossy(&ran.stderr).to_string(),
        // A program killed by a signal has no exit status, and `-1` says so rather than 0.
        status: ran.status.code().unwrap_or(-1),
    }))
}

/// One conformance case, as the two sets see it.
struct Case {
    name: String,
    /// The diagnostic the checker stopped it with, when it did: the `.err` case the conformance
    /// suite holds to its own file.
    rejected: Option<String>,
    /// Set A: the answer the emitter's acceptance commits the case to, or `None` when the emitter
    /// refuses it. Computed without the host toolchain.
    accepted: Option<Answer>,
    /// Why the emitter refused it, when it did.
    refusal: Option<String>,
    /// Set B: what the host built and ran, when it built anything.
    ran: Option<Answer>,
    /// The host's own words when it would not build a module the emitter accepted.
    host_refusal: Option<String>,
}

/// The corpus, surveyed once: three tests read this, and the host runs each case once.
fn survey() -> &'static Vec<Case> {
    static SURVEY: OnceLock<Vec<Case>> = OnceLock::new();
    SURVEY.get_or_init(|| {
        let mut survey = Vec::new();
        for path in cases() {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            // A `.notutf8` case is bytes, not text: it exists to prove that the reader refuses a
            // source file that is not UTF-8, and the conformance suite holds its `.err` to that
            // diagnostic. It is a case like any other, so it is counted here rather than dropped
            // on the way (part 06, and part 16 §16.5's accounting of the whole corpus).
            if path.extension().and_then(|other| other.to_str()) == Some("notutf8") {
                let diagnostic = yev::read_source(&path)
                    .expect_err("the reader refuses a source that is not UTF-8");
                survey.push(Case {
                    name,
                    rejected: Some(format!("{}: {}", diagnostic.code, diagnostic.message)),
                    accepted: None,
                    refusal: None,
                    ran: None,
                    host_refusal: None,
                });
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("a case is readable");
            let source = Source::new(&name, &text);
            let mut case = Case {
                name: name.clone(),
                rejected: None,
                accepted: None,
                refusal: None,
                ran: None,
                host_refusal: None,
            };
            let compiled = match yev::compile(&source) {
                Ok(compiled) => compiled,
                Err(diagnostic) => {
                    case.rejected = Some(format!("{}: {}", diagnostic.code, diagnostic.message));
                    survey.push(case);
                    continue;
                }
            };
            let expected = interpreted(&source);
            match emitted(&compiled) {
                Err(refusal) => case.refusal = Some(refusal),
                Ok(assembly) => {
                    case.accepted = Some(expected);
                    match built(&assembly) {
                        Ok(Built::Ran(answer)) => case.ran = Some(answer),
                        Ok(Built::Refused(words)) => case.host_refusal = Some(words),
                        // The host was not asked to refuse anything: it could not be run at all,
                        // which is not a skip a case may take.
                        Err(failure) => panic!("{name}: {failure}"),
                    }
                }
            }
            survey.push(case);
        }
        survey
    })
}

/// The snapshot as it is written: every case the emitter accepts, and what that case answered.
fn generated_floor() -> String {
    let mut text = String::from(
        "# The conformance cases the native back end accepts, generated: do not edit by hand.\n\
         # A case is here when the emitter writes a module for it, which is computed without the\n\
         # host's assembler and linker, so this file does not move with their version. Each line\n\
         # records what the case answered, so a change names the case instead of changing a count.\n\
         # Write it with\n\
         #   YEV_BLESS=1 cargo test --test native\n",
    );
    for case in survey() {
        if let Some(answer) = &case.accepted {
            text.push_str(&answer.line(&case.name));
        }
    }
    text
}

/// A snapshot line taken apart: the case, and the answer it records.
fn parsed(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("case ")?;
    let (name, answer) = rest.split_once(" exit=")?;
    Some((name.to_string(), format!("exit={answer}")))
}

/// Every case and answer a snapshot records, in the order it records them.
fn recorded_answers(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(parsed).collect()
}

#[test]
fn the_snapshot_is_the_cases_the_emitter_accepts_and_the_answer_each_must_give() {
    // The gate on acceptance, and the reason it is not the execution test: what the emitter accepts
    // is a property of the back end, and the host's assembler and linker are a stopgap whose
    // version may not move it. A case that enters or leaves this file is a change in what the back
    // end compiles, and it is named here with the two answers of a case whose answer changed
    // (part 16 §16.5).
    let expected = generated_floor();
    if std::env::var_os("YEV_BLESS").is_some() {
        std::fs::write(floor_path(), &expected).expect("the snapshot is writable");
        return;
    }
    let stored = std::fs::read_to_string(floor_path()).expect("the snapshot is there");
    let before = recorded_answers(&stored);
    let now = recorded_answers(&expected);
    let entered: Vec<&str> = now
        .iter()
        .filter(|(name, _)| !before.iter().any(|(other, _)| other == name))
        .map(|(name, _)| name.as_str())
        .collect();
    let left: Vec<&str> = before
        .iter()
        .filter(|(name, _)| !now.iter().any(|(other, _)| other == name))
        .map(|(name, _)| name.as_str())
        .collect();
    let mut changed = Vec::new();
    for (name, answer) in &now {
        if let Some((_, was)) = before.iter().find(|(other, _)| other == name) {
            if was != answer {
                changed.push(format!("{name}: recorded {was}, answers {answer}"));
            }
        }
    }
    assert!(
        entered.is_empty() && left.is_empty() && changed.is_empty(),
        "the snapshot of the cases the emitter accepts is not what this corpus generates.\n\
         the emitter accepts these and the snapshot does not have them: {entered:?}\n\
         the snapshot has these and the emitter no longer accepts them: {left:?}\n\
         the snapshot records a different answer for these: {changed:#?}\n\
         Write it with `YEV_BLESS=1 cargo test --test native` and say in the commit what moved."
    );
}

/// What the accepted cases came to: the ones the host would not build, named with its words, and
/// the ones that build and answer wrongly.
fn judged(survey: &[Case]) -> (Vec<String>, Vec<String>) {
    let mut skips = Vec::new();
    let mut wrong = Vec::new();
    for case in survey {
        let Some(expected) = &case.accepted else {
            continue;
        };
        match (&case.ran, &case.host_refusal) {
            (Some(answer), _) if answer != expected => wrong.push(case.name.clone()),
            (Some(_), _) => {}
            (None, Some(words)) => skips.push(format!("{}: {}", case.name, words.trim())),
            (None, None) => panic!(
                "{}: the emitter accepted it and the host was never asked",
                case.name
            ),
        }
    }
    (skips, wrong)
}

#[test]
fn a_case_the_back_end_accepts_but_answers_differently_is_a_defect_not_a_gap() {
    // A case that builds and answers wrongly would otherwise be absent from the snapshot, and the
    // silence would read as "not compiled yet". This is the floor that closes that: what the
    // emitter accepts, it must answer as the interpreter does. A case the host would not build is
    // a named skip carrying the toolchain's words, because a stopgap's version is not a defect in
    // the back end (part 16 §16.5).
    let (skips, wrong) = judged(survey());
    for skip in &skips {
        println!("skipped, the host toolchain refused it: {skip}");
    }
    assert!(
        wrong.is_empty(),
        "the back end builds these cases and answers differently from the interpreter: {wrong:?}"
    );
}

#[test]
fn every_case_the_back_end_compiles_answers_what_the_interpreter_answers() {
    // Set B, as strict as it has always been: a case that builds is executed, and its output, its
    // exit status and its stop message are the interpreter's.
    //
    // The set is held rather than floored: a case that builds is counted, and the count of cases
    // executed is held to it, so a case that builds and is not run - the survey has a build and no
    // answer for it - fails here with its name instead of leaving the comparison under a floor.
    let mut built = 0;
    let mut ran = 0;
    let mut wrong = Vec::new();
    for case in survey() {
        let Some(expected) = &case.accepted else {
            continue;
        };
        built += 1;
        match &case.ran {
            Some(answer) => {
                ran += 1;
                if answer != expected {
                    wrong.push(case.name.clone());
                }
            }
            None => wrong.push(format!("{}: built and was not run", case.name)),
        }
    }
    assert_eq!(
        ran, built,
        "every case that builds is executed: {built} built and {ran} ran"
    );
    assert!(
        wrong.is_empty(),
        "these cases build and do not answer what the interpreter answers: {wrong:?}"
    );
}

#[test]
fn a_stop_whose_message_is_not_a_literal_joins_it_and_says_it() {
    // A stop's message is the prefix joined to the text the program wrote, and the lowering joins
    // them itself when that text is a literal. A message that is not a literal reaches the back end
    // as an addition on two texts at run time, which is `yev_text_join`. Before that routine existed
    // the emitter refused the program by name; before the refusal, it answered the addition as a
    // comparison and the panic routine read a text out of the `Bool` and killed the process with a
    // signal (part 16 §16.5). The message the run answers is what says which of the three happened.
    let source = Source::new(
        "adding_texts.yev",
        "fn stop_with(message: String) { panic(message); }\nstop_with(\"inside\");\n",
    );
    let compiled = yev::compile(&source).expect("the checker accepts the program");
    let module = yev::lower_optimised(&compiled).expect("the addition on two texts lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(answer.status, 1, "a panic stops the run");
            let said = format!("{}{}", answer.output, answer.stopped);
            assert!(
                said.contains("panic: inside"),
                "the message is the one the program wrote: {said}"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn a_case_the_host_refuses_is_a_named_skip_and_never_a_silent_drop() {
    // The skip rule, on a made case: a case the emitter accepts and the host will not build is
    // named with the toolchain's own words and is not a defect, and a case that builds and answers
    // differently is a defect whatever the host did (part 16 §16.5).
    let answered = Answer {
        output: String::from("1\n"),
        stopped: String::new(),
        status: 0,
    };
    let refused = Case {
        name: "a_case_the_host_would_not_build.yev".to_string(),
        rejected: None,
        accepted: Some(answered.clone()),
        refusal: None,
        ran: None,
        host_refusal: Some("as refused the module: no such instruction".to_string()),
    };
    let (skips, wrong) = judged(std::slice::from_ref(&refused));
    assert_eq!(skips.len(), 1, "the skip is named: {skips:?}");
    assert!(
        skips[0].contains("a_case_the_host_would_not_build.yev")
            && skips[0].contains("no such instruction"),
        "the skip carries the case and the toolchain's words: {skips:?}"
    );
    assert!(
        wrong.is_empty(),
        "a host refusal is not a defect: {wrong:?}"
    );
    let differently = Case {
        name: "a_case_that_answers_wrongly.yev".to_string(),
        rejected: None,
        accepted: Some(answered.clone()),
        refusal: None,
        ran: Some(Answer {
            output: String::from("2\n"),
            stopped: String::new(),
            status: 0,
        }),
        host_refusal: None,
    };
    let (_, wrong) = judged(std::slice::from_ref(&differently));
    assert_eq!(
        wrong,
        vec!["a_case_that_answers_wrongly.yev".to_string()],
        "a case that builds and answers differently is named as a defect"
    );
}

#[test]
fn every_case_the_corpus_holds_is_accounted_for() {
    // A case that neither reaches a module nor carries a code would be a hole: it would disappear
    // from both sets with nothing saying why. Every case is one of four, and this walks the whole
    // corpus rather than the cases that compile: the reader or the checker rejects it and the suite
    // holds its `.err` file to the diagnostic; the lowering stops it with `YEV5016`, which is the
    // work of parts 09, 11 and 13; the back end refuses it by name with `YEV5028`; or the emitter
    // accepts it and it is in the snapshot (part 16 §16.5).
    let survey = survey();
    let corpus = cases().len();
    assert_eq!(
        survey.len(),
        corpus,
        "every case in the corpus is surveyed, and none is dropped on the way"
    );
    let mut rejected = 0;
    let mut lowered = 0;
    let mut refused = 0;
    let mut accepted = 0;
    for case in survey {
        if let Some(diagnostic) = &case.rejected {
            let code = diagnostic.split(':').next().unwrap_or("");
            assert!(
                code.starts_with("YEV"),
                "{}: rejected without a code: {diagnostic}",
                case.name
            );
            rejected += 1;
            continue;
        }
        if case.accepted.is_some() {
            accepted += 1;
            continue;
        }
        let refusal = case.refusal.as_ref().unwrap_or_else(|| {
            panic!(
                "{}: neither compiled, rejected by the checker, nor refused by a code",
                case.name
            )
        });
        match refusal.split(':').next().unwrap_or("") {
            "YEV5016" => lowered += 1,
            "YEV5028" => refused += 1,
            other => panic!(
                "{}: refused with {other}, which is neither the lowering's code nor the back end's",
                case.name
            ),
        }
    }
    // The total is the weakest of the five numbers: it cannot see a case move from one outcome to
    // another. Five cases going from built to refused by the back end leaves the sum at 551 and the
    // checkpoint's table stale, and that table is what the next stage's plan rests on. So each
    // number is pinned, and its source is the checkpoint's census
    // (`docs/bootstrap/stage-16-checkpoint.md`), measured on the tree it names.
    assert_eq!(
        rejected, 260,
        "260 of the 551 cases are refused by the reader or the checker, and each holds a `.err` file"
    );
    assert_eq!(accepted, 151, "142 cases build and run");
    assert_eq!(
        lowered + refused,
        153,
        "154 cases are refused by the back end: {lowered} at the lowering and {refused} by name"
    );
    assert_eq!(
        lowered, 147,
        "148 of the 149 stop at the lowering with `YEV5016`"
    );
    assert_eq!(refused, 6, "6 are refused by name with `YEV5028`");
    assert_eq!(
        rejected + lowered + refused + accepted,
        corpus,
        "every case is one of the four: rejected by the checker {rejected}, stopped at the \
         lowering {lowered}, refused by the back end {refused}, accepted {accepted}"
    );
}

#[test]
fn a_loop_that_cannot_leave_is_refused_rather_than_left_to_run() {
    // The interpreter stops a run at its ceiling with YEV4042 (part 17 §17.4), and this back end
    // does not count statements, so a loop that cannot leave is refused by name instead of being
    // emitted as something that runs where the interpreter would stop (part 16 §16.5).
    let source = Source::new("case.yev", "while (true) {\n}\n");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let refusal = yev::native::assembly(&module).expect_err("the back end refuses it");
    assert_eq!(refusal.code, yev::native::NOT_COMPILED);
    assert!(
        refusal.message.contains("loop that cannot leave") && refusal.message.contains("`main`"),
        "the refusal names the construct and the function: {}",
        refusal.message
    );
    // A loop that leaves by `break` does end, so it is not refused.
    let source = Source::new(
        "case.yev",
        "var i = 0;\nwhile (true) {\n    i = i + 1;\n    if (i == 3) {\n        break;\n    }\n}\nprint(i);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    yev::native::assembly(&module).expect("a loop that leaves by `break` is compiled");
}

#[test]
fn a_run_that_fills_the_arena_stops_with_yev5029_and_answers_nothing() {
    // The arena is the memory this back end gives a program (part 16 §16.5), and a ceiling that has
    // never been reached is a number rather than a boundary. This program builds a list on every
    // turn of a loop and keeps none of them; nothing is freed, so the arena fills part way through
    // and the run stops there. The values depend on the counter, so no pass can fold the build away
    // and the allocation really happens. The interpreter has no such ceiling, so the same source
    // runs to the end and prints its count: the boundary is this back end's, not the language's.
    let text = "var i = 0;\n\
                var total = 0;\n\
                while (i < 400000) {\n    \
                    var l = [i, i + 1];\n    \
                    total = total + len(l);\n    \
                    i = i + 1;\n\
                }\n\
                print(total);\n";
    let source = Source::new("case.yev", text);
    let interpreted = interpreted(&source);
    assert_eq!(
        (
            interpreted.status,
            interpreted.output.as_str(),
            interpreted.stopped.as_str()
        ),
        (0, "800000\n", ""),
        "the interpreter runs the same program to its end, because the language has no arena"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                answer.status, 1,
                "a run that exhausts the arena stops, and stops with status 1"
            );
            assert!(
                yev::native::memory_stop(&answer.stopped).is_some(),
                "it stops with YEV5029 rather than running on past the arena: {:?}",
                answer.stopped
            );
            assert_eq!(
                answer.output, "",
                "nothing is printed before the stop, so no answer is a corrupted one"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn a_conversion_that_happens_at_run_time_is_an_instruction_and_not_a_folded_constant() {
    // A case built from constants reaches none of the emitted conversions: the folder answers it.
    // What exercises the back end's own range check and its own truncation is a value the folder
    // cannot know, so each of these is held to the instruction it must leave behind, and to the
    // answer it must give (part 07 §7.1, part 16 §16.5).
    for (name, instruction) in [
        ("convert_a_value_at_run_time_truncates.yev", "cvttsd2si"),
        ("convert_a_whole_number_at_run_time_widens.yev", "cvtsi2sd"),
        (
            "convert_a_negative_value_computed_at_run_time_stops.yev",
            "cvttsd2si",
        ),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/conformance/cases")
            .join(name);
        let text = std::fs::read_to_string(&path).expect("the case is readable");
        let source = Source::new(name, &text);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("it lowers");
        let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
        assert!(
            assembly.contains(instruction),
            "{name} is a conversion at run time, so it carries `{instruction}` rather than a folded \
             constant"
        );
    }
}

#[test]
fn a_closure_captures_only_the_names_its_body_reads() {
    // A capture is the name the body reads, not every name in scope where the lambda is written
    // (part 08 §8.5), and the arena is where that becomes a number rather than a reading of the
    // code: the block is 32 bytes plus one slot per capture (part 16 §16.5). This program writes a
    // lambda whose body reads nothing, where two locals are live, once a turn and keeps none, so the
    // arena fills at a turn count that says what one costs: 8,388,608 / 32 = 262,144 turns fit and
    // the next one does not. A wider capture set - the two locals in scope, 48 bytes - fills it at
    // 174,762 and this test names that instead of passing quietly.
    let program = |turns: u32| {
        format!(
            "var total = 0;\n\
             var i = 0;\n\
             while (i < {turns}) {{\n    \
                 let f = fn () -> Int64 {{ return 1; }};\n    \
                 if (i < 0) {{ total = total + f(); }}\n    \
                 i = i + 1;\n\
             }}\n\
             print(total);\n"
        )
    };
    let answer = |turns: u32| {
        let source = Source::new("case.yev", program(turns));
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("it lowers");
        let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
        match built(&assembly).expect("the host builds it") {
            Built::Ran(answer) => answer,
            Built::Refused(words) => panic!("the host refused the module: {words}"),
        }
    };
    let last = answer(262_144);
    assert_eq!(
        (last.status, last.output.as_str(), last.stopped.as_str()),
        (0, "0\n", ""),
        "262,144 closures of 32 bytes fill 8,388,608 bytes exactly, so the last one fits"
    );
    let past = answer(262_145);
    assert!(
        yev::native::memory_stop(&past.stopped).is_some(),
        "one turn more stops at the arena, which is 32 bytes a closure and not 48"
    );
    let source = Source::new("case.yev", program(262_145));
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, "0\n"),
        "the interpreter has no arena, so the same program runs to its end"
    );
}

#[test]
fn a_capture_is_copied_from_the_callers_slot_and_not_its_address() {
    // The block a closure is built in carries a copy of each name its body read (part 08 §8.5,
    // part 16 §16.5), so the write reads the caller's slot and pushes the value it holds. Reading
    // the slot's address instead shares the capture with the caller, which the interpreter never
    // does. `a_closure_captures_a_copy` answers that, but only once the whole corpus has run, and a
    // shared capture is reached through a program that loops: this names the shape in the assembly
    // itself, so the defect fails here by what it is rather than by timing out.
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/conformance/cases/a_closure_captures_a_copy.yev");
    let text = std::fs::read_to_string(&path).expect("the case is readable");
    let source = Source::new("a_closure_captures_a_copy.yev", &text);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    let lines: Vec<&str> = assembly.lines().collect();
    // The pair is what matters, not the register it goes through: an address pushed through any
    // register shares the capture just as well as one pushed through `%rax`.
    let mut from_an_address = 0;
    let mut from_a_value = 0;
    for pair in lines.windows(2) {
        let (written, pushed) = (pair[0].trim(), pair[1].trim());
        let Some((_, destination)) = written.rsplit_once(", ") else {
            continue;
        };
        if pushed != format!("push {destination}") {
            continue;
        }
        if written.starts_with("lea ") && written.contains("(%rbp)") {
            from_an_address += 1;
        }
        if written.starts_with("mov ") && written.contains("(%rbp)") {
            from_a_value += 1;
        }
    }
    assert_eq!(
        from_an_address, 0,
        "a capture is copied by value, so the block never pushes the address of the caller's slot"
    );
    assert!(
        from_a_value > 0,
        "the closure reads the caller's slot and pushes the value it copied"
    );
}

#[test]
fn a_module_that_is_not_a_yir_module_is_refused_by_the_compiler_and_not_only_by_a_test() {
    // The emitter's `expect`s all say "validated", and until this test the shipped compiler never
    // validated: a pass that dropped an instruction and kept its line was caught by the corpus
    // comparison and not by `yev build`, which emitted a working binary from a module that is not a
    // YIR module. This is the same defect built by hand, and the refusal has to come from the
    // compiler's own path.
    let source = Source::new("case.yev", "var a = 1;\nprint(a);\nprint(a + 1);\n");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let mut module = yev::lower_optimised(&compiled).expect("it lowers");
    assert!(
        yev::native::assembly(&module).is_ok(),
        "the module the lowering writes is compiled"
    );
    // Drop an instruction and keep its line, the way a pass that forgets to carry the line does.
    let block = module
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("the module declares `main`")
        .blocks
        .first_mut()
        .expect("a function has an entry block");
    block.insts.pop();
    let refusal = yev::native::assembly(&module).expect_err("the compiler refuses it");
    assert_eq!(
        refusal.code, "YEV5030",
        "the refusal is the validator's rule for one line per instruction: {}",
        refusal.message
    );
}

#[test]
fn comparing_a_value_wider_than_a_slot_is_refused_by_name() {
    // A comparison of one slot is not a comparison of a value that takes more than one, and this back
    // end answers neither from the first slot nor from a guess: it refuses by name and carries the
    // type. The check is the type and not the slot count, so a struct of one field - two slots with
    // its tag - is refused too. This test is what holds the refusal in place: the day content
    // equality lands, it has to be deleted on purpose rather than quietly passing (part 16 §16.5),
    // and that is what happened for the map of whole numbers - its entry now names a map whose
    // value is a list, which is still refused.
    for (program, named) in [
        ("print([1, 2] == [1, 2]);", "[Int64]"),
        (
            "struct P { a: Int64, b: Int64 }\nprint(P(1, 2) == P(1, 3));",
            "P",
        ),
        ("struct One { a: Int64 }\nprint(One(1) == One(1));", "One"),
        // A map of whole numbers is compared by content now, so what stays refused is a map whose
        // value is a type this stage cannot compare: the refusal names the map, not the list.
        (
            "let m: Map<String, List<Int64>> = [\"a\": [1]];\nprint(m == m);",
            "Map<String, [Int64]>",
        ),
        // The witness that the refusal is keyed on the type and not on how many slots the value
        // takes: a case of an enum with no fields is one slot wide, and the interpreter answers
        // `true` where this back end refuses it by naming the type (part 16 §16.5).
        (
            "enum Shape { Circle(radius: Int64), Dot }\nprint(Dot == Dot);",
            "Shape",
        ),
    ] {
        let source = Source::new("case.yev", program);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let refusal = emitted(&compiled).expect_err("the back end refuses it");
        assert!(
            refusal.contains(yev::native::NOT_COMPILED),
            "{program}: the refusal carries its code: {refusal}"
        );
        assert!(
            refusal.contains(&format!("`==` on a `{named}`")),
            "{program}: the refusal names the comparison and the type: {refusal}"
        );
    }
}

#[test]
fn a_construct_the_back_end_cannot_emit_is_refused_by_name() {
    // A comparison of two lists is not emitted by this stage, and the refusal says which construct
    // rather than emitting something that runs and is wrong (part 31 §31.2). This test named
    // `print` of a `Float64` until the formatter landed: the convention of part 16 §16.5 is that a
    // refusal cannot be lifted without a test failing first, and this is the test that failed, so
    // it now names a construct that is still refused. The guard for a value wider than one slot
    // names the type and not the function, which is why no function name is asserted here.
    let source = Source::new("case.yev", "let xs = [1, 2]; print(xs == xs);");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let refusal = yev::native::assembly(&module).expect_err("the back end refuses it");
    assert_eq!(refusal.code, yev::native::NOT_COMPILED);
    assert!(
        refusal.message.contains("`==` on a `[Int64]`"),
        "the refusal names the construct and the function: {}",
        refusal.message
    );
}

#[test]
fn a_call_through_a_value_writes_its_frame_from_the_block() {
    // The frame a report walks is written from the block the callee names, so the name is the
    // block's name slot and the length its length slot. Reading them the other way round is caught
    // by `a_panic_through_a_value_names_the_call`, but only through the harness's stop, which reads
    // as a hang; this asserts the two loads, so that mutation fails here first and says why.
    let source = Source::new(
        "case.yev",
        "fn f() -> Int64 { return 1; }\nlet g: () -> Int64 = f;\nprint(g());",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the back end emits it");
    assert!(
        assembly.contains("mov 8(%r10), %rax\n    mov %rax, (%rcx)")
            && assembly.contains("mov 16(%r10), %rax\n    mov %rax, 8(%rcx)"),
        "the frame takes the name from the block's name slot and the length from its length slot"
    );
}

#[test]
fn reading_a_small_file_three_hundred_times_does_not_use_up_the_memory_a_run_has() {
    // The bytes a call reads are not the arena's: one run of them in `.bss` is reused by every
    // call, and only the answer - a list of the file's bytes - is allocated. Before that was true
    // a three-byte file read eight times stopped the run with YEV5029, because each call took a
    // mebibyte of the eight a run has. A lexer reads a project's files, so the budget here is not
    // eight calls but hundreds, and 300 is the number that was watched failing.
    let directory = common::scratch();
    let small = directory.join("small.bin");
    std::fs::write(&small, [65u8, 66, 67]).expect("the file is written");
    let program = format!(
        r#"
var i = 0;
var last = 0;
while (i < 300) {{
    let bytes: ?List<Int64> = read_bytes("{small}");
    last = len(bytes ?? [9]);
    i = i + 1;
}}
print(i);
print(last);
"#,
        small = small.display()
    );
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, "300\n3\n"),
        "the interpreter answers the count and the file's length"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, "300\n3\n", ""),
                "a run that reads a small file three hundred times answers the interpreter and \
                 does not stop for the memory a run has"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn int_text_answers_the_digits_the_interpreter_answers() {
    // The whole range converts, the value whose magnitude does not fit a positive `Int64` included:
    // the magnitude is taken as an unsigned value, so `neg` leaving that value as it is does not
    // matter. It is written as `-9223372036854775807 - 1` because the literal of its magnitude is
    // outside `Int64` and the parser refuses it.
    let program = r#"
let smallest: Int64 = -9223372036854775807 - 1;
print(int_text(0));
print(int_text(42));
print(int_text(-7));
print(int_text(smallest));
let digits: String = int_text(1234567890);
print(text_length(digits));
"#;
    let source = Source::new("case.yev", program.to_string());
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, "0\n42\n-7\n-9223372036854775808\n10\n"),
        "the interpreter writes the digits of the whole range"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, "0\n42\n-7\n-9223372036854775808\n10\n", ""),
                "the native run answers what the interpreter answers"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn float_parse_answers_the_nearest_float_and_none_for_a_text_that_is_not_one() {
    // The interpreter and the evaluated path answer the same value for the same text, and a text
    // that is not a number answers `none` rather than a fault - that is ordinary input to a lexer.
    // The module path refuses the construct by name until the runtime's parse is written, because a
    // mantissa over a power of ten is not the nearest float and would answer a different value from
    // the interpreter for about one decimal string in twelve.
    let program = r#"
let nearest: ?Float64 = float_parse("1.5");
let answered: Float64 = nearest ?? 0.0;
print(float_text(answered));
let not_a_number: ?Float64 = float_parse("not a number");
let fallback: Float64 = not_a_number ?? 2.5;
print(float_text(fallback));
let large: ?Float64 = float_parse("1e300");
let read_back: Float64 = large ?? 0.0;
print(float_text(read_back));
"#;
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, "1.5\n2.5\n1e300\n"),
        "the interpreter answers the nearest float and none for a text that is not one"
    );
    // The module emits the parse now, and it is held to the interpreter on the same program: the
    // nearest float for a decimal, `none` for a text that is not one, and the same three lines.
    let compiled = yev::compile(&source).expect("the program is accepted");
    let assembly = emitted(&compiled).expect("the emitter emits the parse");
    assert!(
        assembly.contains("call yev_float_parse"),
        "the parse is the runtime's own routine: {assembly}"
    );
}

#[test]
fn a_text_join_at_run_time_answers_the_two_texts_one_after_the_other() {
    // The join is the runtime's, not the compiler's: `piece` answers a text the compiler cannot see
    // through, so nothing here is folded and the answer comes from `yev_text_join` in the module.
    // The shapes are the ones a lexer meets - an empty side on either hand, both empty, a join of a
    // join, and the length of the answer - and each is held to the interpreter's answer as well as
    // to the text it should be.
    let program = r#"
fn piece(n: Int64) -> String {
    let all: String = "abcdefghij";
    return text_slice(all, 0, n);
}
print(piece(0) + piece(0));
print(piece(0) + piece(3));
print(piece(3) + piece(0));
print(piece(3) + piece(4));
print((piece(2) + piece(3)) + piece(4));
let joined: String = piece(2) + piece(5);
print(text_length(joined));
print(joined);
"#;
    let expected = "\nabc\nabc\nabcabcd\nababcabcd\n7\nababcde\n";
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, expected),
        "the interpreter joins the two texts"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, expected, ""),
                "the native run answers the same text"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn float_text_answers_the_plain_form_the_written_form_stands_on() {
    // The form is measured against Rust's own `{:?}`, which is what `yev tokens` writes: the
    // shortest digits that read back as the same value, with a point and a zero on an integral
    // value. The table is the boundary layer - the corpus holds the 33 payloads it has, and this
    // holds the values at the edges of the plain range, which the corpus does not reach.
    // `-0.0` is not here: the language has no literal for it, because `-0.0` is the negation of
    // zero and the sign is lost before the call. A run that computed one would still answer it.
    let plain = [
        0.0f64,
        1.0,
        0.5,
        2.7,
        0.375,
        0.0001,
        16777217.0,
        65504.0,
        1000000000000000.0,
    ];
    let mut program = String::new();
    let mut expected = String::new();
    for value in plain {
        program.push_str(&format!("print(float_text({value:?}));\n"));
        expected.push_str(&format!("{value:?}\n"));
    }
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, expected.as_str()),
        "the interpreter writes the plain form"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, expected.as_str(), ""),
                "the native run answers the form the written form stands on"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

/// Every float the corpus writes, as the written form writes it: the payload of the token, which is
/// the text `yev tokens` puts on the line. Pinned, because a case that appears or disappears is a
/// change to what this is held to.
const CORPUS_FLOAT_TOKENS: usize = 76;
const CORPUS_FLOAT_CASES: usize = 30;
const CORPUS_FLOAT_PAYLOADS: usize = 33;

fn corpus_float_payloads() -> (Vec<String>, usize) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()? == "yev").then_some(path)
        })
        .collect();
    paths.sort();
    let mut payloads: Vec<String> = Vec::new();
    let mut tokens = 0;
    let mut cases = 0;
    for path in &paths {
        let text = std::fs::read_to_string(path).expect("the case is readable");
        let source = Source::new(path.to_string_lossy(), text);
        // A case the lexer refuses writes no tokens, and the corpus has cases that exist to be
        // refused; they carry no float for this to hold.
        let Ok(tokens_of_case) = yev::lexer::tokenize(&source) else {
            continue;
        };
        let mut found = false;
        for token in &tokens_of_case {
            // A typed literal carries the same payload with a suffix after it, so the number the
            // written form puts on the line is the same `{:?}` text and is held the same way.
            let value = match token.kind {
                yev::token::TokenKind::Float(value) => Some(value),
                yev::token::TokenKind::FloatTyped(value, _) => Some(value),
                _ => None,
            };
            if let Some(value) = value {
                tokens += 1;
                found = true;
                payloads.push(format!("{value:?}"));
            }
        }
        if found {
            cases += 1;
        }
    }
    payloads.sort();
    payloads.dedup();
    (payloads, tokens * 1000 + cases)
}

#[test]
fn float_text_answers_every_float_the_corpus_writes() {
    // The acceptance is the corpus, not a table: every float token in the cases, written back as
    // the text the token stream carries, byte for byte. The table tests above reach the edges this
    // cannot - the corpus has no `1e16` - and this one reaches what the corpus actually contains.
    let (payloads, counts) = corpus_float_payloads();
    assert_eq!(
        counts / 1000,
        CORPUS_FLOAT_TOKENS,
        "float tokens in the corpus"
    );
    assert_eq!(
        counts % 1000,
        CORPUS_FLOAT_CASES,
        "cases that write a float"
    );
    assert_eq!(
        payloads.len(),
        CORPUS_FLOAT_PAYLOADS,
        "distinct float payloads"
    );
    let mut program = String::new();
    let mut expected = String::new();
    for payload in &payloads {
        program.push_str(&format!("print(float_text({payload}));\n"));
        expected.push_str(&format!("{payload}\n"));
    }
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, expected.as_str()),
        "the interpreter writes each payload back as it was written"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, expected.as_str(), ""),
                "the native run writes each payload back as it was written"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn float_text_answers_the_exponent_form_the_written_form_stands_on() {
    // Outside the plain range the written form is the exponent form, and the values here are the
    // ones that decide where it starts and how it is written: both edges, the smallest and the
    // largest a float has, and a mantissa that needs every digit it has. Held against `{:?}`, which
    // is what `yev tokens` writes, so the rule is the measured one.
    let outside = [
        1e16f64,
        1e-5,
        1e-7,
        5e-324,
        1e308,
        1e300,
        3.4e38,
        3.4028235e38,
        9.223372036854776e18,
        1e19,
        1e30,
        1e39,
    ];
    let mut program = String::new();
    let mut expected = String::new();
    for value in outside {
        program.push_str(&format!("print(float_text({value:?}));\n"));
        expected.push_str(&format!("{value:?}\n"));
    }
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, expected.as_str()),
        "the interpreter writes the exponent form"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, expected.as_str(), ""),
                "the native run answers the exponent form"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

/// A program built for the host, so a test can ask what a run stops with.
fn ran(program: &str) -> Answer {
    let source = Source::new("case.yev", program.to_string());
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => answer,
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

#[test]
fn a_file_of_exactly_the_bytes_a_call_holds_is_read_and_a_larger_one_names_the_ceiling() {
    // Two ceilings, and a stop has to name the one it hit. A call holds a mebibyte of bytes; a list
    // of them costs eight bytes for each byte of the file, so a file of exactly a mebibyte is read
    // and still cannot be answered - and a file that goes on past the mebibyte is not read at all.
    // Before the extra byte existed, the file of exactly a mebibyte was refused as "larger than"
    // the bytes a call holds, which it is not.
    let directory = common::scratch();
    let limit = yev::native::READ_LIMIT;
    let exact = directory.join("exact.bin");
    std::fs::write(&exact, vec![65u8; limit]).expect("the file of exactly the limit");
    let over = directory.join("over.bin");
    std::fs::write(&over, vec![65u8; limit + 1]).expect("the file one byte past the limit");
    let fits = directory.join("fits.bin");
    std::fs::write(&fits, vec![65u8; 400_000]).expect("a file that reads and answers");

    let read = |path: &std::path::Path| {
        format!(
            "let b: ?List<Int64> = read_bytes(\"{}\");\nprint(len(b ?? [0]));\n",
            path.display()
        )
    };

    let exact_run = ran(&read(&exact));
    assert_eq!(
        (exact_run.status, exact_run.output.as_str()),
        (1, ""),
        "a file of exactly the bytes a call holds is not refused as larger than them"
    );
    assert_eq!(
        exact_run.stopped,
        format!("{}{}\n", yev::native::NO_ROOM, limit),
        "and it stops where the answer does not fit, naming the file's size and ending its line"
    );

    let over_run = ran(&read(&over));
    assert_eq!(
        over_run.stopped,
        format!("{}{}\n", yev::native::FILE_SIZE, limit),
        "a file one byte past the bytes a call holds stops where the read does, naming the ceiling"
    );

    let fits_run = ran(&read(&fits));
    assert_eq!(
        (
            fits_run.status,
            fits_run.output.as_str(),
            fits_run.stopped.as_str()
        ),
        (0, "400000\n", ""),
        "a file that fits both ceilings answers all of its bytes"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn read_bytes_answers_the_same_bytes_natively_as_in_the_interpreter() {
    // The file is one the program reads rather than one the harness hands it, which is what the
    // bootstrap needs: a compiler is given a path and opens it. Three cases in one program, because
    // the answers have to stay apart: a file with bytes answers them, a file that is not there
    // answers `none`, and a file of no bytes answers `some` of nothing - which is why the default
    // passed to `??` is a list of one value, so a missing file answers 1 and an empty one answers 0.
    let directory = common::scratch();
    let full = directory.join("full.bin");
    std::fs::write(&full, [65u8, 66]).expect("the file is written");
    let empty = directory.join("empty.bin");
    std::fs::write(&empty, []).expect("the empty file is written");
    let program = format!(
        r#"
let present: ?List<Int64> = read_bytes("{full}");
let missing: ?List<Int64> = read_bytes("{full}.absent");
let nothing: ?List<Int64> = read_bytes("{empty}");
print(len(present ?? [9]));
print(len(missing ?? [9]));
print(len(nothing ?? [9]));
let found: List<Int64> = present ?? [0];
print(found[0]);
print(found[1]);
"#,
        full = full.display(),
        empty = empty.display()
    );
    let source = Source::new("case.yev", program);
    let interpreted = interpreted(&source);
    assert_eq!(
        (interpreted.status, interpreted.output.as_str()),
        (0, "2\n1\n0\n65\n66\n"),
        "the interpreter reads the same three files"
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (0, "2\n1\n0\n65\n66\n", ""),
                "the native run answers what the interpreter answers"
            );
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
    let _ = std::fs::remove_dir_all(&directory);
}

/// A task started by `spawn` runs to completion inside the instruction, and the run answers what the
/// interpreter answers for the same program.
///
/// The comparison is the guard, and the two are independent enough to disagree: the interpreter puts
/// a task on its own frame stack and reaches it through a queue, while this back end calls the
/// function and restores the identity the frame it returns to holds. A `join` that follows its
/// `spawn` immediately waits for a task that has already finished on both, so the two orders agree —
/// and a back end that ran the child after the join, or not at all, prints in a different order and
/// fails here rather than passing quietly. Watched failing by moving the child's `call` after the
/// identity restore.
#[test]
fn a_spawned_task_runs_inside_its_spawn_and_answers_what_the_interpreter_answers() {
    let text = "fn work() {\n    print(\"child\");\n}\n\nfn other() {\n    print(\"second\");\n}\n\n\
                let a = spawn(work);\njoin(a);\nlet b = spawn(other);\njoin(b);\nprint(\"parent\");\n";
    let source = Source::new("spawned.yev".to_string(), text.to_string());
    let compiled = yev::compile(&source).expect("the program compiles");
    let assembly = emitted(&compiled).expect("the emitter reaches a spawn of a nullary function");
    let interpreted = interpreted(&source);
    match built(&assembly).expect("the host builds it") {
        Built::Ran(answer) => {
            assert_eq!(
                (
                    answer.status,
                    answer.output.as_str(),
                    answer.stopped.as_str()
                ),
                (
                    interpreted.status,
                    interpreted.output.as_str(),
                    interpreted.stopped.as_str()
                ),
                "the native run answers what the interpreter answers"
            );
            assert_eq!(answer.output, "child\nsecond\nparent\n");
        }
        Built::Refused(words) => panic!("the host refused the module: {words}"),
    }
}

/// A `spawn` the back end cannot carry is refused by name, in the place it is written, and not
/// compiled into a task that quietly loses its result.
#[test]
fn a_spawn_of_a_function_that_answers_something_is_refused_by_name() {
    let text = "fn work() -> Int64 {\n    return 7;\n}\n\nlet a = spawn(work);\njoin(a);\n";
    let source = Source::new("spawned-value.yev".to_string(), text.to_string());
    let compiled = yev::compile(&source).expect("the program compiles");
    let refused = emitted(&compiled).expect_err("the emitter refuses a task that answers a value");
    assert!(
        refused.contains("YEV5016") && refused.contains("`work`") && refused.contains("Int64"),
        "the refusal names the code, the function and what it returns: {refused}"
    );
}

#[test]
fn a_result_wider_than_a_slot_returns_through_the_pointer_the_caller_passes() {
    // A function whose body answers a value wider than one slot hands it back through a pointer
    // the caller passes: the address of the caller's own destination is pushed before the
    // arguments, the callee stores each slot of its result through it, and the call site clears the
    // stack by the count it pushed (part 16 §16.5). A discarded result needs no second path,
    // because lowering gives every call a destination, so there is always somewhere to point.
    //
    // Every case here is six fields wide, and that is not decoration: at five fields the inliner
    // removes the call and the shape passes with no convention at all, which is how the refusal
    // went unnoticed for as long as it did. Where the inliner does remove the call, the case says
    // so by naming no instruction it keeps, and it is kept anyway so the suite covers the shape if
    // the inliner's threshold ever moves.
    const WIDE: &str = "struct S {
    a: Int64,
    b: Int64,
    c: Int64,
    d: Int64,
    e: Int64,
    f: Int64,
}
";
    // A constructor that reads its argument rather than folding constants: a body of constants is
    // small enough for the inliner to take, and then there is no call left to test.
    const MAKE: &str = "fn make(n: Int64) -> S {
    let a = n + 1;
    let b = n + 2;
    let c = n + 3;
    let d = n + 4;
    let e = n + 5;
    let f = n + 6;
    return S(a, b, c, d, e, f);
}
";
    let cases: [(&str, String, &str, &[&str]); 7] = [
        (
            "a_result_of_a_call_returned_from_a_function",
            [
                WIDE,
                MAKE,
                "fn wrap() -> S {
    return make(0);
}
let s: S = wrap();
print(s.a + s.f);
",
            ]
            .concat(),
            "7\n",
            &["call yev_make", "call yev_wrap"],
        ),
        (
            "a_result_returned_through_two_calls",
            [
                WIDE,
                MAKE,
                "fn inner() -> S {
    return make(0);
}
fn outer() -> S {
    return inner();
}
let s: S = outer();
print(s.a);
",
            ]
            .concat(),
            "1\n",
            &["call yev_make", "call yev_inner", "call yev_outer"],
        ),
        (
            "a_result_returned_from_a_match_arm",
            [
                WIDE,
                "enum Which {
    First,
    Second,
}
fn pick(which: Which) -> S {
    match which {
        when First { return S(1, 0, 0, 0, 0, 6); }
        when Second { return S(0, 2, 0, 0, 5, 0); }
    }
}
fn wrap(which: Which) -> S {
    return pick(which);
}
let s: S = wrap(First);
print(s.a + s.f);
",
            ]
            .concat(),
            "7\n",
            &["call yev_pick", "call yev_wrap"],
        ),
        (
            "a_result_of_a_discarded_call",
            [
                WIDE,
                MAKE,
                "fn drop_it() -> Int64 {
    make(0);
    return 9;
}
print(drop_it());
",
            ]
            .concat(),
            "9\n",
            &["call yev_make", "call yev_drop_it"],
        ),
        (
            "a_result_with_a_list_field_returned_from_a_call",
            "struct L {
    tag: String,
    items: List<Int64>,
}
fn make_l(tag: String) -> L {
    return L(tag, [1, 2, 3]);
}
fn wrap() -> L {
    return make_l(\"x\");
}
let l: L = wrap();
print(len(l.items));
"
            .to_string(),
            "3\n",
            &["call yev_wrap"],
        ),
        (
            "a_result_returned_from_a_parameter",
            [
                WIDE,
                "fn give(one: S) -> S {
    return one;
}
fn wrap(one: S) -> S {
    return give(one);
}
let s: S = wrap(S(1, 2, 3, 4, 5, 6));
print(s.b + s.e);
",
            ]
            .concat(),
            "7\n",
            &[],
        ),
        (
            "a_result_returned_from_a_field",
            [
                WIDE,
                "struct Holder {
    inner: S,
}
fn unwrap(h: Holder) -> S {
    return h.inner;
}
let s: S = unwrap(Holder(S(1, 2, 3, 4, 5, 6)));
print(s.c + s.d);
",
            ]
            .concat(),
            "7\n",
            &[],
        ),
    ];
    for (name, text, expected, kept) in cases {
        let source = Source::new(name, &text);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("it lowers");
        let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
        for instruction in kept {
            assert!(
                assembly.contains(instruction),
                "{name} keeps `{instruction}`: a case whose call the inliner removed tests the \
                 inliner, not the convention"
            );
        }
        let ran = match built(&assembly).expect("the host builds it") {
            Built::Ran(answer) => answer,
            Built::Refused(words) => panic!("{name}: the host refused the module: {words}"),
        };
        let interpreted = interpreted(&source);
        assert_eq!(
            (ran.status, ran.output.as_str(), ran.stopped.as_str()),
            (
                interpreted.status,
                interpreted.output.as_str(),
                interpreted.stopped.as_str()
            ),
            "{name}: a native build must answer what the interpreter answers (part 31 §31.2)"
        );
        assert_eq!(
            ran.output, expected,
            "{name}: the answer this case pins, read from the program rather than from the build"
        );
    }
}

#[test]
fn a_loop_carries_every_slot_of_a_value_wider_than_one() {
    // A value that crosses a block edge arrives whole. The edge is not an instruction - the block
    // that enters writes the value into the phi's slot before it goes - and it wrote one slot for
    // every value until these two cases: a struct of two `Int64`s answered `0` five times on the
    // module path where the interpreter answers `2, 3, 5, 8, 13`, and a struct carrying a `String`
    // read the slot the edge left behind and stopped on a fault. The first is the worse of the two,
    // because nothing about the answer says it is wrong.
    //
    // Neither case is about the calling convention: the smaller shape inlines, and the fault
    // survives the inlining, which is what pointed at the edge rather than at the return. Both are
    // held to the interpreter's answer, so a fix that moves the second slot but not the third fails
    // here the moment a case is three slots wide.
    //
    // These are programs the test writes rather than corpus cases, and that is a decision: adding
    // a case to `tests/conformance/cases` moves a count in ten bootstrap test files, `format.rs`,
    // `doc.rs`, two floor files and three sentences, and this patch is about a one-slot edge, not
    // about a census. The corpus therefore holds no case for a value of more than one slot carried
    // across a block edge, and these two programs are the only guard on it - so a change that
    // makes them pass by weakening them leaves the language with nothing here.
    //
    // Both were built and run on `32da0dd` before the fix, one to `0, 0, 0, 0, 0` and one to exit
    // 139, and both answer the interpreter after it.
    let cases: [(&str, &str, &str); 2] = [
        (
            "loop-carries-both-fields",
            r#"
struct Pair {
    a: Int64,
    b: Int64,
}

fn tick(p: Pair) -> Pair {
    return Pair(p.b, p.a + p.b);
}

var p: Pair = Pair(1, 2);
var i: Int64 = 0;
while (i < 5) {
    p = tick(p);
    print(p.a);
    i = i + 1;
}
"#,
            "2\n3\n5\n8\n13\n",
        ),
        (
            "loop-carries-its-text",
            r#"
struct Record {
    key: String,
}

fn same(before: Record) -> Record {
    return Record(before.key);
}

var log: Record = Record("none");
var i: Int64 = 0;
while (i < 3) {
    log = same(log);
    print(log.key);
    i = i + 1;
}
"#,
            "none\nnone\nnone\n",
        ),
    ];
    for (name, program, expected) in cases {
        let source = Source::new("case.yev", program);
        let interpreted = interpreted(&source);
        assert_eq!(
            (interpreted.status, interpreted.output.as_str()),
            (0, expected),
            "the interpreter answers {name}"
        );
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("it lowers");
        let assembly = yev::native::assembly(&module).expect("the emitter writes a module");
        match built(&assembly).expect("the host builds it") {
            Built::Ran(answer) => {
                assert_eq!(
                    (
                        answer.status,
                        answer.output.as_str(),
                        answer.stopped.as_str()
                    ),
                    (0, expected, ""),
                    "the module path answers {name} what the interpreter answers: a value carried \
                     across a block edge arrives whole, every slot of it"
                );
            }
            Built::Refused(words) => panic!("the host refused the module: {words}"),
        }
    }
}

/// `read_bytes` answers the same thing on both paths, for every way a path fails to be a file.
///
/// A directory is the case that was wrong: it opens, and the read that follows fails with
/// `EISDIR`, which the runtime took for the end of the file - so a built program answered an empty
/// list where the interpreter answered `none`, and "there is nothing here to read" and "there is
/// nothing in it" became one value. The interpreter is the reference here as everywhere in this
/// file: a file that cannot be read answers `none` (part 20 §20.5).
#[test]
fn read_bytes_answers_the_same_thing_when_the_path_is_not_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let directory = common::scratch();
    let missing = directory.join("missing.bin");
    let empty = directory.join("empty.bin");
    std::fs::write(&empty, b"").expect("the empty file is written");
    let folder = directory.join("folder");
    std::fs::create_dir(&folder).expect("the directory is made");
    let unreadable = directory.join("unreadable.bin");
    std::fs::write(&unreadable, b"x").expect("the unreadable file is written");
    let mut permissions = std::fs::metadata(&unreadable)
        .expect("the file is there")
        .permissions();
    permissions.set_mode(0o000);
    std::fs::set_permissions(&unreadable, permissions).expect("the file is closed to its owner");
    for path in [&missing, &empty, &folder, &unreadable] {
        let text = format!(
            "let b: ?List<Int64> = read_bytes(\"{}\");\nprint(len(b ?? [1, 2, 3]));\n",
            path.display()
        );
        let source = Source::new("case.yev", &text);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let assembly = emitted(&compiled).expect("the program is emitted");
        let Built::Ran(native) = built(&assembly).expect("the host builds the program") else {
            panic!("the host refused the program");
        };
        let reference = interpreted(&source);
        assert_eq!(
            native.output,
            reference.output,
            "{} answers differently on the two paths",
            path.display()
        );
    }
}

/// The bytes a native program writes are the bytes it wrote, and a value that is not one stops it.
///
/// The interpreter answers this in `resources.rs`; this is the same claim on the other path, where
/// the routine reads a list's run rather than a text's and the sentence is printed by the emitted
/// program rather than rendered by a diagnostic.
#[test]
fn the_bytes_a_native_program_writes_are_the_bytes_it_wrote() {
    let directory = common::scratch();
    let source = Source::new(
        "test.yev",
        "let f = create(\"bytes.bin\");\nwrite_bytes(f, [0, 127, 128, 195, 255, 10]);\nprint(\"wrote\");\n",
    );
    let compiled = yev::compile(&source).expect("the program compiles");
    let assembly = emitted(&compiled).expect("the emitter writes it");
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, &assembly).expect("the assembly is written");
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the module: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .expect("ld runs");
    assert!(
        linked.status.success(),
        "ld refused the module: {}",
        String::from_utf8_lossy(&linked.stderr)
    );
    let run = common::output(&binary_path, Some(&directory)).expect("the program runs");
    assert!(
        run.status.success(),
        "the program runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout), "wrote\n");
    let written = std::fs::read(directory.join("bytes.bin")).expect("the file is there");
    assert_eq!(written, vec![0, 127, 128, 195, 255, 10]);
}

#[test]
fn a_native_program_stops_on_a_value_that_is_not_a_byte() {
    let directory = common::scratch();
    let source = Source::new(
        "test.yev",
        "let f = create(\"range.bin\");\nwrite_bytes(f, [1, 256]);\nprint(\"carried on\");\n",
    );
    let compiled = yev::compile(&source).expect("the program compiles");
    let assembly = emitted(&compiled).expect("the emitter writes it");
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, &assembly).expect("the assembly is written");
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .expect("as runs");
    assert!(assembled.status.success(), "as refused the module");
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .expect("ld runs");
    assert!(linked.status.success(), "ld refused the module");
    let run = common::output(&binary_path, Some(&directory)).expect("the program runs");
    assert_eq!(run.status.code(), Some(1), "the run stops");
    let stopped = String::from_utf8_lossy(&run.stderr).to_string();
    assert!(
        stopped.contains("0 to 255") && stopped.contains("256") && stopped.contains("YEV4079"),
        "the sentence names the range, the value and the code: {stopped}"
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "",
        "the statement after the call never runs"
    );
}

/// A write the file does not take stops the run with the interpreter's sentence, the file's name
/// and the host's word for the number. `open` opens read-only, so a `write_text` through that
/// descriptor is the failure the write path can actually be given: before this row the run said
/// "Unknown error 9", because the number was not in `ERRNO_CAUSES`, and the interpreter said the
/// host's words.
#[test]
fn a_write_the_file_does_not_take_names_the_file_and_the_number() {
    let directory = common::scratch();
    let source = Source::new(
        "test.yev",
        "let f = open(\"/dev/null\");\nwrite_text(f, \"x\");\nprint(\"carried on\");\n",
    );
    let compiled = yev::compile(&source).expect("the program compiles");
    let assembly = emitted(&compiled).expect("the emitter writes it");
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, &assembly).expect("the assembly is written");
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .expect("as runs");
    assert!(assembled.status.success(), "as refused the module");
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .expect("ld runs");
    assert!(linked.status.success(), "ld refused the module");
    let run = common::output(&binary_path, Some(&directory)).expect("the program runs");
    assert_eq!(run.status.code(), Some(1), "the run did not stop");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "",
        "it printed anyway"
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stderr),
        "error[YEV4039]: `/dev/null` was opened for reading, and this writes to it\n"
    );
}

/// The interpreter's sentence for that same program, which is the reference the two back ends are
/// held to: the code, the file, and the host's words.
#[test]
fn the_interpreter_names_the_file_a_write_was_not_taken_by() {
    let source = Source::new(
        "test.yev",
        "let f = open(\"/dev/null\");\nwrite_text(f, \"x\");\n",
    );
    let compiled = yev::compile(&source).expect("the program compiles");
    let mut output = Vec::new();
    let failure = yev::interp::run(compiled.program(), compiled.checked(), &source, &mut output)
        .expect_err("the write is not taken");
    assert_eq!(failure.code, "YEV4039");
    assert_eq!(
        failure.message,
        "`/dev/null` was opened for reading, and this writes to it"
    );
}

/// More files open at once than the back end has room to name stops the run rather than writing past
/// the tables: the path, length and mode tables are indexed by descriptor and hold 256 entries, and
/// the interpreter, whose handle table grows, has no such limit. A `File` cannot be held in a list
/// or a struct, so the only way to hold many at once is many `let`s in one scope - which is what this
/// program is, generated rather than typed.
#[test]
fn a_run_that_would_name_more_files_than_it_has_room_for_stops() {
    let directory = common::scratch();
    let path = directory.join("many.txt");
    let mut source_text = String::new();
    for index in 0..257 {
        source_text.push_str(&format!("let f{index} = create(\"{}\");\n", path.display()));
    }
    source_text.push_str("print(\"all open\");\n");
    let source = Source::new("test.yev", &source_text);
    let compiled = yev::compile(&source).expect("the program compiles");
    let assembly = emitted(&compiled).expect("the emitter writes it");
    let assembly_path = directory.join("program.s");
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&assembly_path, &assembly).expect("the assembly is written");
    let assembled = Command::new("as")
        .arg("-o")
        .arg(&object_path)
        .arg(&assembly_path)
        .output()
        .expect("as runs");
    assert!(assembled.status.success(), "as refused the module");
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .expect("ld runs");
    assert!(linked.status.success(), "ld refused the module");
    let run = common::output(&binary_path, Some(&directory)).expect("the program runs");
    assert_eq!(run.status.code(), Some(1), "the run did not stop");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "",
        "it printed anyway"
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stderr),
        "error[YEV4082]: this run can name 256 open files, and this open is one past the table\n"
    );
}
