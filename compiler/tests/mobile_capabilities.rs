//! The device capability seam of part 32 §32.1, held to the table it is built from.
//!
//! The seam is a struct whose fields are functions: one field per capability area the
//! specification's table names, and an adapter is whichever functions the caller puts in
//! them. Two things make it checkable without a device:
//!
//! - the seam reports one line per capability, in the table's order, so a field that is
//!   missing, duplicated or moved shows up as a line that is missing, duplicated or in the
//!   wrong place;
//! - every capability answers a code of its own, and the walk holds each line to the code
//!   its position in the table implies. That is the half a set test cannot do: two fields
//!   holding each other's function keep the set of functions identical, and only a per-line
//!   answer notices.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

/// The capability areas §32.1's table names, in the order it writes them.
fn catalogue() -> Vec<String> {
    let spec = std::fs::read_to_string(root().join("docs/spec/32-mobile-platform.md"))
        .expect("part 32 is readable");
    let start = spec.find("## 32.1").expect("§32.1 is in the part");
    let end = spec.find("## 32.2").expect("§32.2 follows it");
    let mut names: Vec<String> = Vec::new();
    for line in spec[start..end].lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').collect();
        if cells.len() < 2 {
            continue;
        }
        let name = cells[0].trim();
        if name.is_empty() || name == "Engine" || name.starts_with("---") {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

/// The fields of the seam, in the order the library declares them.
fn fields() -> Vec<String> {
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

#[test]
fn every_capability_the_specification_names_is_one_field_of_the_seam() {
    let names = catalogue();
    let fields = fields();
    assert_eq!(
        names.len(),
        12,
        "§32.1 names twelve capability areas, and this test is built on that number: {names:?}"
    );
    assert_eq!(
        fields.len(),
        names.len(),
        "the seam has one field per capability area: {fields:?} against {names:?}"
    );
}

#[test]
fn the_seam_reports_one_line_per_capability_and_each_answers_its_own_code() {
    // The library runs in the interpreter: this is the seam's contract, not the back end's.
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(root().join("bootstrap/mobile/capability.yev"))
        .output()
        .expect("the compiler runs");
    assert!(
        run.status.success(),
        "the seam runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let rendered = String::from_utf8_lossy(&run.stdout).to_string();
    let lines: Vec<&str> = rendered.lines().collect();
    let fields = fields();
    assert_eq!(
        lines.len(),
        fields.len(),
        "the seam reports one line per field, and the render is {rendered:?}"
    );
    for (position, (line, field)) in lines.iter().zip(fields.iter()).enumerate() {
        let mut parts = line.split_whitespace();
        let named = parts.next().unwrap_or_default();
        let answer = parts.next().unwrap_or_default();
        assert_eq!(
            named,
            field.as_str(),
            "line {} of the render names `{named}`, and field {} of the seam is `{field}`",
            position + 1,
            position + 1
        );
        // The stub answers a code of its own, and the code is the capability's position in
        // the table. Two fields holding each other's function pass any test that only asks
        // whether every function is present; this line does not.
        let expected = format!("{}", 0 - (101 + position as i64));
        if answer != expected {
            // Name the other field as well: a line answering another capability's code is the swap
            // this test exists for, and the failure should say which two fields it is.
            let owner = fields
                .iter()
                .enumerate()
                .find(|(index, _)| format!("{}", 0 - (101 + *index as i64)) == answer)
                .map(|(_, name)| name.clone())
                .unwrap_or_else(|| "no field of the seam".to_string());
            panic!(
                "line {} names `{field}` and answers `{answer}`, which is `{owner}`'s code: \
                 `{field}` and `{owner}` hold each other's function, so neither answers the \
                 capability its field names",
                position + 1
            );
        }
    }
}

/// The twelve capability names, written down.
///
/// The seam and the broker are checked against §32.1's count - twelve - and against each other.
/// A count is not a set: losing one capability from the seam, the broker's list and the table
/// together would leave eleven everywhere and pass every count in the tree, which is the defect
/// this file's own comment calls the floor where the claim is a set. So the names are pinned here,
/// and a capability that leaves or arrives has to come and say so in this line.
const NAMES: [&str; 12] = [
    "camera",
    "media",
    "audio",
    "video",
    "location",
    "maps",
    "sensors",
    "nearby",
    "biometric",
    "contacts",
    "files",
    "haptics",
];

#[test]
fn the_twelve_capability_names_are_the_ones_the_seam_and_the_broker_carry() {
    let pinned: Vec<String> = NAMES.iter().map(|name| name.to_string()).collect();
    assert_eq!(
        fields(),
        pinned,
        "the seam's fields are the twelve names, in this order: a capability that leaves the seam \
         and the broker together would otherwise pass every count in the tree"
    );

    // The broker's own list, read from the file rather than taken on trust: it walks the
    // capabilities as strings, and a name lost there is a capability nobody asks about.
    let broker = std::fs::read_to_string(root().join("bootstrap/mobile/permission.yev"))
        .expect("the broker is readable");
    let start = broker
        .find("let capabilities: List<String> = [")
        .expect("the broker names the capabilities");
    let end = broker[start..].find(']').expect("the list ends") + start;
    let carried: Vec<String> = broker[start..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(|name| name.to_string())
        .collect();
    assert_eq!(
        carried, pinned,
        "the broker walks the same twelve capabilities the seam declares: a capability the seam \
         offers and the broker does not ask about is a permission nobody can be refused"
    );
}
