//! The parser in YEV, held to Stage 0 over the corpus: the token stream it read, and the item header
//! it parsed out of it (`docs/bootstrap/parser.md`).
//!
//! `bootstrap/parser/parse.yev` prints two answers, in order: the token stream it read, and then,
//! after `-- tree --`, the header of every item it reached. The first half is the reader's guard -
//! a tree parsed from a stream that was read wrongly would be a tree of the wrong program - and the
//! second half is the parser's, compared line for line with the header lines of `yev ast` for the
//! same case.
//!
//! A case the parser does not cover is not skipped silently: it is named, and the test requires that
//! the reason it is not covered is a boundary it can see in Stage 0's tree and one the parser states -
//! an expression node it does not read, a `where` clause, a case's field written with a name - rather
//! than a construct it happened to fail on. Every case Stage 0 answers is covered now, so that rule
//! waits for the first case that fails rather than having been run.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 550;

/// The cases whose header the parser answers, pinned: a case that starts or stops being covered
/// without this number moving is a change to what the parser is held to.
const COVERED: usize = 511;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// What `yev <command>` writes for a case, or nothing when it refuses it.
fn run(compiler: &str, path: &Path) -> Option<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(compiler)
        .arg(path)
        .output()
        .expect("the compiler runs");
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).to_string())
}

fn parser() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/parser/parse.yev"),
    )
    .expect("the parser is there")
}

/// The header lines of a tree: the item's line for a function, and the attributes, parameters and
/// result written under it. That is exactly the part of the form this increment parses.
fn header_lines(tree: &str) -> Vec<String> {
    tree.lines()
        .filter(|line| {
            // A statement, an expression, a match arm and its pattern are part of what this
            // increment parses, at whatever depth they were written: the parser prints one line for
            // every node it reaches, in the form's own words. `Then` and `Else` are not printed by
            // it, so they are not expected here either.
            let trimmed_line = line.trim_start();
            for family in FAMILIES {
                if trimmed_line.starts_with(family) {
                    return true;
                }
            }
            // Only the children of a top-level function: a lambda has a `Result` and `Param` line of
            // its own, four spaces in, and a header comparison that picked those up would be
            // comparing the parser against a tree it does not parse.
            // A method written inside an extension is a function item one level in, and it is
            // compared like any other: the form writes it as `Item::Fn` at that depth.
            if trimmed_line.starts_with("Item::Fn") {
                return true;
            }
            let at_the_header = line.starts_with("  ") && !line.starts_with("    ");
            at_the_header && line.trim_start().starts_with("Attribute ")
        })
        .map(str::to_string)
        .collect()
}

