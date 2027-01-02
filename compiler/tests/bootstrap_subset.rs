//! The subset of YEV the compiler source may use, held to the toolchain (part 31 §31.8).
//!
//! `docs/bootstrap/subset.md` states the subset. Two of its claims can be checked today, before any
//! of the compiler is written in YEV: that every word it lists as refused is refused by this
//! compiler, and that a program written only in the constructs it permits compiles and runs. The
//! third - that the source stays inside the subset - arrives with the source.

use std::process::Command;

use yev::source::Source;

#[path = "common/mod.rs"]
mod common;

/// A program using every construct the subset permits, and nothing else: the types `Int64`, `Bool`
/// and `String`, a struct, an enum with a payload and a `match` over its cases, a function with
/// parameters and a return, recursion, `let`/`var` and assignment, `if`/`else`, `while` with `break`
/// and `continue`, `loop`, `guard`, `defer`, a bare block, a list built from its values with its
/// length, its positions read and a value pushed onto it, a `for` over a list and a `for` over a
/// `range`, `some`, `none`, `??`, arithmetic, comparison, `&&`, `!` and `print`.
const PROBE: &str = r#"
struct Pair {
    left: Int64,
    right: Int64,
}

enum Token {
    Word,
    Number(value: Int64),
}

fn describe(token: Token) -> String {
    match token {
        when Word { return "word"; }
        when Number(n) { return "number"; }
    }
}

fn count_down(n: Int64) -> Int64 {
    if (n <= 0) {
        return 0;
    }
    return 1 + count_down(n - 1);
}

fn positive(values: List<Int64>) -> Int64 {
    var index: Int64 = 0;
    while (index < len(values)) {
        var value: Int64 = values[index];
        index = index + 1;
        if (value <= 0) {
            continue;
        }
        return value;
    }
    return 0;
}

fn answer_or(maybe: ?Int64, fallback: Int64) -> Int64 {
    guard fallback >= 0 else {
        return 0;
    }
    return maybe ?? fallback;
}

fn with_defer(n: Int64) -> Int64 {
    defer {
        print("leaving");
    }
    return n + 1;
}

fn doubled(values: List<Int64>) -> List<Int64> {
    var out: List<Int64> = [];
    for (value in values) {
        out = push(out, value * 2);
    }
    return out;
}

fn run() {
    var values: List<Int64> = [1, 2, 3];
    var pair: Pair = Pair(1, 2);
    var total: Int64 = pair.left + pair.right;
    var index: Int64 = 0;
    loop {
        if (index >= len(values)) {
            break;
        }
        if (index == 1) {
            index = index + 1;
            continue;
        }
        total = total + values[index];
        index = index + 1;
    }
    for (value in values) {
        total = total + value;
    }
    for (step in range(0, 3)) {
        total = total + step;
    }
    {
        var inner: Int64 = 1;
        total = total + inner;
    }
    var grown: List<Int64> = doubled(values);
    var flag: Bool = total > 0 && !(len(grown) == 0);
    var maybe: ?Int64 = some(total);
    print(describe(Word));
    print(describe(Number(3)));
    print(total + count_down(3) + positive(values) + answer_or(maybe, 0) + with_defer(1));
    if (flag) {
        print("flag holds");
    }
    // The text builtins and the read, which the lexer in YEV is written with: a text's length, one
    // of its bytes, a slice of it, and the bytes of a file - or `none` when the path names none.
    var word: String = "yev";
    print(text_length(word));
    print(text_byte(word, 1));
    print(text_slice(word, 0, 2));
    var absent: ?List<Int64> = read_bytes("/yev/probe/absent");
    print(len(absent ?? [7]));
    // The byte sink, which the assembler in YEV is written with: six bytes written to a file the
    // probe names, each one the byte it is rather than a character of a text.
    {
        let sink = create("bytes.bin");
        write_bytes(sink, [0, 127, 128, 195, 255, 10]);
    }
    print("bytes written");
    // Two texts compared, and compared at run time: `text_slice` answers a text the compiler
    // cannot fold, so the comparison is machine code rather than a constant answer worked out
    // while the program was built. The lexer decides whether a payload is the one it expected this
    // way. Joining two texts is not in the subset yet: the back end has no routine for it.
    // The join's operands come from `text_slice`, which the compiler cannot fold, so the answer is
    // the runtime's routine and not a text worked out while the program was built.
    let half: String = text_slice(word, 0, 2);
    let joined: String = half + "!";
    print(joined);
    let whole: String = text_slice(word, 0, 3);
    let short: String = text_slice(word, 0, 2);
    if (whole == "yev") {
        print("compared holds");
    }
    if (short == "yev") {
        print("compared wrongly");
    }
}

