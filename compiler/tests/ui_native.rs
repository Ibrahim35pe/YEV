//! The UI library's own programs, built and run, held to the interpreter.
//!
//! Stage 16's 36 components are held by the catalogue's rows and the library's text: `ui_catalog.rs`,
//! `ui_tree.rs`, `ui_state.rs` and `ui_layout.rs` carry no reference to `yev::native`,
//! `native::assembly` or `interpreted`, so nothing in that stage would have caught a program the
//! back end answers differently from the interpreter. It very nearly did not matter - the four
//! programs below were compared by hand while a defect in the back end's block edge was fixed, and
//! all four answered identically - but a measurement made once is not a guard.
//!
//! What this covers: the four programs the library is made of - `element.yev`, `layout.yev`,
//! `state.yev`, `tree.yev` - each built natively and held to the interpreter's answer, byte for
//! byte and exit for exit. What it does not cover: the 36 components individually. A component is
//! held by the catalogue's rows and the library's text, not by a native build of its own, and a
//! program added to the library without being added to this list is covered by nothing here.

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

/// The programs the library is made of, named rather than walked: a walk would cover a program
/// added tomorrow without anyone deciding that it should be covered, and a list that is written
/// down fails when the library loses one.
const PROGRAMS: [&str; 4] = [
    "bootstrap/ui/element.yev",
    "bootstrap/ui/layout.yev",
    "bootstrap/ui/state.yev",
    "bootstrap/ui/tree.yev",
];

#[test]
fn every_program_the_ui_library_is_made_of_answers_the_same_natively() {
    let directory = std::env::temp_dir().join(format!("yev-ui-native-{}", std::process::id()));
    for program in PROGRAMS {
        let path = root().join(program);
        assert!(
            path.is_file(),
            "{program} is a program the library is made of"
        );

        // The interpreter's answer, which is the one that is right: the back end is held to it,
        // never the other way round.
        let interpreted = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("run")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        assert!(
            interpreted.status.success(),
            "{program} runs in the interpreter: {}",
            String::from_utf8_lossy(&interpreted.stderr)
        );
        let expected = String::from_utf8_lossy(&interpreted.stdout).to_string();
        assert!(
            !expected.is_empty(),
            "{program} prints something, so an empty answer cannot pass by matching an empty one"
        );

        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a directory to build in");
        let binary = directory.join(
            Path::new(program)
                .file_stem()
                .expect("a program has a name")
                .to_string_lossy()
                .to_string(),
        );
        let build = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("build")
            .arg(&path)
            .arg("-o")
            .arg(&binary)
            .output()
            .expect("the compiler runs");
        assert!(
            build.status.success(),
            "{program} builds: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let ran = common::output(&binary, None).expect("the built program runs");
        assert_eq!(
            (
                ran.status.code(),
                String::from_utf8_lossy(&ran.stdout).to_string()
            ),
            (Some(0), expected.clone()),
            "{program} answers what the interpreter answers on the module path: a program the back \
             end compiles is not a program whose answer anyone checked unless this comparison runs"
        );
    }
    let _ = std::fs::remove_dir_all(&directory);
}