/// Why Stage 0's tree holds something this parser does not read, or nothing when everything in it
/// is inside the grammar. A case the parser does not cover has to give one of these, and it has to be
/// a boundary the tree shows - a node the parser stops on by name - rather than a construct it
/// happened to fail on.
///
/// Every boundary named here is one the parser states: a `where` clause and a contract are the two
/// things it stops on after a header, a generic function is one whose name carries type parameters,
/// a struct's field and an enum case's field are the two shapes `record_at` refuses, and the rest are
/// the expression nodes and the statements inside an expression that `expr_at` and `statement_at`
/// do not read. A boundary that stops being true is a defect here as much as in the parser: the
/// reasons a case is not covered are part of what this test reports.
fn outside_the_grammar(tree: &str, source: &str) -> Option<String> {
    // A `record` is written by the form as a struct - `Item::Struct`, field for field - so the tree
    // cannot tell the two apart and the source is what names this one.
    if source.lines().any(|line| line.starts_with("record ")) {
        return Some("a `record` item".to_string());
    }
    let mut last_at_depth: std::collections::HashMap<usize, String> =
        std::collections::HashMap::new();
    for line in tree.lines() {
        let trimmed = line.trim_start();
        let depth = (line.len() - trimmed.len()) / 2;
        // A `where` clause is part of the header and not of the grammar yet: the parser reads a
        // function whose header is its attributes, `pub`, `async`, its name, its parameters and its
        // result, and a clause after the result stops it.
        if trimmed.starts_with("Where ") {
            return Some("a `where` clause".to_string());
        }
        if trimmed.starts_with("Requires ") || trimmed.starts_with("Ensures ") {
            return Some("a contract".to_string());
        }
        // A function whose name carries type parameters, at the top of a program or as a method one
        // level in: the form writes `types` on the `Item::Fn` line either way.
        if trimmed.starts_with("Item::Fn") && trimmed.contains(" types ") {
            return Some("a generic function".to_string());
        }
        if trimmed.starts_with("Item::Trait") && trimmed.contains(" types ") {
            return Some("a generic trait".to_string());
        }
        // A struct's field is read as a name and a type, and the type is read as a name: one that is
        // more than that - `List<Int64>`, `Task<Group>`, a function type - stops the parser. A field
        // inside a `Case` is a case's field, and a case's field written with a name is a different
        // shape the parser refuses, so the two are told apart by the line above them.
        if trimmed.starts_with("Field ") {
            let inside_a_case = last_at_depth
                .get(&depth.saturating_sub(1))
                .is_some_and(|parent| parent.trim_start().starts_with("Case "));
            if inside_a_case {
                return Some("an enum case whose field has a name".to_string());
            }
            if let Some(hex) = trimmed
                .split("type ")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
            {
                if let Some(text) = from_hex(hex) {
                    if !text.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
                        return Some("a struct field whose type is not a plain name".to_string());
                    }
                }
            }
        }
        if trimmed.starts_with("Stmt::") && depth > 1 {
            if let Some(parent) = last_at_depth.get(&(depth - 1)) {
                let parent = parent.trim_start();
                // Only a statement whose parent node is an expression is a statement written inside
                // one. A statement under an `Item::Fn` is a method's statement, and saying it is
                // inside an expression would name a cause the case does not have.
                if parent.starts_with("Expr::") {
                    return Some("a statement written inside an expression".to_string());
                }
            }
        }
        last_at_depth.insert(depth, line.to_string());
        // The expression nodes this increment reads. A case that holds any other is outside the
        // grammar for a reason the tree shows, because the node's own name is the reason.
        if let Some(kind) = trimmed.split(' ').next() {
            if let Some(name) = kind.strip_prefix("Expr::") {
                // Every node `parse.yev` prints, and nothing else: a node named here is one the
                // parser reads, so a case it does not cover cannot give one of them as its reason.
                let read = [
                    "Int",
                    "IntTyped",
                    "Float",
                    "FloatTyped",
                    "Str",
                    "Bool",
                    "None",
                    "Var",
                    "List",
                    "Tuple",
                    "Map",
                    "Unary",
                    "Binary",
                    "Call",
                    "Lambda",
                    "Field",
                    "Index",
                    "MacroParam",
                    "Cast",
                    "Fallback",
                    "Element",
                    "Borrow",
                    "MacroCall",
                ];
                if !read.contains(&name) {
                    return Some(format!(
                        "an expression this increment does not read: Expr::{name}"
                    ));
                }
            }
        }
    }
    None
}

fn from_hex(hex: &str) -> Option<String> {
    if hex.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::new();
    let mut index = 0;
    while index < hex.len() {
        let byte = u8::from_str_radix(&hex[index..index + 2], 16).ok()?;
        bytes.push(byte);
        index += 2;
    }
    String::from_utf8(bytes).ok()
}

/// The families of line the comparison collects, as `header_lines` matches them.
const FAMILIES: [&str; 23] = [
    "Stmt::",
    "Expr::",
    "Arg ",
    "Entry ",
    "Position ",
    "Param ",
    "Result ",
    "Arm ",
    "Guard ",
    "Where ",
    "Requires ",
    "Ensures ",
    "Pattern::",
    "Item::Struct",
    "Item::Enum",
    "Field ",
    "Case ",
    "Item::Trait",
    "Method ",
    "Item::Macro",
    "Item::Import",
    "Item::Extension",
    "Item::Fn",
];

