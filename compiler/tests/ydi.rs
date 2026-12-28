//! YDI held to the source it describes (`docs/ydi.md`).
//!
//! The file a debug build writes is checked against the program a person wrote and not against the
//! writer's idea of it: the file name, the function names, and the source lines the line table names
//! are read out of the source itself, for three shapes of program — a function declared above the
//! statements, no function at all, and comments and blank lines between them.

use std::path::PathBuf;
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

/// A directory of this test's own, emptied first.
fn workspace(name: &str) -> PathBuf {
    let directory = common::scratch(&format!("ydi-{name}"));
    directory
}

/// The lines of a source that have code on them, by line number: what a line table may name. A line
/// holding nothing but a brace opens or closes a block and carries no statement of its own.
fn lines_with_code(source: &str) -> Vec<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, text)| {
            let text = text.trim();
            !text.is_empty()
                && !text.starts_with("//")
                && !text
                    .chars()
                    .all(|character| character == '{' || character == '}')
        })
        .map(|(index, _)| index + 1)
        .collect()
}

/// The functions the source declares, and the line each is declared on.
fn declared_functions(source: &str) -> Vec<(String, usize)> {
    source
        .lines()
        .enumerate()
        .filter_map(|(index, text)| {
            let rest = text.trim().strip_prefix("fn ")?;
            let name = rest.split(['(', ' ']).next()?.to_string();
            Some((name, index + 1))
        })
        .collect()
}

/// The line the brace closes the body a function declared on `declared_on` opens: the first line
/// that returns the braces to depth 0. A body holding a block of its own has braces that come back
/// to the depth they left and not to 0, so the count is the only way to find the end.
fn body_closes(source: &str, declared_on: usize) -> usize {
    let mut depth = 0i32;
    // A brace inside a text literal or a comment is not a brace of the source's shape: `print("}")`
    // would close the body on the line it is written on, and a comment saying `}` would do the same.
    let mut in_text = false;
    for (index, text) in source.lines().enumerate().skip(declared_on - 1) {
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            if in_text {
                match character {
                    '\\' => {
                        characters.next();
                    }
                    '"' => in_text = false,
                    _ => {}
                }
                continue;
            }
            match character {
                '"' => in_text = true,
                '/' if characters.peek() == Some(&'/') => break,
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return index + 1;
                    }
                }
                _ => {}
            }
        }
    }
    panic!("the body a function is declared on line {declared_on} opens is closed");
}

/// The lines of code inside the body of a function declared on `declared_on`: everything after the
/// declaration up to the brace that closes it.
fn body_lines(source: &str, declared_on: usize) -> Vec<usize> {
    let closes = body_closes(source, declared_on);
    lines_with_code(source)
        .into_iter()
        .filter(|line| *line > declared_on && *line < closes)
        .collect()
}

/// The lines of the file's own statements: the code that is not inside a function a `fn` declares.
/// These are the lines `main` is lowered from, and `main` has no declaration of its own.
fn statement_lines(source: &str) -> Vec<usize> {
    let mut inside: Vec<usize> = Vec::new();
    for (_, declared_on) in declared_functions(source) {
        inside.extend(declared_on..=body_closes(source, declared_on));
    }
    lines_with_code(source)
        .into_iter()
        .filter(|line| !inside.contains(line))
        .collect()
}

/// Build `program` with the debug profile and read the YDI back.
fn build_and_read(name: &str, program: &str) -> (PathBuf, yev::ydi::Ydi) {
    let directory = workspace(name);
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, program).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .arg("--profile")
        .arg("debug")
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the program builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let ydi_path = binary.with_extension("ydi");
    let text = std::fs::read_to_string(&ydi_path)
        .unwrap_or_else(|error| panic!("the build wrote {}: {error}", ydi_path.display()));
    let ydi = yev::ydi::parse(&text).expect("the file parses");
    assert_eq!(
        ydi.file,
        source_path.display().to_string(),
        "the file YDI names is the one the compiler was given"
    );
    (source_path, ydi)
}

