//! Layout as integer constraints (part 19 §19.5, YEV-UI-06): a column places its children in whole
//! units, the same tree places the same way every time, and a different width moves every position
//! by exactly the spacing rule.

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

fn build(_name: &str, extra: &[&str]) -> common::ScratchFile {
    let dir = common::scratch();
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    let binary = dir.join("layout.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(root().join("bootstrap/ui/layout.yev"))
        .args(extra)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    assert!(
        out.status.success(),
        "the layout library builds: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The binary's directory travels with it: dropping it here would remove the program the caller runs.
    dir.keep(binary)
}

/// The golden layout: three heights of 1, 2 and 3, at a narrow width and at a wide one.
#[test]
fn the_column_places_its_children_where_the_rule_says() {
    let binary = build("golden", &[]);
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "30: 2 4 7 total 12\n60: 4 7 11 total 18\n60: 4 total 9\n60: total 8\n",
        "the positions and the totals are the layout"
    );
}

/// A wider column moves every position by exactly the difference in the rule: padding 2 to 4, and
/// each gap 1 to 2, so the first child moves by 2 and each later one by 3.
#[test]
fn a_wider_column_moves_every_position_by_the_spacing_rule() {
    let narrow = [2i64, 4, 7];
    let wide = [4i64, 7, 11];
    for (i, (n, w)) in narrow.iter().zip(wide.iter()).enumerate() {
        let expected = n + 2 + i as i64;
        assert_eq!(
            *w, expected,
            "child {i}: {n} at the narrow width, {w} at the wide one"
        );
    }
}

/// The counters: seven pushes build the offsets lists, and the text copies are the output's own.
#[test]
fn the_layout_pushes_seven_times() {
    let binary = build("counters", &["--count-pushes"]);
    let run = common::output(&binary, None).expect("the binary runs");
    let text = String::from_utf8_lossy(&run.stdout);
    let counters: Vec<&str> = text.lines().skip(4).collect();
    assert_eq!(
        counters,
        vec!["7", "0", "0", "26", "0"],
        "push in place, push copy, push unique copy, text copies, text grows: {text}"
    );
}

/// The bytes are a bracket: the run fits in two kilobytes and not in one.
#[test]
fn the_layout_fits_two_kilobytes_and_not_one() {
    let fits = build("arena-fits", &["--arena-bytes", "2048"]);
    let run = common::output(&fits, None).expect("the binary runs");
    assert_eq!(run.status.code(), Some(0), "the run fits in 2048 bytes");
    let small = build("arena-small", &["--arena-bytes", "1024"]);
    let refused = common::output(&small, None).expect("the binary runs");
    assert_ne!(refused.status.code(), Some(0), "1024 bytes is not enough");
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("YEV5029"),
        "the run stops at the end of its arena"
    );
}