run();
"#;

/// The words the document lists as refused today, each with a program that uses it.
const REFUSED: &[(&str, &str)] = &[
    ("throws", "fn f() throws { }"),
    ("try", "fn run() { try { } }"),
    ("catch", "fn run() { catch { } }"),
    ("finally", "fn run() { finally { } }"),
    ("throw", "fn run() { throw 1; }"),
    ("class", "class Point { }"),
    ("interface", "interface Shape { }"),
    ("union", "union Value { }"),
    ("alias", "alias Name = Text;"),
    ("extends", "record A extends B { }"),
    ("implements", "record A implements B { }"),
    (
        "operator",
        "operator + (a: Int64, b: Int64) -> Int64 { return a; }",
    ),
    ("init", "fn init() { }"),
    ("yield", "fn f() { yield 1; }"),
    ("select", "fn run() { select { } }"),
    ("isolate", "isolate { }"),
    ("unsafe", "fn run() { unsafe { } }"),
];

#[test]
fn a_program_inside_the_subset_compiles_and_runs() {
    let source = Source::new("probe.yev".to_string(), PROBE.to_string());
    let compiled = yev::compile(&source).expect("the subset's constructs compile");
    let module = yev::lower_optimised(&compiled).expect("they lower");
    let assembly = yev::native::assembly(&module).expect("they reach the back end");
    assert!(!assembly.is_empty(), "the probe reaches the back end");
    // The join row is held by the runtime's routine, not by a fold: if the compiler folded the
    // probe's join there would be no call here, and the row would pass with the back end doing
    // nothing. This is the assertion that keeps that from happening quietly.
    assert!(
        assembly.contains("call yev_text_join"),
        "the probe's join reaches the runtime's routine"
    );
    // The run is the binary's, not the interpreter's. A row of the subset table claims the back end
    // reaches a construct, and assembly that is not empty does not hold that claim: only a program
    // built by `yev build` and run says the construct reached the back end and did what the source
    // said. The path is the one a reader runs (docs/bootstrap/subset.md).
    let directory = common::scratch();
    let case = directory.join("probe.yev");
    std::fs::write(&case, PROBE).expect("the probe is written");
    let binary = directory.join("probe");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&case)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the compiler runs");
    assert!(
        build.status.success(),
        "the probe builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = common::output(&binary, Some(&directory)).expect("the probe runs");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        run.status.success(),
        "the probe ran to its end: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let printed = String::from_utf8_lossy(&run.stdout).to_string();
    assert!(printed.contains("word"), "the match answered: {printed}");
    assert!(printed.contains("number"), "the match answered: {printed}");
    assert!(
        printed.contains("leaving"),
        "the defer block ran: {printed}"
    );
    assert!(printed.contains("flag holds"), "the flag held: {printed}");
    assert!(
        printed.contains("101"),
        "text_byte answered the byte of `e`: {printed}"
    );
    assert!(
        printed.contains("ye"),
        "text_slice answered the first two bytes: {printed}"
    );
    assert!(
        printed.contains("ye!"),
        "the joined text is both texts one after the other: {printed}"
    );
    assert!(
        printed.contains("compared holds"),
        "two texts compared equal when they hold the same bytes: {printed}"
    );
    assert!(
        !printed.contains("compared wrongly"),
        "two texts that differ did not compare equal: {printed}"
    );
    assert!(
        printed.contains("40"),
        "the arithmetic came to 40: {printed}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn every_word_the_subset_refuses_is_refused_by_this_compiler() {
    let mut accepted = Vec::new();
    for (word, program) in REFUSED {
        let source = Source::new(format!("{word}.yev"), program.to_string());
        match yev::compile(&source) {
            Ok(_) => accepted.push(*word),
            Err(diagnostic) => assert!(
                !diagnostic.code.is_empty(),
                "`{word}` is refused with a code: {}",
                diagnostic.message
            ),
        }
    }
    assert!(
        accepted.is_empty(),
        "these words are listed as refused and this compiler accepts them: {accepted:?}"
    );
}
