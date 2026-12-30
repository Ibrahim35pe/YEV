//! The readiness report (part 25 §25.1, YEV-PLAT-10): a release is not described as ready until
//! its platform's report exists and passes, the report is about the tree it measured, and a
//! platform this tree did not build and run here is not ready however its packaging reads.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "common/mod.rs"]
mod common;

/// A repository with one commit, so a report has a tree to measure that this test made rather than
/// one that depends on the working tree the suite is running in.
fn repo(name: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("yev-release-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.email=release@example.invalid"])
            .args(["-c", "user.name=release"])
            .args(args)
            .output()
            .expect("git should run");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    fs::write(dir.join("README.md"), "a tree to report on\n").expect("the file");
    git(&["add", "README.md"]);
    git(&["commit", "-q", "-m", "one commit"]);
    let commit = git(&["rev-parse", "HEAD"]);
    (dir, commit)
}

fn release(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("release")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("the yev binary should run")
}

fn text(output: &Output) -> (String, String) {
    (
        String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8"),
    )
}

/// The one platform whose binary this tree can build and run here passes, and the report names the
/// tree it measured and the artefact it built and ran.
#[test]
fn linux_readiness_passes_and_names_its_evidence() {
    let (dir, commit) = repo("linux");
    let out = release(&dir, &["--readiness", "linux", "--tree", &commit]);
    let (out_text, err) = text(&out);
    assert!(out.status.success(), "linux passes: {err}{out_text}");
    assert!(
        out_text.contains(&format!("readiness: linux on {commit}")),
        "{out_text}"
    );
    assert!(out_text.contains("ready: yes"), "{out_text}");
    assert!(
        out_text.contains(&format!("the tree measured here is `{commit}`")),
        "the report measured the tree rather than repeating what it was told: {out_text}"
    );
    assert!(
        out_text.contains("probe.bin") && out_text.contains("exit 0"),
        "the report names the artefact it built and ran: {out_text}"
    );
}

/// A report asked for one tree and measured in another is refused before anything is printed: a
/// report that measured one tree while claiming another passes for work that was never done.
#[test]
fn a_report_asked_for_another_tree_is_refused() {
    let (dir, commit) = repo("mismatch");
    let asked = "0000000000000000000000000000000000000000";
    assert_ne!(asked, commit);
    let out = release(&dir, &["--readiness", "linux", "--tree", asked]);
    let (out_text, err) = text(&out);
    assert!(!out.status.success(), "the report is refused: {out_text}");
    assert!(
        err.contains("YEV6031"),
        "the refusal carries its own code: {err}"
    );
    assert!(
        err.contains(asked) && err.contains(&commit),
        "the refusal names the tree asked for and the tree measured: {err}"
    );
    assert!(
        out_text.is_empty(),
        "no report is printed for a tree that was not measured: {out_text}"
    );
}

/// A platform whose SDK is not on this machine fails, names the requirement, and the diagnostic
/// names the line that failed.
#[test]
fn android_readiness_fails_and_names_the_sdk() {
    let (dir, commit) = repo("android");
    let out = release(&dir, &["--readiness", "android", "--tree", &commit]);
    let (out_text, err) = text(&out);
    assert!(!out.status.success(), "android does not pass: {out_text}");
    assert!(out_text.contains("ready: no"), "{out_text}");
    assert!(out_text.contains("YEV-PLAT-01"), "{out_text}");
    assert!(out_text.contains("Android SDK"), "{out_text}");
    assert!(
        err.contains("YEV6030"),
        "the refusal carries its own code: {err}"
    );
}

/// A release is never described as ready without a passing report: asking for a release with no
/// platform is refused rather than answered with a claim.
#[test]
fn a_release_without_a_report_is_refused() {
    let (dir, _) = repo("bare");
    let out = release(&dir, &[]);
    let (out_text, err) = text(&out);
    assert!(!out.status.success(), "the release is refused: {out_text}");
    assert!(
        err.contains("YEV6029"),
        "the refusal carries its own code: {err}"
    );
    assert!(
        out_text.is_empty(),
        "nothing is described as ready: {out_text}"
    );
}

/// A directory git cannot name a commit in has no tree, and a report about no tree is refused
/// rather than printed as ready.
#[test]
fn a_tree_that_cannot_be_read_is_refused() {
    let dir = std::env::temp_dir().join(format!("yev-release-none-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    let out = release(&dir, &["--readiness", "linux"]);
    let (out_text, err) = text(&out);
    assert!(!out.status.success(), "the report is refused: {out_text}");
    assert!(
        err.contains("YEV6032"),
        "the refusal carries its own code: {err}"
    );
    assert!(out_text.is_empty(), "no report is printed: {out_text}");
}
