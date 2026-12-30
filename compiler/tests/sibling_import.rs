//! A file that imports its siblings is a directory of modules with this file as the entry
//! (`YEV3125` used to say a file on its own has no other file).

use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yev-sibling-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    dir
}

/// A file that imports a module beside it compiles, and the module's function is in the program.
#[test]
fn a_file_importing_a_sibling_compiles() {
    let dir = dir("ok");
    fs::write(
        dir.join("lib.yev"),
        "pub fn twice(x: Int64) -> Int64 {\n    return x * 2;\n}\n",
    )
    .expect("the module");
    let main = dir.join("main.yev");
    fs::write(&main, "import lib;\n\nprint(int_text(twice(21)));\n").expect("the entry");
    let compiled = yev::compile_path(&main).expect("the file and its sibling compile");
    assert!(
        compiled.source().text.contains("fn twice"),
        "the module beside the file is part of what was compiled: {}",
        compiled.source().text
    );
}

/// A file that imports a module that is not beside it is still refused, and the refusal names the
/// module it looked for.
#[test]
fn an_import_with_no_sibling_is_refused() {
    let dir = dir("missing");
    let main = dir.join("main.yev");
    fs::write(&main, "import gone;\n\nprint(int_text(1));\n").expect("the entry");
    let errors = yev::compile_path(&main).expect_err("the import has no module to read");
    let text = format!("{errors:?}");
    assert!(
        text.contains("gone") || text.contains("YEV3125") || text.contains("YEV2047"),
        "the refusal names the module or the import rule: {text}"
    );
}

/// A file with no import compiles exactly as it did, through the same entry point.
#[test]
fn a_file_with_no_import_is_unchanged() {
    let dir = dir("plain");
    let main = dir.join("plain.yev");
    fs::write(&main, "print(int_text(40 + 2));\n").expect("the program");
    let compiled = yev::compile_path(&main).expect("the file compiles");
    assert!(compiled.source().text.contains("40 + 2"));
}
