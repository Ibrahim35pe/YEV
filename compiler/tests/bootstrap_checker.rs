//! The checker in YEV, held to the form over the cases it claims.
//!
//! `docs/bootstrap/check.md` names what the checker claims first: the refusals a walk with names,
//! scopes, signatures and the item table can decide. This test builds `bootstrap/checker/check.yev`
//! with `yev build`, runs it over the corpus, and holds it to `yev types` - the form - on the cases
//! named here. A case not named is not claimed, and the second test is what keeps the checker from
//! claiming one by accident: it raises nothing where the compiler accepts.

use std::path::{Path, PathBuf};
use std::process::Command;

mod common;

/// The cases in `tests/conformance/cases`, pinned.
const CASES: usize = 563;

/// The cases the checker in YEV answers, by name: the ones where it writes the same diagnostics as
/// the form, code for code, span for span, in the same order. A case joins when that has been
/// watched, and a case that is not on the list is not claimed.
const CLAIMED: [&str; 56] = [
    "a_file_on_its_own_cannot_import.yev",
    "a_macro_call_names_a_macro_the_program_declares.yev",
    "a_macro_is_declared_once.yev",
    "a_macro_takes_the_arguments_its_template_uses.yev",
    "a_main_function_beside_statements_is_refused.yev",
    "a_main_function_nothing_calls_is_refused.yev",
    "a_type_carries_one_derive_for_each_comparison.yev",
    "builtin_case_collision.yev",
    "builtin_function_collision.yev",
    "builtin_struct_collision.yev",
    "builtin_type_name_collision.yev",
    "a_type_is_reflected_once.yev",
    "deprecated_is_written_once_on_a_declaration.yev",
    "a_closure_parameter_is_bound_once.yev",
    "a_nested_closure_cannot_assign_outside.yev",
    "a_range_held_by_let_cannot_be_rebound.yev",
    "case_sensitive_negative.yev",
    "const_reassignment.yev",
    "let_reassignment.yev",
    "list_held_by_let_cannot_be_rebound.yev",
    "match_unknown_case.yev",
    "parameter_is_bound_once.yev",
    "undefined_variable.yev",
    "a_captured_name_cannot_be_assigned.yev",
    "based_literal_suffix_does_not_fit.yev",
    "int16_upper_bound.yev",
    "int32_upper_bound.yev",
    "int8_upper_bound.yev",
    "suffix_does_not_fit.yev",
    "uint16_upper_bound.yev",
    "uint32_upper_bound.yev",
    "uint8_upper_bound.yev",
    "uint8_lower_bound.yev",
    "uint16_lower_bound.yev",
    "uint32_lower_bound.yev",
    "uint64_lower_bound.yev",
    "uint128_lower_bound.yev",
    "float16_upper_bound.yev",
    "float16_negative_upper_bound.yev",
    "float32_upper_bound.yev",
    "float32_negative_upper_bound.yev",
    "float_suffix_does_not_fit.yev",
    "exponent_does_not_fit.yev",
    "int16_lower_bound.yev",
    "int32_lower_bound.yev",
    "int64_below_minimum.yev",
    "int8_lower_bound.yev",
    "a_trailing_attribute_is_refused_inside_a_block.yev",
    "an_attribute_before_a_field_is_refused.yev",
    "an_attribute_before_a_statement_is_refused.yev",
    "an_attribute_before_an_import_is_refused.yev",
    "text_is_not_a_number.yev",
    "add_text_and_number.yev",
    "equality_across_types.yev",
    "type_mismatch.yev",
    "function_argument_mismatch.yev",
];

/// The codes the checker in YEV answers, pinned: sixteen of the twenty-two the list of forty-three
/// names, and a seventeenth would be a code this test does not hold.
const CODES: usize = 16;

fn cases() -> Vec<PathBuf> {
    // The corpus's programs, from the one definition in `common`: this test walks source text, and
    // the corpus's 551st case is a file that is not text, which the reader refuses before a token,
    // a tree or a type exists. It is counted by the census, not walked here, and the sentence says
    // so rather than leaving the smaller set to look like the corpus.
    common::programs()
}

/// The checker in YEV, as it is written: the token form's path is the one thing the build rewrites.
fn checker() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/checker/check.yev"),
    )
    .expect("the checker is there")
}

