//! The application lifecycle of part 32 §32.4, walked over every row of its table.
//!
//! §32.4 names seven states and events and says what YEV must do in each. The rows do not reduce
//! to "save" and "do not save": background and suspended says release, memory pressure says
//! discard and rebuild, permission changed says re-evaluate. So the duty is an enum whose cases
//! are the table's verbs, and this walk holds each phase to its own row rather than to a shape the
//! rows share.
//!
//! What this holds: one phase per row of the table, in the table's order; the duty the row asks
//! for, from a table written down here rather than inferred from the program's own answers; and the
//! record carried forward from phase to phase - a save leaves state under a key, a restore rebuilds
//! exactly what was saved, a release lets go of resources and keeps the saved state because the
//! application will be resumed, and a discard lets go of caches and marks them rebuildable, which is
//! the one thing that tells a discard from a release.
//!
//! The record is the part that has to be carried rather than asserted line by line: what one phase
//! saved is what a later phase restores or keeps, and a walk of single-line assertions passes a
//! program whose record is a constant. The expected record is therefore computed here from the duty
//! table, starting from an application that has something saved - a relaunch after a termination,
//! which is the state the launch row exists for.
//!
//! What it does not hold: whether a platform suspends, stops or reclaims the process at the moment
//! the table says - that is the system's, not the language's - and the order the phases arrive in.
//! The walk pins them to the table's order and a device does not deliver them that way: it delivers
//! launch, active, inactive and background, and then any of memory pressure, termination or a
//! permission change, in whatever order the system decides. The walk survives that because each
//! phase's record is computed from the record before it and its own duty, so nothing here depends on
//! the sequence - but a reader should know the sequence in the test is the table's, not a device's.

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

/// The rows of §32.4's table, in the order it writes them: the first cell of every data row.
fn rows() -> Vec<String> {
    let spec = std::fs::read_to_string(root().join("docs/spec/32-mobile-platform.md"))
        .expect("part 32 is readable");
    let start = spec.find("## 32.4").expect("§32.4 is in the part");
    let end = spec[start..].find("## 32.5").unwrap_or(spec.len() - start) + start;
    spec[start..end]
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if !line.starts_with('|') {
                return None;
            }
            let cells: Vec<&str> = line.trim_matches('|').split('|').collect();
            let name = cells.first()?.trim();
            (!name.is_empty() && name != "State or event" && !name.starts_with("---"))
                // The table writes the row as prose - "Launch and resume" - and the program writes
                // the case as `LaunchAndResume`. The written form is derived from the row rather than
                // kept as a second list.
                .then(|| name.to_lowercase().replace(' ', "-"))
        })
        .collect()
}

/// The phases the program declares, in the order it declares them.
fn phases() -> Vec<String> {
    let source = std::fs::read_to_string(root().join("bootstrap/mobile/lifecycle.yev"))
        .expect("the lifecycle program is readable");
    let start = source
        .find("enum Phase {")
        .expect("the program declares the phases");
    let end = source[start..].find('}').expect("the enum ends") + start;
    source[start..end]
        .lines()
        .filter_map(|line| {
            let name = line.trim().trim_end_matches(',');
            (!name.is_empty()
                && name != "enum Phase {"
                && name.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| name.to_string())
        })
        .collect()
}

/// An enum case written the way the program writes it: `LaunchAndResume` is `launch-and-resume`.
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

/// The duty each row asks for, with the row's own sentence above it. The specification names the
/// behaviour and not a duty, so this table is where the verbs are pinned: a phase that changed its
/// duty without the table changing fails, and a table that changed without the sentence failing
/// beside it is a change someone made on purpose.
const DUTIES: [(&str, &str); 7] = [
    // "Minimal initialisation, safe state restoration, and no assumption that every service is
    // ready."
    ("launch-and-resume", "restore"),
    // "Allow interaction, interface updates and foreground work."
    ("active-and-foreground", "nothing"),
    // "Stop sensitive interactions and save the temporary state that is needed."
    ("inactive-and-transition", "save"),
    // "Stop unnecessary work, release resources, and complete only what is permitted."
    ("background-and-suspended", "release"),
    // "Reduce caches and media, and reload what can be rebuilt."
    ("memory-pressure", "discard"),
    // "Do not rely on guaranteed termination code; save state before the transition where
    // possible."
    ("process-termination", "save"),
    // "Re-evaluate the application's capabilities and handle a permission being withdrawn while it
    // runs."
    ("permission-changed", "recheck"),
];

