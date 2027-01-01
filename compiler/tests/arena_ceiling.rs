//! The arena a build can be given, held to what a reference to it can encode.
//!
//! The back end names the arena as `yev_arena+<bytes>(%rip)`, and a PC-relative reference is 32
//! bits, signed. A build given more than that reaches further than its field can carry, and the
//! field used to be truncated in silence: `--arena-bytes 2147483648` built, and the program died on
//! its first arena access with a segfault (`docs/bootstrap/limits.md`, `docs/spec/OPEN-QUESTIONS.md`
//! Q-27). The host `ld` had refused the relocation - `relocation truncated to fit: R_X86_64_PC32` -
//! and the day the linker became YEV's own the refusal went away with it.
//!
//! The boundary is the program's rather than the arena's: what has to fit is the distance from the
//! instruction that names the arena to the arena's end, so a program with more text in front of it
//! reaches the boundary at a smaller arena. This test therefore holds the two sides that were
//! measured rather than a byte-exact edge: an arena that cannot be reached is refused by name, and
//! an arena of 1.5 GiB builds and runs.

use std::process::Command;

#[path = "common/mod.rs"]
mod common;

/// A program of one statement, built at the arena size given. Answers what the build said, what it
/// exited with, whether a binary is at the output path, and where that binary is - read before the
/// scratch directory is dropped, so "refused" can be held to "wrote nothing".
fn build(arena: &str) -> (String, i32, bool, Option<common::ScratchFile>) {
    let directory = common::scratch();
    let path = directory.join("arena.yev");
    std::fs::write(&path, "print(1);\n").expect("the case is written");
    let binary = directory.join("arena.bin");
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&path)
        .arg("-o")
        .arg(&binary)
        .arg("--arena-bytes")
        .arg(arena)
        .output()
        .expect("yev build runs");
    // Kept before the directory is dropped: the caller runs the binary, so it has to outlive this.
    let wrote = binary.exists();
    let kept = if wrote {
        Some(directory.keep(binary))
    } else {
        None
    };
    (
        String::from_utf8_lossy(&run.stderr).to_string(),
        run.status.code().unwrap_or(-1),
        wrote,
        kept,
    )
}

/// An arena a reference cannot reach is refused at build time, by name, before anything is written.
///
/// This is the case that shipped: the build answered a binary and the program segfaulted on its
/// first arena access, which is a program nobody can debug from its source, because the source is
/// right. The size here is the largest the flag accepts, so what answers is the linker: a size past
/// that is refused before the source is read, and `a_size_no_program_can_encode_is_refused_before_the_source_is_read`
/// holds that one.
#[test]
fn an_arena_a_reference_cannot_reach_is_refused_by_name() {
    let (stderr, code, wrote, _) = build("2147483647");
    assert_ne!(code, 0, "an unreachable arena was built: {stderr}");
    assert!(
        stderr.contains("YEV6033"),
        "the refusal is not the named one: {stderr}"
    );
    assert!(
        stderr.contains("-2147483648 to 2147483647"),
        "the refusal does not name what a PC-relative reference reaches: {stderr}"
    );
    assert!(!wrote, "a refused build wrote a binary");
}

/// And an arena that is reachable is not refused, and the program runs: a test that only holds the
/// refusal cannot tell which side of the boundary the linker put its check on.
#[test]
fn an_arena_a_reference_reaches_is_built_and_runs() {
    let (stderr, code, wrote, binary) = build("1610612736");
    assert_eq!(code, 0, "an arena of 1.5 GiB was refused: {stderr}");
    assert!(wrote, "the build answered no binary: {stderr}");
    let binary = binary.expect("the binary was kept");
    // Through the suite's helper, which retries a busy executable: a program a test wrote is
    // started through it and never through `Command` directly (`tests/cli.rs` holds that).
    let run = common::output(&binary, None).expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "1\n",
        "the program did not run at 1.5 GiB"
    );
}

/// A size no program can encode is refused before the source is read, and that is the difference
/// between an early refusal and a late one.
///
/// The file named here does not exist. If the arena were refused at the link, the answer would be
/// the reader's - `YEV1000`, the file could not be read - because reading comes first. The answer is
/// the arena's, so the refusal happens before the compiler opens anything, and a build of the walk
/// that used to spend its whole compile before saying no now spends nothing. With this check
/// removed the same command answers `YEV1000`, which is the red this was watched as.
#[test]
fn a_size_no_program_can_encode_is_refused_before_the_source_is_read() {
    let directory = common::scratch();
    let absent = directory.join("absent.yev");
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&absent)
        .arg("--arena-bytes")
        .arg("2147483648")
        .output()
        .expect("yev build runs");
    let stderr = String::from_utf8_lossy(&run.stderr).to_string();
    assert_eq!(
        run.status.code(),
        Some(2),
        "the refusal is not a usage error: {stderr}"
    );
    assert!(
        stderr.contains("cannot be encoded"),
        "the refusal does not say why: {stderr}"
    );
    assert!(
        stderr.contains("2147483647"),
        "the refusal does not name the most any program can be given: {stderr}"
    );
    assert!(
        !stderr.contains("YEV1000"),
        "the source was read before the size was refused: {stderr}"
    );
}
