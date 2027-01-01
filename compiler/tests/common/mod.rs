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

use std::path::{Path, PathBuf};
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
pub fn build_and_run(assembly: &str) -> Result<Ran, String> {
    let directory = scratch();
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
/// How long a `yev` this harness spawns may run before the test fails instead of waiting: a test that hangs
/// costs a whole cycle and looks exactly like a dead worker, so every command gets a ceiling that names
/// itself when it is hit.
///
/// Where the ceiling applies: to a command that walks the whole repository, which is the one whose duration
/// is set by the machine rather than by what the test wrote. `compiler/tests/doc.rs` is that binary today:
/// its commands run `yev doc` over every `.yev` file in the repository. The other spawn sites in this suite
/// run `yev` over a file or a small directory in the test's own scratch space, and they are left as they
/// are, because a mechanical sweep of fifty more call sites is more risk than the hang it would guard. A
/// binary whose command grows into a repository walk should take the ceiling the way `doc.rs` does.
pub const COMMAND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// What the kernel says a child was doing, read while it is still alive.
///
/// A child that is blocked, a child that is spinning, and a child that has already exited unseen all
/// leave a wait loop asking the same question, so the ceiling alone cannot say which happened: it says
/// only that the loop never got an answer. The line is what tells them apart - `S` asleep on a wchan is
/// a wait and the wchan names the syscall, `R` with the CPU climbing is a spin, `Z` is a child that
/// exited and was never collected - so the next occurrence arrives as a fact rather than as another
/// 120s question about the box.
fn child_state(pid: u32) -> String {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // The command name is in parentheses and may hold spaces and parentheses of its own, so the fields
    // after it begin at the last `)`: state is the first of those, and the user and system times are
    // the eleventh and twelfth (`man 5 proc`, fields 14 and 15), in clock ticks.
    let (state, utime, stime) = match stat.rfind(')') {
        Some(end) => {
            let fields: Vec<&str> = stat[end + 1..].split_whitespace().collect();
            (
                fields.first().copied().unwrap_or("?").to_string(),
                fields.get(11).copied().unwrap_or("?").to_string(),
                fields.get(12).copied().unwrap_or("?").to_string(),
            )
        }
        None => (String::from("?"), String::from("?"), String::from("?")),
    };
    let wchan = std::fs::read_to_string(format!("/proc/{pid}/wchan"))
        .map(|wchan| wchan.trim().to_string())
        .ok()
        .filter(|wchan| !wchan.is_empty())
        .unwrap_or_else(|| String::from("?"));
    format!("state {state}, {utime} ticks of user time and {stime} of system time, in `{wchan}`")
}

/// Run a command to completion, failing the test if it outlives [`COMMAND_TIMEOUT`].
///
/// The child's output goes to files rather than pipes on purpose: a child that writes more than a pipe
/// buffer holds would block on its own output while this loop waits for it to exit, which is the hang the
/// timeout exists to catch, reached by a different road.
pub fn output_within(command: &mut std::process::Command) -> std::process::Output {
    output_within_for(command, COMMAND_TIMEOUT)
}

/// Run a command to completion, failing the test if it writes nothing for `stall`.
///
/// A ceiling on the whole run measures the box rather than the command: the doc command took two
/// seconds here and a hundred and eight on a slower machine, so a ceiling tight enough to catch a
/// hang is a coin toss against a machine that is merely slow. What a hang looks like and slowness
/// does not is silence - the doc command prints a path for every file it writes - so this waits while
/// the command keeps producing output and fails when it stops producing any.
///
/// A real hang is still caught: a command that stops writing for `stall` is killed and named, and a
/// command that loops forever without printing anything is a hang by this rule. What it does not
/// catch is a command that prints steadily and never finishes; that is what the caller's own
/// assertions on what it wrote are for.
pub fn output_with_stall(
    command: &mut std::process::Command,
    stall: std::time::Duration,
) -> std::process::Output {
    use std::process::{Output, Stdio};
    use std::time::{Duration, Instant};

    let directory = scratch();
    let out_path = directory.join("stdout");
    let err_path = directory.join("stderr");
    let out = std::fs::File::create(&out_path).expect("a file for the command's stdout");
    let err = std::fs::File::create(&err_path).expect("a file for the command's stderr");
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("the command starts");
    let written =
        |path: &std::path::Path| std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    let mut seen = 0u64;
    let mut last = Instant::now();
    loop {
        match child.try_wait().expect("the command is waited for") {
            Some(status) => {
                let output = Output {
                    status,
                    stdout: std::fs::read(&out_path).unwrap_or_default(),
                    stderr: std::fs::read(&err_path).unwrap_or_default(),
                };
                let _ = std::fs::remove_dir_all(&directory);
                return output;
            }
            None => {
                let now = written(&out_path) + written(&err_path);
                if now != seen {
                    seen = now;
                    last = Instant::now();
                } else if last.elapsed() >= stall {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!(
                        "the command wrote nothing for {stall:?}: {command:?} (what it wrote is in {})",
                        directory.display()
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

/// [`output_within`] with the deadline given, so the guard on the deadline can be watched firing in a test
/// that does not have to wait two minutes for it.
pub fn output_within_for(
    command: &mut std::process::Command,
    limit: std::time::Duration,
) -> std::process::Output {
    use std::process::{Output, Stdio};
    use std::time::Instant;

    let directory = scratch();
    let out_path = directory.join("stdout");
    let err_path = directory.join("stderr");
    let out = std::fs::File::create(&out_path).expect("a file for the command's stdout");
    let err = std::fs::File::create(&err_path).expect("a file for the command's stderr");
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .spawn()
        .expect("the command starts");
    let deadline = Instant::now() + limit;
    loop {
        match child.try_wait().expect("the command is waited for") {
            Some(status) => {
                let output = Output {
                    status,
                    stdout: std::fs::read(&out_path).unwrap_or_default(),
                    stderr: std::fs::read(&err_path).unwrap_or_default(),
                };
                // The command finished, so the files were only ever a way to read its output without
                // a pipe: the directory goes. Left behind, one per command, they filled `/tmp` with
                // eleven thousand directories in a day of runs, and a full disk fails tests in ways
                // that look like something else entirely.
                let _ = std::fs::remove_dir_all(&directory);
                return output;
            }
            None if Instant::now() >= deadline => {
                // Read before the kill: after it there is no process to ask.
                let state = child_state(child.id());
                let _ = child.kill();
                let _ = child.wait();
                panic!(
                    "the command did not finish within {limit:?}: {command:?} (what it wrote is in {}); \
                     when the ceiling fired the child was {state}",
                    directory.display()
                );
            }
            None => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
}

/// The names this process has handed out, and where each was asked for.
///
/// CI once failed on `slots.rs` asking for `directory("corpus")` from two places: one test's `remove_dir_all`
/// landed between the other's `create_dir_all` and its `write`, and the loser saw `ENOENT` on a
/// machine that scheduled the two tests differently from this one. The literal check the gate runs
/// over the sources cannot see a name that arrives through a variable, so the claim is made here, at
/// the one place every helper asks for a path, and a second ask names both call sites.
static CLAIMED: std::sync::Mutex<Vec<(String, &'static std::panic::Location<'static>)>> =
    std::sync::Mutex::new(Vec::new());

/// Claims a path for this process, or fails naming the two places that asked for it.
#[track_caller]
fn claim(path: &std::path::Path) {
    let here = std::panic::Location::caller();
    let name = path.display().to_string();
    // A test that asks for a path twice panics while this lock is held, and poisoning it would turn
    // that one failure into a binary where every test fails: take it back, as `compiler_lock` does.
    let mut claimed = CLAIMED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match claimed.iter().find(|(taken, _)| *taken == name) {
        // Two places picking one name is the defect: each of them wipes the other's directory. One
        // place asking twice is one caller asking for a fresh directory again, which is what a test
        // that runs a case interpreted and then linked does on purpose.
        Some((_, first)) if *first != here => panic!(
            "the scratch path `{name}` is asked for from two places: at {first} and at {here}. Give \
             one of them a name of its own: two places sharing a path fail with ENOENT on whichever \
             machine runs them in parallel."
        ),
        Some(_) => {}
        None => claimed.push((name, here)),
    }
}

/// A path of this process's own for one test, without creating anything.
///
/// This is the only entry point that takes a name, and the name is the caller's to choose, so it is
/// for the rare case that needs a specific file name rather than a directory to work in. What it
/// answers may not exist: it clears nothing and creates nothing, where [`scratch`] does both. A test
/// that wants a directory wants `scratch`.
#[track_caller]
pub fn scratch_path(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("yev-{name}-{}", std::process::id()));
    claim(&path);
    path
}

/// A directory of this process's own, named here rather than by the caller, cleared and created.
///
/// A helper that takes its name from its caller only moves the choice: two callers can still pass
/// the same string, and a name that arrives through a variable is one the gate's literal check
/// cannot see. So there is no way to pass one. Each call takes the next number, clears the directory
/// it answers and creates it; the claim still catches a name that arrives through the one named
/// entry point, [`scratch_path`].
#[track_caller]
pub fn scratch() -> Scratch {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = scratch_path(&format!("dir-{number}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a scratch directory of its own");
    Scratch(path)
}

/// A directory of this process's own that removes itself when it is dropped.
///
/// The suite used to leave one directory per test per run in the temporary directory and never remove
/// it: measured on this machine after a full gate, 143,781 entries in `/tmp`, of which 13,174 were
/// `yev-dir-N-N` from this function and thousands more were the assembly and object files a build
/// leaves beside its binary. A run that fills the disk produces failures that look like code defects,
/// which is the one class of red this suite must never hand anyone.
///
/// Removal on drop rather than at the end of the test is the part that matters: a test that panics
/// never reaches its last line, so a cleanup written there is skipped exactly when it is needed. A
/// process that is killed cannot run anything, which is why the guard test compares the set of
/// `yev-` entries before and after a run rather than assuming there are none.
#[derive(Debug)]
pub struct Scratch(std::path::PathBuf);

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl AsRef<std::path::Path> for Scratch {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl AsRef<std::ffi::OsStr> for Scratch {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.0.as_os_str()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A file inside a [`Scratch`] directory, carrying the directory so it outlives the file.
///
/// A helper that builds a case has to hand back the case's path, and a path alone cannot remove the
/// directory it sits in. Handing back the directory as well would move the choice to every caller, so
/// the path carries it: this dereferences to the file and removes the directory when it is dropped.
#[derive(Debug)]
pub struct ScratchFile {
    directory: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl std::ops::Deref for ScratchFile {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for ScratchFile {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for ScratchFile {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for ScratchFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

impl Scratch {
    /// A path inside this directory that carries the directory with it.
    pub fn keep(mut self, path: std::path::PathBuf) -> ScratchFile {
        // The directory moves into the guard that outlives it; what is left here is empty, so the
        // drop that follows removes nothing.
        let directory = std::mem::take(&mut self.0);
        ScratchFile { directory, path }
    }
}

/// Whether a process that has finished was killed by a signal rather than exiting on its own.
///
/// A run the suite bounded never reaches its caller when the deadline fires: [`output_within`] panics
/// instead. So a returned process finished, and a finished process with no exit code was killed by a
/// signal. That is a crash, and naming it as one is the difference between sending a reader to look
/// for a hang and telling them the program died.
pub fn ended_by_a_signal(status: &std::process::ExitStatus) -> bool {
    status.code().is_none()
}

/// Every entry in the temporary directory this suite could have made, by name.
///
/// The suite names everything it creates with the `yev-` prefix and its own process id - `scratch` and
/// `scratch_path` are the only two places that choose a name, and both write both. So the entries this
/// function answers are the set this binary is answerable for, and the guard is the difference between
/// two readings of it, not a count: other work on the same machine adds and removes entries of its own
/// while the suite runs, and a count would either be flaky or be loosened until it meant nothing.
pub fn temporary_entries() -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return names;
    };
    // Only this process's own names. `scratch` and `scratch_path` put the process id in every name
    // they make, so a name that does not carry it belongs to another test binary - and CI runs every
    // binary at once, where one binary's cleanup lands inside another's window. Watching the whole
    // `yev-` namespace made the guard's subject the machine: it went red on CI with two entries
    // *missing* from the after-snapshot, which is a guard reporting a leak that was a removal by a
    // neighbour. Filtering to our own pid leaves it a guard about this binary, and every binary still
    // catches its own leaks.
    // The id, with the extension stripped first: `scratch` makes directories named `yev-dir-2-1234`
    // and `scratch_path` makes files named `yev-resources-x-1234.txt`, whose callers add the extension
    // after. Testing the whole name for the id would keep the directories and drop every file, which
    // is exactly the leak this guard exists to catch.
    let own = format!("-{}", std::process::id());
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("yev-") {
            continue;
        }
        let stem = name
            .rsplit_once('.')
            .map(|(before, _)| before)
            .unwrap_or(&name);
        if stem.ends_with(&own) {
            names.insert(name);
        }
    }
    names
}

/// The lock a test takes before it spawns the compiler.
///
/// The tests in one binary run in parallel, and a test that spawns `yev` is not one thread's work: it is a
/// process that parses, compiles and runs a program, and several at once finish in whatever order the
/// machine's cores allow. Measured on this suite, the doc binary takes 0.77s with one thread, 10.1s with
/// nine, and once took more than a hundred seconds, which is the same defect as a test that reads the clock:
/// it measures the box. Taking this lock makes the order the tests' own.
///
/// It is one lock per binary, which is what the contention is: `cargo test` runs the binaries one after the
/// other, so two of them never race each other here.
pub fn compiler_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    // A test that panicked while holding the lock leaves it poisoned, and the next test is not the one at
    // fault: take it back rather than turn one failure into a binary where every test fails.
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The lock a test holds while it runs programs from the corpus.
///
/// A case writes files at paths fixed in its own source, and the harness runs each case twice - once
/// interpreted, once linked - inside one process, with the tests of a binary running in threads. Two
/// runs that hold the same host path see each other's writes, and `create` truncates, so the answer
/// becomes whatever the file held at the instant of the read rather than what the program does: the
/// same tree then answers differently on a slower machine or under a different thread count. Holding
/// this for the whole of a test that runs programs is what makes the answers independent of the
/// harness's threads and of the order it picks.
static EXECUTING: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn executing_programs() -> std::sync::MutexGuard<'static, ()> {
    EXECUTING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The absolute paths a case names in its source: the files it writes and reads back.
///
/// A case that works with a file names it in the source, so reading the names out of the text is the
/// whole of what the harness needs - it is not a parser and does not try to be one.
pub fn files_a_case_writes(text: &str) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("\"/") {
        let after = &rest[open + 1..];
        match after.find('"') {
            Some(close) => {
                let path = &after[..close];
                if !paths.iter().any(|seen| seen == path) {
                    paths.push(path.to_string());
                }
                rest = &after[close + 1..];
            }
            None => break,
        }
    }
    paths
}

/// Removes the files a case writes, so that a run starts from a filesystem that has none of them.
///
/// The interpreter's answer is the reference only when both runs start from the same state, so the
/// harness clears these before each of the two runs rather than trusting what the last one left.
pub fn clear_case_files(paths: &[String]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

/// What each of those files held, and whether it was there at all: the state a run left behind,
/// printed in the record of a disagreement so the machine that disagreed says what it saw.
pub fn file_states(paths: &[String]) -> String {
    let mut states = Vec::new();
    for path in paths {
        match std::fs::read(path) {
            Ok(bytes) => states.push(format!("{path}: {} bytes {:?}", bytes.len(), bytes)),
            Err(error) => states.push(format!("{path}: not read ({error})")),
        }
    }
    format!("[{}]", states.join("; "))
}

/// Whether a path in `tests/conformance/cases` is a case the suite runs.
///
/// A case is a `.yev` program or a `.notutf8` file: a file that is not UTF-8 is one of the
/// reader's answers, and the suite holds it to its `.err` like any other case. This is the one
/// definition of a case in the suite - the two runners enumerate through it, and a test that
/// enumerates the directory itself is defining the corpus a second time.
pub fn is_case(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension == "yev" || extension == "notutf8")
}

/// Whether a path in the corpus is a program: the `.yev` files, which are source text.
pub fn is_program(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension == "yev")
}

/// The bootstrap project, copied into `directory` with its driver pointed at `case`, and built.
///
/// The bootstrap is a project, not a program with two files beside it: the lexer and the parser are
/// modules and `src/driver.yev` is the one file that runs. A test therefore builds it the way a
/// person does, with `yev build` on the directory, rather than compiling one file. A module that
/// stops being declarations, or a manifest that stops naming the driver, fails here rather than in a
/// copy of the sources that only the suite has.
#[track_caller]
pub fn bootstrap(directory: &Path, case: &Path) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap");
    let project = directory.join("bootstrap");
    std::fs::create_dir_all(project.join("src")).expect("the project is made");
    std::fs::copy(root.join("yev.toml"), project.join("yev.toml")).expect("the manifest is copied");
    for source in std::fs::read_dir(root.join("src")).expect("the sources are readable") {
        let path = source.expect("a source").path();
        if path.extension().is_some_and(|extension| extension == "yev") {
            let name = path.file_name().expect("a name").to_owned();
            std::fs::copy(&path, project.join("src").join(name)).expect("the source is copied");
        }
    }
    let driver = project.join("src/driver.yev");
    let text = std::fs::read_to_string(&driver).expect("the driver is readable");
    std::fs::write(
        &driver,
        text.replace("/yev/driver/case.yev", &case.display().to_string()),
    )
    .expect("the driver is written");
    let binary = directory.join("driver");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&project)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the bootstrap builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    binary
}

/// The token lines a driver wrote, cut at the separator the tree follows, or why there are none.
///
/// The separator is a line no token line can be. A token line is `Kind payload span` or
/// `Kind span`: its first byte is the first letter of its kind, every kind the scan writes begins
/// with an ASCII letter, and `-` is not one, so `-- tree --` cannot be a line the scan wrote.
///
/// The cut fails rather than passing the whole output through: a marker that went missing would
/// otherwise leave a comparison holding the tree as if it were the stream, which is a green that
/// means nothing. More than one marker is the same defect from the other side, so the count is what
/// is checked.
///
/// A marker's presence is also the scan's own verdict, and that is why this answers `Err` instead of
/// `None`: the driver writes the stream and the marker before it parses anything, so a run that
/// wrote no marker stopped in the lexer, and a run that wrote one answered the scan whatever it did
/// afterwards. The exit code cannot say that any more, because the driver's is the whole chain's: a
/// fragment that lexes and does not parse leaves a stream behind and exits non-zero.
pub fn stream_written(output: &Output) -> Result<Vec<String>, String> {
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    let lines: Vec<&str> = text.lines().collect();
    let marks: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| **line == "-- tree --")
        .map(|(position, _)| position)
        .collect();
    if marks.is_empty() {
        return Err(format!(
            "the scan did not answer: the driver wrote no `-- tree --` line, so it stopped before \
             the stream was complete, and a missing separator is not a refusal and not a pass: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    if marks.len() > 1 {
        return Err(format!(
            "the driver wrote {} lines `-- tree --`, where it writes exactly one between the \
             stream and the tree",
            marks.len()
        ));
    }
    Ok(lines[..marks[0]]
        .iter()
        .map(|line| line.to_string())
        .collect())
}

/// The token lines a driver wrote, cut at the separator the tree follows, named for the case.
///
/// For a site whose every run is expected to answer the scan: a run that wrote no marker is a
/// failure of that site's own premise, and it says so with the case's name in it.
#[track_caller]
pub fn stream_of(output: &Output, case: &str) -> Vec<String> {
    match stream_written(output) {
        Ok(lines) => lines,
        Err(reason) => panic!("{case}: {reason}"),
    }
}

/// The directory the corpus lives in.
pub fn corpus_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases")
}

/// The corpus: every case the suite runs, 561 of them - 560 programs and one that is not text.
///
/// This is the survey's denominator and the census's. A test that walks programs rather than cases
/// asks [`programs`] and says why, because a test that walks the smaller set while pinning a count
/// of it is how one case stayed missing through a checkpoint, a review and two recounts: every
/// count agreed with every other count and none of them counted the corpus.
pub fn corpus() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(corpus_dir())
        .expect("the corpus is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| is_case(path))
        .collect();
    paths.sort();
    paths
}

/// The corpus's programs: the 560 `.yev` files, which are the ones with source text in them.
pub fn programs() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(corpus_dir())
        .expect("the corpus is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| is_program(path))
        .collect();
    paths.sort();
    paths
}

/// What `print` answers for a value: the host's shortest round-trip text, `-0.0` as `0`.
pub fn anchor(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        value.to_string()
    }
}

/// The program that prints every value, one per line.
pub fn program(values: &[f64]) -> String {
    let mut text = String::new();
    for value in values {
        text.push_str(&format!("print({value:?});\n"));
    }
    text
}

/// The values the gate and the sweep use: the ends of the type, the powers of ten, both zeros, the
/// whole-number boundaries, and a seeded sweep of bit patterns.
pub fn values(count: usize, seed: u64) -> Vec<f64> {
    let mut values = vec![
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.5,
        -2.5,
        0.1 + 0.2,
        1.0 / 3.0,
        1e-7,
        1e-323,
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::MIN,
        9007199254740992.0,
        9007199254740993.0,
        4503599627370495.5,
        123456789012345678.0,
        // A binade bottom, where the lower midpoint is half a step closer: the widening is what
        // decides this value's text, so a formatter that drops it answers differently here.
        f64::from_bits(18014398509481984),
        f64::from_bits(22517998136852480),
        // The smallest denormal, because it is the one value that shows a wrong buffer: its plain form
        // is 326 characters and its exact form is 1076, and the 900 bytes the digit buffers hold are
        // the 751 significant digits between those two numbers. It is here rather than in a list of
        // extremes so the seeded sweep touches the edge of the buffer on every run.
        f64::from_bits(1),
        // Two values whose digits and point are not the same count either side of the point, which is
        // the shape a renderer that splits at the wrong index gets wrong: `0.5` came out as
        // `0.50000000000000000` when the comparison padded on the left, and `-2.25` as `-22.5` when
        // the renderer stopped its top loop at the point. Both are here so a return of either shows
        // up as a wrong line rather than as a sweep disagreeing somewhere.
        0.5,
        -2.25,
    ];
    for power in -320..=308 {
        if let Ok(value) = format!("1e{power}").parse::<f64>() {
            values.push(value);
        }
    }
    for number in [-1000i64, -1, 1, 1000, 1 << 40, -(1 << 40)] {
        values.push(number as f64);
    }
    let mut state = seed;
    while values.len() < count {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f64::from_bits(state);
        if value.is_finite() {
            values.push(value);
        }
    }
    values
}

/// The same program with the prints spread over functions of `per_function` statements each, for a
/// back end whose address offset carries twelve bits: a slot is eight bytes of frame, so a single
/// function can hold 4095 of them and no more. The AArch64 emitter refuses the displacement past
/// that, loudly, which is how the bound was found; the values and the text are the same as
/// `program`'s, so the two shapes cannot disagree about what a program prints.
pub fn program_chunked(values: &[f64], per_function: usize) -> String {
    let mut text = String::new();
    let chunks: Vec<&[f64]> = values.chunks(per_function).collect();
    for (index, chunk) in chunks.iter().enumerate() {
        text.push_str(&format!("fn show_{index}() {{\n"));
        for value in *chunk {
            // One `print` a value, and no line end of its own: `print` writes its values and ends the
            // line in both back ends, which is what part 16 says it does (16:55).
            text.push_str(&format!("print({value:?});\n"));
        }
        text.push_str("}\n");
    }
    for index in 0..chunks.len() {
        text.push_str(&format!("show_{index}();\n"));
    }
    text
}

/// How many patterns the long sweep uses: two hundred thousand, or the count named in
/// `YEV_SWEEP_PATTERNS` when the environment sets one. The default is the sweep, which is what the
/// local per-increment run uses; the variable is how the continuous integration job runs a bounded
/// share of it, because the full one costs about two minutes in a debug build and the job runs on
/// every push (part 16 §16.5).
pub fn sweep_patterns() -> usize {
    std::env::var("YEV_SWEEP_PATTERNS")
        .ok()
        .and_then(|count| count.parse().ok())
        .unwrap_or(200_000)
}