/// A function's table, held to the shape the format gives it and to the lines its source has.
fn hold_to_the_source(ydi: &yev::ydi::Ydi, name: &str, expected: &[usize]) {
    let function = ydi
        .functions
        .iter()
        .find(|function| function.name == name)
        .unwrap_or_else(|| panic!("YDI names the function {name:?}"));
    assert!(
        function.instructions > 0,
        "{name:?} has instruction slots in YDI"
    );
    // The frame is slot 0 and it has no source line: a writer that gave it the line the function
    // opens on fails here, whichever function it is.
    let first = function
        .lines
        .first()
        .copied()
        .unwrap_or_else(|| panic!("{name:?} has a line table"));
    assert_eq!(
        first,
        (0, 0),
        "{name:?} opens with its frame at slot 0 on line 0, and the table opens with slot {} on line {}",
        first.0,
        first.1
    );
    let frame_entries = function.lines.iter().filter(|(_, line)| *line == 0).count();
    assert_eq!(
        frame_entries, 1,
        "{name:?} has line 0 once, for the frame, and the table is {:?}",
        function.lines
    );
    // Every other entry names a line of this function's own code, and every such line is named.
    let named: Vec<usize> = function
        .lines
        .iter()
        .map(|(_, line)| *line as usize)
        .filter(|line| *line != 0)
        .collect();
    assert_eq!(
        named, expected,
        "{name:?} names the lines its source has: {expected:?}, and the table names {named:?}"
    );
    // Slots rise, and none is past the count the function line gave.
    let mut previous = None;
    for (slot, _) in &function.lines {
        if let Some(previous) = previous {
            assert!(
                slot > &previous,
                "{name:?}: the entries are in slot order: {slot} after {previous}"
            );
        }
        previous = Some(*slot);
        assert!(
            *slot < function.instructions,
            "{name:?} has {} slots and an entry at slot {slot}",
            function.instructions
        );
    }
}

/// The program `docs/ydi.md` prints: a function declared above the statements.
const WITH_A_FUNCTION: &str = "fn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\nlet x: Int64 = add(2, 3);\nprint(x);\n";

/// A program with no function at all: `main` is the whole file, and no `fn` line exists to scan for.
const WITHOUT_A_FUNCTION: &str = "let x: Int64 = 1;\nprint(x);\n";

/// The shape the push route built: a comment first, a function above the statements, and comments and
/// blank lines between the statements of `main`.
const WITH_COMMENTS: &str = "// a program with a comment first\n\nfn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\nlet x: Int64 = 1;\n// a comment between the statements\n\nlet y: Int64 = add(x, 2);\nprint(int_text(y));\n";

/// A function whose body holds a block of its own: the brace that closes the inner block is not the
/// one that closes the body, and a line table that stopped at the first `}` would expect a short set.
const WITH_A_NESTED_BLOCK: &str = "fn f(a: Int64) -> Int64 {\n    if (a > 0) {\n        return 1;\n    }\n    return 2;\n}\n\nlet x: Int64 = f(1);\nprint(x);\n";

/// A brace inside a text literal and a brace inside a comment: neither closes the body, and a reader
/// that counted braces in raw text would end the body on the first of them.
const WITH_A_BRACE_IN_A_TEXT: &str = "fn f(a: Int64) -> Int64 {\n    // a } in a comment\n    print(\"}\");\n    return a;\n}\n\nlet x: Int64 = f(1);\nprint(x);\n";

#[test]
fn the_debug_build_writes_ydi_and_it_names_the_source_it_describes() {
    for (name, program) in [
        ("program", WITH_A_FUNCTION),
        ("no-function", WITHOUT_A_FUNCTION),
        ("comments", WITH_COMMENTS),
        ("nested", WITH_A_NESTED_BLOCK),
        ("braces-in-text", WITH_A_BRACE_IN_A_TEXT),
    ] {
        let (source_path, ydi) = build_and_read(name, program);
        let source = std::fs::read_to_string(&source_path).expect("the source is readable");
        let declared = declared_functions(&source);
        assert!(
            !declared.is_empty() || program == WITHOUT_A_FUNCTION,
            "the test reads the functions out of the source"
        );
        // The functions the source declares, each held to the lines of its own body.
        for (function, line) in &declared {
            hold_to_the_source(&ydi, function, &body_lines(&source, *line));
        }
        // `main` is the file's own statements, and it is in the table whether or not the source
        // declares a function above it.
        hold_to_the_source(&ydi, "main", &statement_lines(&source));
        assert_eq!(
            ydi.functions.len(),
            declared.len() + 1,
            "{name}: the table has the functions the source declares and main, and it has {:?}",
            ydi.functions
                .iter()
                .map(|function| function.name.as_str())
                .collect::<Vec<_>>()
        );
    }
}