/// What `yev <command>` writes for a case.
fn run(command: &str, path: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(command)
        .arg(path)
        .output()
        .expect("the compiler runs");
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    text
}

/// A command run with its exit status checked, answering its output or the reason it failed.
///
/// The stream the checker reads is an input, and an empty one makes it walk nothing: a run that
/// could not produce the stream is a missing input rather than a different walk. It is reported as
/// that - the command, its exit code and its own words - instead of reaching the comparison as a
/// case where the checker wrote nothing.
fn run_checked(command: &str, path: &Path) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg(command)
        .arg(path)
        .output()
        .map_err(|error| format!("`yev {command}` could not be started: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`yev {command}` on {} exited {:?}: {}",
            path.display(),
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// The diagnostics the form names for a case, one line each.
fn form(path: &Path) -> Vec<String> {
    run("types", path)
        .lines()
        .filter(|line| line.starts_with("error "))
        .map(|line| line.to_string())
        .collect()
}

/// The numbers the phase-13 cell states about this file are the numbers this file holds.
///
/// The cell said "43 of the 259 refusals ... the other 180 of the checker's 220 ... and the 39 the
/// front end answers", which does not add up and mixes two sets: 43 + 180 = 223 against 220, and
/// four of the 43 are parse-phase refusals (`YEV2048`, the attribute ones) that the parser refuses
/// before a scope exists, so no walk of names, scopes, signatures and the item table could decide
/// them. Measured here: 52 of the claimed cases are check-phase and 4 are parse-phase, and the
/// corpus holds 220 cases the checker refuses, so 168 are unclaimed. Each count names its set.
/// The corpus's ledger of refusals is the numbers the phase-13 cell states.
///
/// The cell names 328 refusals and splits them 24 lexer, 16 parser, 220 checker, 68 run time, read
/// off the files beside the cases rather than off a run - which is why it is not the census's
/// `checker` fate of 259: that counts what the compiler refuses at the reader and the checker when
/// it runs, and the one case whose bytes are not UTF-8 is counted there as not a program. A number
/// in the cell without its set is the defect this and the test below it exist to stop.
#[test]
fn the_corpus_ledger_is_the_four_numbers_the_roadmap_names() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut phases = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(&directory).expect("the corpus is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("err") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a case's refusal");
        let first = text.lines().next().unwrap_or("").trim();
        let phase = first
            .strip_prefix("code: ")
            .and_then(|code| code.chars().nth(3))
            .unwrap_or_else(|| panic!("{} does not open with a code: {first}", path.display()));
        *phases.entry(phase).or_insert(0usize) += 1;
    }
    let lexer = phases.get(&'1').copied().unwrap_or(0);
    let parser = phases.get(&'2').copied().unwrap_or(0);
    let checker = phases.get(&'3').copied().unwrap_or(0);
    let run_time = phases.get(&'4').copied().unwrap_or(0);
    assert_eq!(
        (lexer, parser, checker, run_time),
        (24, 16, 220, 68),
        "the cell names 24 lexer, 16 parser, 220 checker and 68 run-time refusals"
    );
    assert_eq!(
        lexer + parser + checker + run_time,
        328,
        "the cell says the corpus holds 328 refusals"
    );
}

#[test]
fn the_claimed_cases_are_the_two_sets_the_roadmap_names() {
    let directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut check_phase = 0usize;
    let mut parse_phase = 0usize;
    for name in CLAIMED {
        let err = directory.join(name.replace(".yev", ".err"));
        let text = std::fs::read_to_string(&err)
            .unwrap_or_else(|_| panic!("{} has no .err to read", err.display()));
        let first = text.lines().next().unwrap_or("").trim().to_string();
        let code = first
            .strip_prefix("code: ")
            .unwrap_or_else(|| panic!("{} does not open with a code: {first}", err.display()));
        match code.chars().nth(3) {
            Some('3') => check_phase += 1,
            Some('2') => parse_phase += 1,
            other => panic!(
                "{} is refused with {code}, which is neither phase: {other:?}",
                err.display()
            ),
        }
    }
    assert_eq!(
        (check_phase, parse_phase),
        (52, 4),
        "the cell names 52 check-phase and 4 parse-phase cases"
    );
    let mut refused_by_the_checker = 0usize;
    for entry in std::fs::read_dir(&directory).expect("the corpus is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().and_then(|value| value.to_str()) != Some("err") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a case's refusal");
        let first = text.lines().next().unwrap_or("").trim();
        if first
            .strip_prefix("code: ")
            .and_then(|code| code.chars().nth(3))
            == Some('3')
        {
            refused_by_the_checker += 1;
        }
    }
    assert_eq!(
        refused_by_the_checker, 220,
        "the cell says the checker decides 220 refusals"
    );
    assert_eq!(
        refused_by_the_checker - check_phase,
        168,
        "the cell says 168 of the checker's refusals are unclaimed"
    );
}