#[test]
fn every_line_the_parser_writes_is_a_line_the_comparison_collects() {
    // The comparison keeps a line of Stage 0's tree only when it begins with one of the families it
    // knows. A family it does not know is a line dropped from the expected answer, which shifts every
    // line after it and fails a case on a line that was right - so a family that is missing has to
    // fail here, by name, rather than somewhere inside a case.
    //
    // Two places are scanned: the literal a `print` begins a line with, and any literal that names a
    // node family, which is how a line built from its facts - an item's header - is written.
    let source = parser();
    let mut checked = 0usize;
    let mut missing: Vec<String> = Vec::new();
    let mut literals: Vec<String> = Vec::new();
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] != '"' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < chars.len() && chars[end] != '"' {
            // An escaped quote is part of the literal and not its end.
            if chars[end] == '\\' {
                end += 1;
            }
            end += 1;
        }
        literals.push(chars[start..end].iter().collect());
        i = end + 1;
    }
    for line in source.lines() {
        if let Some(at) = line.find("print(") {
            let rest = &line[at..];
            if let Some(open) = rest.find('"') {
                if let Some(close) = rest[open + 1..].find('"') {
                    literals.push(rest[open + 1..open + 1 + close].trim_start().to_string());
                }
            }
        }
    }
    for literal in literals {
        let begins_a_family = literal.starts_with("Item::")
            || literal.starts_with("Expr::")
            || literal.starts_with("Stmt::");
        let begins_a_print = literal.starts_with("Where ")
            || literal.starts_with("Requires ")
            || literal.starts_with("Ensures ")
            || literal.starts_with("Param ")
            || literal.starts_with("Result ")
            || literal.starts_with("Arg ")
            || literal.starts_with("Entry ")
            || literal.starts_with("Position ")
            || literal.starts_with("Arm ")
            || literal.starts_with("Guard ")
            || literal.starts_with("Pattern::")
            || literal.starts_with("Method ")
            || literal.starts_with("Field ")
            || literal.starts_with("Case ")
            || literal.starts_with("Attribute ");
        if !begins_a_family && !begins_a_print {
            continue;
        }
        checked += 1;
        if !FAMILIES
            .iter()
            .any(|family| literal.starts_with(family.trim_end()))
        {
            missing.push(literal);
        }
    }
    assert!(
        checked > 20,
        "the scan found only {checked} lines to check, which is fewer than the parser writes"
    );
    assert!(
        missing.is_empty(),
        "the comparison would drop these lines the parser writes: {missing:?}"
    );
}

#[test]
fn the_parser_reads_the_stream_and_answers_the_item_headers_stage_zero_answers() {
    let directory = common::scratch("bootstrap-parse");
    let stream = directory.join("tokens.txt");
    let program = directory.join("parse.yev");
    std::fs::write(
        &program,
        parser().replace("/yev/parser/tokens.txt", &stream.display().to_string()),
    )
    .expect("the parser is written");
    let binary = directory.join("parse");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the parser builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut covered = 0usize;
    let mut uncovered: Vec<String> = Vec::new();
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(tokens) = run("tokens", &path) else {
            continue;
        };
        let Some(tree) = run("ast", &path) else {
            continue;
        };
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        std::fs::write(&stream, &tokens).expect("the stream is written");
        let answered = common::output(&binary, None).expect("the parser runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        if !answered.status.success() {
            // Not covered, and the reason has to be one the test can see in Stage 0's tree.
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            match outside_the_grammar(&tree, &source) {
                Some(reason) => uncovered.push(format!("{name}: {reason}")),
                None => defects.push(format!(
                    "{name}: the parser stopped on a case its grammar covers: {}",
                    String::from_utf8_lossy(&answered.stderr)
                        .lines()
                        .next()
                        .unwrap_or_default()
                )),
            }
            continue;
        }
        let Some((read, parsed)) = written.split_once("-- tree --\n") else {
            defects.push(format!("{name}: the parser wrote no tree at all"));
            continue;
        };
        if read != tokens {
            defects.push(format!(
                "{name}: the stream the parser read is not the stream it was given"
            ));
            continue;
        }
        let expected = header_lines(&tree).join("\n");
        if parsed.trim_end_matches('\n') != expected {
            let first = expected
                .lines()
                .zip(parsed.lines())
                .position(|(want, got)| want != got);
            match first {
                Some(index) => defects.push(format!(
                    "{name}: header line {} is {:?} where Stage 0 says {:?}",
                    index + 1,
                    parsed.lines().nth(index).unwrap_or_default(),
                    expected.lines().nth(index).unwrap_or_default()
                )),
                None => defects.push(format!(
                    "{name}: the parser wrote {} header lines where Stage 0 has {}",
                    parsed.lines().count(),
                    expected.lines().count()
                )),
            }
            continue;
        }
        covered += 1;
    }
    assert!(
        defects.is_empty(),
        "the parser does not answer what Stage 0 answers:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size the parser was measured over"
    );
    assert_eq!(
        covered,
        COVERED,
        "the cases the parser covers are {covered}, and this test pins a different number; it does not cover: {}",
        uncovered.join(", ")
    );
}

