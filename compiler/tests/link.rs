//! What each module's names mean once a project is linked (part 05 §5.6).

use yev::lexer::tokenize;
use yev::link::analyse;
use yev::modules::ModuleSource;
use yev::parser::parse;
use yev::Source;

fn module(name: &str, text: &str) -> ModuleSource {
    let source = Source::new(format!("{name}.yev"), text);
    let program = parse(tokenize(&source).expect("the module lexes")).expect("the module parses");
    ModuleSource {
        name: name.to_string(),
        program,
    }
}

#[test]
fn a_module_that_is_not_the_entry_has_a_namespace_of_its_own() {
    let modules = vec![
        module(
            "main",
            "import domain.User;\nimport domain.Point.{Point, describe};\nprint(1);\n",
        ),
        module("domain.User", "pub fn describe() -> Int64 { return 1; }\n"),
        module(
            "domain.Point",
            "pub struct Point { x: Int64 }\npub fn describe() -> Int64 { return 2; }\n",
        ),
    ];
    let link = analyse(&modules, "main").expect("a link");
    let main = link.env("main").expect("the entry's environment");
    assert_eq!(main.prefix, "");
    assert_eq!(main.qualifier("User"), Some("domain.User::"));
    // A selective import brings the names and not the qualifier, so `Point` is not a
    // module name here even though the module is called `domain.Point`.
    assert_eq!(main.qualifier("Point"), None);
    assert_eq!(main.resolve("Point"), Some("domain.Point::Point"));
    assert_eq!(main.resolve("describe"), Some("domain.Point::describe"));
    // The entry module keeps the names it wrote; the others are namespaced.
    assert_eq!(
        link.env("domain.User").expect("an env").resolve("describe"),
        Some("domain.User::describe")
    );
    // Two modules may declare one name, which is the point of the namespace.
    assert!(link.decls.contains_key("domain.User::describe"));
    assert!(link.decls.contains_key("domain.Point::describe"));
}

#[test]
fn a_name_that_arrives_twice_is_refused() {
    let modules = vec![
        module(
            "main",
            "import domain.User.{describe};\nimport domain.Point.{describe};\nprint(1);\n",
        ),
        module("domain.User", "pub fn describe() -> Int64 { return 1; }\n"),
        module("domain.Point", "pub fn describe() -> Int64 { return 2; }\n"),
    ];
    let diagnostic = analyse(&modules, "main").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3119");
    assert!(diagnostic.message.contains("`describe`"));
}

#[test]
fn a_name_a_module_does_not_declare_is_refused() {
    let modules = vec![
        module("main", "import domain.User.{missing};\nprint(1);\n"),
        module("domain.User", "pub fn describe() -> Int64 { return 1; }\n"),
    ];
    let diagnostic = analyse(&modules, "main").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3118");
    assert!(diagnostic.message.contains("`missing`"));
}

#[test]
fn an_imported_name_the_module_also_declares_points_at_the_import() {
    let text =
        "import domain.User.{describe};\nfn describe() -> Int64 {\n    return 1;\n}\nprint(1);\n";
    let modules = vec![
        module("main", text),
        module("domain.User", "pub fn describe() -> Int64 { return 2; }\n"),
    ];
    let diagnostic = analyse(&modules, "main").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV3121");
    let expected = text.find("import domain.User").expect("the line");
    assert_eq!(diagnostic.span.start, expected);
}