#[test]
fn the_checker_answers_the_cases_it_claims() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut answered = 0usize;
    let mut codes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut defects: Vec<String> = Vec::new();
    for name in CLAIMED {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/conformance/cases")
            .join(name);
        std::fs::write(&stream, run("tokens", &path)).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        // The checker reads the tree as well as the stream: a refusal it decides from the tree - a
        // value in the wrong place - is decided from the file this writes, and a case run with a stale
        // tree is a case run against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered_run = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered_run.stdout).to_string();
        let got: Vec<String> = written
            .lines()
            .filter(|line| line.starts_with("error "))
            .map(|line| line.to_string())
            .collect();
        let want = form(&path);
        if got != want {
            defects.push(format!(
                "{name}: the checker wrote {got:?} and the form says {want:?}"
            ));
        }
        answered += 1;
        for line in &got {
            let words: Vec<&str> = line.split_whitespace().collect();
            let bytes: Vec<u8> = (0..words[1].len() / 2)
                .map(|at| u8::from_str_radix(&words[1][at * 2..at * 2 + 2], 16).expect("hex"))
                .collect();
            codes.insert(String::from_utf8(bytes).expect("a code is text"));
        }
    }
    assert!(
        defects.is_empty(),
        "the checker does not answer what the form answers:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        cases().len(),
        CASES,
        "the corpus is not the size it was measured at"
    );
    assert_eq!(
        answered,
        CLAIMED.len(),
        "a case on the list was not compared"
    );
    assert_eq!(codes.len(), CODES, "the codes the checker answers moved");
}