/// `yev ydi <program>` prints what the file says, and refuses a file it cannot read.
#[test]
fn the_ydi_command_prints_what_the_file_says() {
    let directory = workspace("command");
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, WITH_A_FUNCTION).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .arg("--profile")
        .arg("debug")
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the program builds");
    let printed = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("ydi")
        .arg(&binary)
        .output()
        .expect("the reader runs");
    assert!(
        printed.status.success(),
        "the reader accepts the file the build wrote: {}",
        String::from_utf8_lossy(&printed.stderr)
    );
    let text = String::from_utf8_lossy(&printed.stdout).to_string();
    assert!(
        text.contains(&format!("file {}", source_path.display())),
        "the reader names the source: {text:?}"
    );
    // The counts the reader prints are the file's own, read back through the same parse.
    let file = std::fs::read_to_string(binary.with_extension("ydi")).expect("the file is there");
    let parsed = yev::ydi::parse(&file).expect("the file parses");
    for function in &parsed.functions {
        let printed = text
            .lines()
            .find(|line| line.starts_with(&format!("function {} ", function.name)))
            .unwrap_or_else(|| panic!("the reader names {:?}: {text:?}", function.name));
        assert!(
            printed.contains(&format!("{} instructions", function.instructions))
                && printed.contains(&format!("{} scopes", function.scopes.len()))
                && printed.contains(&format!("{} names", function.variables.len())),
            "the reader prints what the file says for {:?}: {printed}",
            function.name
        );
    }

    // A file this reader does not know is refused with the reason, not printed as if it were YDI.
    let broken = directory.join("broken.ydi");
    std::fs::write(&broken, "YDI 9\nfile \"a.yev\"\n").expect("the file is written");
    let refused = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("ydi")
        .arg(&broken)
        .output()
        .expect("the reader runs");
    assert!(
        !refused.status.success(),
        "a version this reader does not write is refused"
    );
    let stderr = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(
        stderr.contains("this reader knows version"),
        "the refusal names the reason: {stderr:?}"
    );
}

#[test]
fn the_release_build_writes_no_ydi() {
    let directory = workspace("release");
    let source_path = directory.join("program.yev");
    std::fs::write(&source_path, WITH_A_FUNCTION).expect("the program is written");
    let binary = directory.join("program");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source_path)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(build.status.success(), "the program builds");
    assert!(
        !binary.with_extension("ydi").exists(),
        "the release profile writes no YDI, because it carries no line table"
    );
}

#[test]
fn a_file_this_reader_does_not_know_is_an_error_rather_than_a_guess() {
    for text in [
        "",
        // A version this reader does not write: it knows 5.
        "YDI 4\nfile \"a.yev\"\n",
        "YDI 1\nfile a.yev\n",
        "YDI 7\nfile \"a.yev\"\nscope 0\n",
        "YDI 7\nfile \"a.yev\"\nline 0 1\n",
        // A table that does not open with the frame's slot at line 0, and a line 0 that is not the
        // frame's.
        "YDI 7\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 0 1\nframe 16 16\nplace 1 -8 1\n",
        "YDI 7\nfile \"a.yev\"\nfunction \"f\" 2\nscope 0 -\nregion 0 0\nline 1 0\nline 2 0\nframe 16 16\nplace 1 -8 1\n",
        "YDI 7\nfile \"a.yev\"\nfunction \"f\" 3\nscope 0 -\nregion 0 0\nline 0 0\nline 1 1\nline 2 0\nframe 16 16\nplace 1 -8 1\n",
        // A slot past the count the function line gave.
        "YDI 7\nfile \"a.yev\"\nfunction \"f\" 1\nscope 0 -\nregion 0 0\nline 0 0\nline 1 2\nframe 16 16\nplace 1 -8 1\n",
    ] {
        assert!(
            yev::ydi::parse(text).is_err(),
            "this should not parse: {text:?}"
        );
    }
    let ok = "YDI 7\nfile \"a.yev\"\nfunction \"f\" 3\nscope 0 -\nregion 0 0\nline 0 0\nline 1 1\nline 2 2\nframe 16 16\nplace 1 -8 1\n";
    let parsed = yev::ydi::parse(ok).expect("this parses");
    assert_eq!(parsed.functions.len(), 1);
    assert_eq!(parsed.functions[0].lines, vec![(0, 0), (1, 1), (2, 2)]);
}

