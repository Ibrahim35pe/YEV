//! The standard library compiles, and something compiles it.
//!
//! The library is carried by the compiler as modules (`LIBRARY` in `lib.rs`, one entry per module),
//! and a project reaches them by import. Nothing in this repository imported them, so nothing built
//! them: a library that no build reads is a library that rots, and this one had rotted - `text.yev`
//! declared `join`, which is a builtin, so the file could not be checked on its own at all.
//!
//! Two things hold it now. A project that imports every module and calls one function from each is
//! built and run, so the library is compiled by something on every run of the suite; and each file is
//! checked on its own, so a declaration that takes a builtin's name is red where it is written rather
//! than three modules away.

mod common;

use std::process::Command;

/// The root of the repository, which is where the library is.
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

/// A program that imports every module the compiler carries and calls one function from each.
const PROGRAM: &str = "import yev.core;\nimport yev.collections;\nimport yev.math;\nimport yev.text;\n\nlet parts = [\"a\", \"b\"];\nprint(text.joinWith(parts, \"-\"));\nprint(math.maxInt(1, 2));\nprint(collections.count(parts));\nprint(core.identity(7));\n";

/// A project that imports every library module compiles and runs, and answers what the library says.
///
/// The oracle is the library's own documented behaviour: `joinWith(["a", "b"], "-")` is `a-b`, the
/// larger of 1 and 2 is 2, two parts are two, and `identity(7)` is 7. A library that stopped compiling
/// fails at the build; a library whose functions changed their answers fails on the output.
#[test]
fn a_project_that_imports_the_whole_library_compiles_and_runs() {
    let directory = common::scratch("library");
    std::fs::create_dir_all(directory.join("src")).expect("a source directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"library\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    std::fs::write(directory.join("src/main.yev"), PROGRAM).expect("a program");

    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&directory)
        .output()
        .expect("yev run runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the library did not build: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "a-b\n2\n2\n7\n",
        "the library's functions do not answer what they say they do"
    );
}

/// No library file declares a name a builtin already has, and each one checks on its own.
///
/// `collections.yev` imports another module, which a file on its own cannot resolve - that is what a
/// module is - so it is checked the way a module is checked, in a project. The other three are files a
/// person can check on their own, and `text.yev` was not: it declared `join`, and `join` is a builtin,
/// so the whole file was refused with YEV3043.
#[test]
fn a_library_file_names_nothing_a_builtin_names() {
    for name in ["core", "math", "text"] {
        let file = root()
            .join("compiler/library/yev")
            .join(format!("{name}.yev"));
        let checked = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("check")
            .arg(&file)
            .output()
            .expect("yev check runs");
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{name}.yev does not check on its own: {}",
            String::from_utf8_lossy(&checked.stderr)
        );
    }
}
