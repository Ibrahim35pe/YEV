//! The permission broker of part 32 §32.2, walked over every capability and every state.
//!
//! YEV-MOB-02 says no engine asks for a permission itself: every request passes through the
//! broker. YEV-MOB-03 says the broker distinguishes seven states. YEV-MOB-06 says a refusal
//! is never fatal. The three together are a cross product, not a list: twelve capabilities
//! by seven states is eighty-four cells, and a test that names the interesting ones passes
//! as soon as its list is complete and says nothing about the cells nobody thought of.
//!
//! What this walk holds, per cell, and why each half can fail:
//!
//! - every capability is answered for every state, and the line names both - a capability
//!   the broker skipped, or a state it collapsed, shows up as a missing or repeated line;
//! - the answer is a function of the state alone, so the twelve capabilities agree on it -
//!   a capability that answered differently is an engine reaching around the broker, which
//!   is exactly the defect YEV-MOB-02 names;
//! - no cell is fatal (YEV-MOB-06), read from the field rather than from a comment;
//! - the six states that are not `granted` answer six different negative codes, and the
//!   granted one answers zero, so two states cannot collapse into one answer silently;
//! - and every state's answer matches its own row in a table, which is the only assertion here
//!   that says what an answer SHOULD be: the others compare cells to each other, and a broker
//!   that was uniformly wrong kept that shape - four mutations of the broker passed this walk
//!   before the table existed.
//!
//! This walk holds the broker to the one thing it decides - the answer for a state, the same for
//! every capability. It does not hold the other three inputs YEV-MOB-02 names, because the broker
//! does not read them yet, and it does not hold YEV-MOB-06's end-to-end claim that a refused
//! program keeps running, which `bootstrap/mobile/refusal_is_not_fatal.yev` does.

use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

/// The capability names the seam declares, in the order it declares them.
fn capabilities() -> Vec<String> {
    let source = std::fs::read_to_string(root().join("bootstrap/mobile/capability.yev"))
        .expect("the seam is readable");
    let start = source
        .find("struct Capabilities {")
        .expect("the seam is a struct");
    let end = source[start..].find('}').expect("the struct ends") + start;
    source[start..end]
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.trim().split_once(':')?;
            rest.trim()
                .starts_with("() -> Int64")
                .then(|| name.to_string())
        })
        .collect()
}

/// The states the broker's own enum declares, in the order it declares them.
fn states() -> Vec<String> {
    let source = std::fs::read_to_string(root().join("bootstrap/mobile/permission.yev"))
        .expect("the broker is readable");
    let start = source
        .find("enum Permission {")
        .expect("the broker declares the states");
    let end = source[start..].find('}').expect("the enum ends") + start;
    source[start..end]
        .lines()
        .filter_map(|line| {
            let name = line.trim().trim_end_matches(',');
            (!name.is_empty()
                && name != "enum Permission {"
                && name.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| name.to_string())
        })
        .collect()
}

/// An enum case written the way the broker writes it: `RefusedForGood` is `refused-for-good`.
fn written(case: &str) -> String {
    let mut out = String::new();
    for (index, character) in case.chars().enumerate() {
        if character.is_ascii_uppercase() && index > 0 {
            out.push('-');
        }
        out.extend(character.to_lowercase());
    }
    out
}

/// The answer each state gives, in the broker's own vocabulary, with the sentence it stands on.
///
/// YEV-MOB-03 names the seven states and says their answers differ; it names no codes, so the
/// codes below are the broker's own vocabulary and this table is what pins them. It exists
/// because every other assertion here compares cells to each other - capability to capability,
/// state to state - and a broker that was uniformly wrong kept the shape: `RefusedForGood`
/// answering `again=true`, every state answering `again=true`, a refusal carrying code `0`, and
/// two states swapping codes all passed the walk before this table was here.
const ANSWERS: [(&str, &str, &str); 7] = [
    // "granted": the application may proceed, and there is nothing to ask again for.
    ("granted", "0", "false"),
    // "refused": not now, and the application may ask again later.
    ("refused", "-1", "true"),
    // "refused with no further asking": asking again is the defect this row prevents.
    ("refused-for-good", "-2", "false"),
    // "limited or partial": what was granted is less than what was asked, and more may follow.
    ("limited", "-3", "true"),
    // "unavailable": nothing to ask on this device now, and a later run may find it.
    ("unavailable", "-4", "false"),
    // "requires a system setting": asking again is right once the setting is set.
    ("needs-setting", "-5", "true"),
    // "request cancelled": the person stopped this request, and may allow the next one.
    ("cancelled", "-6", "true"),
];