/// The scopes and the names a function binds: a parameter names the slot of its copy, two bindings
/// of the same constant are two variables each naming a slot that exists, and a binding whose value
/// the lowering computes inside a nested block names that instruction's slot and lives in that
/// block's scope.
#[test]
fn the_file_carries_the_scopes_and_the_names_they_bind() {
    let program = "fn add(a: Int64, b: Int64) -> Int64 {\n    let y: Int64 = a + b;\n    return y;\n}\n\nlet x: Int64 = 5;\nlet z: Int64 = 5;\nif (x > 0) {\n    let w: Int64 = add(x, z);\n    print(w);\n}\n";
    let (_path, ydi) = build_and_read("scopes", program);
    let function = |name: &str| {
        ydi.functions
            .iter()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("YDI names the function {name:?}"))
    };
    let named = |function: &yev::ydi::Function, name: &str| {
        function
            .variables
            .iter()
            .filter(|variable| variable.name == name)
            .map(|variable| (variable.slot, variable.scope, variable.ty.clone()))
            .collect::<Vec<_>>()
    };

    let add = function("add");
    assert_eq!(
        add.scopes.first(),
        Some(&None),
        "the first scope is the function's own"
    );
    assert!(
        add.scopes.iter().skip(1).all(|parent| parent.is_some()),
        "every other scope is inside one: {:?}",
        add.scopes
    );
    assert_eq!(
        named(add, "a"),
        vec![(Some(1), 0, "Int64".to_string())],
        "the parameter names the slot of its copy"
    );
    assert_eq!(
        named(add, "b"),
        vec![(Some(2), 0, "Int64".to_string())],
        "the second parameter names the slot of its copy"
    );
    let y = named(add, "y");
    assert_eq!(y.len(), 1, "y is bound once");
    assert!(
        y[0].0.is_some_and(|slot| slot > 2),
        "y names the slot of the addition and not a parameter copy: {y:?}"
    );

    let main = function("main");
    for name in ["x", "z"] {
        let bindings = named(main, name);
        assert_eq!(bindings.len(), 1, "{name} is bound once: {bindings:?}");
        let (slot, scope, ty) = &bindings[0];
        assert_eq!(*scope, 0, "{name} is bound in the file's own scope");
        assert_eq!(ty, "Int64", "{name} is an Int64");
        assert!(
            slot.is_some_and(|slot| slot > 0 && slot < main.instructions),
            "{name} names a slot the function has: {bindings:?}"
        );
    }
    let w = named(main, "w");
    assert_eq!(w.len(), 1, "w is bound once");
    let (w_slot, w_scope, _) = &w[0];
    assert_ne!(*w_scope, 0, "w is bound inside the block");
    let scope_at = |slot: usize| -> u32 {
        main.regions
            .iter()
            .rev()
            .find(|(at, _)| *at <= slot)
            .map(|(_, scope)| *scope)
            .unwrap_or_else(|| panic!("slot {slot} is in a region"))
    };
    assert_eq!(
        scope_at(w_slot.expect("w has a slot")),
        *w_scope,
        "the region at w's slot is the scope w was bound in"
    );
    assert_ne!(
        scope_at(1),
        *w_scope,
        "the first slot is not in the block's scope"
    );
    assert_eq!(
        main.regions.first(),
        Some(&(0, 0)),
        "the frame is in the function's own scope"
    );
    for (slot, scope) in &main.regions {
        assert!(
            *slot < main.instructions,
            "a region starts inside the function: {slot}"
        );
        assert!(
            (*scope as usize) < main.scopes.len(),
            "a region names a scope the tree has"
        );
    }
}

/// Where a value lives, held to the frame the emitter reserved: every place inside the frame, the
/// places in slot order, and the chain a debugger walks — a name, the slot of the instruction that
/// defined it, and the place for that slot.
#[test]
fn the_file_says_where_a_value_lives() {
    let program = "fn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\nlet x: Int64 = add(2, 3);\nprint(x);\n";
    let (_path, ydi) = build_and_read("layout", program);
    for function in &ydi.functions {
        let (bytes, alignment) = function
            .frame
            .unwrap_or_else(|| panic!("{} has a frame", function.name));
        assert!(
            alignment > 0 && bytes % alignment == 0,
            "{}: a {bytes}-byte frame is a whole number of its {alignment}-byte alignment",
            function.name
        );
        let mut previous = None;
        for (slot, place) in &function.places {
            assert!(
                *slot >= 1 && *slot < function.instructions,
                "{}: slot {slot} is inside the function",
                function.name
            );
            if let Some(previous) = previous {
                assert!(
                    slot > &previous,
                    "{}: the places are in slot order: {slot} after {previous}",
                    function.name
                );
            }
            previous = Some(*slot);
            if let yev::ydi::Place::Memory { offset, words } = place {
                assert!(
                    *offset < 0 && *words >= 1,
                    "{}: a place in the frame is below the frame pointer and at least one word",
                    function.name
                );
                assert!(
                    (-*offset) as usize + (words - 1) * 8 <= bytes,
                    "{}: {words} words at {offset} are inside a {bytes}-byte frame",
                    function.name
                );
            }
        }
    }
    // Every slot whose instruction defines a value has exactly one place, and every other slot has
    // none: which slots those are is a fact of the module, so the test lowers it and asks.
    let source = yev::source::Source::new("layout.yev", program);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    for function in &ydi.functions {
        let lowered = module
            .functions
            .iter()
            .find(|lowered| lowered.name == function.name)
            .unwrap_or_else(|| panic!("the module has {:?}", function.name));
        let mut defining: Vec<usize> = Vec::new();
        let mut slot = 1usize;
        for block in &lowered.blocks {
            for inst in &block.insts {
                if inst.defined().is_some() {
                    defining.push(slot);
                }
                slot += 1;
            }
        }
        let placed: Vec<usize> = function.places.iter().map(|(at, _)| *at).collect();
        assert_eq!(
            placed, defining,
            "{}: a place line exists for a slot whose instruction defines a value and for no other",
            function.name
        );
    }
    // The chain a debugger walks for `add`'s parameter: the name names a slot, and that slot has a
    // place, and the place is in the frame because a parameter is copied into it.
    let add = ydi
        .functions
        .iter()
        .find(|function| function.name == "add")
        .expect("add is in the file");
    let parameter = add
        .variables
        .iter()
        .find(|variable| variable.name == "a")
        .expect("a is bound");
    let slot = parameter.slot.expect("a names a slot");
    let place = add
        .places
        .iter()
        .find(|(at, _)| *at == slot)
        .unwrap_or_else(|| panic!("slot {slot} has a place"));
    assert!(
        matches!(place.1, yev::ydi::Place::Memory { .. }),
        "a parameter lives in the frame: {place:?}"
    );
}

