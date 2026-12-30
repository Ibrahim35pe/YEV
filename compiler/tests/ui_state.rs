//! Reactive state, with the re-runs counted (part 19 §19.3, YEV-UI-03 and YEV-UI-05): a change to a
//! field re-runs exactly the components that read it, and the text it costs is a number.

use std::fs;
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

fn build(name: &str, extra: &[&str]) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("yev-ui-state-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    let binary = dir.join("state.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(root().join("bootstrap/ui/state.yev"))
        .args(extra)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    assert!(
        out.status.success(),
        "the state library builds: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (dir, binary)
}

/// A change to `count` re-runs the two components that read it, a change to `title` re-runs the one
/// that reads it, and a change to a field no component reads re-runs none.
#[test]
fn a_change_reruns_only_what_read_it() {
    let (_dir, binary) = build("reruns", &[]);
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "2 of 5: Count: 1;badge 1;\n1 of 5: Title: Count: 1;\n0 of 5: \nrefused: 3 is not a field of this screen\n1488 pairs, 0 wrong\nrefused: 4611686018427387904 is not a field of this screen\n",
        "the count, the components, the refusal of a field that is not a power of two, every valid field from 1 to 2^61 against every mask from -8 to 15 held to a bit test, and the refusal of 2^62"
    );
}

/// The updates and the exhaustive check cost twenty-eight text copies, which is what "only the affected part is updated"
/// buys: the same three changes over five components each would be more.
///
/// The number has moved twice, and the name moved with it the third time: 21 at 0315, 26 at
/// 0316 when two print lines joined the sample, and 28 at 0319 when the 2^62 refusal did, with
/// every engine counter unchanged across all three.
#[test]
fn the_updates_copy_twenty_eight_times() {
    let (_dir, binary) = build("counters", &["--count-pushes"]);
    let run = common::output(&binary, None).expect("the binary runs");
    let text = String::from_utf8_lossy(&run.stdout);
    let counters: Vec<&str> = text.lines().skip(6).collect();
    assert_eq!(
        counters,
        vec!["0", "0", "0", "28", "0"],
        "push in place, push copy, push unique copy, text copies, text grows: {text}"
    );
}

/// The arena bracket the state sample is measured at: it runs in `RUNS_AT` bytes and stops below
/// `STOPS_BELOW`. These two are the claim this case makes. The bisected minimum is the measurement -
/// 1078 bytes when the mask walk was widened - and it is recorded here rather than in the case's
/// name, because a name that carries a number goes stale the moment the sample moves: three names in
/// this stage did, the counter case, this one, and the tree sample's bracket.
const RUNS_AT: &str = "2048";
const STOPS_BELOW: &str = "1024";

/// The bytes are a bracket: the run fits at the measured size and stops below it.
#[test]
fn the_updates_fit_the_measured_arena_bracket() {
    let (_dir, fits) = build("arena-fits", &["--arena-bytes", RUNS_AT]);
    let run = common::output(&fits, None).expect("the binary runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the run fits in {RUNS_AT} bytes"
    );
    let (_dir2, small) = build("arena-small", &["--arena-bytes", STOPS_BELOW]);
    let refused = common::output(&small, None).expect("the binary runs");
    assert_ne!(
        refused.status.code(),
        Some(0),
        "{STOPS_BELOW} bytes is not enough"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("YEV5029"),
        "the run stops at the end of its arena"
    );
}
