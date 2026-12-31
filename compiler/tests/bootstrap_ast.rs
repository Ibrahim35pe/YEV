//! The parser's answer in a written form, over the whole corpus (`docs/bootstrap/ast.md`).
//!
//! The bootstrap's third item is a parser written in YEV, and it will be held to Stage 0's parser the
//! way the lexer is held to Stage 0's tokens: both sides write the same lines and a test compares them
//! one line at a time. This is the test of Stage 0's side of that comparison, and it holds two things
//! the form has to be worth comparing against: the spelling of a small program, pinned exactly, and
//! the structure of every case in the corpus, where a node's span has to sit inside the span of the
//! node that carries it.

#[path = "common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The cases in `tests/conformance/cases`, pinned: a case that appears or disappears without this
/// number moving is a change to what the comparison is held to, and it says so here.
const CASES: usize = 550;

/// The cases the parser refuses, pinned for the same reason as the lexer's refusals: those are the
/// ones the YEV parser has to refuse with the same code rather than answer a tree for. Thirty-nine,
/// and the split is worth naming: the twenty-three `docs/bootstrap/tokens.md` counts are refused
/// before the parser sees them, and sixteen more lex and are refused by the parser itself.
const REFUSED_BY_THE_PARSER: usize = 39;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// What one case answered: its lines when it parsed, or the code it was refused with.
enum Answer {
    Form(Vec<String>),
    Refused(String),
}

fn form(path: &Path) -> Answer {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("ast")
        .arg(path)
        .output()
        .expect("the compiler runs");
    if output.status.success() {
        return Answer::Form(
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_string)
                .collect(),
        );
    }
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let first = stderr.lines().next().unwrap_or_default().to_string();
    Answer::Refused(first)
}

/// A line's depth, its span, and the rest of it.
fn parsed(line: &str) -> Option<(usize, usize, usize, &str)> {
    let depth = line.len() - line.trim_start_matches(' ').len();
    if depth % 2 != 0 {
        return None;
    }
    let (rest, span) = line.rsplit_once(' ')?;
    let (start, end) = span.split_once("..")?;
    Some((
        depth / 2,
        start.parse().ok()?,
        end.parse().ok()?,
        rest.trim_start(),
    ))
}

