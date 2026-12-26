//! The project manifest and the names a module answers to (part 05 §5.6).
//!
//! These live here rather than beside the code because the diagnostics test reads the
//! compiler's sources for the messages each code reports, and a test that names a code
//! beside an example string is not a message.

use std::path::Path;

use yev::project::{
    is_module_name, module_name, module_path, modules, parse_manifest, read_manifest, read_project,
    read_project_with, Manifest,
};
use yev::Source;

fn manifest(text: &str) -> Result<Manifest, yev::Diagnostic> {
    parse_manifest(&Source::new("yev.toml", text))
}

fn code(text: &str) -> &'static str {
    manifest(text).expect_err("a refusal").code
}

#[test]
fn a_manifest_declares_a_name_and_an_entry() {
    let read = manifest("name = \"my-app\"\nentry = \"src/main.yev\"\n").expect("a manifest");
    assert_eq!(
        read,
        Manifest {
            name: "my-app".to_string(),
            entry: "src/main.yev".to_string(),
        }
    );
}

#[test]
fn a_manifest_ignores_comments_and_blank_lines() {
    let read = manifest("# a comment\n\nname = \"x\"\nentry = \"main.yev\"\n");
    // `main.yev` is not under `src/`, so the entry rule refuses it: the comment and the
    // blank line are skipped, and the next thing the reader sees is the entry.
    assert_eq!(read.expect_err("a refusal").code, "YEV2031");
    let read =
        manifest("# a comment\n\nname = \"x\"\nentry = \"src/main.yev\"\n").expect("a manifest");
    assert_eq!(read.name, "x");
}

#[test]
fn a_key_this_compiler_does_not_read_is_refused() {
    let diagnostic = manifest("name = \"x\"\nentry = \"src/m.yev\"\nversion = \"0.1.0\"\n")
        .expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2015");
    assert!(diagnostic.message.contains("`version`"));
}

#[test]
fn a_key_written_twice_is_refused() {
    let diagnostic =
        manifest("name = \"x\"\nname = \"y\"\nentry = \"src/m.yev\"\n").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2022");
    assert!(diagnostic.message.contains("`name`"));
    assert_eq!(
        manifest("name = \"x\"\nentry = \"src/m.yev\"\nentry = \"src/n.yev\"\n")
            .expect_err("a refusal")
            .code,
        "YEV2022"
    );
}

#[test]
fn a_missing_name_or_entry_is_refused() {
    assert_eq!(code("entry = \"src/m.yev\"\n"), "YEV2018");
    assert_eq!(code("name = \"x\"\n"), "YEV2020");
}

#[test]
fn a_value_that_is_not_quoted_is_refused() {
    assert_eq!(code("name = x\nentry = \"src/m.yev\"\n"), "YEV2019");
}

#[test]
fn a_comment_after_a_value_is_not_part_of_the_value() {
    // The format is one `key = "value"` per line: a comment is a line of its own, so a
    // `#` after the closing quote makes the value unquoted, and that is refused.
    assert_eq!(
        code("name = \"x\" # the name\nentry = \"src/m.yev\"\n"),
        "YEV2019"
    );
}

#[test]
fn a_name_that_is_not_a_package_name_is_refused() {
    for name in ["", "9 bad!", "a b", "-lead", "has.dot"] {
        assert_eq!(
            code(&format!("name = \"{name}\"\nentry = \"src/m.yev\"\n")),
            "YEV2023",
            "name {name:?}"
        );
    }
    assert!(manifest("name = \"my-app_2\"\nentry = \"src/m.yev\"\n").is_ok());
}

#[test]
fn an_entry_that_leaves_the_project_is_refused() {
    for entry in [
        "../../etc/passwd",
        "/etc/passwd",
        "src/../../x.yev",
        "src/../m.yev",
    ] {
        assert_eq!(
            code(&format!("name = \"x\"\nentry = \"{entry}\"\n")),
            "YEV2024",
            "entry {entry:?}"
        );
    }
}

#[test]
fn an_entry_is_a_module_under_the_source_root() {
    for entry in ["m.yev", "lib/m.yev"] {
        assert_eq!(
            code(&format!("name = \"x\"\nentry = \"{entry}\"\n")),
            "YEV2031",
            "entry {entry:?}"
        );
    }
    for entry in ["src/m.txt", "src"] {
        assert_eq!(
            code(&format!("name = \"x\"\nentry = \"{entry}\"\n")),
            "YEV2032",
            "entry {entry:?}"
        );
    }
    // A dot in the entry's file name is not a directory separator, so this is not the
    // module `a.b` that `src/a/b.yev` answers to.
    assert_eq!(code("name = \"x\"\nentry = \"src/a.b.yev\"\n"), "YEV2030");
    // `./` names the same file, so it is inside the project and accepted.
    assert!(manifest("name = \"x\"\nentry = \"src/./m.yev\"\n").is_ok());
    assert!(manifest("name = \"x\"\nentry = \"src/domain/app.yev\"\n").is_ok());
}

