//! Runs every program in `examples/` and checks its output.
//!
//! Each example has a golden file in `examples/expected/` holding exactly what
//! the program prints. Adding an example without its golden file fails here,
//! and so does leaving a golden file behind after removing an example.

use std::fs;
use std::path::{Path, PathBuf};

use yev::source::Source;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

fn examples_dir() -> PathBuf {
    root().join("examples")
}

fn expected_dir() -> PathBuf {
    examples_dir().join("expected")
}

fn example_names() -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(examples_dir())
        .expect("examples/ should exist")
        .map(|entry| entry.expect("readable directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "yev"))
        .map(|path| {
            path.file_stem()
                .expect("a file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

#[test]
fn every_example_matches_its_expected_output() {
    let names = example_names();
    assert!(
        names.len() >= 5,
        "expected at least five examples, found {}",
        names.len()
    );
    for name in names {
        let path = examples_dir().join(format!("{name}.yev"));
        let text = fs::read_to_string(&path).expect("the example should be readable");
        let source = Source::from_path(&path, text);
        let mut output = Vec::new();
        yev::run(&source, &mut output)
            .unwrap_or_else(|error| panic!("examples/{name}.yev failed: {}", error.message));

        let expected_path = expected_dir().join(format!("{name}.out"));
        let expected = fs::read_to_string(&expected_path).unwrap_or_else(|_| {
            panic!(
                "examples/expected/{name}.out is missing; it should hold the exact output of the example"
            )
        });
        assert_eq!(
            String::from_utf8(output).expect("program output is UTF-8"),
            expected,
            "examples/{name}.yev printed something different from examples/expected/{name}.out"
        );
    }
}

#[test]
fn every_expected_file_belongs_to_an_example() {
    let names = example_names();
    for entry in fs::read_dir(expected_dir()).expect("examples/expected/ should exist") {
        let path = entry.expect("readable directory entry").path();
        if path.extension().is_some_and(|ext| ext == "out") {
            let stem = path.file_stem().expect("a file name").to_string_lossy();
            assert!(
                names.iter().any(|name| name == &stem),
                "examples/expected/{stem}.out has no matching example"
            );
        }
    }
}

#[test]
fn every_example_passes_the_checker() {
    for name in example_names() {
        let path = examples_dir().join(format!("{name}.yev"));
        let text = fs::read_to_string(&path).expect("the example should be readable");
        let source = Source::from_path(&path, text);
        if let Err(error) = yev::compile(&source) {
            panic!(
                "examples/{name}.yev did not pass `yev check`: {}",
                error.message
            );
        }
    }
}