#[test]
fn the_checker_raises_nothing_where_the_compiler_accepts() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut accepted = 0usize;
    let mut wrong: Vec<String> = Vec::new();
    for path in cases() {
        if !form(&path).is_empty() {
            continue;
        }
        accepted += 1;
        std::fs::write(&stream, run("tokens", &path)).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let refused: Vec<&str> = written
            .lines()
            .filter(|line| line.starts_with("error "))
            .collect();
        if !refused.is_empty() {
            wrong.push(format!(
                "{}: the compiler accepts it and the checker wrote {refused:?}",
                path.display()
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "the checker refuses a program the compiler accepts:\n{}",
        wrong.join("\n")
    );
    assert_eq!(
        accepted, 304,
        "the cases the compiler accepts moved, so this guard covers a different set"
    );
}

/// The names in a marked block of the checker's source, one per line.
fn names_in(marker: &str) -> Vec<String> {
    let text = checker();
    let begin = format!("// {marker}-begin");
    let end = format!("// {marker}-end");
    let mut inside = false;
    let mut names = Vec::new();
    for line in text.lines() {
        if line.contains(&begin) {
            inside = true;
            continue;
        }
        if line.contains(&end) {
            break;
        }
        if !inside {
            continue;
        }
        let trimmed = line.trim().trim_end_matches(',');
        if let Some(rest) = trimmed.strip_prefix('"') {
            let name = rest.strip_suffix('"').unwrap_or_else(|| {
                panic!("a name in the {marker} block is not a quoted string: {trimmed}")
            });
            names.push(name.to_string());
        }
    }
    assert!(!names.is_empty(), "the {marker} block holds no names");
    names
}

/// The checker's copy of the builtin names is the compiler's, in both directions.
///
/// The checker in YEV cannot call `builtin_arity` or `is_builtin_type_name`, so it carries the names
/// itself, and a copy that drifts is the checker refusing a name the compiler accepts or the other way
/// round. This compares the two lists name by name, both ways, with the counts pinned: a name added on
/// one side and not the other fails here rather than in a case nobody wrote.
#[test]
fn the_checkers_builtin_names_are_the_compilers_builtin_names() {
    let functions = names_in("builtin-functions");
    let types = names_in("builtin-types");
    let standard = names_in("builtin-std-types");
    let compiled_standard: Vec<String> = yev::checker::standard_type_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(
        standard.len(),
        5,
        "the checker lists {} standard type names where the compiler names 5",
        standard.len()
    );
    for name in &compiled_standard {
        assert!(
            standard.contains(name),
            "the compiler names the standard type `{name}` and the checker does not list it"
        );
    }
    for name in &standard {
        assert!(
            compiled_standard.contains(name),
            "the checker lists `{name}` as a standard type and the compiler does not name it"
        );
    }
    let compiled_functions: Vec<String> = yev::checker::builtin_function_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    let compiled_types: Vec<String> = yev::resolver::builtin_type_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(
        functions.len(),
        42,
        "the checker lists {} builtin function names where the compiler answers for 42",
        functions.len()
    );
    assert_eq!(
        types.len(),
        24,
        "the checker lists {} builtin type names where the compiler answers for 24",
        types.len()
    );
    for name in &compiled_functions {
        assert!(
            functions.contains(name),
            "the compiler answers for the builtin `{name}` and the checker does not list it"
        );
    }
    for name in &functions {
        assert!(
            compiled_functions.contains(name),
            "the checker lists `{name}` as a builtin and the compiler does not answer for it"
        );
    }
    for name in &compiled_types {
        assert!(
            types.contains(name),
            "the compiler treats `{name}` as a builtin type and the checker does not list it"
        );
    }
    for name in &types {
        assert!(
            compiled_types.contains(name),
            "the checker lists `{name}` as a builtin type and the compiler does not treat it as one"
        );
    }
}

/// The walk's lines - scopes, bindings and reads - of `yev resolve` for a case, in order.
fn resolver_scopes(path: &Path) -> Option<Vec<String>> {
    let output = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("resolve")
        .arg(path)
        .output()
        .expect("the compiler runs");
    output.status.success().then(|| {
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| {
                line.starts_with("scope ")
                    || line.starts_with("  binding ")
                    || line.starts_with("use ")
            })
            .map(|line| line.to_string())
            .collect()
    })
}

/// The checker's walk is the resolver's walk: the same scopes, the same names, the same reads.
///
/// The walk the checker carries is the resolver's, and this holds it to the
/// resolver's own record: every scope line with its number and its span, every binding line under the
/// scope it belongs to, and every read with the scope it was found in and the binding it resolved to,
/// over the 452 cases the resolver answers. The read's resolution is compared and not only its name and
/// span: a comparison that stopped at the first fields is how a wrong resolution would read as a pass.
#[test]
fn the_checkers_walk_is_the_resolvers_walk() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut answered = 0usize;
    let mut scopes = 0usize;
    let mut bindings = 0usize;
    let mut reads = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let Some(want) = resolver_scopes(&path) else {
            continue;
        };
        answered += 1;
        let tokens = run_checked("tokens", &path).unwrap_or_else(|why| {
            panic!("{}: the checker's stream is missing: {why}", path.display())
        });
        std::fs::write(&stream, tokens).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        assert!(
            ast.status.success(),
            "{}: the checker's tree is missing: `yev ast` exited {:?}: {}",
            path.display(),
            ast.status.code(),
            String::from_utf8_lossy(&ast.stderr)
        );
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered_run = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered_run.stdout).to_string();
        let got: Vec<String> = written
            .lines()
            .filter(|line| {
                line.starts_with("scope ")
                    || line.starts_with("  binding ")
                    || line.starts_with("use ")
            })
            .map(|line| line.to_string())
            .collect();
        // A case the resolver answers has at least one scope, so a checker that wrote none of them
        // did not disagree with the resolver - it walked nothing. That is what an input it could not
        // read looks like from here, and it is reported as that rather than as a mismatch at line 1
        // against a line the checker never wrote.
        assert!(
            !got.is_empty(),
            "{}: the checker wrote no scope lines and the resolver answers this case with {}: exit {:?}, {}",
            path.display(),
            want.len(),
            answered_run.status.code(),
            String::from_utf8_lossy(&answered_run.stderr)
        );
        // The type table is a third section and it is compared by its own test.
        scopes += got.iter().filter(|line| line.starts_with("scope ")).count();
        bindings += got
            .iter()
            .filter(|line| line.starts_with("  binding "))
            .count();
        reads += got.iter().filter(|line| line.starts_with("use ")).count();
        for line in written.lines().filter(|line| !line.is_empty()) {
            if !line.starts_with("scope ")
                && !line.starts_with("  binding ")
                && !line.starts_with("use ")
                && !line.starts_with("type ")
                && !line.starts_with("error ")
            {
                defects.push(format!("{}: the checker wrote {line:?}", path.display()));
            }
        }
        if got != want {
            let at = got
                .iter()
                .zip(want.iter())
                .position(|(a, b)| a != b)
                .unwrap_or(got.len().min(want.len()));
            defects.push(format!(
                "{}: the checker's scope and binding lines differ at line {} - it wrote {:?} where the resolver writes {:?}",
                path.display(),
                at + 1,
                got.get(at),
                want.get(at)
            ));
        }
    }
    assert!(
        defects.is_empty(),
        "the checker's walk is not the resolver's walk:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        answered, 465,
        "the cases the resolver answers moved, so this comparison covers a different set"
    );
    assert_eq!(
        scopes, 1036,
        "the scope lines over those cases moved: the resolver's record names 1019"
    );
    assert_eq!(
        bindings, 863,
        "the binding lines over those cases moved: the resolver's record names 844"
    );
    assert_eq!(
        reads, 3634,
        "the read lines over those cases moved: the resolver's record names 3544"
    );
}

