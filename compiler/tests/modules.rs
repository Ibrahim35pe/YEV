//! The order modules are built in, and the cycles that are refused (part 05 §5.6).
//!
//! The order is decided by the names, not by the order the files were read in: the same
//! set of modules gets the same order from a different layout on disk, which is what
//! YEV-FILE-06 asks of a build.

use yev::lexer::tokenize;
use yev::modules::{order, ModuleSource};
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

fn names(order: &[&ModuleSource]) -> Vec<String> {
    order.iter().map(|module| module.name.clone()).collect()
}

#[test]
fn a_module_is_built_after_the_modules_it_imports() {
    let main = module("main", "import domain.User;\nprint(User.describe());\n");
    let user = module(
        "domain.User",
        "import domain.Point;\npub fn describe() -> Int64 { return 1; }\n",
    );
    let point = module("domain.Point", "pub struct Point { x: Int64 }\n");
    let modules = vec![main, user, point];
    let ordered = order(&modules).expect("an order");
    assert_eq!(
        names(&ordered),
        vec![
            "domain.Point".to_string(),
            "domain.User".to_string(),
            "main".to_string()
        ]
    );
}

#[test]
fn the_order_does_not_depend_on_the_order_the_files_were_given() {
    let a = || module("a", "import b;\nprint(1);\n");
    let b = || module("b", "import c;\npub fn f() -> Int64 { return 1; }\n");
    let c = || module("c", "pub fn g() -> Int64 { return 2; }\n");
    let forward = vec![a(), b(), c()];
    let backward = vec![c(), b(), a()];
    let first = order(&forward).expect("an order");
    let second = order(&backward).expect("an order");
    assert_eq!(names(&first), names(&second));
    assert_eq!(
        names(&first),
        vec!["c".to_string(), "b".to_string(), "a".to_string()]
    );
}

#[test]
fn the_three_import_forms_name_what_they_bring() {
    let parsed = module(
        "main",
        "import domain.User;\nimport domain.Point.{Point, describe};\nimport other.Util as U;\nprint(1);\n",
    );
    let imports: Vec<_> = parsed.program.imports().collect();
    assert_eq!(imports.len(), 3);
    assert_eq!(imports[0].module, "domain.User");
    assert!(imports[0].names.is_empty());
    assert_eq!(imports[0].alias, None);
    assert_eq!(imports[1].module, "domain.Point");
    assert_eq!(
        imports[1].names,
        vec!["Point".to_string(), "describe".to_string()]
    );
    assert_eq!(imports[2].module, "other.Util");
    assert_eq!(imports[2].alias, Some("U".to_string()));
}

#[test]
fn a_module_that_imports_itself_is_a_cycle() {
    let modules = vec![module("main", "import main;\nprint(1);\n")];
    let diagnostic = order(&modules).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2034");
    assert!(
        diagnostic.message.contains("`main` imports `main`"),
        "message: {}",
        diagnostic.message
    );
}

#[test]
fn a_cycle_is_refused_with_the_chain_named() {
    let a = module("a", "import b;\nprint(1);\n");
    let b = module("b", "import c;\nprint(2);\n");
    let c = module("c", "import a;\nprint(3);\n");
    let modules = vec![a, b, c];
    let diagnostic = order(&modules).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2034");
    assert!(
        diagnostic
            .message
            .contains("`a` imports `b` imports `c` imports `a`"),
        "message: {}",
        diagnostic.message
    );
}

#[test]
fn an_import_of_a_module_the_project_does_not_hold_is_refused() {
    let modules = vec![module("main", "import yev.net.Http;\nprint(1);\n")];
    let diagnostic = order(&modules).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2033");
    assert!(
        diagnostic.message.contains("`yev.net.Http`"),
        "message: {}",
        diagnostic.message
    );
    assert!(diagnostic.message.contains("`main`"));
}

#[test]
fn a_cycle_points_at_the_import_that_closed_it() {
    // The chain is `a` -> `b` -> `a`, so the import that closed it is `b`'s `import a`,
    // and the caret belongs there rather than on a first import that has nothing to do
    // with the cycle.
    let text = "// b\nimport a;\nprint(2);\n";
    let modules = vec![
        module("a", "import c;\nimport b;\nprint(1);\n"),
        module("b", text),
        module("c", "print(3);\n"),
    ];
    let diagnostic = order(&modules).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2034");
    let expected = text.find("import a;").expect("the line");
    assert_eq!(
        diagnostic.span.start, expected,
        "the caret lands on the import that closed the cycle"
    );
}

#[test]
fn two_sources_with_one_name_are_refused() {
    let modules = vec![module("a", "print(1);\n"), module("a", "print(2);\n")];
    let diagnostic = order(&modules).expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2037");
    assert!(
        diagnostic.message.contains("`a`"),
        "message: {}",
        diagnostic.message
    );
}
