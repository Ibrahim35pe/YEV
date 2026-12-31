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
//!   granted one answers zero, so two states cannot collapse into one answer silently.

use std::path::{Path, PathBuf};
use std::process::Command;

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

#[test]
fn every_capability_is_answered_for_every_state_the_broker_distinguishes() {
    let capabilities = capabilities();
    let states = states();
    assert_eq!(
        states.len(),
        7,
        "§32.2 names seven permission states: {states:?}"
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