/// The rule the record states, walked from the file alone: at a stop on a slot, a name resolves to
/// the binding in the innermost scope containing that slot whose defining slot is at or before it,
/// and of two bindings in one scope, the later.
fn resolve(function: &yev::ydi::Function, slot: usize, name: &str) -> Option<(usize, u32)> {
    let scope = function
        .regions
        .iter()
        .rev()
        .find(|(at, _)| *at <= slot)
        .map(|(_, scope)| *scope)?;
    let mut chain = vec![scope];
    let mut current = scope;
    while let Some(Some(parent)) = function.scopes.get(current as usize) {
        chain.push(*parent);
        current = *parent;
    }
    let mut best: Option<(usize, usize, u32)> = None;
    for variable in &function.variables {
        if variable.name != name {
            continue;
        }
        let Some(bound) = variable.slot else {
            continue;
        };
        if bound > slot {
            continue;
        }
        let Some(depth) = chain.iter().position(|scope| *scope == variable.scope) else {
            continue;
        };
        let candidate = (depth, bound, variable.scope);
        best = match best {
            None => Some(candidate),
            Some(previous) => {
                let inner = candidate.0 < previous.0
                    || (candidate.0 == previous.0 && candidate.1 > previous.1);
                if inner {
                    Some(candidate)
                } else {
                    Some(previous)
                }
            }
        };
    }
    best.map(|(_, bound, scope)| (bound, scope))
}

/// A name resolves to the binding that has run at the stop, not merely to the innermost scope: a
/// block that binds a name again does not answer for the code before its binding, and the file
/// carries both bindings and the regions that say which scope a slot is in.
#[test]
fn a_name_resolves_to_the_binding_that_has_run_at_that_slot() {
    let program = "let x: Int64 = 1;\n{\n    print(int_text(x));\n    let x: Int64 = 2;\n    print(int_text(x));\n}\nprint(int_text(x));\n";
    let (_path, ydi) = build_and_read("shadowed", program);
    let main = ydi
        .functions
        .iter()
        .find(|function| function.name == "main")
        .expect("main is in the file");
    let bindings: Vec<(Option<usize>, u32)> = main
        .variables
        .iter()
        .filter(|variable| variable.name == "x")
        .map(|variable| (variable.slot, variable.scope))
        .collect();
    assert_eq!(
        bindings.len(),
        2,
        "the outer x and the block's x are both in the file: {bindings:?}"
    );
    let outer = bindings[0];
    let inner = bindings[1];
    assert_ne!(
        outer.1, inner.1,
        "the two bindings are in different scopes: {bindings:?}"
    );
    // The block opens at slot 2, where the outer `x` is the only binding that has run: the inner one
    // is defined later, and a rule without the slot condition would answer with it.
    let first_print = 2;
    assert_eq!(
        resolve(main, first_print, "x"),
        Some((outer.0.expect("the outer x names a slot"), outer.1)),
        "a stop before the inner binding runs resolves to the outer one: {:?}",
        main.variables
    );
    let inner_slot = inner.0.expect("the inner x names a slot");
    assert_eq!(
        resolve(main, inner_slot + 1, "x"),
        Some((inner_slot, inner.1)),
        "a stop after the inner binding runs resolves to it"
    );
    assert_eq!(
        resolve(main, main.instructions - 1, "x"),
        Some((outer.0.expect("the outer x names a slot"), outer.1)),
        "after the block the outer binding is the one in scope again"
    );
}