#[test]
fn every_capability_is_answered_for_every_state_the_broker_distinguishes() {
    let capabilities = capabilities();
    let states = states();
    assert_eq!(
        states.len(),
        7,
        "§32.2 names seven permission states: {states:?}"
    );
    assert_eq!(
        ANSWERS.len(),
        states.len(),
        "the table has a row per state the enum declares: {ANSWERS:?}"
    );
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(root().join("bootstrap/mobile/permission.yev"))
        .output()
        .expect("the compiler runs");
    assert!(
        run.status.success(),
        "the broker runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let rendered = String::from_utf8_lossy(&run.stdout).to_string();
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        lines.len(),
        capabilities.len() * states.len(),
        "the walk answers every capability in every state: {} cells for {} capabilities and {} states",
        lines.len(),
        capabilities.len(),
        states.len()
    );

    // The answer each state gives, taken from the first capability's row: every other
    // capability is held to it below.
    let mut by_state: Vec<Option<(String, String, String)>> = vec![None; states.len()];
    for (position, line) in lines.iter().enumerate() {
        let facts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            facts.len(),
            5,
            "line {} is `<capability> <state> <code> <again> <fatal>`: {line}",
            position + 1
        );
        let capability = capabilities[position / states.len()].as_str();
        // The enum's case is `RefusedForGood`; the broker writes it the way a reader reads it,
        // `refused-for-good`. The comparison is against the written form, derived from the case
        // rather than kept as a second list that could drift from the first.
        let state = written(&states[position % states.len()]);
        assert_eq!(
            (facts[0], facts[1]),
            (capability, state.as_str()),
            "line {} names `{} {}`, and the cell at that position is `{capability} {state}`: the \
             broker answers every capability in every state, in the order both lists are written",
            position + 1,
            facts[0],
            facts[1]
        );
        assert_eq!(
            facts[4], "false",
            "`{capability}` in state `{state}` answers fatal={}: YEV-MOB-06 says a refusal is never \
             fatal, so no cell may stop the program",
            facts[4]
        );
        // The state's own row, which is the only anchor in this file to what an answer should
        // be rather than to what the other answers are.
        let row = ANSWERS
            .iter()
            .find(|(name, _, _)| *name == state)
            .unwrap_or_else(|| {
                panic!(
                "`{state}` has no row in the table: every state the enum declares has one, and a \
                 state added without a row fails here rather than passing on its shape"
            )
            });
        assert_eq!(
            (facts[2], facts[3]),
            (row.1, row.2),
            "`{capability}` in state `{state}` answers code={} again={} where the table says `{}` \
             and `{}`: the answer belongs to the state, and a broker that is uniformly wrong keeps \
             every cell equal to every other cell",
            facts[2],
            facts[3],
            row.1,
            row.2
        );
        let answer = (
            facts[2].to_string(),
            facts[3].to_string(),
            facts[4].to_string(),
        );
        match &by_state[position % states.len()] {
            None => by_state[position % states.len()] = Some(answer),
            Some(first) => assert_eq!(
                first, &answer,
                "`{capability}` in state `{state}` answers `{} {} {}` where the first capability \
                 answered `{} {} {}` for the same state: the broker's answer is a function of the \
                 state, and a capability that answers differently is an engine reaching around it \
                 (YEV-MOB-02)",
                answer.0, answer.1, answer.2, first.0, first.1, first.2
            ),
        }
    }

    // Seven states, seven answers: granted is the one that proceeds, and the other six are
    // distinct negative codes, so no two states can collapse into one answer unnoticed.
    let granted = states
        .iter()
        .position(|state| state == "Granted")
        .expect("the broker distinguishes granted");
    let answers: Vec<&Option<(String, String, String)>> = by_state.iter().collect();
    assert_eq!(
        answers[granted].as_ref().map(|answer| answer.0.as_str()),
        Some("0"),
        "the granted state is the one that proceeds"
    );
    let mut codes: Vec<&str> = by_state
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != granted)
        .map(|(_, answer)| answer.as_ref().expect("every state is answered").0.as_str())
        .collect();
    let before = codes.len();
    codes.sort();
    codes.dedup();
    assert_eq!(
        codes.len(),
        before,
        "the six states that are not granted answer six different codes: {codes:?}"
    );
}

