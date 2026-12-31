//! `@reflect` emits a description for the types that ask and for no others, and a program that
//! asks for none emits nothing (part 14 §14.3, YEV-META-04).
use std::path::Path;

mod common;

use std::path::PathBuf;
use std::process::Command;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

fn write_case(name: &str, text: &str) -> common::ScratchFile {
    let directory = common::scratch();
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    // The directory travels with the file: dropping it here would remove the case the caller builds.
    directory.keep(path)
}

fn metadata(path: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("metadata")
        .arg(path)
        .current_dir(workspace())
        .output()
        .expect("yev metadata runs");
    assert!(
        output.status.success(),
        "`yev metadata` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("the metadata is text")
}

/// The description is the one the types that asked for it wrote, the same bytes twice, and a type
/// that did not ask is not in it.
#[test]
fn the_description_is_the_same_twice_and_only_what_asked() {
    let path = write_case(
        "point",
        "struct Plain {\n    a: Int64,\n}\n\n@reflect\nstruct Point {\n    x: Int64,\n    y: Int64,\n}\n\nprint(1);\n",
    );
    let first = metadata(&path);
    assert_eq!(first, metadata(&path), "two builds emit the same bytes");
    assert_eq!(
        first, "type Point {\n    x: Int64\n    y: Int64\n}\n",
        "the type that asked is described, and the one that did not is not"
    );
}

/// A program that asks for nothing carries nothing: the command prints no bytes at all.
#[test]
fn a_program_that_asks_for_nothing_emits_nothing() {
    let path = write_case("plain", "print(1);\n");
    assert_eq!(metadata(&path), "");
}
