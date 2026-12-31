//! The adapter boundary: what a program gets when a capability has no adapter on its target.
//!
//! Two halves, and only one of them is in this tree. The answer a build gives without an adapter is
//! here: a capability that answers unavailability, a program that takes its alternative and carries
//! on, on both paths a program runs on. The adapter itself - a call into Kotlin, Java, Swift or
//! Objective-C - is not, because the C ABI of part 21 §21.1 does not exist in this tree: `extern`
//! is a keyword and nothing parses it. So the second half is the refusal a build gives for a target
//! it does not produce, which is measured here, and the adapter is named absent rather than faked.
//!
//! What this does not hold: that any platform adapter exists, or that a capability which answers
//! unavailability here would answer differently on a device. It holds the shape of the answer and
//! the shape of the refusal.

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

#[test]
fn a_capability_with_no_adapter_answers_unavailable_and_the_program_carries_on() {
    let program = root().join("bootstrap/mobile/adapter.yev");
    let interpreted = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&program)
        .output()
        .expect("the compiler runs");
    assert!(
        interpreted.status.success(),
        "the program runs to its end with two capabilities unavailable: {}",
        String::from_utf8_lossy(&interpreted.stderr)
    );
    // The code each capability answered is in the line, so the output comes from the adapter the
    // field holds: a field holding the wrong capability prints the wrong code, and a match that
    // never called the capability prints nothing at all.
    let expected = "camera unavailable (-101): the picker is used instead\n\
                    location unavailable (-105): the area is asked for instead\n\
                    the program is still running\n";
    assert_eq!(
        String::from_utf8_lossy(&interpreted.stdout),
        expected,
        "each unavailable capability is named, its alternative is taken, and the program's last \
         line comes after both"
    );

    let directory = std::env::temp_dir().join("yev-adapter");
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
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (
            ran.status.code(),
            String::from_utf8_lossy(&ran.stdout).to_string()
        ),
        (Some(0), expected.to_string()),
        "the module path answers what the interpreter answers, so an unavailable capability is a \
         value on both paths rather than a fault on one"
    );
}

#[test]
fn a_target_this_compiler_does_not_produce_is_refused_by_name() {
    // The other half of the boundary: a build for a platform whose adapter would be needed is
    // refused before anything is emitted, with the target and the one this compiler produces named.
    let directory = std::env::temp_dir().join("yev-adapter-target");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to build in");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(root().join("bootstrap/mobile/adapter.yev"))
        .arg("--target")
        .arg("aarch64-apple-ios")
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        !build.status.success(),
        "a target this bootstrap does not carry is refused rather than built"
    );
    let said = String::from_utf8_lossy(&build.stderr).to_string();
    assert!(
        said.contains("YEV6027") && said.contains("aarch64-apple-ios"),
        "the refusal names the code and the target that was asked for: {said}"
    );
    assert!(
        !binary.exists(),
        "a refused build writes no program, so nothing can be run as if it had succeeded"
    );
}

/// The `Outcome` the program declares, and the one `docs/mobile/api.md` fixes, are one type.
///
/// Two declarations of the same idea drift unless something reads both: the document is what
/// YEV-MOB-15 requires fixed before implementation, and the program is the first place the type is
/// used. This holds them to each other in the direction that matters - a case the document names
/// and the program does not is a result nothing can answer, and a case the program names and the
/// document does not is a sixth result the specification never agreed to.
#[test]
fn the_program_declares_the_outcome_the_document_fixes() {
    fn cases(text: &str) -> Vec<String> {
        let start = text.find("enum Outcome {").expect("the type is declared");
        let end = text[start..].find('}').expect("the declaration ends") + start;
        text[start..end]
            .lines()
            .filter_map(|line| {
                let name = line.trim().trim_end_matches(',');
                let name = name.split('(').next().unwrap_or("").trim();
                (!name.is_empty()
                    && name != "enum Outcome {"
                    && name.chars().all(|c| c.is_ascii_alphanumeric()))
                .then(|| name.to_string())
            })
            .collect()
    }

    let document = std::fs::read_to_string(root().join("docs/mobile/api.md"))
        .expect("the API document is readable");
    let program = std::fs::read_to_string(root().join("bootstrap/mobile/adapter.yev"))
        .expect("the program is readable");
    let fixed = cases(&document);
    assert_eq!(
        fixed.len(),
        5,
        "YEV-MOB-01 names five results, and the document fixes them: {fixed:?}"
    );
    assert_eq!(
        cases(&program),
        fixed,
        "the program declares the document's five results, in the document's order: two \
         declarations of one type drift unless something reads both"
    );
}