#[test]
fn a_manifest_whose_entry_is_not_a_file_is_refused() {
    let directory = std::env::temp_dir().join("yev-project-no-entry");
    std::fs::create_dir_all(&directory).expect("a directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"x\"\nentry = \"src/missing.yev\"\n",
    )
    .expect("a manifest");
    let diagnostic = read_manifest(&directory).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2027");
    assert!(diagnostic.message.contains("src/missing.yev"));
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_module_is_named_by_its_path() {
    let root = Path::new("/p/src");
    assert_eq!(
        module_name(root, Path::new("/p/src/domain/User.yev")),
        Some("domain.User".to_string())
    );
    assert_eq!(
        module_name(root, Path::new("/p/src/main.yev")),
        Some("main".to_string())
    );
    assert_eq!(module_name(root, Path::new("/p/other/User.yev")), None);
    // A dot in the file name is not a directory separator, so this file is not a module
    // at all rather than the module `a.b.c` a directory would give.
    assert_eq!(module_name(root, Path::new("/p/src/a/b.c.yev")), None);
    assert_eq!(
        module_name(root, Path::new("/p/src/a/b/c.yev")),
        Some("a.b.c".to_string())
    );
    assert_eq!(module_name(root, Path::new("/p/src/a/b.txt")), None);
    assert_eq!(
        module_path(root, "domain.User"),
        Some(Path::new("/p/src/domain/User.yev").to_path_buf())
    );
}

#[test]
fn a_name_that_is_not_a_module_name_is_refused() {
    let root = Path::new("/p/src");
    for name in ["", ".", "..", "../evil", "/etc/passwd", "a..b", "a/b", "a."] {
        assert!(!is_module_name(name), "{name:?}");
        assert_eq!(module_path(root, name), None, "{name:?}");
    }
    assert!(is_module_name("domain.User"));
    assert!(is_module_name("main"));
}

#[test]
fn a_project_lists_its_modules_and_refuses_two_files_with_one_name() {
    let directory = std::env::temp_dir().join("yev-project-modules");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src/domain")).expect("a directory");
    std::fs::write(directory.join("src/main.yev"), "print(1);\n").expect("a file");
    std::fs::write(directory.join("src/domain/User.yev"), "pub fn f() {}\n").expect("a file");
    let found = modules(&directory.join("src")).expect("the modules");
    assert_eq!(
        found
            .iter()
            .map(|module| module.name.as_str())
            .collect::<Vec<_>>(),
        vec!["domain.User", "main"]
    );

    // `src/a/b.c.yev` is not a module, so it is refused rather than answering to
    // `a.b.c` beside `src/a/b/c.yev`.
    std::fs::create_dir_all(directory.join("src/a/b")).expect("a directory");
    std::fs::write(directory.join("src/a/b/c.yev"), "pub fn f() {}\n").expect("a file");
    std::fs::write(directory.join("src/a/b.c.yev"), "pub fn g() {}\n").expect("a file");
    let diagnostic = modules(&directory.join("src")).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2028");
    assert!(diagnostic.message.contains("b.c.yev"));
    std::fs::remove_file(directory.join("src/a/b.c.yev")).expect("cleanup");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_symbolic_link_where_a_module_is_expected_is_refused() {
    let directory = std::env::temp_dir().join("yev-project-symlink");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src/a")).expect("a directory");
    std::fs::write(directory.join("src/a/m.yev"), "print(1);\n").expect("a file");
    std::fs::write(directory.join("outside.yev"), "print(2);\n").expect("a file");
    std::os::unix::fs::symlink(&directory, directory.join("src/a/loop")).expect("a link");
    let diagnostic = modules(&directory.join("src")).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2035");
    assert!(diagnostic.message.contains("loop"));
    std::fs::remove_file(directory.join("src/a/loop")).expect("cleanup");

    // A link out of `src/` is refused for the same reason: the file it names is not a
    // module of this project.
    std::os::unix::fs::symlink(
        directory.join("outside.yev"),
        directory.join("src/linked.yev"),
    )
    .expect("a link");
    let diagnostic = modules(&directory.join("src")).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2035");
    assert!(diagnostic.message.contains("linked.yev"));
    std::fs::remove_file(directory.join("src/linked.yev")).expect("cleanup");

    // The entry is checked the same way, so a manifest whose entry is a link to a file
    // outside the project is refused rather than accepted through the link.
    std::os::unix::fs::symlink(
        directory.join("outside.yev"),
        directory.join("src/main.yev"),
    )
    .expect("a link");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"x\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    let diagnostic = read_manifest(&directory).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2035");
    assert!(diagnostic.message.contains("main.yev"));
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_of_several_modules_runs_the_entry_and_sees_every_module() {
    let directory = std::env::temp_dir().join("yev-project-run");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src/domain")).expect("a directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"demo\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    std::fs::write(
        directory.join("src/main.yev"),
        "import domain.Util;\nprint(Util.helper(2));\nprint(\"done\");\n",
    )
    .expect("a file");
    std::fs::write(
        directory.join("src/domain/Util.yev"),
        "pub fn helper(n: Int64) -> Int64 {\n    return n * 21;\n}\n",
    )
    .expect("a file");
    let project = read_project(&directory).expect("a project");
    assert_eq!(project.entry, "main");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "42\ndone\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn an_error_in_a_module_points_at_that_modules_file() {
    let directory = std::env::temp_dir().join("yev-project-error");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src/domain")).expect("a directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"demo\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    std::fs::write(directory.join("src/main.yev"), "print(1);\n").expect("a file");
    std::fs::write(
        directory.join("src/domain/Bad.yev"),
        "pub fn broken( -> Int64 {\n",
    )
    .expect("a file");
    let failure = read_project(&directory).expect_err("a refusal");
    let source = failure.source.expect("the text the error is in");
    let rendered = failure.diagnostic.render(&source);
    assert!(
        rendered.contains("domain/Bad.yev:1:"),
        "rendered: {rendered}"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_source_root_that_is_a_link_is_refused() {
    let directory = std::env::temp_dir().join("yev-project-root-link");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("elsewhere")).expect("a directory");
    std::fs::write(directory.join("elsewhere/m.yev"), "print(1);\n").expect("a file");
    std::os::unix::fs::symlink(directory.join("elsewhere"), directory.join("src")).expect("a link");
    let diagnostic = modules(&directory.join("src")).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2035");
    assert!(diagnostic.message.contains("src"));
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

/// A project directory with the given modules, and a manifest naming `src/main.yev`.
fn project_directory(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src/domain")).expect("a directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"demo\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    for (path, text) in files {
        let file = directory.join("src").join(path);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("a directory");
        }
        std::fs::write(file, text).expect("a file");
    }
    directory
}

#[test]
fn a_report_in_a_project_names_the_file_each_call_is_written_in() {
    // A line number without a file cannot be followed in a project, so the report names the file
    // too, and both paths name it: the interpreter and the module read the same merged text
    // (part 12 §12.8).
    let directory = project_directory(
        "yev-project-report",
        &[
            ("main.yev", "import domain.Util;\nprint(Util.boom(1));\n"),
            (
                "domain/Util.yev",
                "pub fn boom(n: Int64) -> Int64 {\n    panic(\"the util failed\");\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut interpreted = Vec::new();
    let stopped = yev::execute(&compiled, &mut interpreted).expect_err("the interpreter stops");
    assert_eq!(stopped.code, "YEV4043");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the project lowers");
    let mut evaluated = Vec::new();
    let fault =
        yev::run_module(&module, compiled.source(), &mut evaluated).expect_err("the module stops");
    assert_eq!(fault.code, "YEV5027");
    // The frame names the function that was called and the file the call is written in, and both
    // paths name it the same way: the module's report is the interpreter's, file and all.
    for answer in [&stopped.message, &fault.report()] {
        assert!(answer.contains("(at `boom`, line 2 in "), "{answer}");
        assert!(answer.contains("src/main.yev)"), "{answer}");
    }
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_statement_in_a_module_other_than_the_entry_is_refused() {
    let directory = project_directory(
        "yev-project-module-statement",
        &[
            ("main.yev", "print(1);\n"),
            ("domain/Util.yev", "print(2);\n"),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = project.program().expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2040");
    assert!(diagnostic.message.contains("domain.Util"));
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_whose_entry_is_not_one_of_its_modules_is_refused() {
    // `entry` names a module the project holds, so a build that starts from a module
    // that is not in the list is refused rather than merged with nothing.
    let source = yev::Source::new("other.yev", "fn f() -> Int64 {\n    return 1;\n}\n");
    let program =
        yev::parser::parse(yev::lexer::tokenize(&source).expect("tokens")).expect("a program");
    let modules = [yev::modules::ModuleSource {
        name: "other".to_string(),
        program,
    }];
    let ordered: Vec<&yev::modules::ModuleSource> = modules.iter().collect();
    let diagnostic = yev::modules::merge(&ordered, "main").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2041");
}

#[test]
fn an_error_in_the_last_module_names_that_module_and_not_the_first() {
    // The module that sorts last is the one with the error, so a rendered path that took
    // the first file's name would be caught here.
    let directory = project_directory(
        "yev-project-error-last",
        &[
            ("main.yev", "print(1);\n"),
            ("a.yev", "pub fn fine() -> Int64 {\n    return 1;\n}\n"),
            ("zone/Zed.yev", "pub fn broken( -> Int64 {\n"),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    let source = failure.source.expect("the text the error is in");
    let rendered = failure.diagnostic.render(&source);
    assert!(rendered.contains("zone/Zed.yev:1:"), "rendered: {rendered}");
    assert!(!rendered.contains("main.yev"), "rendered: {rendered}");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_statement_in_another_module_points_at_that_statement() {
    let directory = project_directory(
        "yev-project-statement-span",
        &[
            ("main.yev", "print(1);\n"),
            (
                "zone/Zed.yev",
                "fn f() -> Int64 {\n    return 1;\n}\nprint(2);\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = project.program().expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2040");
    let rendered = diagnostic.render(&project.source);
    assert!(
        rendered.contains("zone/Zed.yev:4:1"),
        "rendered: {rendered}"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn an_unterminated_module_is_reported_against_itself() {
    let directory = project_directory(
        "yev-project-unterminated",
        &[
            ("main.yev", "print(1);\n"),
            (
                "zone/Zed.yev",
                "pub fn broken() -> Int64 {\n    return 1;\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    let source = failure.source.expect("the text the error is in");
    let rendered = failure.diagnostic.render(&source);
    assert!(rendered.contains("zone/Zed.yev:"), "rendered: {rendered}");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_panic_frame_names_the_file_of_the_call() {
    let directory = project_directory(
        "yev-project-panic-frame",
        &[
            ("main.yev", "import zone.Zed;\nprint(Zed.outer(1));\n"),
            (
                "zone/Zed.yev",
                "pub fn inner(n: Int64) -> Int64 {\n    panic(\"stop\");\n}\npub fn outer(n: Int64) -> Int64 {\n    return inner(n);\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    let diagnostic = yev::execute(&compiled, &mut output).expect_err("the run stops");
    // The message carries the stack, and no header, so this is what a frame naming the file
    // has to show: the rendered report always names the file the diagnostic is in.
    assert!(
        diagnostic.message.contains("in ")
            && diagnostic.message.contains("main.yev")
            && diagnostic.message.contains("zone/Zed.yev"),
        "each frame names its own file: {}",
        diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_resolves_the_three_import_forms() {
    let directory = project_directory(
        "yev-project-imports",
        &[
            (
                "main.yev",
                "import domain.Util;\nimport domain.Util as U;\nimport domain.Util.{helper};\nprint(Util.helper(2));\nprint(U.helper(3));\nprint(helper(4));\n",
            ),
            (
                "domain/Util.yev",
                "pub fn helper(n: Int64) -> Int64 {\n    return n * 21;\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "42\n63\n84\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn two_modules_may_declare_one_name_and_each_call_its_own() {
    let directory = project_directory(
        "yev-project-namespaces",
        &[
            (
                "main.yev",
                "import domain.Util.{helper};\nfn local() -> Int64 {\n    return 1;\n}\nprint(local());\nprint(helper());\n",
            ),
            (
                "domain/Util.yev",
                "fn local() -> Int64 {\n    return 2;\n}\npub fn helper() -> Int64 {\n    return local();\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    // Each `local` is the one in its own module, which is what the namespace is for.
    assert_eq!(String::from_utf8(output).unwrap(), "1\n2\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_name_that_arrives_twice_is_refused_in_a_project() {
    let directory = project_directory(
        "yev-project-two-imports",
        &[
            (
                "main.yev",
                "import domain.Util.{helper};\nimport domain.Other.{helper};\nprint(helper());\n",
            ),
            (
                "domain/Util.yev",
                "pub fn helper() -> Int64 {\n    return 1;\n}\n",
            ),
            (
                "domain/Other.yev",
                "pub fn helper() -> Int64 {\n    return 2;\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3119");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_private_declaration_in_another_module_is_refused() {
    let directory = project_directory(
        "yev-project-private",
        &[
            ("main.yev", "import domain.Util;\nprint(Util.secret());\n"),
            (
                "domain/Util.yev",
                "fn secret() -> Int64 {\n    return 7;\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3122");
    assert!(
        failure.diagnostic.message.contains("`domain.Util`"),
        "message: {}",
        failure.diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_private_declaration_is_reachable_from_its_own_module() {
    let directory = project_directory(
        "yev-project-private-own",
        &[
            ("main.yev", "import domain.Util;\nprint(Util.public_one());\n"),
            (
                "domain/Util.yev",
                "fn secret() -> Int64 {\n    return 7;\n}\npub fn public_one() -> Int64 {\n    return secret();\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "7\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_sealed_trait_implemented_in_another_module_is_refused() {
    let directory = project_directory(
        "yev-project-sealed",
        &[
            (
                "main.yev",
                "import domain.Shapes.{Shape};\nstruct Square { side: Int64 }\nextension Square: Shape {\n    fn area(value: Square) -> Int64 { return value.side; }\n}\nprint(1);\n",
            ),
            (
                "domain/Shapes.yev",
                "pub sealed trait Shape {\n    fn area(value: Self) -> Int64;\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3123");
    assert!(
        failure.diagnostic.message.contains("`domain.Shapes`"),
        "message: {}",
        failure.diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_sealed_trait_implemented_where_it_is_declared_is_accepted() {
    let directory = project_directory(
        "yev-project-sealed-own",
        &[
            ("main.yev", "import domain.Shapes;\nprint(1);\n"),
            (
                "domain/Shapes.yev",
                "pub sealed trait Shape {\n    fn area(value: Self) -> Int64;\n}\nstruct Square { side: Int64 }\nextension Square: Shape {\n    fn area(value: Square) -> Int64 { return value.side; }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "1\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn an_enum_in_a_project_declares_and_matches_its_cases() {
    let directory = project_directory(
        "yev-project-enum",
        &[(
            "main.yev",
            "enum Color { Red, Blue }\nfn code(c: Color) -> Int64 {\n    match c {\n        when Red { return 1; }\n        when Blue { return 2; }\n    }\n}\nprint(code(Red));\nprint(code(Blue));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "1\n2\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn an_enum_in_a_module_declares_and_matches_its_cases() {
    let directory = project_directory(
        "yev-project-enum-module",
        &[
            ("main.yev", "import domain.Colours.{Colour, code, Red};\nprint(code(Red));\n"),
            (
                "domain/Colours.yev",
                "pub enum Colour { Red, Blue }\npub fn code(c: Colour) -> Int64 {\n    match c {\n        when Red { return 1; }\n        when Blue { return 2; }\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "1\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_qualified_name_reaches_a_generic_function_and_a_constructor() {
    let directory = project_directory(
        "yev-project-qualified-call",
        &[
            ("main.yev", "import domain.Util;\nprint(Util.id(3));\nprint(Util.Wrap(4).n);\n"),
            (
                "domain/Util.yev",
                "pub struct Wrap { n: Int64 }\npub fn id<T>(value: T) -> T {\n    return value;\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "3\n4\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_top_level_let_hides_an_import() {
    let directory = project_directory(
        "yev-project-top-level-shadow",
        &[
            (
                "main.yev",
                "import domain.Util.{X};\nlet X = 5;\nprint(X);\n",
            ),
            (
                "domain/Util.yev",
                "pub fn X() -> Int64 {\n    return 1;\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "5\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_private_enums_case_is_not_reachable_from_another_module() {
    let directory = project_directory(
        "yev-project-private-case",
        &[
            ("main.yev", "let c = Red;\nprint(1);\n"),
            ("domain/Colours.yev", "enum Colour { Red, Blue }\n"),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = yev::compile_project(&project).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3005");
    assert!(
        diagnostic.message.contains("`Red`"),
        "message: {}",
        diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_private_name_taken_by_a_selective_import_is_refused() {
    let directory = project_directory(
        "yev-project-private-selective",
        &[
            ("main.yev", "import domain.Util.{secret};\nprint(1);\n"),
            (
                "domain/Util.yev",
                "fn secret() -> Int64 {\n    return 7;\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3122");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn two_modules_may_each_declare_a_case_with_one_name() {
    let directory = project_directory(
        "yev-project-two-cases",
        &[
            (
                "main.yev",
                "import domain.One.{One, one, Red};\nimport domain.Two.{Two, two, Green};\nprint(one(Red));\nprint(two(Green));\n",
            ),
            (
                "domain/One.yev",
                "pub enum One { Red, Blue }\npub fn one(c: One) -> Int64 {\n    match c {\n        when Red { return 1; }\n        when Blue { return 2; }\n    }\n}\n",
            ),
            (
                "domain/Two.yev",
                "pub enum Two { Red, Green }\npub fn two(c: Two) -> Int64 {\n    match c {\n        when Red { return 3; }\n        when Green { return 4; }\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "1\n4\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_case_imported_from_another_module_is_a_pattern_and_not_a_binding() {
    // The enum is declared in one module, matched in a third, and both the enum and its
    // cases arrive by a selective import: a name that is a case has to be a case in a
    // pattern, or every arm matches everything.
    let directory = project_directory(
        "yev-project-imported-case",
        &[
            (
                "main.yev",
                "import domain.Color.{Color, Red, Blue};\nimport domain.Use.{f};\nprint(f(Blue));\nprint(f(Red));\n",
            ),
            ("domain/Color.yev", "pub enum Color { Red, Blue }\n"),
            (
                "domain/Use.yev",
                "import domain.Color.{Color, Red, Blue};\npub fn f(c: Color) -> Int64 {\n    match c {\n        when Red { return 1; }\n        when Blue { return 2; }\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "2\n1\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_private_extension_is_not_reachable_from_another_module() {
    let directory = project_directory(
        "yev-project-private-extension",
        &[
            ("main.yev", "let n = 3;\nprint(n.twice());\n"),
            (
                "domain/Util.yev",
                "extension Int64 {\n    fn twice(value: Int64) -> Int64 {\n        return value * 2;\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = yev::compile_project(&project).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3126");
    assert!(
        diagnostic.message.contains("`domain.Util`"),
        "message: {}",
        diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_pub_extension_is_reachable_from_another_module() {
    let directory = project_directory(
        "yev-project-pub-extension",
        &[
            ("main.yev", "let n = 3;\nprint(n.twice());\n"),
            (
                "domain/Util.yev",
                "pub extension Int64 {\n    fn twice(value: Int64) -> Int64 {\n        return value * 2;\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "6\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_public_function_may_not_name_a_private_type() {
    let directory = project_directory(
        "yev-project-private-signature",
        &[
            ("main.yev", "import domain.Util.{make};\nprint(1);\n"),
            (
                "domain/Util.yev",
                "struct Wrap { n: Int64 }\npub fn make() -> Wrap {\n    return Wrap(1);\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3127");
    assert!(
        failure.diagnostic.message.contains("`Wrap`"),
        "message: {}",
        failure.diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_public_function_may_name_a_public_type() {
    let directory = project_directory(
        "yev-project-public-signature",
        &[
            (
                "main.yev",
                "import domain.Util.{make, Wrap};\nprint(make().n);\n",
            ),
            (
                "domain/Util.yev",
                "pub struct Wrap { n: Int64 }\npub fn make() -> Wrap {\n    return Wrap(1);\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "1\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_a_standard_library_module() {
    let directory = project_directory(
        "yev-project-library",
        &[(
            "main.yev",
            "import yev.collections.{sum, count, contains, first};\nprint(sum([1, 2, 3]));\nprint(count([1, 2, 3]));\nprint(contains([4, 5], 5));\nprint(first([7, 8]) ?? 0);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "6\n3\ntrue\n7\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_standard_library_module_is_read_as_a_module_of_the_build() {
    // The library is one more module in the merged source, named as the build carries it
    // rather than by a path on disk, so a diagnostic in it points at it.
    let directory = project_directory(
        "yev-project-library-name",
        &[(
            "main.yev",
            "import yev.collections.{sum};\nprint(sum([1, 2]));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let names: Vec<&str> = project
        .source
        .regions()
        .iter()
        .map(|region| region.name.as_str())
        .collect();
    assert!(names.contains(&"<yev.collections>"), "regions: {names:?}");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_public_function_may_not_name_a_private_trait_in_a_bound() {
    let directory = project_directory(
        "yev-project-private-bound",
        &[
            ("main.yev", "import domain.Util.{show};\nprint(show(1));\n"),
            (
                "domain/Util.yev",
                "trait Show {\n    fn text(value: Self) -> String;\n}\npub fn show<T>(value: T) -> Int64 where T: Show {\n    return 1;\n}\n",
            ),
        ],
    );
    let failure = read_project(&directory).expect_err("a refusal");
    assert_eq!(failure.diagnostic.code, "YEV3127");
    assert!(
        failure.diagnostic.message.contains("`Show`"),
        "message: {}",
        failure.diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn an_entrys_own_private_extension_is_reachable_where_it_is_declared() {
    let directory = project_directory(
        "yev-project-entry-extension",
        &[(
            "main.yev",
            "extension Int64 {\n    fn twice(value: Int64) -> Int64 {\n        return value * 2;\n    }\n}\nlet n = 3;\nprint(n.twice());\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "6\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_the_text_library() {
    let directory = project_directory(
        "yev-project-library-text",
        &[(
            "main.yev",
            "import yev.text.{length, contains, startsWith, endsWith, trim, split, join, replace};\nprint(length(\"yev\"));\nprint(contains(\"yevlang\", \"vla\"));\nprint(contains(\"yevlang\", \"xyz\"));\nprint(contains(\"yev\", \"\"));\nprint(startsWith(\"yevlang\", \"yev\"));\nprint(endsWith(\"yevlang\", \"lang\"));\nprint(trim(\"  yev\\n\\t\"));\nprint(length(trim(\" é \")));\nlet parts = split(\"a,b,c\", \",\");\nprint(len(parts));\nprint(parts[0]);\nprint(parts[2]);\nprint(join(parts, \"-\"));\nlet whole = split(\"abc\", \"\");\nprint(len(whole));\nprint(whole[0]);\nlet absent = split(\"abc\", \"z\");\nprint(len(absent));\nprint(join([], \",\"));\nprint(join([\"only\"], \",\"));\nlet wide = split(\"aébéc\", \"é\");\nprint(len(wide));\nprint(wide[1]);\nprint(replace(\"a-b-c\", \"-\", \"+\"));\nprint(replace(\"aébéc\", \"é\", \"e\"));\nprint(replace(\"abc\", \"z\", \"y\"));\nprint(replace(\"abc\", \"\", \"x\"));\nprint(length(replace(\"éé\", \"é\", \"ee\")));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "3\ntrue\nfalse\ntrue\ntrue\ntrue\nyev\n2\n3\na\nc\na-b-c\n1\nabc\n1\n\nonly\n3\nb\na+b+c\naebec\nabc\nabc\n4\n"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_projects_own_module_wins_over_a_library_module_of_that_name() {
    // §20.18: the library fills a name the project lacks. A project that holds
    // `yev.math` itself means its own, and the library still fills `yev.text`.
    let directory = project_directory(
        "yev-project-own-library-name",
        &[
            (
                "main.yev",
                "import yev.math.{absInt, onlyHere};\nimport yev.text.{length};\nprint(absInt(-4));\nprint(onlyHere());\nprint(length(\"yev\"));\n",
            ),
            (
                "yev/math.yev",
                "pub fn absInt(value: Int64) -> Int64 {\n    return 99;\n}\n\npub fn onlyHere() -> Int64 {\n    return 7;\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "99\n7\n3\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn the_text_library_reads_text_that_is_not_ascii() {
    // A character that is more than one byte begins at one byte and continues at the next,
    // so a search that cut the text at every position would be refused here. These answer
    // the same thing a character search would, and none of them fails.
    let directory = project_directory(
        "yev-project-library-text-wide",
        &[(
            "main.yev",
            "import yev.text.{length, contains, startsWith, endsWith, trim};\nprint(contains(\"aéb\", \"b\"));\nprint(contains(\"aéb\", \"c\"));\nprint(contains(\"aéb\", \"éb\"));\nprint(startsWith(\"éa\", \"é\"));\nprint(startsWith(\"éa\", \"a\"));\nprint(endsWith(\"aé\", \"é\"));\nprint(endsWith(\"aé\", \"a\"));\nprint(trim(\" é \"));\nprint(length(trim(\" é \")));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "true\nfalse\ntrue\ntrue\nfalse\ntrue\nfalse\né\n2\n"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

/// A standard library of two modules where one imports the other, handed to
/// `read_project_with` so the rule part 20 §20.18 states for a library module's own import
/// is exercised rather than promised.
fn a_library_of_two_modules(name: &str) -> Option<&'static str> {
    match name {
        "yev.base" => Some("pub fn base() -> Int64 {\n    return 1;\n}\n"),
        "yev.uses" => {
            Some("import yev.base.{base};\npub fn uses() -> Int64 {\n    return base() + 1;\n}\n")
        }
        _ => None,
    }
}

#[test]
fn a_library_module_imports_another_library_module() {
    let directory = project_directory(
        "yev-project-library-imports",
        &[("main.yev", "import yev.uses.{uses};\nprint(uses());\n")],
    );
    let project = read_project_with(&directory, &a_library_of_two_modules).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "2\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_projects_module_answers_for_a_library_modules_import() {
    // One name means one thing: a project that holds `yev.base` replaces it for every
    // reader, the library's own modules included (§20.18).
    let directory = project_directory(
        "yev-project-library-import-shadowed",
        &[
            ("main.yev", "import yev.uses.{uses};\nprint(uses());\n"),
            (
                "yev/base.yev",
                "pub fn base() -> Int64 {\n    return 10;\n}\n",
            ),
        ],
    );
    let project = read_project_with(&directory, &a_library_of_two_modules).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "11\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_projects_core_module_answers_for_the_collections_import() {
    // `yev.collections` imports `yev.core` for `Eq` and `Ord`, so a project that holds
    // `yev.core` replaces it for the library too: the library is written against what the
    // project declares. The `eq` below is deliberately not the library's — it answers `true`
    // for `other` one more than `value` — so `contains([1, 2], 3)` answering `true` is
    // something only the project's trait can produce, and the rule is guarded rather than
    // restated. A project's core that left `Ord` out would be refused where the library asks
    // for it.
    let directory = project_directory(
        "yev-project-library-core-shadowed",
        &[
            (
                "main.yev",
                "import yev.core.{identity};\nimport yev.collections.{contains};\nprint(identity(5));\nprint(contains([1, 2], 2));\nprint(contains([1, 2], 3));\nprint(contains([1, 2], 9));\n",
            ),
            (
                "yev/core.yev",
                "pub fn identity<T>(value: T) -> T {\n    return value;\n}\n\npub trait Eq {\n    fn eq(value: Self, other: Self) -> Bool;\n}\n\npub trait Ord {\n    fn less(value: Self, other: Self) -> Bool;\n}\n\npub extension Int64: Eq {\n    fn eq(value: Int64, other: Int64) -> Bool {\n        return value + 1 == other;\n    }\n}\n\npub extension Int64: Ord {\n    fn less(value: Int64, other: Int64) -> Bool {\n        return value < other;\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "5\ntrue\ntrue\nfalse\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_list_of_text_is_not_sorted() {
    // Text has equality and no ordering (part 07 §7.9), so `sorted` asks for `Ord` and text
    // does not answer. The refusal names what the reader wrote, never a module's own name.
    let directory = project_directory(
        "yev-project-library-sorted-text",
        &[(
            "main.yev",
            "import yev.collections.{sorted};\nlet words: List<String> = [\"b\", \"a\"];\nprint(sorted(words)[0]);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = yev::compile_project(&project).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3080");
    assert!(
        diagnostic
            .message
            .contains("`String` does not satisfy `Ord`, and `sorted` needs it for `T`"),
        "message: {}",
        diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_projects_own_type_answers_eq() {
    // The library cannot write an extension for a type it has not seen, so a program's own
    // `struct` answers `Eq` itself, and `contains` then compares through it.
    let directory = project_directory(
        "yev-project-library-eq-struct",
        &[(
            "main.yev",
            "import yev.core.{Eq};\nimport yev.collections.{contains};\nstruct Point {\n    x: Int64,\n    y: Int64,\n}\nextension Point: Eq {\n    fn eq(value: Point, other: Point) -> Bool {\n        return value.x == other.x && value.y == other.y;\n    }\n}\nlet points: List<Point> = [Point(x: 1, y: 2), Point(x: 3, y: 4)];\nprint(contains(points, Point(x: 3, y: 4)));\nprint(contains(points, Point(x: 9, y: 9)));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "true\nfalse\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_folds_a_list_with_its_own_first_value() {
    // `reduce` answers a `?T`, and this build reads one with `??` rather than a `match`.
    let directory = project_directory(
        "yev-project-library-reduce",
        &[(
            "main.yev",
            "import yev.collections.{reduce};\nfn add(total: Int64, value: Int64) -> Int64 {\n    return total + value;\n}\nlet numbers: List<Int64> = [1, 2, 3];\nprint(reduce(numbers, add) ?? 0);\nlet empty: List<Int64> = [];\nprint(reduce(empty, add) ?? 0);\nprint(reduce(empty, add) ?? 99);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "6\n0\n99\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn the_narrow_floats_are_compared_and_ordered() {
    // `Float16` and `Float32` are types with a width and the language gives them `==` and `<`,
    // so `Eq` and `Ord` answer for them as they do for `Float64`.
    let directory = project_directory(
        "yev-project-library-narrow-floats",
        &[(
            "main.yev",
            "import yev.collections.{contains, sorted};\nlet narrow: List<Float32> = [1.0];\nlet one: Float32 = 1.0;\nprint(contains(narrow, one));\nlet half: List<Float16> = [2.0, 1.0];\nlet ordered = sorted(half);\nprint(ordered[0]);\nprint(ordered[1]);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "true\n1\n2\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_message_names_another_modules_type_the_way_a_reader_writes_it() {
    // The merged program names the type `domain::Point`, and no program writes that: a message
    // says `domain.Point`, which is how the language qualifies a name (part 05 §5.4).
    let directory = project_directory(
        "yev-project-message-written-name",
        &[
            (
                "main.yev",
                "import domain.{Point, read};\nmatch read() {\n    when ok(value) { print(value); }\n    when err(reason) { print(\"bad\"); }\n}\n",
            ),
            (
                "domain.yev",
                "pub struct Point {\n    x: Int64,\n}\n\npub fn read() -> Result<Int64, Point> {\n    return ok(1);\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let diagnostic = yev::compile_project(&project).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3037");
    assert!(
        diagnostic.message.contains("`Result<Int64, domain.Point>`"),
        "message: {}",
        diagnostic.message
    );
    assert!(
        !diagnostic.message.contains("::"),
        "the message keeps a name no program writes: {}",
        diagnostic.message
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_method_of_a_type_in_another_module_is_called() {
    // A method call records the type it is on as the interpreter registers it, and a type of
    // another module is `domain::Point` there: the call and the registration have to be the
    // same string, which they were not when the display name and the key were separated.
    let directory = project_directory(
        "yev-project-method-other-module",
        &[
            (
                "main.yev",
                "import domain.{Point};\nimport yev.core.{Eq};\nlet point = Point(x: 3);\nprint(point.twice());\nprint(point.eq(Point(x: 3)));\nprint(point.eq(Point(x: 4)));\n",
            ),
            (
                "domain.yev",
                "import yev.core.{Eq};\n\npub struct Point {\n    x: Int64,\n}\n\npub extension Point {\n    fn twice(value: Point) -> Int64 {\n        return value.x * 2;\n    }\n}\n\npub extension Point: Eq {\n    fn eq(value: Point, other: Point) -> Bool {\n        return value.x == other.x;\n    }\n}\n",
            ),
        ],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "6\ntrue\nfalse\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_cancels_a_task_before_it_starts() {
    let directory = project_directory(
        "yev-project-cancel",
        &[(
            "main.yev",
            "fn work() -> Unit {\n    print(\"work\");\n}\nlet queued = spawn(work);\nprint(\"main\");\ncancel(queued);\nprint(\"after\");\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "main\nafter\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_a_tasks_result() {
    // A task body answers a value, and `join` answers it (part 13 §13.4.3).
    let directory = project_directory(
        "yev-project-task-result",
        &[(
            "main.yev",
            "let first = spawn(fn () -> Int64 { return 20; });\nlet answer = join(first);\nprint(answer + 1);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "21\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_awaits_a_task_and_the_queue_carries_on() {
    // A task body suspends at its own `await` and the queue runs the task it waits for
    // (part 13 §13.4).
    let directory = project_directory(
        "yev-project-await",
        &[(
            "main.yev",
            "fn other() -> Unit {\n    print(\"other\");\n}\nfn waiter() -> Unit {\n    print(\"waiter start\");\n    await(handle);\n    print(\"waiter done\");\n}\nlet second = spawn(waiter);\nlet handle = spawn(other);\njoin(second);\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "waiter start\nother\nwaiter done\n"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_cancels_a_group_and_drains_it() {
    // The phase's third acceptance item: a cancelled group, drained by `join_group`, leaves
    // no live member (part 13 §13.4.7). The assertion inside the program is the check, so a
    // count that did not reach zero fails the project rather than passing silently.
    let directory = project_directory(
        "yev-project-group-cancel",
        &[(
            "main.yev",
            "fn worker() -> Unit {\n    print(\"worker\");\n}\nlet g = group();\nlet first = spawn_in(g, worker);\ncancel_group(g);\njoin_group(g);\nassert(group_live(g) == 0, \"a cancelled group leaves no live member\");\nprint(\"done\");\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "done\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_the_core_library() {
    // `identity` answers any type, and `Eq` is what a generic function asks a type for, so a
    // project can write one over any type the build answers for.
    let directory = project_directory(
        "yev-project-library-core",
        &[(
            "main.yev",
            "import yev.core.{Eq, identity};\nfn same<T>(left: T, right: T) -> Bool where T: Eq {\n    return left.eq(right);\n}\nprint(identity(7));\nprint(identity(\"yev\"));\nprint(same(2, 2));\nprint(same(2, 3));\nprint(same(\"a\", \"a\"));\nprint(same(\"a\", \"b\"));\nprint(same(true, true));\nprint(same(1.5, 1.5));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "7\nyev\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\n"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_the_collection_functions() {
    let directory = project_directory(
        "yev-project-library-collections",
        &[(
            "main.yev",
            "import yev.collections.{map, filter, any, all, fold, contains, distinct, sorted, flatMap, zip, chunked};\nfn twice(value: Int64) -> Int64 {\n    return value * 2;\n}\nfn isEven(value: Int64) -> Bool {\n    return value % 2 == 0;\n}\nfn add(total: Int64, value: Int64) -> Int64 {\n    return total + value;\n}\nfn shout(text: String) -> String {\n    return text + \"!\";\n}\nfn repeat(value: Int64) -> List<Int64> {\n    return [value, value * 10];\n}\nlet numbers: List<Int64> = [1, 2, 3, 4];\nlet doubled = map(numbers, twice);\nprint(doubled[0]);\nprint(doubled[3]);\nprint(len(doubled));\nlet evens = filter(numbers, isEven);\nprint(len(evens));\nprint(evens[1]);\nprint(any(numbers, isEven));\nprint(all(numbers, isEven));\nprint(fold(numbers, 0, add));\nlet words: List<String> = [\"yev\", \"lang\"];\nlet shouted = map(words, shout);\nprint(shouted[1]);\nprint(len(map(words, shout)));\nprint(contains(words, \"lang\"));\nprint(contains(words, \"z\"));\nlet repeated: List<Int64> = [1, 2, 1, 3, 2];\nlet unique = distinct(repeated);\nprint(len(unique));\nprint(unique[2]);\nlet ordered = sorted(repeated);\nprint(ordered[0]);\nprint(ordered[1]);\nprint(ordered[4]);\nlet spread = flatMap([1, 2], repeat);\nprint(len(spread));\nprint(spread[3]);\nlet pairs = zip([1, 2, 3], [\"a\", \"b\"]);\nprint(len(pairs));\nlet first = pairs[0];\nprint(first.0);\nprint(first.1);\nlet groups = chunked([1, 2, 3, 4, 5], 2);\nprint(len(groups));\nlet last = groups[2];\nprint(len(last));\nprint(last[0]);\nprint(len(chunked([1, 2], 0)));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(
        String::from_utf8(output).unwrap(),
        "2\n8\n4\n2\n4\ntrue\nfalse\n10\nlang!\n2\ntrue\nfalse\n3\n3\n1\n1\n3\n4\n20\n2\n1\na\n3\n1\n5\n0\n"
    );
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

#[test]
fn a_project_reads_the_math_library() {
    let directory = project_directory(
        "yev-project-library-math",
        &[(
            "main.yev",
            "import yev.math.{absInt, absFloat, minInt, maxInt, clampInt, signInt};\nprint(absInt(-4));\nprint(absFloat(-2.5));\nprint(minInt(3, 5));\nprint(maxInt(3, 5));\nprint(clampInt(9, 1, 7));\nprint(signInt(-3));\n",
        )],
    );
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "4\n2.5\n3\n5\n7\n-1\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}

/// A type that derives `Eq` in a module is reachable from that module: the generated method
/// carries the module the linker gave it, so a private extension is as reachable as the type it
/// extends (part 14 §14.4, part 05 §5.6).
#[test]
fn a_derived_comparison_is_reachable_in_the_module_that_declares_it() {
    let directory = std::env::temp_dir().join("yev-project-derive");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("src")).expect("a directory");
    std::fs::write(
        directory.join("yev.toml"),
        "name = \"demo\"\nentry = \"src/main.yev\"\n",
    )
    .expect("a manifest");
    std::fs::write(
        directory.join("src/main.yev"),
        "@derive(Eq)\nstruct Here {\n    x: Int64,\n}\n\nprint(Here(1).equal(Here(1)));\nprint(Here(1).equal(Here(2)));\n",
    )
    .expect("a file");
    let project = read_project(&directory).expect("a project");
    let compiled = yev::compile_project(&project).expect("the project compiles");
    let mut output = Vec::new();
    yev::execute(&compiled, &mut output).expect("the project runs");
    assert_eq!(String::from_utf8(output).unwrap(), "true\nfalse\n");
    std::fs::remove_dir_all(&directory).expect("cleanup");
}