/// The checker and the form agree over the whole corpus, except where both name a defect.
///
/// The list of claimed cases cannot show a false positive: a program the checker refuses and the
/// compiler accepts is not on the list. This walks all 550 cases and names the ones where the two
/// disagree while the checker writes a diagnostic. One case is there: an attribute written in front of
/// an `import`, where the compiler refuses the attribute and the checker refuses the import - two
/// findings about one program, and the form stops at its first. A second name here is a defect to fix
/// or to explain, which is what makes this the guard the claimed list is not.
#[test]
fn the_checker_and_the_form_agree_over_the_whole_corpus() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut differing: Vec<String> = Vec::new();
    for path in cases() {
        let want = form(&path);
        std::fs::write(&stream, run("tokens", &path)).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let got: Vec<String> = written
            .lines()
            .filter(|line| line.starts_with("error "))
            .map(|line| line.to_string())
            .collect();
        if got != want && !got.is_empty() {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            differing.push(name);
        }
    }
    assert_eq!(
        differing,
        Vec::<String>::new(),
        "no case writes a diagnostic the form does not: the last two were a misplaced attribute \
         refused as an entry point and as an `import`, and both are `YEV2048` now"
    );
}
/// The cases whose type table the checker writes as the form writes it, by name.
///
/// The table is the type of every arithmetic expression whose operands this can type - a literal's own,
/// a typed literal's suffix, a name's from the binding the tree records for it, a negation's from what
/// it negates - and these are the cases where that answer is the form's answer. A case not named is not
/// claimed: its table differs, and the difference is a span this does not compute or an operand it
/// cannot type.
const TYPED: [&str; 78] = [
    "a_block_that_returns_leaves_the_function.yev",
    "a_break_ends_a_while_that_can_only_end_that_way.yev",
    "a_break_in_a_while_leaves_the_inner_loop_only.yev",
    "a_break_stops_a_bounded_while_at_once.yev",
    "a_call_through_a_parenthesised_value.yev",
    "a_clause_is_discharged_on_every_call_in_a_loop.yev",
    "a_closure_captures_a_copy.yev",
    "a_closure_is_a_function_value.yev",
    "a_divisor_that_propagation_makes_zero.yev",
    "a_float_division_by_zero_stops.yev",
    "a_float_that_leaves_its_range_stops.yev",
    "a_hint_does_not_change_what_a_program_does.yev",
    "a_lambda_in_a_block_in_a_lambda_reads_outside_both.yev",
    "a_loop_that_cannot_leave_still_stops_at_the_depth_limit.yev",
    "a_loop_that_cannot_leave_still_stops_on_a_division.yev",
    "a_loop_that_cannot_leave_still_stops_on_an_overflow.yev",
    "a_map_written_in_yev_runs_once_per_element.yev",
    "a_parameter_change_declares_a_var.yev",
    "a_pub_declaration_is_callable_in_its_own_module.yev",
    "a_recursion_at_the_depth_the_language_allows_answers.yev",
    "a_recursive_panic_names_every_frame_it_passed.yev",
    "a_result_is_propagated_with_the_question_mark.yev",
    "a_sum_that_propagation_makes_overflow.yev",
    "a_task_answers_the_value_its_body_returns.yev",
    "a_wait_inside_a_nested_loop_resumes.yev",
    "a_wait_inside_a_while_in_a_task_body_resumes.yev",
    "a_zero_over_zero_stops.yev",
    "an_anonymous_function_changes_its_own_names.yev",
    "an_optional_of_a_function_type.yev",
    "an_overload_set_is_told_apart_by_arity.yev",
    "break_and_continue_are_at_home_in_a_while.yev",
    "call_through_a_field.yev",
    "call_through_a_position.yev",
    "convert_a_whole_number_at_run_time_widens.yev",
    "division_by_zero.yev",
    "field_wins_over_a_method_of_the_same_name.yev",
    "float_arithmetic_and_comparisons.yev",
    "float_forms.yev",
    "function_values.yev",
    "loop_break_continue.yev",
    "range_is_lazy.yev",
    "recursion_before_declaration.yev",
    "reserved_word_neighbours.yev",
    "runaway_recursion.yev",
    "var_reassignment.yev",
    "whitespace_free.yev",
    "a_guard_leaves_the_function_when_it_fails.yev",
    "a_negative_float_division_by_zero_stops.yev",
    "a_negative_float_is_the_number_it_writes.yev",
    "a_precondition_is_checked_when_the_function_is_called.yev",
    "a_receive_inside_a_while_loop_keeps_its_iteration.yev",
    "convert_a_negative_value_computed_at_run_time_stops.yev",
    "convert_a_value_at_run_time_truncates.yev",
    "int16_negation_overflow.yev",
    "int32_negation_overflow.yev",
    "int64_negation_overflow.yev",
    "int8_negation_overflow.yev",
    "int128_below_int64.yev",
    "int64_minimum.yev",
    "literal_suffixes.yev",
    "negative_bounds.yev",
    "a_closed_mailbox_ends_an_actors_loop.yev",
    "a_task_spawned_by_an_actor_reads_a_copy_of_its_state.yev",
    "an_actor_reads_its_mailbox_through_a_stream.yev",
    "two_senders_change_an_actors_state_once_per_message.yev",
    "method_call.yev",
    "struct_declaration_and_fields.yev",
    "a_remainder_at_the_edge_of_the_range.yev",
    "an_overflowing_division_stops.yev",
    "comments.yev",
    "precedence.yev",
    "two_parameters_with_two_clauses.yev",
    "function_types.yev",
    "int8_overflow.yev",
    "literal_either_side.yev",
    "null_and_equality.yev",
    "typed_declarations.yev",
    "two_shared_borrows_are_allowed.yev",
];

