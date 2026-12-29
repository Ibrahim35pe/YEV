//! The analysis reaches the instruction it is about.
//!
//! `compiler/src/unique.rs` decides which `push` may grow its list where it is; this holds the
//! lowering to that decision, so a rule that answered correctly and was never read would fail here
//! rather than look finished.

use yev::source::Source;
use yev::yir::Inst;

fn in_place(text: &str) -> Vec<bool> {
    let source = Source::new("unique.yev", text);
    let compiled = yev::compile(&source).expect("the program compiles");
    let module =
        yev::lower::lower(compiled.program(), compiled.source()).expect("the program lowers");
    let mut flags: Vec<bool> = Vec::new();
    for function in &module.functions {
        for block in &function.blocks {
            for instruction in &block.insts {
                if let Inst::Append { in_place, .. } = instruction {
                    flags.push(*in_place);
                }
            }
        }
    }
    flags
}

#[test]
fn a_push_that_may_grow_in_place_says_so() {
    let flags = in_place(
        "fn f(text: String) -> List<String> {\n    var out: List<String> = [];\n    var i: Int64 = 0;\n    while (i < text_length(text)) {\n        if (text_byte(text, i) == 10) {\n            out = push(out, text_slice(text, i, i));\n        }\n        i = i + 1;\n    }\n    return out;\n}\n\nprint(len(f(\"a\")));\n",
    );
    assert_eq!(flags, vec![true], "the accumulator may grow in place");
}

#[test]
fn a_push_on_a_list_another_name_holds_does_not() {
    let flags = in_place(
        "fn f() -> Int64 {\n    var xs: List<Int64> = [1];\n    var seen: List<Int64> = xs;\n    xs = push(xs, 2);\n    return len(seen) + len(xs);\n}\n\nprint(f());\n",
    );
    assert_eq!(flags, vec![false], "another name reads the list");
}
