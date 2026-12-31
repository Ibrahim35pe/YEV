//! A process that was killed by a signal is a crash, and a crash is not a run that did not finish.
//!
//! The correspondence test compares programs the target built, and a program it built can die three
//! ways: it exits, it stops with a report, or it is killed. A run the suite bounds and then has to
//! kill never reaches the caller - `common::output_within` panics when its deadline fires - so the
//! only way a compared program arrives with no exit code is that a signal ended it. The bucket said
//! "did not finish" until this was written down, which sends a reader looking for a hang in a program
//! that had already died.
//!
//! The test does not need the corpus or the emitter to exercise that: a shell that signals itself is
//! a process that finished and has no exit code, which is the whole of the classification.

use std::process::Command;

#[path = "common/mod.rs"]
mod common;

#[test]
fn a_process_a_signal_ended_is_a_crash_and_an_exit_is_not() {
    let mut signalled = Command::new("sh");
    signalled.arg("-c").arg("kill -SEGV $$");
    let killed = common::output_within(&mut signalled);
    assert!(
        killed.status.code().is_none(),
        "a process a signal ended has no exit code: {:?}",
        killed.status
    );
    assert!(
        common::ended_by_a_signal(&killed.status),
        "and that is what the classification says it is"
    );

    let mut exited = Command::new("sh");
    exited.arg("-c").arg("exit 3");
    let finished = common::output_within(&mut exited);
    assert_eq!(
        finished.status.code(),
        Some(3),
        "a process that exits has a code"
    );
    assert!(
        !common::ended_by_a_signal(&finished.status),
        "and an exit is not a crash, whatever its code"
    );
}