/// The type lines over those cases, pinned.
const TYPE_LINES: usize = 118;

/// The checker's type table is the form's, over the cases it claims.
///
/// The checker reads the tree the parser writes - one line a node, its depth the spaces in front of it,
/// and the span it covers the last word - rather than parsing expressions a second time: the parser in
/// YEV is already held to Stage 0's trees, and a second grammar would be a second thing to keep right.
/// The type lines it writes for a case are compared to the `type` lines of `yev types` for that case,
/// in order, and the cases are the ones named above.
#[test]
fn the_checkers_type_table_is_the_forms_over_the_cases_it_claims() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut compared = 0usize;
    let mut lines = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for name in TYPED {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/conformance/cases")
            .join(name);
        let form = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("types")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        let want: Vec<String> = format!(
            "{}{}",
            String::from_utf8_lossy(&form.stdout),
            String::from_utf8_lossy(&form.stderr)
        )
        .lines()
        .filter(|line| line.starts_with("type "))
        .map(|line| line.to_string())
        .collect();
        std::fs::write(&stream, run("tokens", &path)).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let got: Vec<String> = written
            .lines()
            .filter(|line| line.starts_with("type "))
            .map(|line| line.to_string())
            .collect();
        compared += 1;
        lines += got.len();
        if got != want {
            defects.push(format!(
                "{name}: the checker wrote {got:?} and the form says {want:?}"
            ));
        }
    }
    assert!(
        defects.is_empty(),
        "the checker's type table is not the form's:\n{}",
        defects.join("\n")
    );
    assert_eq!(compared, TYPED.len(), "a case on the list was not compared");
    assert_eq!(lines, TYPE_LINES, "the type lines over those cases moved");
}