#[test]
fn the_spelling_of_a_small_program_is_pinned() {
    let directory = std::env::temp_dir().join(format!("yev-ast-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a scratch directory");
    let path = directory.join("small.yev");
    std::fs::write(
        &path,
        "fn add(a: Int64, b: Int64) -> Int64 {\n    let total = a + b;\n    return total;\n}\n\nprint(add(2, 3));\n",
    )
    .expect("the case is written");
    let Answer::Form(lines) = form(&path) else {
        panic!("the form was refused");
    };
    let expected = [
        "Item::Fn name 616464 public false async false 0..80",
        "  Param name 61 type 496e743634 7..8",
        "  Param name 62 type 496e743634 17..18",
        "  Result type 496e743634 30..35",
        "  Stmt::Let kind let name 746f74616c type none 42..60",
        "    Expr::Binary + 54..59",
        "      Expr::Var name 61 54..55",
        "      Expr::Var name 62 58..59",
        "  Stmt::Return 65..78",
        "    Expr::Var name 746f74616c 72..77",
        "Stmt::Expr 82..98",
        "  Expr::Call callee 7072696e74 82..98",
        "    Arg 88..97",
        "      Expr::Call callee 616464 88..97",
        "        Arg 92..93",
        "          Expr::Int 2 92..93",
        "        Arg 95..96",
        "          Expr::Int 3 95..96",
    ];
    assert_eq!(lines, expected, "the form changed its spelling");
}

/// Every case in the corpus, and every node of every tree: a node's span sits inside the span of the
/// node that carries it, and no line is at a depth the form cannot express. A printer that wrote a
/// child's span where its parent's belongs, or dropped a level of nesting, fails here on the line
/// that carries the difference rather than in a comparison against a parser that does not exist yet.
#[test]
fn every_node_sits_inside_the_node_that_carries_it() {
    let mut parsed_cases = 0usize;
    let mut refused_cases = 0usize;
    let mut failures: Vec<String> = Vec::new();
    for case in cases() {
        match form(&case) {
            Answer::Refused(code) => {
                refused_cases += 1;
                if !code.starts_with("error[YEV") {
                    failures.push(format!(
                        "{}: refused without a code: {code}",
                        case.display()
                    ));
                }
            }
            Answer::Form(lines) => {
                parsed_cases += 1;
                // The enclosing node at each depth, as (start, end).
                let mut open: Vec<(usize, usize)> = Vec::new();
                for line in &lines {
                    let Some((depth, start, end, _)) = parsed(line) else {
                        failures.push(format!("{}: unreadable line {line:?}", case.display()));
                        continue;
                    };
                    if start > end {
                        failures.push(format!("{}: backwards span {line:?}", case.display()));
                    }
                    if depth > open.len() {
                        failures.push(format!(
                            "{}: a node at depth {depth} with no parent: {line:?}",
                            case.display()
                        ));
                        continue;
                    }
                    if depth > 0 {
                        let (parent_start, parent_end) = open[depth - 1];
                        if start < parent_start || end > parent_end {
                            failures.push(format!(
                                "{}: {line:?} is outside its parent {parent_start}..{parent_end}",
                                case.display()
                            ));
                        }
                    }
                    open.truncate(depth);
                    open.push((start, end));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the form does not describe the trees it was given:\n{}",
        failures.join("\n")
    );
    assert_eq!(
        parsed_cases + refused_cases,
        CASES,
        "the corpus is not the size the form was measured over"
    );
    assert_eq!(
        refused_cases, REFUSED_BY_THE_PARSER,
        "the cases the parser refuses are not the ones the lexer's record names"
    );
}

/// Every `Method` line says what the method returns, and says it once.
///
/// A trait method's result is what a call through a value answers, and the form did not carry it
/// until this line existed: `fn items(value: Self) -> List<T>` reached the tree as a name and its
/// parameters, and a reader could not tell a method that returns `Unit` from one that returns a list.
/// A signature that states no result says `none`, so an absent line is a defect rather than a unit.
#[test]
fn every_method_line_says_what_it_returns() {
    let mut methods = 0usize;
    let mut with_one_result = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Answer::Form(lines) = form(&path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            if !trimmed.starts_with("Method ") {
                continue;
            }
            methods += 1;
            let depth = line.len() - trimmed.len();
            let mut results = 0usize;
            for next in lines.iter().skip(index + 1) {
                let inside = next.trim_start();
                let inner = next.len() - inside.len();
                if inner <= depth {
                    break;
                }
                if inner == depth + 2 && inside.starts_with("Result type ") {
                    results += 1;
                }
            }
            if results == 1 {
                with_one_result += 1;
            } else {
                defects.push(format!(
                    "{name}: `{trimmed}` carries {results} result lines"
                ));
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert_eq!(
        methods, with_one_result,
        "every method line says what it returns, once"
    );
    assert_eq!(methods, 39, "the corpus declares trait methods: {methods}");
}

/// Every `Where` line says which arguments its trait is named with, and says it once.
///
/// A clause that names `Iterable<Int64>` is what makes a `for` over `c.items()` answer an `Int64`,
/// and the form wrote the trait's name without them until this field existed. A clause that names no
/// arguments says `none`, so an absent field is a defect rather than a constraint written bare.
#[test]
fn every_where_line_says_what_its_trait_is_named_with() {
    let mut clauses = 0usize;
    let mut with_arguments = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Answer::Form(lines) = form(&path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        for line in lines
            .iter()
            .filter(|line| line.trim_start().starts_with("Where "))
        {
            clauses += 1;
            let facts: Vec<&str> = line.split_whitespace().collect();
            let at = facts.iter().position(|fact| *fact == "trait_args");
            match at {
                Some(index) if index + 1 < facts.len() => {
                    if facts[index + 1] != "none" {
                        with_arguments += 1;
                    }
                }
                _ => defects.push(format!("{}: `{}` has no trait_args", name, line.trim())),
            }
        }
    }
    assert!(defects.is_empty(), "{}", defects.join("\n"));
    assert_eq!(clauses, 22, "the corpus writes where clauses: {clauses}");
    assert_eq!(
        with_arguments, 4,
        "and at least one names its trait's arguments: {with_arguments}"
    );
}
