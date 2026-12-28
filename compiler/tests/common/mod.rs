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

/// What a program answered when a test built it from emitted assembly and ran it.
pub struct Ran {
    pub output: String,
    pub stopped: String,
    pub status: i32,
}

/// Turn emitted assembly into a program with the host's `as` and `ld`, run it, and answer what it
/// said. `Err` carries the toolchain's own words when it would not build the module, so a test can
/// tell "the program answered this" from "the host refused to make the program".
///
/// The run is bounded: a program still going after a minute is killed and named, because the
/// interpreter stops a run at its ceiling and a native run that outlives it is a failure of the back
/// end rather than a test that hangs (part 17 §17.4).
pub fn build_and_run(name: &str, assembly: &str) -> Result<Ran, String> {
    let directory = std::env::temp_dir().join(format!("yev-run-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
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
        return Err(format!(
            "as refused the module: {}",
            String::from_utf8_lossy(&assembled.stderr)
        ));
    }
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .map_err(|error| format!("ld did not run: {error}"))?;
    if !linked.status.success() {
        return Err(format!(
            "ld refused the module: {}",
            String::from_utf8_lossy(&linked.stderr)
        ));
    }
    let mut child = spawn(
        &binary_path,
        Some(&directory),
        Stdio::piped(),
        Stdio::piped(),
    )
    .map_err(|error| format!("the program did not run: {error}"))?;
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
    Ok(Ran {
        output: String::from_utf8_lossy(&ran.stdout).to_string(),
        stopped: String::from_utf8_lossy(&ran.stderr).to_string(),
        status: ran.status.code().unwrap_or(-1),
    })
}

/// A scratch path for one test, unique to this process, without creating anything: a name a test
/// writes a file to rather than a directory it works in.
pub fn scratch_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("yev-{name}-{}", std::process::id()))
}

/// A scratch directory for one test, unique to this process.
///
/// The process id is in the path because two `cargo test` invocations at once - a CI matrix, or a
/// developer running one target while another runs the suite - would otherwise `remove_dir_all` each
/// other's directory of the same name. A test that builds its own path instead of asking here is a
/// test that can collide, so the helper is where the guarantee lives rather than each file.
pub fn scratch(name: &str) -> std::path::PathBuf {
    let path = scratch_path(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a scratch directory of its own");
    path
}