/// The file names every spawn site and the function a task started there runs.
///
/// The slots are the spawn instructions and not the calls around them: the test reads the slots out
/// of the module's own instructions and holds the file to them, so a writer that named a slot one
/// off, or named a site twice, fails here. Watched failing by numbering the site from the
/// instruction after it.
#[test]
fn the_file_names_every_spawn_site_and_the_function_it_starts() {
    let program = "fn work() {\n    print(\"child\");\n}\n\nfn other() {\n    print(\"second\");\n}\n\n\
                   let a = spawn(work);\njoin(a);\nlet b = spawn(other);\njoin(b);\nprint(\"parent\");\n";
    let (_path, ydi) = build_and_read("tasks", program);
    let source = yev::source::Source::new("program.yev".to_string(), program.to_string());
    let compiled = yev::compile(&source).expect("the program compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let mut expected: Vec<(usize, String)> = Vec::new();
    for function in &module.functions {
        let mut slot = 1usize;
        for block in &function.blocks {
            for inst in &block.insts {
                if let yev::yir::Inst::Spawn {
                    function: started, ..
                } = inst
                {
                    expected.push((slot, started.clone()));
                }
                slot += 1;
            }
        }
    }
    let written: Vec<(usize, String)> = ydi
        .functions
        .iter()
        .flat_map(|function| function.tasks.clone())
        .collect();
    assert_eq!(
        written, expected,
        "the file's task lines are the module's spawn instructions, slot for slot"
    );
    // The bijection, both ways, rather than a number: every site the file names is a spawn
    // instruction of the module at that slot, and every spawn instruction of the module is a site
    // the file names. A site number is the slot the spawn sits at, so the numbers come out of the
    // program and not out of an allocation order: a commit that moves where a site is emitted
    // changes the number and this still holds, and a site with no spawn behind it, or a spawn with
    // no site, fails here.
    assert_eq!(
        written, expected,
        "the file's sites and the module's spawn instructions are the same set"
    );
    assert_eq!(
        written.len(),
        module
            .functions
            .iter()
            .flat_map(|function| function.blocks.iter())
            .flat_map(|block| block.insts.iter())
            .filter(|inst| matches!(inst, yev::yir::Inst::Spawn { .. }))
            .count(),
        "every spawn instruction in the module is a site in the file"
    );
    let mut numbers: Vec<usize> = written.iter().map(|(slot, _)| *slot).collect();
    let distinct = numbers.len();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), distinct, "no two spawns share a site number");
    assert!(
        written.iter().all(|(slot, _)| *slot > 0),
        "no spawn sits at slot 0, which is the frame"
    );
    // What the program writes, in the order it writes it, without a number: the two sites name
    // `work` then `other` and there are exactly two of them. The slots come from the module above,
    // so a commit that moves where a site is emitted changes the number and leaves this holding.
    assert_eq!(
        written
            .iter()
            .map(|(_, started)| started.as_str())
            .collect::<Vec<_>>(),
        vec!["work", "other"],
        "the two sites name the functions the program spawns, in the order it spawns them"
    );
    // A task line names a function the file describes, and every function it names is one this file
    // has a table for: a reader that followed a name with no table would have nowhere to go.
    for (_, started) in &written {
        assert!(
            ydi.functions
                .iter()
                .any(|function| &function.name == started),
            "the file describes the function a task starts: {started}"
        );
    }
}

/// A task line is refused when it names a function the file does not describe, when it sits at slot
/// 0, and when the sites are out of slot order.
///
/// The column is a name where every other column is a number, so the reader holds it: a file that
/// named a function it does not describe would send a debugger to a table that is not there.
#[test]
fn a_task_line_that_names_nothing_the_file_describes_is_refused() {
    let header = "YDI 7\nfile \"program.yev\"\nfunction \"work\" 5\nline 0 0\nscope 0 -\nregion 0 0\nframe 16 16\n";
    let refused = |body: &str| {
        let text = format!("{header}{body}");
        yev::ydi::parse(&text).expect_err("the reader refuses this")
    };
    let unknown = refused("task 1 \"nowhere\"\n");
    assert!(
        unknown.contains("nowhere") && unknown.contains("no function of that name"),
        "the refusal names the function the file does not have: {unknown}"
    );
    let at_zero = refused("task 0 \"work\"\n");
    assert!(
        at_zero.contains("slot 0"),
        "the refusal names the slot: {at_zero}"
    );
    let backwards = refused("task 2 \"work\"\ntask 1 \"work\"\n");
    assert!(
        backwards.contains("after one at slot"),
        "the refusal names the order: {backwards}"
    );
}

