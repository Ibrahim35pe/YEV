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
    // `import lib;` brings the module's name as a qualifier and `import lib.{twice};` brings the
    // name itself: a bare call after a plain import is refused, by this path and by the project
    // path alike, and a program that says it is not the program this test is about.
    fs::write(
        &main,
        "import lib.{twice};\n\nprint(int_text(twice(21)));\n",
    )
    .expect("the entry");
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
    let failure = yev::compile_path(&main).expect_err("the import has no module to read");
    let text = format!("{:?}", failure.diagnostics);
    assert!(
        text.contains("gone") || text.contains("YEV3125") || text.contains("YEV2047"),
        "the refusal names the module or the import rule: {text}"
    );
}

/// The sibling is linked, not only read: the declaration it holds is in the program under the name
/// the linker gives it, which is the name the back end emits a symbol for.
#[test]
fn the_sibling_is_linked_into_the_program() {
    let dir = dir("linked");
    fs::write(
        dir.join("lib.yev"),
        "pub fn twice(x: Int64) -> Int64 {\n    return x * 2;\n}\n",
    )
    .expect("the module");
    let main = dir.join("main.yev");
    fs::write(
        &main,
        "import lib.{twice};\n\nprint(int_text(twice(21)));\n",
    )
    .expect("the entry");
    let compiled = yev::compile_path(&main).expect("the file and its sibling compile");
    let names: Vec<String> = compiled
        .program()
        .items
        .iter()
        .filter_map(|item| match item {
            yev::ast::Item::Fn(declaration) => Some(declaration.name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        names.iter().any(|name| name == "lib::twice"),
        "the module's function carries its module's name: {names:?}"
    );
}

/// A diagnostic in a sibling is reported against the sibling.
///
/// The modules are one merged source, so a span rendered against the entry file's text would name
/// the entry file and the wrong line: a diagnostic that states a false cause is a defect.
#[test]
fn a_diagnostic_in_a_sibling_names_the_sibling() {
    let dir = dir("span");
    let lib = dir.join("lib.yev");
    fs::write(
        &lib,
        "pub fn twice(x: Int64) -> Int64 {\n    return x * true;\n}\n",
    )
    .expect("the module");
    let main = dir.join("main.yev");
    fs::write(
        &main,
        "import lib.{twice};\n\nprint(int_text(twice(21)));\n",
    )
    .expect("the entry");
    let failure = yev::compile_path(&main).expect_err("the module's body does not check");
    let source = failure
        .source
        .as_ref()
        .expect("a failure after the modules are read carries their text");
    let rendered = failure
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(source))
        .collect::<String>();
    assert!(
        rendered.contains("lib.yev:2:"),
        "the span is in the module the mistake is in: {rendered}"
    );
    assert!(
        !rendered.contains("main.yev"),
        "and not in the entry file: {rendered}"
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