/// The programs the corpus does not carry.
///
/// The only `match` the corpus covers is one wildcard arm in a program of statements, so a guard, a
/// binding and a case with fields would be read by this parser and printed by it with nothing
/// watching; and the only macro it covers takes one parameter, so the comma between two names would
/// be written and never compared. These are that evidence, compared the way the corpus is compared:
/// the parser's lines against the form's own lines for the same program.
#[test]
fn the_programs_the_corpus_does_not_carry_are_read_the_way_the_form_writes_them() {
    let directory = common::scratch("bootstrap-patterns");
    let stream = directory.join("tokens.txt");
    let program = directory.join("parse.yev");
    std::fs::write(
        &program,
        parser().replace("/yev/parser/tokens.txt", &stream.display().to_string()),
    )
    .expect("the parser is written");
    let binary = directory.join("parse");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the parser builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let patterns = [
        (
            "a guard on a binding",
            "let n = 3;\nmatch (n) {\n    when x if (x > 2) { print(\"big\"); }\n    when _ { print(\"small\"); }\n}\n",
        ),
        (
            "a case with two fields, one of them unused",
            "let c = 1;\nmatch (c) {\n    when Red(r, _) { print(r); }\n    when _ { print(\"no\"); }\n}\n",
        ),
        (
            "a case with one field",
            "let p = 1;\nmatch (p) {\n    when Point(x) { print(x); }\n    when _ { print(\"none\"); }\n}\n",
        ),
        // The corpus covers a macro of one parameter and no other, so the comma between two names
        // would be written and never compared: these two are what hold it.
        (
            "a macro of two parameters",
            "macro sum2($a, $b) {\n    $a + $b\n}\n",
        ),
        (
            "a macro of three parameters",
            "macro first3($a, $b, $c) {\n    $a\n}\n",
        ),
    ];
    let mut defects: Vec<String> = Vec::new();
    for (name, source) in patterns {
        let path = directory.join(format!("{}.yev", name.replace(' ', "-")));
        std::fs::write(&path, source).expect("the case is written");
        let Some(tokens) = run("tokens", &path) else {
            defects.push(format!("{name}: the compiler read no token stream"));
            continue;
        };
        let Some(tree) = run("ast", &path) else {
            defects.push(format!("{name}: the compiler wrote no tree"));
            continue;
        };
        std::fs::write(&stream, &tokens).expect("the stream is written");
        let answered = common::output(&binary, None).expect("the parser runs");
        if !answered.status.success() {
            defects.push(format!(
                "{name}: the parser stopped: {}",
                String::from_utf8_lossy(&answered.stderr)
                    .lines()
                    .next()
                    .unwrap_or_default()
            ));
            continue;
        }
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let Some((read, parsed)) = written.split_once("-- tree --\n") else {
            defects.push(format!("{name}: the parser wrote no tree at all"));
            continue;
        };
        if read != tokens {
            defects.push(format!(
                "{name}: the stream the parser read is not the stream it was given"
            ));
            continue;
        }
        let expected = header_lines(&tree).join("\n");
        if parsed.trim_end_matches('\n') != expected {
            let first = expected
                .lines()
                .zip(parsed.lines())
                .position(|(want, got)| want != got);
            match first {
                Some(index) => defects.push(format!(
                    "{name}: line {} is {:?} where Stage 0 says {:?}",
                    index + 1,
                    parsed.lines().nth(index).unwrap_or_default(),
                    expected.lines().nth(index).unwrap_or_default()
                )),
                None => defects.push(format!(
                    "{name}: the parser wrote {} lines where Stage 0 has {}",
                    parsed.lines().count(),
                    expected.lines().count()
                )),
            }
        }
    }
    assert!(
        defects.is_empty(),
        "the parser does not answer what Stage 0 answers for these programs:\n{}",
        defects.join("\n")
    );
}