/// The record states where the identity word sits, and the prologue writes it there.
///
/// The number is the kind that drifts: a paragraph saying one offset and an emitter writing another
/// would both look right on their own. So this reads the record's sentence, takes the offset out of
/// it, and holds it to the constant the emitter uses — and then holds the emitted assembly to the
/// same number, in every function of a program that spawns. Watched failing by moving the constant
/// one word.
#[test]
fn the_record_states_the_frame_word_that_holds_the_task_and_the_prologue_writes_it_there() {
    let record = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ydi.md"),
    )
    .expect("the record is there");
    let stated = record
        .lines()
        .find_map(|line| {
            let rest = line.strip_prefix("- The task a frame runs in sits at ")?;
            rest.split(' ')
                .next()
                .map(|token| token.trim_end_matches(','))
        })
        .expect("the record states the offset of the task word");
    assert_eq!(
        stated,
        format!("{}(%rbp)", yev::native::TASK_WORD),
        "the record states the offset the emitter writes"
    );
    let program = "fn work() {\n    print(\"child\");\n}\n\nlet a = spawn(work);\njoin(a);\n";
    let source = yev::source::Source::new("program.yev".to_string(), program.to_string());
    let compiled = yev::compile(&source).expect("the program compiles");
    let module = yev::lower::lower(compiled.program(), compiled.source()).expect("it lowers");
    let assembly = yev::native::assembly(&module).expect("the emitter reaches it");
    let prologue = format!(
        "    mov yev_task(%rip), %rax\n    mov %rax, {}(%rbp)\n",
        yev::native::TASK_WORD
    );
    assert_eq!(
        assembly.matches(&prologue).count(),
        module.functions.len(),
        "every function's prologue writes the identity at the stated word, and the root frame does too"
    );
    // The identity a spawn answers is the queue's tail plus one, taken after the tail is checked
    // against the room the queue has: the program itself is 0 and no task is the root's, and the
    // number a task runs in is the number `spawn` handed back. The check is the sequence, not a
    // single instruction, because the counter moved from a symbol of its own to the queue's tail
    // and the property is what has to survive that.
    assert!(
        assembly.contains("    mov yev_task_tail(%rip), %rax\n    cmp $")
            && assembly.contains("    add $1, %rax\n    mov %rax, yev_task_tail(%rip)\n"),
        "the identity a spawn answers is the queue's tail plus one, so no task is the root's 0"
    );
    assert!(
        !assembly.contains("yev_task_next"),
        "the counter is the queue's tail, and a second counter beside it would be two numbers for \
         one identity"
    );
    // The drain runs a task in the task's identity and gives the caller's back afterwards: it holds
    // the parent's identity in a register of its own across the task and restores it, rather than
    // reading the caller's frame word again, so a task that fails cannot leave the run in the
    // child's identity.
    assert!(
        assembly.contains("    mov yev_task(%rip), %r12\n")
            && assembly.contains("    mov %r12, yev_task(%rip)\n"),
        "the drain saves the caller's identity and restores it after the task"
    );
}

/// Build the program from its own assembly and run it: what it wrote, and how it ended.
///
/// The identity a task runs in and the site a failure names are facts about a run, not about the
/// file's text, so the tests that hold them need a program that actually ran. The build and the run
/// live in `common`, so every test that starts a program it wrote goes through the one helper that
/// retries a busy executable.
fn ran(name: &str, program: &str) -> common::Ran {
    let source = yev::source::Source::new(format!("{name}.yev"), program.to_string());
    let compiled = yev::compile(&source).unwrap_or_else(|diagnostic| {
        panic!(
            "{name}: it compiles: {}: {}",
            diagnostic.code, diagnostic.message
        )
    });
    let module = yev::lower_optimised(&compiled).unwrap_or_else(|diagnostic| {
        panic!(
            "{name}: it lowers: {}: {}",
            diagnostic.code, diagnostic.message
        )
    });
    let assembly = yev::native::assembly(&module).unwrap_or_else(|diagnostic| {
        panic!(
            "{name}: the emitter reaches it: {}: {}",
            diagnostic.code, diagnostic.message
        )
    });
    common::build_and_run(name, &assembly).unwrap_or_else(|reason| panic!("{name}: {reason}"))
}

