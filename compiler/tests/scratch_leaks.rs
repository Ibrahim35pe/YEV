//! The suite removes what it creates in the temporary directory.
//!
//! A run that fills the disk produces failures that look like code defects, which is the one class of
//! red this suite must not hand anyone. The directory was measured before this test existed: a full
//! gate left 143,781 entries in `/tmp` on this machine, of which 13,174 were `yev-dir-N-N` from
//! `common::scratch` and thousands more were the assembly and object files a build leaves beside its
//! binary. The fix is that every directory the suite makes removes itself when it drops.
//!
//! The guard is a set difference, not a count. Other work on the same machine adds and removes entries
//! while the suite runs, so a count would be flaky or would be loosened until it meant nothing. The
//! suite names everything it creates with the `yev-` prefix - `common::scratch` and
//! `common::scratch_path` are the only two places that choose a name, and both write it - so the set
//! of `yev-` entries is the set the suite is answerable for. A new test that makes a temporary file
//! some other way is outside the guard, which is why it must make it through those two entry points.

use std::path::Path;
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

/// One guard at a time.
///
/// The three tests here read the same namespace: each takes a snapshot of this process's `yev-`
/// entries, does one thing, and asks what changed. Run in parallel, one test's `scratch` directory is
/// another's addition, and the guard reports a leak that is its own sibling working. The lock makes the
/// window belong to one test, which is what a measurement of "did this leave anything" needs.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn a_scratch_directory_is_removed_when_it_is_dropped() {
    let _alone = one_at_a_time();
    let before = common::temporary_entries();
    let path = {
        let directory = common::scratch();
        let path = directory.to_path_buf();
        assert!(
            path.exists(),
            "the directory is there while it is held: {}",
            path.display()
        );
        path
    };
    assert!(
        !path.exists(),
        "and gone once it is dropped: {}",
        path.display()
    );
    assert_eq!(
        common::temporary_entries(),
        before,
        "a directory that was dropped leaves nothing behind"
    );
}

#[test]
fn a_case_file_removes_the_directory_it_sits_in() {
    let _alone = one_at_a_time();
    let before = common::temporary_entries();
    let path = {
        let directory = common::scratch();
        let path = directory.join("a_case.yev");
        std::fs::write(&path, "print(1);\n").expect("the case is written");
        directory.keep(path)
    };
    assert!(
        path.exists(),
        "the file is there while the case is held: {}",
        path.display()
    );
    let directory = path
        .parent()
        .expect("the file is inside a directory")
        .to_path_buf();
    drop(path);
    assert!(
        !directory.exists(),
        "and its directory goes with it: {}",
        directory.display()
    );
    assert_eq!(
        common::temporary_entries(),
        before,
        "a case that was dropped leaves nothing behind"
    );
}

/// The build path is the one that leaked most: a program built into the temporary directory leaves
/// its binary, its assembly and its object beside the path it was given, so the path has to be inside
/// a directory the suite removes.
#[test]
fn a_build_leaves_the_temporary_directory_as_it_found_it() {
    let _alone = one_at_a_time();
    let before = common::temporary_entries();
    {
        let directory = common::scratch();
        let source = directory.join("leaks.yev");
        std::fs::write(&source, "print(7);\n").expect("the program is written");
        let binary = directory.join("program");
        let built = Command::new(env!("CARGO_BIN_EXE_yev"))
            .args([
                "build",
                &source.to_string_lossy(),
                "-o",
                &binary.to_string_lossy(),
                "--profile",
                "debug",
            ])
            .output()
            .expect("the compiler runs");
        assert!(
            built.status.success(),
            "the build should succeed, stderr: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        assert!(
            binary.exists(),
            "the binary is beside the source: {}",
            binary.display()
        );
        let ran = common::output(&binary, None).expect("the program runs");
        assert_eq!(
            String::from_utf8_lossy(&ran.stdout),
            "7\n",
            "it prints what it says"
        );
        assert!(
            Path::new(&format!("{}.s", binary.display())).exists()
                || Path::new(&format!("{}.o", binary.display())).exists(),
            "the build leaves its assembly or object beside the binary, which is what makes the \
             directory the thing to remove"
        );
    }
    let added: Vec<String> = common::temporary_entries()
        .difference(&before)
        .cloned()
        .collect();
    assert!(
        added.is_empty(),
        "a build inside a scratch directory leaves the temporary directory as it found it, and this \
         test added: {added:?}"
    );
}