/// YEV-MOB-06 as a program: a refusal arrives as a value, the program keeps running, and the
/// granted path runs too.
///
/// The field `fatal` is a constant - no state is fatal - and a constant assertion is passed by a
/// broker that never produces a refusal at all. This test is the other half: the smallest program
/// that asks, is refused, and carries on with something observable afterwards, run on both paths
/// a program runs on. Its limit is stated in the program: the program chooses to continue, so what
/// it holds is the broker's answer and the runtime, not the application's choices.
#[test]
fn a_refused_capability_does_not_stop_the_program() {
    let program = root().join("bootstrap/mobile/refusal_is_not_fatal.yev");
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&program)
        .output()
        .expect("the compiler runs");
    assert!(
        run.status.success(),
        "the program runs to its end with a refusal in it: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let rendered = String::from_utf8_lossy(&run.stdout).to_string();
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        lines.len(),
        3,
        "the program prints the refusal, the granted path and its last line: {rendered:?}"
    );
    assert!(
        lines[0].starts_with("camera refused:"),
        "the refused capability says so first: {rendered:?}"
    );
    assert!(
        lines[1].starts_with("microphone granted:"),
        "the granted capability runs its own path: {rendered:?}"
    );
    assert_eq!(
        lines[2], "the program is still running",
        "the last line is printed after the refusal, so a refusal that stopped the program fails here"
    );

    // The code the broker itself answers for `refused`, read from the broker's own walk rather
    // than repeated: the program carries a copy of the shape, and this holds the copy to it.
    let broker = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(root().join("bootstrap/mobile/permission.yev"))
        .output()
        .expect("the broker runs");
    let broker = String::from_utf8_lossy(&broker.stdout).to_string();
    let refused_code = broker
        .lines()
        .find_map(|line| {
            let facts: Vec<&str> = line.split_whitespace().collect();
            (facts.get(1) == Some(&"refused")).then(|| facts[2].to_string())
        })
        .expect("the broker answers the refused state");
    let program_source = std::fs::read_to_string(&program).expect("the program is readable");
    // A negative literal is written `0 - 1` in this language, so the program's text may spell
    // the code either way; the code itself is what is compared.
    let magnitude = refused_code.trim_start_matches('-');
    assert!(
        program_source.contains(&format!("return Answer(0 - {}, true, false);", magnitude))
            || program_source.contains(&format!("return Answer({}, true, false);", refused_code)),
        "the program's refusal is the broker's own code, {refused_code}, rather than a second \\
         vocabulary that could drift from it"
    );

    // The same program through the back end: the refusal is a value on both paths, and a native
    // run that stopped or answered differently fails here.
    let directory =
        std::env::temp_dir().join(format!("yev-refusal-is-not-fatal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to build in");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the program builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ran = common::output(&binary, None).expect("the built program runs");
    assert_eq!(
        (
            ran.status.code(),
            String::from_utf8_lossy(&ran.stdout).to_string()
        ),
        (Some(0), rendered.clone()),
        "the module path answers what the interpreter answers"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The totality of `answer_for` is a fact about its text, not about the compiler.
///
/// Adding a state to the enum is refused by YEV3039 at both matches, which is real - but a
/// `when _` arm compiles, and an arm that answers a default is a state absorbed without anyone
/// naming it: the same shape as a capability that leaves the seam and the broker together. So the
/// function is read here, the way `capabilities()` reads the seam: one arm per state the enum
/// declares, in the order it declares them, and no wildcard.
#[test]
fn answer_for_has_one_arm_per_state_and_no_wildcard() {
    let source = std::fs::read_to_string(root().join("bootstrap/mobile/permission.yev"))
        .expect("the broker is readable");
    let start = source
        .find("fn answer_for(perm: Permission) -> Answer {")
        .expect("the broker has one function that answers");
    let end = source[start..].find("\n}\n").expect("the function ends") + start;
    let mut arms: Vec<String> = Vec::new();
    for line in source[start..end].lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("when ") {
            let pattern = rest.split([' ', '{']).next().unwrap_or("").to_string();
            arms.push(pattern);
        }
    }
    assert!(
        !arms.iter().any(|pattern| pattern == "_"),
        "`answer_for` has no `when _` arm: a wildcard compiles, and it answers a state nobody \
         named - the arms are {arms:?}"
    );
    assert_eq!(
        arms,
        states(),
        "`answer_for` has one arm per state the enum declares, in the same order: an arm missing \
         is a state that falls through to nothing, and an arm that is not a state is a state that \
         was removed and left behind"
    );
}