/// Every case that has a token form runs to the end, whatever it says.
///
/// A panic is a defect in the checker whether or not the case is claimed: the corpus guard compares the
/// diagnostics of the cases the checker answers, and a case it dies on answers nothing. Twenty-three
/// cases have no token form at all - the lexer refuses the file before there is one - and they are named
/// here rather than counted, so a case that stops for another reason cannot pass as one of them.
#[test]
fn every_case_with_a_token_form_runs_to_the_end() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut without_a_form = 0usize;
    let mut stopped: Vec<String> = Vec::new();
    for path in cases() {
        let tokens = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("tokens")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        let form = String::from_utf8_lossy(&tokens.stdout).to_string();
        if !tokens.status.success() || form.is_empty() {
            without_a_form += 1;
            continue;
        }
        std::fs::write(&stream, &form).expect("the stream is written");
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        if common::output(&binary, None).is_err() {
            stopped.push(path.display().to_string());
        }
    }
    assert!(
        stopped.is_empty(),
        "the checker stopped on a case that has a token form:\n{}",
        stopped.join("\n")
    );
    assert_eq!(
        without_a_form, 23,
        "the cases the lexer refuses moved, so this covers a different set"
    );
}

/// A span in a form is a byte offset. A reader that opens the source as text normalises line
/// endings, and every offset after the first line then moves by one per line before it - the shift
/// that made a measurement of the type table report expressions starting mid-identifier. This is the
/// guard for the paragraph in `docs/bootstrap.md`: the same case written with `\n` and with `\r\n`
/// must tokenise to the same tokens, with every span after the first line shifted by the number of
/// line endings before it. A reader that hands back text fails here instead of in a measurement.
#[test]
fn a_form_reads_bytes_so_a_line_ending_moves_every_span_after_it() {
    let directory = common::scratch();
    let case = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/conformance/cases/a_break_ends_a_while_that_can_only_end_that_way.yev");
    let source = std::fs::read(&case).expect("the case is there");
    let lf = directory.join("lf.yev");
    let crlf = directory.join("crlf.yev");
    std::fs::write(&lf, &source).expect("the case is written");
    let mut windows: Vec<u8> = Vec::with_capacity(source.len());
    for byte in &source {
        if *byte == b'\n' {
            windows.push(b'\r');
        }
        windows.push(*byte);
    }
    std::fs::write(&crlf, &windows).expect("the case is written");

    let lf_form = run("tokens", &lf);
    let crlf_form = run("tokens", &crlf);
    let lf_lines: Vec<&str> = lf_form.lines().collect();
    let crlf_lines: Vec<&str> = crlf_form.lines().collect();
    assert_eq!(
        lf_lines.len(),
        crlf_lines.len(),
        "the same tokens, in the same order, whatever the line endings"
    );

    let mut on_the_first_line = 0usize;
    let mut after_a_line_ending = 0usize;
    for (lf_line, crlf_line) in lf_lines.iter().zip(&crlf_lines) {
        let (lf_head, lf_span) = split_span(lf_line);
        let (crlf_head, crlf_span) = split_span(crlf_line);
        assert_eq!(
            lf_head, crlf_head,
            "a token's kind and text do not depend on the line endings: {lf_line}"
        );
        let line_endings_before = source[..lf_span.0]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count();
        assert_eq!(
            crlf_span,
            (
                lf_span.0 + line_endings_before,
                lf_span.1 + line_endings_before
            ),
            "a span is a byte offset, so a line ending before it moves it: {lf_line}"
        );
        if line_endings_before == 0 {
            on_the_first_line += 1;
        } else {
            after_a_line_ending += 1;
        }
    }
    assert!(
        on_the_first_line > 0,
        "the first line does not move, which is what makes the shift easy to miss"
    );
    assert!(
        after_a_line_ending > 0,
        "every token after a line ending moves, and this case has them"
    );
}

