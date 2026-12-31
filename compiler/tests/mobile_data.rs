//! The data policy of part 32 §32.5 and §32.6, held to a table rather than to itself.
//!
//! YEV-MOB-08 says a model that holds something sensitive declares how it is encrypted, backed up
//! and kept; YEV-MOB-10 says the connection state is an estimate rather than a promise; YEV-MOB-11
//! says a conflict is resolved by a policy the model declares, with "newest wins" as one choice
//! among them. The three are checked here against answers written down, not against each other:
//! a merge that ignored its policy would answer the same thing under every policy and pass any
//! assertion that compared policies to each other.
//!
//! What this holds: the answer each policy gives for the same two versions; the answer each
//! connection state gives, which is an action and not a promise; the names a record carries; the
//! same answers on both paths a program runs on; and that a model leaving a policy out is refused
//! by the checker rather than defaulted.
//!
//! What it does not hold: whether a device encrypts, backs up or keeps anything as declared. That
//! is the platform's, and nothing here can observe it.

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

/// The answer each conflict policy gives for versions 5 and 3, with §32.6's sentence above it.
const CONFLICTS: [(&str, &str); 3] = [
    // "a conflict policy the model declares" - the newest of the two is kept.
    ("newest-wins", "5"),
    // The oldest is kept, which is the same two versions answering differently.
    ("oldest-wins", "3"),
    // The policy refuses to choose, and the answer says so as its own case rather than as a
    // sentinel inside the version domain: a record whose version is -1 is not a refusal.
    ("refuse", "refused"),
];

/// What the application may do in each connection state, with §32.6's sentence above it.
const LINKS: [(&str, &str); 3] = [
    // The device believes it has a route; the application sends.
    ("online", "send"),
    // It believes it has none; the application waits.
    ("offline", "wait"),
    // It does not know, and the application asks rather than guessing.
    ("unknown", "ask"),
];

/// The last line: a full queue cannot send whatever the link believes, which is the queue's own
/// length being read rather than printed.
const FULL: (&str, &str) = ("online", "full");

/// The record the program builds, and the names its policies answer to.
const RECORD: &str = "ada person-key excluded days-30 refuse";

fn run_both(name: &str, program: &Path) -> (String, String) {
    let interpreted = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(program)
        .output()
        .expect("the compiler runs");
    assert!(
        interpreted.status.success(),
        "{name} runs in the interpreter: {}",
        String::from_utf8_lossy(&interpreted.stderr)
    );
    let directory = std::env::temp_dir().join(format!("yev-data-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to build in");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "{name} builds: {}",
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
fn every_policy_answers_the_table_and_the_module_path_agrees() {
    let (interpreted, native) = run_both("policies", &root().join("bootstrap/mobile/data.yev"));
    assert_eq!(
        interpreted, native,
        "the module path answers what the interpreter answers: a policy that answers differently \
         after compilation is a data rule nobody checked"
    );
    let lines: Vec<&str> = interpreted.lines().collect();
    assert_eq!(
        lines.len(),
        1 + CONFLICTS.len() + LINKS.len() + 1,
        "one line for the record, one per conflict policy and one per connection state: {interpreted:?}"
    );
    assert_eq!(lines[0], RECORD, "the record names every policy it carries");
    for (position, (policy, answer)) in CONFLICTS.iter().enumerate() {
        let line = lines[1 + position];
        assert_eq!(
            line,
            format!("{policy} {answer}"),
            "the same two versions under `{policy}` answer `{answer}`: a merge that ignored its \
             policy would answer the same thing under every policy"
        );
    }
    for (position, (link, action)) in LINKS.iter().enumerate() {
        let line = lines[1 + CONFLICTS.len() + position];
        assert_eq!(
            line,
            format!("{link} {action}"),
            "in state `{link}` the application may `{action}`, and `unknown` asks rather than \
             guessing"
        );
    }
    let last = lines[lines.len() - 1];
    assert_eq!(
        last,
        format!("{} {}", FULL.0, FULL.1),
        "a link that believes it is online with a full queue may not send: the queue's length is a \
         fact the decision reads, not a field the record prints"
    );
    // The two policies that are not "refuse" answer the two different versions, so a merge that
    // returned the same number for both is not passing by agreeing with a table that repeats.
    assert_ne!(
        CONFLICTS[0].1, CONFLICTS[1].1,
        "the table's own two answers differ, so `newest-wins` and `oldest-wins` are not the same \
         rule written twice"
    );
}

#[test]
fn a_model_that_leaves_a_policy_out_is_refused_rather_than_defaulted() {
    let directory = std::env::temp_dir().join(format!("yev-data-omitted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to write in");
    let program = directory.join("omitted.yev");
    std::fs::write(
        &program,
        "enum Encryption { PlatformKey, Cleartext }\n\
         struct Record {\n    name: String,\n    encryption: Encryption,\n}\n\
         let r: Record = Record(\"ada\");\nprint(r.name);\n",
    )
    .expect("the program is written");
    let checked = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&program)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        !checked.status.success(),
        "a record built without its policy is refused, not defaulted"
    );
    let said = String::from_utf8_lossy(&checked.stderr).to_string();
    assert!(
        said.contains("YEV3044"),
        "the refusal is the checker's own count of the constructor's values, not a policy default: \
         {said}"
    );
}
