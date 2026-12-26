//! `@derive(Eq)` generates source, and the source is what runs: the build prints it, and two
//! builds of the same file print the same bytes (part 14 §14.4, YEV-META-05).

use std::path::PathBuf;
use std::process::Command;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

fn write_case(name: &str, text: &str) -> PathBuf {
    let directory = PathBuf::from("/tmp/yev-derive-tests");
    std::fs::create_dir_all(&directory).expect("a place to write the case");
    let path = directory.join(format!("{name}.yev"));
    std::fs::write(&path, text).expect("the case is written");
    path
}

fn derive_output(path: &PathBuf) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("derive")
        .arg(path)
        .current_dir(workspace())
        .output()
        .expect("yev derive runs");
    assert!(
        output.status.success(),
        "`yev derive` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("the generated source is text")
}

/// The generated source, printed twice, is the same bytes, and it is the source that runs.
#[test]
fn the_generated_source_is_the_same_twice() {
    let path = write_case(
        "point",
        "@derive(Eq)\nstruct Point {\n    x: Int64,\n    y: Int64,\n}\n\nprint(Point(1, 2).equal(Point(1, 2)));\n",
    );
    let first = derive_output(&path);
    let second = derive_output(&path);
    assert_eq!(first, second, "two builds print the same source");
    assert_eq!(
        first,
        "// generated from `@derive(Eq)`\nextension Point {\n    fn equal(a: Point, b: Point) -> Bool {\n        return a.x == b.x && a.y == b.y;\n    }\n}\n",
        "the generated source is the comparison over every field, in the order they are declared"
    );
    let run = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(&path)
        .output()
        .expect("yev run runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "true");
}

/// A file that asks for nothing generates nothing: the command prints no source at all.
#[test]
fn a_file_without_a_derive_generates_nothing() {
    let path = write_case("plain", "print(1);\n");
    assert_eq!(derive_output(&path), "");
}

/// A comparison the same file refuses to run is not printed: the command compiles first, so a
/// field that has no equality is refused with the code `yev run` gives it.
#[test]
fn a_comparison_the_program_cannot_run_is_not_printed() {
    let path = write_case(
        "holder",
        "@derive(Eq)\nstruct Holder {\n    f: (Int64) -> Int64,\n}\n\nprint(1);\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("derive")
        .arg(&path)
        .current_dir(workspace())
        .output()
        .expect("yev derive runs");
    assert!(!output.status.success(), "the command refuses the file");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("error[YEV3057]:"),
        "the field that has no equality is the reason: {stderr}"
    );
}