#[test]
fn a_run_numbers_the_program_zero_and_the_tasks_it_starts_one_then_two() {
    // The identity is what a debugger shows for a frame and what a failure names, so a run where the
    // program is not 0, or where two tasks share a number, is the failure the tool exists to make
    // impossible. Two tasks that both run, in the order they were spawned.
    let program =
        "fn first() {\n    print(\"first\");\n}\n\nfn second() {\n    print(\"second\");\n}\n\n\
                   let a = spawn(first);\njoin(a);\nlet b = spawn(second);\njoin(b);\n";
    let run = ran("identity", program);
    assert_eq!(run.status, 0, "the run ends cleanly: {}", run.stopped);
    assert_eq!(
        run.output, "first\nsecond\n",
        "both tasks ran, in the order they were spawned"
    );
    // The identities themselves: a task that fails names the task it runs in and the one that
    // spawned it, and the program's own frame is 0, so a failure in the first task the run starts
    // names 1 and says the program started it.
    let naming = "fn boom() {\n    panic(\"bang\");\n}\n\nlet t = spawn(boom);\njoin(t);\n";
    let failed = ran("identity-names", naming);
    assert_eq!(
        failed.status, 1,
        "a task that fails stops the run: {} {}",
        failed.output, failed.stopped
    );
    assert!(
        failed.stopped.contains("in task 1, spawned by the program"),
        "the first task the run starts is 1 and the program is 0: {}",
        failed.stopped
    );
}

#[test]
fn a_run_that_queues_more_tasks_than_it_holds_is_refused_by_name() {
    // The queue holds `TASKS` tasks and the check runs before the tail moves, so the largest
    // identity a spawn takes is `TASKS` and the three arrays, each `TASKS + 1` entries, are in
    // bounds at it. What this holds is the refusal: a program that keeps spawning stops and says
    // which rule it broke, rather than writing past the arrays.
    let tasks = yev::native::TASKS;
    let program = format!(
        "fn work() {{\n}}\n\nvar i = 0;\nwhile (i < {}) {{\n    let t = spawn(work);\n    i = i + 1;\n}}\n",
        tasks + 1
    );
    let run = ran("room", &program);
    assert_eq!(
        run.status, 1,
        "the run stops rather than ending cleanly: {} {}",
        run.output, run.stopped
    );
    assert!(
        run.stopped.contains(yev::native::TASK_ROOM),
        "the refusal names itself: {}",
        run.stopped
    );
    // Both numbers the sentence states: the room the run has, and the identity the refused spawn
    // would have taken. A sentence that names neither is what this replaced.
    assert!(
        run.stopped.contains(&format!(
            "it holds {tasks}, and this spawn is {}",
            tasks + 1
        )),
        "the sentence names the room and the spawn it refused: {}",
        run.stopped
    );
}

/// A name assigned more than once is one entry per binding, not one entry for the first: a name a loop
/// reassigns holds a different value on every pass, and a reader that knows only the first binding
/// cannot say where the name lives after that pass.
#[test]
fn a_name_assigned_more_than_once_has_one_entry_per_binding() {
    let program = "var n = 0;\nwhile (n < 3) {\n    n = n + 1;\n}\nprint(n);\n";
    let (_, ydi) = build_and_read("bindings", program);
    let entries: Vec<&yev::ydi::Variable> = ydi
        .functions
        .iter()
        .flat_map(|function| function.variables.iter())
        .filter(|variable| variable.name == "n")
        .collect();
    assert!(
        entries.len() >= 2,
        "the record kept one binding of a name assigned twice: {entries:?}"
    );
    let mut slots: Vec<usize> = entries
        .iter()
        .filter_map(|variable| variable.slot)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    assert!(
        slots.len() >= 2,
        "every entry of the name names the same slot: {entries:?}"
    );
}

/// A name bound by copying a value that already exists is bound where its own `let` is, not where that
/// value was made: the two entries name one slot and two binding slots, which is what a stop needs to
/// tell the second name from the first.
#[test]
fn a_copy_is_bound_where_its_own_let_is_and_not_where_the_value_was_made() {
    let program = "struct Point { x: Int64, y: Int64 }\n\nlet at = Point(1, 2);\nlet after = at;\nprint(after.x);\n";
    let (_, ydi) = build_and_read("copy-binding", program);
    let entries: Vec<&yev::ydi::Variable> = ydi
        .functions
        .iter()
        .flat_map(|function| function.variables.iter())
        .filter(|variable| variable.name == "at" || variable.name == "after")
        .collect();
    assert_eq!(
        entries.len(),
        2,
        "the record does not name both bindings: {entries:?}"
    );
    let at = entries
        .iter()
        .find(|variable| variable.name == "at")
        .expect("the first binding is recorded");
    let after = entries
        .iter()
        .find(|variable| variable.name == "after")
        .expect("the copy is recorded");
    assert_eq!(
        at.slot, after.slot,
        "the copy is not the same value, so the record changed shape: {at:?} and {after:?}"
    );
    let (Some(at_bound), Some(after_bound)) = (at.bound, after.bound) else {
        panic!("a binding slot is missing: {at:?} and {after:?}");
    };
    assert!(
        after_bound > at_bound,
        "the copy is recorded as bound where the value was made: {at:?} and {after:?}"
    );
}
