//! One place a test starts a program it has just written.
//!
//! A test writes a binary and runs it in the same breath, and the kernel refuses an `exec` on a
//! file that still has a writer open: `ETXTBSY`, "text file busy". Under parallel test threads the
//! refusal lands on whichever test loses the race, which makes a suite that fails for no reason in
//! the code under test. Every spawn of a program a test wrote goes through here, so the retry is
//! one rule rather than one per test that happened to go red.
//!
//! Every one: sites in `linker`, `bootstrap_cost`, `cli`, `elf`, `float_native`, `float_parse` and
//! `registers` were spawning on their own until CI failed a green commit with `ETXTBSY` at
//! `tests/linker.rs:1001`. They go through here now, and `compiler/tests/cli.rs` reads the suite's
//! own sources and refuses a bare spawn of a program a test wrote, so the next test that starts one
//! without the helper is refused there rather than in CI.

#![allow(dead_code)]

use std::path::Path;
use std::process::{Child, Command, ExitStatus, Output, Stdio};

/// How many times a busy executable is tried again before the error is the test's to report: fifty
/// at twenty milliseconds is a second, and the writer is the same thread that closed it.
pub const BUSY_ATTEMPTS: usize = 50;

fn busy(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(26)
}

/// The command a run is started from: the program, and the directory it runs in when one is given.
fn command(binary: &Path, directory: Option<&Path>) -> Command {
    let mut command = Command::new(binary);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    command
}

fn wait_and_retry<T>(mut attempt: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut attempts = 0;
    loop {
        match attempt() {
            Err(error) if busy(&error) && attempts < BUSY_ATTEMPTS => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

/// Runs a program with its output collected, from `directory` when one is given.
pub fn output(binary: &Path, directory: Option<&Path>) -> std::io::Result<Output> {
    let mut command = command(binary, directory);
    wait_and_retry(|| command.output())
}

/// Runs a program and answers its status, from `directory` when one is given.
pub fn status(binary: &Path, directory: Option<&Path>) -> std::io::Result<ExitStatus> {
    let mut command = command(binary, directory);
    wait_and_retry(|| command.status())
}

/// Starts a program without waiting for it, with the streams the caller gives it.
pub fn spawn(
    binary: &Path,
    directory: Option<&Path>,
    stdout: Stdio,
    stderr: Stdio,
) -> std::io::Result<Child> {
    let mut command = command(binary, directory);
    command.stdout(stdout).stderr(stderr);
    wait_and_retry(|| command.spawn())
}

/// Starts a program with its output going to files of its own, retrying a busy executable.
///
/// The files are created and closed here on every attempt, so the only descriptor open when the
/// exec happens is the program's own.
pub fn spawn_with_its_own_files(
    binary: &Path,
    directory: &Path,
    output: &Path,
    stopped: &Path,
) -> std::io::Result<Child> {
    wait_and_retry(|| {
        let output_file = std::fs::File::create(output)?;
        let stopped_file = std::fs::File::create(stopped)?;
        Command::new(binary)
            .current_dir(directory)
            .stdout(output_file)
            .stderr(stopped_file)
            .spawn()
    })
}