/// A line of the token form as its head and its span: `Fn 141..143`, `Ident 6669727374 150..155`.
fn split_span(line: &str) -> (&str, (usize, usize)) {
    let (head, span) = line
        .rsplit_once(' ')
        .expect("a token line ends with a span");
    let (start, end) = span.split_once("..").expect("a span is written start..end");
    (
        head,
        (
            start.parse().expect("a span starts with a number"),
            end.parse().expect("a span ends with a number"),
        ),
    )
}

/// The checker writes no type line the form does not, over the whole corpus.
///
/// The list above names the cases where the table is the form's line for line. This one is the guard
/// that keeps a wrong line out of the cases not on it: a type at a span the form does not type is
/// worse than a missing line, because a code above it could be claimed on it. It failed with
/// twenty-seven lines over twenty cases before a negated literal stopped being typed: the form takes
/// a negated literal's type from the place it is written in and writes no line for it.
#[test]
fn the_checkers_type_table_writes_no_line_the_form_does_not() {
    let directory = common::scratch();
    let stream = directory.join("tokens.txt");
    let tree = directory.join("tree.txt");
    let program = directory.join("check.yev");
    std::fs::write(
        &program,
        checker()
            .replace("/yev/checker/tokens.txt", &stream.display().to_string())
            .replace("/yev/checker/tree.txt", &tree.display().to_string()),
    )
    .expect("the checker is written");
    let binary = directory.join("check");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&program)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the checker builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let mut with_a_table = 0usize;
    let mut defects: Vec<String> = Vec::new();
    for path in cases() {
        let form = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("types")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        let want: Vec<String> = format!(
            "{}{}",
            String::from_utf8_lossy(&form.stdout),
            String::from_utf8_lossy(&form.stderr)
        )
        .lines()
        .filter(|line| line.starts_with("type "))
        .map(|line| line.to_string())
        .collect();
        if want.is_empty() {
            continue;
        }
        with_a_table += 1;
        std::fs::write(&stream, run("tokens", &path)).expect("the stream is written");
        // The checker reads the tree as well as the stream, so a run with a stale tree is a run
        // against another program.
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let ast = Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("ast")
            .arg(&path)
            .output()
            .expect("the compiler runs");
        std::fs::write(&tree, String::from_utf8_lossy(&ast.stdout).to_string())
            .expect("the tree is written");
        let answered = common::output(&binary, None).expect("the checker runs");
        let written = String::from_utf8_lossy(&answered.stdout).to_string();
        let got: Vec<String> = written
            .lines()
            .filter(|line| line.starts_with("type "))
            .map(|line| line.to_string())
            .collect();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        for line in got.iter().filter(|line| !want.contains(line)) {
            defects.push(format!(
                "{name}: the checker wrote {line}, the form does not"
            ));
        }
    }
    assert!(
        defects.is_empty(),
        "the checker's type table has lines the form does not:\n{}",
        defects.join("\n")
    );
    assert_eq!(
        with_a_table, 102,
        "the cases with a type table moved: {with_a_table}"
    );
}

/// The guard on the swallowing: a run that fails is an error naming the command and its exit code,
/// so a stream the checker never received cannot arrive as a case where it wrote nothing.
///
/// The case is a real one and the command is one the compiler does not have, which is the cheapest
/// way to make it exit non-zero without depending on what any case says.
#[test]
fn a_run_that_fails_is_reported_rather_than_swallowed() {
    let directory = common::scratch();
    let case = directory.join("case.yev");
    std::fs::write(&case, "print(1);\n").expect("the case is written");
    let why =
        run_checked("no-such-command", &case).expect_err("a command that does not exist fails");
    assert!(
        why.contains("`yev no-such-command`") && why.contains("exited"),
        "the failure names the command and its exit code: {why}"
    );
}