/// What the program answers, on the interpreter and on the module path.
fn answers(name: &str) -> (String, String) {
    let program = root().join("bootstrap/mobile/lifecycle.yev");
    let interpreted = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&program)
        .output()
        .expect("the compiler runs");
    assert!(
        interpreted.status.success(),
        "the lifecycle program runs: {}",
        String::from_utf8_lossy(&interpreted.stderr)
    );
    let directory =
        std::env::temp_dir().join(format!("yev-lifecycle-{name}-{}", std::process::id()));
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
        "the lifecycle program builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ran = common::output(&binary, None).expect("the built program runs");
    let _ = std::fs::remove_dir_all(&directory);
    (
        String::from_utf8_lossy(&interpreted.stdout).to_string(),
        String::from_utf8_lossy(&ran.stdout).to_string(),
    )
}

#[test]
fn the_enum_has_one_phase_per_row_of_the_table_in_the_tables_order() {
    let rows = rows();
    assert_eq!(
        rows.len(),
        7,
        "§32.4's table has seven data rows, and this test is built on that number: {rows:?}"
    );
    let phases: Vec<String> = phases().iter().map(|case| written(case)).collect();
    assert_eq!(
        phases, rows,
        "the program's phases are the table's rows, in the table's order: a row the program does \
         not answer is a phase nobody implements, and a phase with no row is behaviour invented"
    );
    assert_eq!(
        DUTIES
            .iter()
            .map(|(phase, _)| phase.to_string())
            .collect::<Vec<String>>(),
        rows,
        "the duty table covers the same seven rows, in the same order"
    );
}

#[test]
fn every_phase_answers_its_rows_duty_and_carries_the_record_forward() {
    let (interpreted, native) = answers("duties");
    assert_eq!(
        interpreted, native,
        "the module path answers what the interpreter answers: a phase that answers differently \
         after compilation is a lifecycle nobody checked"
    );
    let lines: Vec<&str> = interpreted.lines().collect();
    assert_eq!(
        lines.len(),
        DUTIES.len(),
        "one line per phase: {interpreted:?}"
    );

    // The expected record, carried forward phase by phase from the duty table and the rules the
    // record follows - not from the program's own answers. Without this every assertion below is a
    // property of a single line, and the record's whole reason to exist is asserted nowhere: what
    // one phase saved is what a later phase restores or keeps.
    //
    // It starts from an application that has something saved, because that is what an application
    // relaunched after a termination looks like, and the launch row's duty is to rebuild it.
    // Starting from nothing saved would let the launch row assert `restored=false` against
    // `saved=false`, which is a fact about the starting value rather than about the row.
    let mut saved = true;
    let mut key = "temporary".to_string();

    for (position, line) in lines.iter().enumerate() {
        let facts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            facts.len(),
            7,
            "line {} is `<phase> <duty> saved=<bool> restored=<bool> released=<bool> \
             reloadable=<bool> key=<key>`: {line}",
            position + 1
        );
        let (phase, duty) = DUTIES[position];
        assert_eq!(
            (facts[0], facts[1]),
            (phase, duty),
            "line {} answers `{} {}` where §32.4's row asks `{phase}` to `{duty}`",
            position + 1,
            facts[0],
            facts[1]
        );

        // What the record must be after this phase, from the duty alone.
        let (restored, released, reloadable) = match duty {
            "restore" => (saved, false, false),
            "save" => {
                saved = true;
                key = "temporary".to_string();
                (false, false, false)
            }
            "release" => (false, true, false),
            "discard" => (false, true, true),
            _ => (false, false, false),
        };
        let expected = [
            format!("saved={saved}"),
            format!("restored={restored}"),
            format!("released={released}"),
            format!("reloadable={reloadable}"),
            format!("key={key}"),
        ];
        assert_eq!(
            facts[2..7].to_vec(),
            expected,
            "after `{phase}` the record is `{}`, and the program printed `{}`: the record is \
             carried from phase to phase, so what an earlier phase saved is what this one \
             restores or keeps",
            expected.join(" "),
            facts[2..7].join(" ")
        );

        // The two invariants that hold the key to the state: a key that names nothing cannot sit
        // beside `saved=true`, and a state that is saved cannot have no key.
        if saved {
            assert_ne!(
                key, "none",
                "`{phase}` leaves state saved under a key, and `none` is not a key"
            );
        } else {
            assert_eq!(
                key, "none",
                "`{phase}` leaves nothing saved, so no key names it"
            );
        }
    }
}
