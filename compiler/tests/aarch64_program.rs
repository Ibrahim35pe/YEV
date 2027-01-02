//! A program that only exits, through this repository's own assembler, object writer and linker,
//! and then actually run.
//!
//! This is the smoke test for the target. There is no host assembler for AArch64 on this machine,
//! so every step from the text to the bytes is the repository's own code, and the only thing that
//! can say whether the chain is sound is running what it produced.

use std::process::Command;

use yev::target::Machine;

/// The module a runtime-only test builds its runtime for: a program with no `spawn` in it, so the
/// drain has no site to dispatch to. The constructor takes a module because the drain is the one
/// piece of the runtime whose text depends on the program, and a test that built a runtime without
/// one would be testing a runtime production never builds.
fn module_with_no_spawns() -> yev::yir::Module {
    let source = yev::Source::new("stub.yev", "1;\n");
    let compiled = yev::compile(&source).expect("the stub program is accepted");
    yev::lower_optimised(&compiled).expect("it lowers")
}

#[path = "common/mod.rs"]
mod common;

/// Where a runner for this target can be. The environment names one when the machine has it
/// somewhere unusual; otherwise the two places a Debian install puts it.
fn runner() -> String {
    if let Ok(named) = std::env::var("YEV_QEMU_AARCH64") {
        return named;
    }
    for candidate in ["/usr/bin/qemu-aarch64", "/usr/bin/qemu-aarch64-static"] {
        if std::path::Path::new(candidate).exists() {
            return candidate.to_string();
        }
    }
    panic!(
        "this test runs an AArch64 program and needs a runner for one: set YEV_QEMU_AARCH64, or \
         install qemu-aarch64. It fails rather than skipping, because a chain nobody ran is a \
         chain nobody checked."
    );
}

#[test]
fn a_program_that_only_exits_runs_on_the_target() {
    let text = ".text\n.globl _start\n_start:\n    mov x0, #0\n    mov x8, #93\n    svc #0\n";
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object =
        yev::elf::object_for(Machine::AArch64, &assembly).expect("the object writer writes it");
    assert_eq!(
        u16::from_le_bytes([object[18], object[19]]),
        183,
        "the object says it is for AArch64"
    );
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads its own object back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    assert_eq!(
        u16::from_le_bytes([binary[18], binary[19]]),
        183,
        "the program says it is for AArch64"
    );
    let directory = scratch();
    let path = directory.join("exit");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, _) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program exits with the status it asked for"
    );
}

/// The same chain, but the text comes from the emitter rather than from this test's string: the
/// first thing the AArch64 back end produces, assembled and run.
#[test]
fn the_emitted_runtime_runs() {
    let source = yev::Source::new("exit.yev", "print(0);\n");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    assert!(
        text.contains("_start:"),
        "the runtime starts where the kernel enters it: {text}"
    );
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what the emitter wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    std::fs::create_dir_all(&directory).expect("a directory to run in");
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, _) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the emitted runtime runs and exits with the status it asked for"
    );
}

/// A program's own `print`, emitted by the back end, assembled, linked and run.
///
/// This is the first test in which the module decides what the program does: before it, the
/// runtime was written by hand and the emitter ignored the module. The assertion is the exact text
/// the program wrote, one value at a time, so a failure names the value that failed.
#[test]
fn a_program_that_prints_runs_and_writes_its_number() {
    for (source, expected) in [
        ("print(0);\n", "0\n"),
        ("print(42);\n", "42\n"),
        ("print(\"hello\");\n", "hello\n"),
        ("print(\"a b\");\n", "a b\n"),
        ("print(\"tab\\there\");\n", "tab\there\n"),
        ("print(\"no\u{a0}break\");\n", "no\u{a0}break\n"),
        ("print(true);\n", "true\n"),
        ("print(false);\n", "false\n"),
    ] {
        let source = yev::Source::new("print.yev", source);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("the module lowers");
        let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
        let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
        let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
        let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
            .expect("the linker reads it back");
        let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
            .expect("the linker links it");
        let directory = scratch();
        std::fs::create_dir_all(&directory).expect("a directory to run in");
        let path = directory.join("program");
        std::fs::write(&path, &binary).expect("the program is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("the program is marked runnable");
        }
        let (status, written) = start(&path);
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(written, expected, "the program writes its number as digits");
        assert_eq!(status, Some(0), "and exits with the status it asked for");
    }
}

/// A value that arrives from outside the routine that prints it.
///
/// Everything before this printed a constant the source wrote. Here the value crosses a call: it is
/// built in one function, passed in an argument register, stored in the callee's frame, and printed
/// there - which is the whole of the path a program's data takes.
#[test]
fn a_value_passed_across_a_call_is_what_gets_printed() {
    let cases = [
        ("fn show(x: Int64) { print(x); }\nshow(42);\n", "42\n"),
        ("fn show(x: Int64) { print(x); }\nshow(0);\n", "0\n"),
        (
            "fn add(a: Int64, b: Int64) -> Int64 { return a + b; }\nprint(add(1, 2));\n",
            "3\n",
        ),
        (
            "fn twice(x: Int64) -> Int64 { return x + x; }\nprint(twice(21));\n",
            "42\n",
        ),
        (
            "fn mul(a: Int64, b: Int64) -> Int64 { return a * b; }\nprint(mul(6, 7));\n",
            "42\n",
        ),
        (
            "fn sub(a: Int64, b: Int64) -> Int64 { return a - b; }\nprint(sub(50, 8));\n",
            "42\n",
        ),
    ];
    for (source, expected) in cases {
        let source = yev::Source::new("call.yev", source);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("the module lowers");
        let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
        let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
        let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
        let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
            .expect("the linker reads it back");
        let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
            .expect("the linker links it");
        let directory = scratch();
        std::fs::create_dir_all(&directory).expect("a directory to run in");
        let path = directory.join("program");
        std::fs::write(&path, &binary).expect("the program is written");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("the program is marked runnable");
        }
        let (status, written) = start(&path);
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(
            written, expected,
            "the program writes the value that crossed the call"
        );
        assert_eq!(status, Some(0), "and exits with the status it asked for");
    }
}

/// The two things the back end refuses, each naming the real cause rather than a symptom.
#[test]
fn a_print_of_two_values_and_a_function_out_of_registers_are_refused_by_name() {
    // A function of nine parameters is the claim that still holds: the first eight arrive in
    // registers and the ninth would go on the stack, which this back end does not write. The
    // two-value print this test used to refuse is written now.
    let source = yev::Source::new(
        "nine.yev",
        "fn f(a: Int64, b: Int64, c: Int64, d: Int64, e: Int64, f: Int64, g: Int64, h: Int64, i: Int64) -> Int64 {\n    return i;\n}\nprint(f(1, 2, 3, 4, 5, 6, 7, 8, 9));\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert!(
        refused.message.contains("stack") || refused.message.contains("parameter 8"),
        "the refusal does not name what it cannot pass: {}",
        refused.message
    )
}

/// A parameter's kind is its type, not the register it arrived in: a `Bool` parameter prints the word
/// the value stands for, where the register's number used to print as `1`.
#[test]
fn a_bool_parameter_prints_the_word_it_stands_for() {
    let source = yev::Source::new(
        "bool-parameter.yev",
        "fn show(b: Bool) { print(b); }\nshow(true);\nshow(false);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native_arm64::assembly(&module).expect("the emitter writes it");
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&assembly, "bool-parameter", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(&source.text).as_str(), ""),
        "a Bool parameter is not the word it stands for"
    );
}

/// A loop runs: `var i = 0; while (i < 3) { print(i); i = i + 1; }` lowers to a join at the loop
/// head with a `Phi` carrying the counter, and the counter has to come out as 0, 1, 2 and stop. Until
/// this patch the program was refused for the `Phi`, so this is the first loop of any kind to run on
/// this target.
#[test]
fn a_while_loop_runs_and_counts() {
    let directory = scratch();
    let source = "var i = 0;\nwhile (i < 3) { print(i); i = i + 1; }\n";
    let (status, written, said) = run_source(source, &directory, "while-loop");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(source).as_str(), ""),
        "the loop did not count from zero to two and stop"
    );
}

/// An `if` whose arms assign the same name and whose join reads it: the join's value comes from one
/// of two blocks, which is the branch-join shape of a `Phi`, and the answer has to be the arm taken.
#[test]
fn a_value_from_two_branches_is_the_arm_taken() {
    let directory = scratch();
    let source = "fn f(b: Bool) -> Int64 { var x = 0; if (b) { x = 1; } return x; }\n\
                  print(f(true));\nprint(f(false));\n";
    let (status, written, said) = run_source(source, &directory, "if-join");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(source).as_str(), ""),
        "the join did not take the value of the arm that ran"
    );
}

/// Two branches in one function, whose joins depend on both: the edge label a conditional jump uses
/// has to land on that block's own edge, not on another block's and not on the next routine's. A
/// label that landed elsewhere would run the other edge's stores and give a wrong number rather than
/// a crash, which is why the four answers are all different.
#[test]
fn two_branches_in_one_function_take_their_own_edges() {
    let directory = scratch();
    let source = "fn f(a: Bool, b: Bool) -> Int64 {\n\
                  \x20   var x = 0;\n\
                  \x20   if (a) { x = 1; }\n\
                  \x20   if (b) { x = x + 10; }\n\
                  \x20   return x;\n\
                  }\n\
                  print(f(true, true));\nprint(f(true, false));\n\
                  print(f(false, true));\nprint(f(false, false));\n";
    let (status, written, said) = run_source(source, &directory, "two-branches");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(source).as_str(), ""),
        "a branch took the wrong edge"
    );
}

#[test]
fn the_exact_decimal_of_a_binary_value_is_the_digits_and_the_point() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::float_expand());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   adr x0, yev_pf_exact\n\
         \x20   mov x1, #5\n\
         \x20   mov x2, #1\n\
         \x20   neg x2, x2\n\
         \x20   bl yev_pf_expand\n\
         \x20   cmp x0, #2\n\
         \x20   b.ne yev_check_failed\n\
         \x20   cmp x1, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x3, yev_pf_exact\n\
         \x20   ldrb w4, [x3]\n\
         \x20   cmp x4, #53\n\
         \x20   b.ne yev_check_failed\n\
         \x20   ldrb w4, [x3, #1]\n\
         \x20   cmp x4, #50\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_exact\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #3\n\
         \x20   bl yev_pf_expand\n\
         \x20   cmp x0, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   cmp x1, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x3, yev_pf_exact\n\
         \x20   ldrb w4, [x3]\n\
         \x20   cmp x4, #56\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_exact\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #1\n\
         \x20   neg x2, x2\n\
         \x20   bl yev_pf_expand\n\
         \x20   cmp x0, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   cmp x1, #0\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x3, yev_pf_exact\n\
         \x20   ldrb w4, [x3]\n\
         \x20   cmp x4, #53\n\
         \x20   b.ne yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         .bss\n\
         yev_pf_exact:\n\
         \x20   .space 900\n",
    );
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&text, "expand", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "the expansion is not the digits and the point the arithmetic gives: {written} / {said}"
    );
}

#[test]
fn two_exact_decimals_compare_by_their_point_then_their_digits() {
    // The bytes are least significant first, the way `yev_pf_expand` writes them, so `"25"` is the
    // digits 5 then 2 from the top and the value is `52` scaled by `10^(point - length)`. The last
    // pair is the one that says a position past a string's length reads as zero on the right: `0.5`
    // and `0.50` are one number, and a comparison that padded on the left called them different.
    let pairs: [(&str, u32, i32, &str, u32, i32, i32); 6] = [
        ("25", 2, 1, "5", 1, 0, 1),
        ("5", 1, 0, "25", 2, 1, -1),
        ("25", 2, 1, "25", 2, 1, 0),
        ("2", 1, 1, "3", 1, 1, -1),
        ("5", 1, 0, "05", 2, 0, 0),
        ("1", 1, 1, "10", 2, 1, 1),
    ];
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::float_compare());
    text.push_str(".globl _start\n_start:\n");
    for (index, (_, a_length, a_point, _, b_length, b_point, expected)) in pairs.iter().enumerate()
    {
        // A negative answer is compared against one built in a register: the immediate field a `cmp`
        // takes has no sign in it, which is the same reason the routine builds its own -1.
        let expected = if *expected < 0 {
            "    mov x6, #1\n    neg x6, x6\n    cmp x0, x6\n".to_string()
        } else {
            format!("    cmp x0, #{expected}\n")
        };
        text.push_str(&format!(
            "    adr x0, yev_pair_a_{index}\n    mov x1, #{a_length}\n    mov x2, #{a_point}\n\
                 adr x3, yev_pair_b_{index}\n    mov x4, #{b_length}\n    mov x5, #{b_point}\n\
                 bl yev_pf_compare\n{expected}    b.ne yev_check_failed\n"
        ));
    }
    text.push_str(
        "    mov x0, #7\n    mov x8, #93\n    svc #0\n\
         yev_check_failed:\n    mov x0, #1\n    mov x8, #93\n    svc #0\n",
    );
    // The digits last: a string's bytes are not instructions, and four bytes of them between two
    // instructions put the next one off its four-byte boundary.
    for (index, (a, _, _, b, _, _, _)) in pairs.iter().enumerate() {
        text.push_str(&format!("yev_pair_a_{index}:\n    .ascii \"{a}\"\n"));
        text.push_str(&format!("yev_pair_b_{index}:\n    .ascii \"{b}\"\n"));
    }
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&text, "compare", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "a pair compared to the wrong answer: {written} / {said}"
    );
}

#[test]
fn increment_carries_and_moves_the_point_only_on_an_overflow() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::float_increment());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x6, #53\n\
         \x20   strb w6, [x0]\n\
         \x20   mov x6, #50\n\
         \x20   strb w6, [x0, #1]\n\
         \x20   mov x1, #2\n\
         \x20   bl yev_pf_increment\n\
         \x20   cmp x1, #0\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   ldrb w6, [x0]\n\
         \x20   cmp x6, #54\n\
         \x20   b.ne yev_check_failed\n\
         \x20   ldrb w6, [x0, #1]\n\
         \x20   cmp x6, #50\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x6, #57\n\
         \x20   strb w6, [x0]\n\
         \x20   strb w6, [x0, #1]\n\
         \x20   mov x1, #2\n\
         \x20   bl yev_pf_increment\n\
         \x20   cmp x1, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   ldrb w6, [x0]\n\
         \x20   cmp x6, #48\n\
         \x20   b.ne yev_check_failed\n\
         \x20   ldrb w6, [x0, #1]\n\
         \x20   cmp x6, #49\n\
         \x20   b.ne yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
    );
    text.push_str(&yev::native_arm64::float_state());
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&text, "increment", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "the carry or the point is wrong: {written} / {said}"
    );
}

#[test]
fn inside_is_the_interval_with_its_flag_respected() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::float_compare());
    text.push_str(&yev::native_arm64::float_inside());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   adr x6, yev_pf_low\n\
         \x20   mov x7, #50\n\
         \x20   strb w7, [x6]\n\
         \x20   adr x6, yev_pf_low_len\n\
         \x20   mov x7, #1\n\
         \x20   str x7, [x6]\n\
         \x20   adr x6, yev_pf_low_point\n\
         \x20   mov x7, #1\n\
         \x20   str x7, [x6]\n\
         \x20   adr x6, yev_pf_high\n\
         \x20   mov x7, #52\n\
         \x20   strb w7, [x6]\n\
         \x20   adr x6, yev_pf_high_len\n\
         \x20   mov x7, #1\n\
         \x20   str x7, [x6]\n\
         \x20   adr x6, yev_pf_high_point\n\
         \x20   mov x7, #1\n\
         \x20   str x7, [x6]\n\
         \x20   adr x6, yev_pf_inclusive\n\
         \x20   mov x7, #1\n\
         \x20   str x7, [x6]\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x7, #51\n\
         \x20   strb w7, [x0]\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #1\n\
         \x20   bl yev_pf_inside\n\
         \x20   cmp x0, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x7, #53\n\
         \x20   strb w7, [x0]\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #1\n\
         \x20   bl yev_pf_inside\n\
         \x20   cmp x0, #0\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x7, #52\n\
         \x20   strb w7, [x0]\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #1\n\
         \x20   bl yev_pf_inside\n\
         \x20   cmp x0, #1\n\
         \x20   b.ne yev_check_failed\n\
         \x20   adr x6, yev_pf_inclusive\n\
         \x20   mov x7, #0\n\
         \x20   str x7, [x6]\n\
         \x20   adr x0, yev_pf_floor\n\
         \x20   mov x1, #1\n\
         \x20   mov x2, #1\n\
         \x20   bl yev_pf_inside\n\
         \x20   cmp x0, #0\n\
         \x20   b.ne yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
    );
    text.push_str(&yev::native_arm64::float_state());
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&text, "inside", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "a candidate was placed on the wrong side of the interval: {written} / {said}"
    );
}

/// A float constant has a kind of its own, and every arm that would treat its bits as a number
/// refuses by name: the arithmetic arm would pick a mnemonic from the operation alone and stamp an
/// integer on the result, which is a multiply of a bit pattern. The refusal is asserted with the
/// words it uses, because a float that silently became an integer is the defect this kind exists to
/// A float operation the arm has no form for is refused by name, and the module is built here rather
/// than compiled from source: the type checker refuses `%` on two floats, so a source that reaches
/// the arm cannot be written, and a test that needed one would test the resolver instead of the back
/// end. The refusal is the guard, and this is the thing that holds it.
#[test]
fn a_float_operation_with_no_form_is_refused_by_name() {
    use yev::yir::{Block, BlockId, Constant, Function, Inst, Module, Op, Type, ValueId};
    let constant = |dst: u32, value: f64| Inst::Const {
        dst: ValueId(dst),
        value: Constant::Float(value),
    };
    let module = Module {
        structs: Vec::new(),
        enums: Vec::new(),
        functions: vec![Function {
            captures: 0,
            name: "f".to_string(),
            params: Vec::new(),
            result: Type::F64,
            blocks: vec![Block {
                id: BlockId(0),
                insts: vec![
                    constant(0, 1.0),
                    constant(1, 2.0),
                    Inst::Bin {
                        dst: ValueId(2),
                        op: Op::Rem,
                        lhs: ValueId(0),
                        rhs: ValueId(1),
                        in_place: false,
                    },
                    Inst::Return {
                        value: Some(ValueId(2)),
                    },
                ],
                lines: Vec::new(),
                spans: Vec::new(),
                scopes: Vec::new(),
            }],
            scopes: vec![None],
            variables: Vec::new(),
        }],
    };
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert!(
        refused.message.contains("Rem") && refused.message.contains("does not write"),
        "the refusal does not name the operation it has no form for: {}",
        refused.message
    );
}

/// The four operations and the four comparisons, through the spec's own case: every operand is a
/// parameter, so the lowering's fold cannot answer them and the emitted instructions are the ones
/// under test. The golden is the interpreter's, line for line.
#[test]
fn a_float_operation_is_the_one_the_source_asked_for() {
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/conformance/cases/float_arithmetic_and_comparisons.yev"
    );
    let source = std::fs::read_to_string(case).expect("the case is in the tree");
    let expected = interpreted_text(&source);
    let directory = scratch();
    let (status, written, said) = run_source(&source, &directory, "float-arithmetic");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), expected.as_str(), ""),
        "the emitted operations are not the interpreter's"
    );
}

/// A division by a float zero stops the run, and the divisor is a parameter so the folder cannot
/// answer it: the three conformance cases for this fault are folded at compile time, so a guard that
/// never ran would pass all three.
///
/// The divisor is `-0.0` on purpose. Its bits are `0x8000000000000000`, so a guard written as a bit
/// test for zero lets it through and the run answers an infinity where the interpreter stops - and
/// no case in the tree has a negative zero divisor, which is why this one does.
///
/// The sentence is compared as bytes against the one the interpreter raises for this same program,
/// not searched for: a guard that stops correctly and writes almost the right sentence - a missing
/// line end, a different code - passes a substring test and is still a wrong program.
#[test]
fn a_float_division_by_a_negative_zero_stops_the_run() {
    let source = "fn divide(x: Float64, y: Float64) -> Bool {\n    return x / y == x;\n}\n\
                  print(divide(1.0, -0.0));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("float-divide-zero.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (raised.code, raised.message.as_str()),
        ("YEV4016", "division by zero"),
        "the interpreter no longer calls this a division by zero, so this test is measuring \
         something else"
    );
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "float-divide-zero");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the run did not stop with the interpreter's sentence, byte for byte: {said:?}"
    );
}

/// An integer that leaves the range stops the run, and the sentence is the interpreter's own,
/// compared byte for byte.
///
/// This is a defect that was found rather than planned: the corpus case below overflows inside a
/// loop that cannot leave, and until this guard existed the AArch64 program printed wrapped numbers
/// forever while the interpreter and the x86-64 build both stopped at `YEV4078`. A wrong number that
/// keeps going is worse than a refusal, because it looks like an answer.
#[test]
fn an_integer_that_leaves_its_range_stops_the_run() {
    let source = "fn add(a: Int64, b: Int64) -> Int64 {\n    return a + b;\n}\n\
                  print(add(2, 3));\nprint(add(9223372036854775807, 1));\nprint(\"unreachable\");\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("overflow.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (raised.code, raised.message.as_str()),
        ("YEV4078", "a run computes an integer outside the range Int64 has"),
        "the interpreter no longer calls this an overflow, so this test is measuring something else"
    );
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "overflow");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "5\n", expected.as_str()),
        "the run did not print what came before the overflow and then stop with the interpreter's \
         sentence: {written:?} {said:?}"
    );
}

/// The same guard inside a loop that does leave, so a check that only fires in a loop that cannot
/// leave is not what passes this: the product leaves the range on its way to the exit, not by never
/// The same guard inside a loop that does leave, so a check that only fires in a loop that cannot
/// leave is not what passes this: the product leaves the range on its way to the exit, not by never
/// reaching it. A name bound once cannot be assigned again, so the accumulation is a recursion that
/// leaves through its base case.
#[test]
fn a_product_that_leaves_the_range_inside_a_loop_stops_the_run() {
    let source = "fn step(i: Int64, total: Int64) -> Int64 {\n    if (i == 70) {\n        \
                  return total;\n    }\n    return step(i + 1, total * 2);\n}\n\
                  print(step(0, 1));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("product.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4078");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "product");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the product's overflow did not stop the run: {written:?} {said:?}"
    );
}

/// The corpus case that found the missing guard, through the path a reader would take: the program
/// is built and run, and it has to stop where the interpreter stops.
#[test]
fn the_corpus_case_that_overflows_in_a_loop_that_cannot_leave_stops_the_run() {
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/conformance/cases/a_loop_that_cannot_leave_still_stops_on_an_overflow.yev"
    );
    let source = std::fs::read_to_string(case).expect("the case is in the tree");
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("overflow-loop.yev", &source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4078");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(&source, &directory, "overflow-loop");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the corpus case did not stop on this target: {written:?} {said:?}"
    );
}

/// A loop that cannot leave is refused by name, with the sentence the x86-64 back end refuses it
/// with - one function in the emitter writes both, so the two cannot drift apart.
///
/// It is refused because the interpreter stops such a run at its ceiling (part 17 §17.4) and this
/// arm does not count statements: compiling it hands back a program that never stops, which is what
/// A loop that cannot leave is refused by name, with the sentence the x86-64 back end refuses it
/// with - one function in the emitter writes both, so the two cannot drift apart.
///
/// It is refused because the interpreter stops such a run at its ceiling (part 17 §17.4) and this
/// arm does not count statements: compiling it hands back a program that never stops, which is what
/// the correspondence test measured before this refusal existed - five seconds, no output, no exit.
#[test]
fn a_loop_that_cannot_leave_is_refused_by_name() {
    let source = "while (true) {\n    print(1);\n}\nprint(2);\n";
    let compiled = yev::compile(&yev::Source::new("spin.yev", source)).expect("it compiles");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert_eq!(refused.code, "YEV5028");
    assert!(
        refused.message.contains("cannot leave") && refused.message.contains("YEV4042"),
        "the refusal does not carry the shared sentence: {}",
        refused.message
    );
}

/// The boundary of that refusal: a loop on a run-time condition is not caught by it (part 16 says
/// so in as many words), so it is compiled and runs - a refusal that caught this one would be
/// refusing a program that terminates.
#[test]
fn a_loop_on_a_run_time_condition_is_compiled() {
    let source = "fn up(n: Int64) -> Int64 {\n    while (n < 3) {\n        print(n);\n    }\n    \
                  return n;\n}\nprint(up(5));\n";
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "run-time-condition");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), "5\n", ""),
        "a loop on a run-time condition was not compiled and run: {written:?} {said:?}"
    );
}

/// The corpus case the correspondence test found hanging, through the same path a reader takes.
#[test]
fn the_corpus_case_that_never_ends_is_refused_by_name() {
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/conformance/cases/a_loop_that_never_ends_is_stopped.yev"
    );
    let source = std::fs::read_to_string(case).expect("the case is in the tree");
    let compiled = yev::compile(&yev::Source::new("never-ends.yev", &source)).expect("it compiles");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert_eq!(refused.code, "YEV5028");
}

/// A float that leaves the range stops the run, and the sentence is the interpreter's own, compared
/// byte for byte.
///
/// Part 07 §7.1, YEV-TYPE-20 is normative and says it in as many words: a float holds finite values
/// only, the type has no infinity and no `NaN` as a value, and a computation that would produce one
/// stops the run with `YEV4017` instead of answering it. This is a decision about YEV rather than a
/// reading of IEEE 754, so the arm answering `inf` is a violation of the clause and not a difference
/// of opinion. Found by the correspondence test: the interpreter stopped on this program and the
/// AArch64 binary printed the largest finite value and exited 0.
#[test]
fn a_float_that_leaves_its_range_stops_the_run() {
    let case = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../tests/conformance/cases/a_float_that_leaves_its_range_stops.yev"
    );
    let source = std::fs::read_to_string(case).expect("the case is in the tree");
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("float-range.yev", &source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4017");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(&source, &directory, "float-range");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the run did not stop with the interpreter's sentence, byte for byte: {written:?} {said:?}"
    );
}

/// The other end of the range: a check that compares against the largest finite value only misses a
/// result that leaves it downwards, which is why this is a test of its own.
#[test]
fn a_float_that_leaves_its_range_negatively_stops_the_run() {
    let source = "print(-1.0e308 * 10.0);\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("float-range-negative.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4017");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "float-range-negative");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the negative direction was not stopped: {written:?} {said:?}"
    );
}

/// The same guard inside a loop that leaves: the product leaves the range on its way to the exit,
/// not by never reaching it.
#[test]
fn a_float_that_leaves_its_range_inside_a_loop_stops_the_run() {
    // Six steps of a hundredfold multiplication leave the range; the recursion has to stay well
    // inside the interpreter's call-depth limit of 200, which is its own fault (`YEV4005`) and not
    // the one this test is about.
    let source = "fn grow(i: Int64, x: Float64) -> Float64 {\n    if (i == 6) {\n        \
                  return x;\n    }\n    return grow(i + 1, x * 1.0e100);\n}\n\
                  print(grow(0, 1.0));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("float-range-loop.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4017");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "float-range-loop");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the product inside the loop did not stop the run: {written:?} {said:?}"
    );
}

/// A recursion past the language's call depth stops the run, with the interpreter's own sentence and
/// its own number (part 08 §8.5, part 16 §16.2): the limit is a guarantee, not a property of the
/// machine's stack. Found by the correspondence test, which named two corpus programs that never
/// finished on this target while the interpreter stopped both at `YEV4005`.
///
/// The source here terminates by its own rule and still passes the depth, so the test is about the
/// limit rather than about a missing base case.
#[test]
fn a_recursion_past_the_call_depth_stops_the_run() {
    let source = "fn down(n: Int64) -> Int64 {\n    if (n == 0) {\n        return 0;\n    }\n    \
                  return down(n - 1);\n}\nprint(down(1000));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("depth.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4005");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "depth");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the run did not stop at the language's depth with the interpreter's sentence: {written:?} {said:?}"
    );
}

/// The two corpus cases the correspondence test found: both are a recursion the interpreter stops at
/// the depth, and both ran until the machine's stack on this target before the counter existed.
#[test]
fn the_corpus_cases_that_pass_the_call_depth_stop_the_run() {
    for case in [
        "runaway_recursion",
        "a_loop_that_cannot_leave_still_stops_at_the_depth_limit",
    ] {
        let path = format!(
            "{}/../tests/conformance/cases/{case}.yev",
            env!("CARGO_MANIFEST_DIR")
        );
        let source = std::fs::read_to_string(&path).expect("the case is in the tree");
        let directory = scratch();
        let raised = yev::run_in(
            &yev::Source::new(format!("{case}.yev"), &source),
            &directory,
            &mut Vec::new(),
        )
        .expect_err("the interpreter stops on this program");
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(
            raised.code, "YEV4005",
            "{case} is not a depth case any more"
        );
        let expected = format!("error[{}]: {}\n", raised.code, raised.message);
        let directory = scratch();
        let (status, written, said) = run_source(&source, &directory, case);
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(
            (status, written.as_str(), said.as_str()),
            (Some(1), "", expected.as_str()),
            "{case} did not stop at the language's depth: {written:?} {said:?}"
        );
    }
}

/// A `panic` stops the run and writes the report: the interpreter's head, then the sentence the
/// lowering built.
///
/// The expected text is taken from the interpreter's own report rather than typed: its first line is
/// the head, the message and the location, and the location is the one part this arm cannot write -
/// it names the line of the CALL in progress, which needs a line table, and the same fact is why a
/// debug build is refused here. So the test cuts the interpreter's line at the location and holds
/// the arm to what is left, which is a correspondence rather than a transcription.
#[test]
fn a_panic_stops_the_run_with_the_interpreter_report() {
    let source = "fn check(n: Int64) -> Int64 {\n    if (n < 0) {\n        \
                  panic(\"a negative number\");\n    }\n    return n;\n}\nprint(check(-1));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("panic.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4043");
    let reported = raised.message.clone();
    let head = reported
        .split_once(" (at ")
        .map(|(before, _)| before)
        .expect("the interpreter's report names where it was raised");
    let expected = format!("error[{}]: {head}\n", raised.code);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "panic");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the panic's report is not the interpreter's head and sentence: {said:?}"
    );
}

/// An assertion that does not hold stops the run with the assertion's own number and the same
/// shape of report as a `panic`: the head is `panic_head(true)`, which is the interpreter's
/// `YEV4044`, and the sentence is the one the lowering built from the assertion's message.
///
/// The corpus reaches this path (`an_assertion_stops_the_run`), and the correspondence test compares
/// that case like any other; this test exists because an untested branch in a guard is what has
/// caught this target out four times tonight, and the branch here is one flag away from the panic's.
#[test]
fn an_assertion_that_does_not_hold_stops_the_run() {
    let source =
        "fn check(age: Int64) -> Int64 {\n    assert(age >= 0, \"an age is not negative\");\n    \
                  return age;\n}\nprint(check(-1));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("assertion.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4044");
    let reported = raised.message.clone();
    let head = reported
        .split_once(" (at ")
        .map(|(before, _)| before)
        .expect("the interpreter's report names where it was raised");
    let expected = format!("error[{}]: {head}\n", raised.code);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "assertion");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the assertion's report is not the interpreter's head and sentence: {said:?}"
    );
}

/// Integer division answers what the interpreter answers, in both signs: `SDIV` rounds toward zero,
/// which is the rule the language states, and a check of one sign would not see a shift-based
/// implementation that rounds down instead.
#[test]
fn a_division_is_the_one_the_source_asked_for() {
    let source = "fn d(a: Int64, b: Int64) -> Int64 {\n    return a / b;\n}\nprint(d(7, 2));\n\
                  print(d(-7, 2));\nprint(d(7, -2));\nprint(d(-7, -2));\n";
    let expected = interpreted_text(source);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "division");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), expected.as_str(), ""),
        "the emitted division is not the interpreter's"
    );
}

/// A divisor of zero stops the run, and the divisor is a parameter so the fold cannot answer it.
#[test]
fn a_division_by_zero_stops_the_run() {
    let source = "fn d(a: Int64, b: Int64) -> Int64 {\n    return a / b;\n}\nprint(d(7, 0));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("divide-zero.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4016");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "divide-zero");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the division by zero did not stop the run with the interpreter's sentence: {said:?}"
    );
}

/// The smallest `Int64` over `-1` leaves the range, which is the other thing `SDIV` does not trap on.
#[test]
fn a_division_that_leaves_the_range_stops_the_run() {
    let source = "fn d(a: Int64, b: Int64) -> Int64 {\n    return a / b;\n}\n\
                  print(d(-9223372036854775807 - 1, -1));\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("divide-overflow.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4078");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "divide-overflow");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the division's overflow did not stop the run: {said:?}"
    );
}

/// A list is the values it was built from: its length is the first word of the run, and a position
/// inside it reads the value at that place. The expectation is the interpreter's own output, so the
/// layout is held to the language rather than to the emitter's idea of it.
#[test]
fn a_list_is_the_values_it_was_built_from() {
    let source =
        "let xs = [7, 8, 9];\nprint(xs[0]);\nprint(xs[2]);\nprint(xs[0] + xs[1] + xs[2]);\n";
    let expected = interpreted_text(source);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "list-values");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), expected.as_str(), ""),
        "the list does not hold the values it was built from"
    );
}

/// A position past the end stops the run, with the interpreter's sentence and both of its numbers:
/// the length the list has and the position that was asked for. The expectation is taken from the
/// interpreter running the same program, so the two numbers are the ones the language writes rather
/// than ones this test typed.
#[test]
fn a_position_past_the_end_stops_the_run() {
    let source = "let xs = [1, 2, 3];\nprint(xs[9]);\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("position.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4026");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "position");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "the position past the end did not stop the run with the interpreter's sentence: {said:?}"
    );
}

/// A negative position is not below the length read unsigned, so it stops the run like any other
/// position the list does not have - the check the x86-64 emitter makes and this one has to make
/// the same way.
#[test]
fn a_negative_position_stops_the_run() {
    let source = "let xs = [1, 2, 3];\nprint(xs[0 - 1]);\n";
    let directory = scratch();
    let raised = yev::run_in(
        &yev::Source::new("negative-position.yev", source),
        &directory,
        &mut Vec::new(),
    )
    .expect_err("the interpreter stops on this program");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(raised.code, "YEV4026");
    let expected = format!("error[{}]: {}\n", raised.code, raised.message);
    let directory = scratch();
    let (status, written, said) = run_source(source, &directory, "negative-position");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(1), "", expected.as_str()),
        "a negative position did not stop the run: {said:?}"
    );
}

/// Run a program that prints every value and compare each line to the host's text for it. The
/// inventory and the program shape come from `common`, which is the same inventory the native back
/// end's `float_native` uses: one list of values, so the two back ends cannot drift apart about what
/// is covered.
fn prints_as_the_host_writes(values: &[f64], name: &str) {
    let source = common::program_chunked(values, 400);
    let mut expected = String::new();
    for value in values {
        expected.push_str(&common::anchor(*value));
        expected.push('\n');
    }
    let directory = scratch();
    let (status, written, said) = run_source(&source, &directory, name);
    let _ = std::fs::remove_dir_all(&directory);
    if written != expected {
        // The first line that differs, named by the value that produced it: a diff of two thousand
        // lines says nothing a reader can use, and the value is what a reader can check.
        let index = written
            .lines()
            .zip(expected.lines())
            .position(|(got, want)| got != want)
            .unwrap_or(0);
        let value = values.get(index).copied().unwrap_or(f64::NAN);
        panic!(
            "value {index} ({value:?}) is written as {:?} and the host writes {:?}; status {status:?}, stderr {said:?}",
            written.lines().nth(index).unwrap_or("<missing>"),
            expected.lines().nth(index).unwrap_or("<missing>"),
        );
    }
    assert_eq!(
        (status, said.as_str()),
        (Some(0), ""),
        "the run did not finish cleanly"
    );
}

/// The floating-point words are the instructions the machine runs, not only the words the manual
/// says: the encoding test pins the bits and this runs them.
///
/// Each case is chosen so that the wrong reading of a field gives a different exit status. `FDIV
/// d2, d0, d1` with `d0 = 3` and `d1 = 2` answers 1, and the reciprocal answers 0, so a form that put
/// the left operand in `Rm` instead of `Rn` cannot pass. `FSUB d2, d0, d1` with `d0 = 2` and `d1 = 3`
/// answers -1, which is 255 as a status, and 1 the other way round. `SCVTF` and `FCVTZS` are the
/// conversion in and out, and `FCMP Dn, #0` is what the division guard tests.
#[test]
fn the_floating_point_words_are_the_instructions_the_machine_runs() {
    let cases: [(u32, u32, &str, &str, i32); 4] = [
        (3, 2, "fdiv d2, d0, d1", "a division of 3 by 2 answers 1", 1),
        (
            2,
            3,
            "fsub d2, d0, d1",
            "a subtraction of 2 less 3 answers -1",
            255,
        ),
        (7, 2, "fadd d2, d0, d1", "a sum of 7 and 2 answers 9", 9),
        (
            6,
            4,
            "fmul d2, d0, d1",
            "a product of 6 and 4 answers 24",
            24,
        ),
    ];
    for (left, right, operation, what, expected) in cases {
        let text = format!(
            ".text\n.globl _start\n_start:\n\
             \x20   mov x0, #{left}\n\
             \x20   mov x1, #{right}\n\
             \x20   scvtf d0, x0\n\
             \x20   scvtf d1, x1\n\
             \x20   {operation}\n\
             \x20   fcvtzs x3, d2\n\
             \x20   mov x0, x3\n\
             \x20   mov x8, #93\n\
             \x20   svc #0\n"
        );
        let directory = scratch();
        let (status, written, said) = run_assembly_fully(&text, "float-words", &directory);
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(
            status,
            Some(expected),
            "{what}, and the run answered {status:?}: {written} / {said}"
        );
    }
    // The comparison against zero is the guard's instruction: `FCMP Dn, #0.0` sets Z when the value
    // is zero, and this run exits 0 only when it is.
    let text = ".text\n.globl _start\n_start:\n\
         \x20   mov x0, #0\n\
         \x20   scvtf d0, x0\n\
         \x20   fcmp d0, #0\n\
         \x20   b.ne yev_not_zero\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_not_zero:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n";
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(text, "float-compare", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "a comparison of zero against zero took the wrong branch: {written} / {said}"
    );
}

/// The five mutations part 16 names, each held by the value chosen for it: a lower bound moved by one
/// is caught by `0.30000000000000004`, the even/odd closure inverted by `1e23`, the widening below a
/// binade bottom dropped by the bottom itself, and the search one digit early and one digit late by
/// `-2.5` and `1.0`.
///
/// Each case is its own program so that a failure names the mutation and the value rather than an
/// index into a sweep. What this holds is the text each of those five values has; what it does not
/// hold is a mutation that was actually made and caught, because no mutation of the routine was
/// compiled for it here - the cases are the ones the specification says catch those changes, and a
/// case that has never seen its mutation fail is a pin, not a guard.
#[test]
fn each_mutation_of_the_search_is_caught_by_the_value_chosen_for_it() {
    let cases: [(f64, &str); 5] = [
        (0.1 + 0.2, "a lower bound moved by one"),
        (1e23, "the even/odd closure inverted"),
        (
            f64::from_bits(18014398509481984),
            "the widening below a binade bottom dropped",
        ),
        (-2.5, "the search one digit early"),
        (1.0, "the search one digit late"),
    ];
    for (value, mutation) in cases {
        let source = common::program_chunked(&[value], 1);
        let expected = format!("{}\n", common::anchor(value));
        let directory = scratch();
        let (status, written, said) = run_source(&source, &directory, "mutation");
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(
            (status, written.as_str(), said.as_str()),
            (Some(0), expected.as_str(), ""),
            "{mutation}: {value:?} is not written as the host writes it"
        );
    }
}

/// The formatter's gate, anchored on the host's own text rather than on the interpreter's: a mistake
/// would have to fool YEV's algorithm and the host's at once to pass this, which is why part 16 calls
/// it the stronger of the two comparisons the formatter is held to.
#[test]
fn a_few_thousand_patterns_are_written_as_the_host_writes_them() {
    prints_as_the_host_writes(&common::values(2_000, 0x2545_f491_4f6c_dd1d), "host-anchor");
}

/// The same comparison over two hundred thousand patterns, marked `#[ignore]` because assembling and
/// linking is what makes it slow and the property does not change between increments. Continuous
/// integration runs it with `--ignored` and a bounded share named by `YEV_SWEEP_PATTERNS`.
#[test]
#[ignore]
fn two_hundred_thousand_patterns_are_written_as_the_host_writes_them() {
    prints_as_the_host_writes(
        &common::values(common::sweep_patterns(), 0x9e37_79b9_7f4a_7c15),
        "host-sweep",
    );
}

/// The float formatter against the interpreter's own text: a corpus printed by a program and
/// compared to `yev::float_text::format` at test time.
///
/// What this test proves and what it does not. It compares the program's text to
/// `yev::float_text::format`, which is the same algorithm the back end was ported from: two
/// implementations of one idea agreeing is evidence that the port is faithful, not evidence that
/// either is right, and a mistake both sides share passes it forever. It is worth having for the
/// machine it runs on - the search, the carry, the interval and the render all execute as AArch64
/// instructions here, so a register the search expected to survive a call shows up as a wrong digit
/// rather than as a compile error - and it is not a value table. What would make it one is the
/// interpreter's own output for these values, which is the language's reference for what a program
/// means; until that fixture exists, read a green here as "the port is faithful", nothing more.
#[test]
fn a_float_prints_the_text_the_interpreter_writes_for_it() {
    let values: Vec<f64> = vec![
        0.0,
        1.0,
        0.5,
        1.5,
        -2.25,
        0.1,
        100.0,
        0.0000001,
        123456789.0,
        2.220446049250313e-16,
        1.7976931348623157e308,
        5e-324,
        // the sign of zero, which the reference writes as `0` rather than `-0`
        -0.0,
        // the plain form's boundaries, either side: this back end writes no exponent, so a value
        // outside the range of the plain form is written out in full and the digits are the test
        0.00001,
        0.000001,
        0.0000001,
        1000000000000000000000.0,
        10000000000000000000000.0,
        // two values no decimal literal spells exactly, so the search has to choose a neighbour
        0.3333333333333333,
        0.30000000000000004,
    ];
    // One value per line, with the line end printed as a text of its own: a run of numbers with
    // nothing between them is one string, and a wrong digit in the middle of it cannot be told from
    // a value that arrived in the wrong place.
    let mut source = String::new();
    for value in &values {
        source.push_str(&format!("print({value:?});\n"));
    }
    let mut expected = String::new();
    for value in &values {
        expected.push_str(&yev::float_text::format(*value));
        expected.push('\n');
    }
    let directory = scratch();
    let (status, written, said) = run_source(&source, &directory, "float-print");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), expected.as_str(), ""),
        "the program's text is not the interpreter's"
    );
}

/// A constant wider than the immediate a `mov` takes is materialised from its halfwords rather than
/// refused: sixteen bits is the immediate's width and sixty-four is the language's, so every value in
/// between has to be built. The five here are the boundary of the immediate, a value that needs three
/// halfwords, a negative one, and the largest the type holds.
#[test]
fn a_constant_wider_than_the_immediate_is_materialised() {
    let directory = scratch();
    let source = "print(65535);\nprint(65536);\nprint(100000000);\nprint(-100000000);\n\
                  print(9223372036854775807);\n";
    let (status, written, said) = run_source(source, &directory, "wide-constants");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (
            Some(0),
            "65535\n65536\n100000000\n-100000000\n9223372036854775807\n",
            ""
        ),
        "a constant wider than the immediate is not the value it names"
    );
}

/// The append is refused by name, and the program that reaches it takes a parameter: the folder
/// evaluates `push([1], 2)` at compile time, so a test written with constants would assert nothing
/// about the back end.
///
/// This test has been each refused operation in turn - the division's refusal, then the
/// remainder's - and each time the operation was written the premise moved to one that is still
/// refused rather than the test being removed. A refusal that nothing reaches is a refusal nobody
/// would notice going wrong.
#[test]
fn an_append_answers_a_new_list_and_leaves_the_one_it_was_given() {
    // The positive side of the refusal that used to stand here. A push answers a new list rather
    // than writing into the one it was given, because a list is a value: the program prints both,
    // so a push that wrote into its operand would print `[1, 2, 3]` twice.
    let directory = scratch();
    let source = "let xs: List<Int64> = [1, 2];\n\
let ys = push(xs, 3);\n\
print(xs);\n\
print(ys);\n\
print(len(ys));\n\
print(push(push(push(xs, 4), 5), 6));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "append");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a push answered something other than the interpreter's answer"
    );
}

/// A spawn past the room the run has stops on the sentence, and the sentence's numbers are the
/// ones the check compared: the room, and the spawn it refused. Before this patch the arm refused
/// `Spawn` by name, so this program did not reach the queue at all.
#[test]
fn a_spawn_past_the_room_the_run_has_stops_with_the_sentence() {
    let directory = scratch();
    let source = |turns: usize| {
        format!(
            "fn body() -> Unit {{\n}}\nvar i = 0;\nwhile (i < {turns}) {{\n    let t = spawn(body);\n    i = i + 1;\n}}\nprint(\"done\");\n"
        )
    };
    let (status, written, said) = run_source(&source(4_096), &directory, "spawn-room-4096");
    assert_eq!(
        status,
        Some(0),
        "4,096 spawns did not finish: {written} / {said}"
    );
    assert_eq!(written, "done\n", "4,096 spawns printed something else");
    let (status, written, said) = run_source(&source(4_100), &directory, "spawn-room-4100");
    assert_eq!(
        status,
        Some(1),
        "4,100 spawns did not stop the run: {written} / {said}"
    );
    assert_eq!(
        said,
        format!(
            "{}{}{}{}{}",
            yev::native::TASK_ROOM,
            yev::native::TASKS,
            yev::native::TASK_ROOM_SPAWN,
            4_097,
            yev::native::TASK_ROOM_CLOSE
        ),
        "the refusal does not name the room and the spawn it refused: {said:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The arena this target gives a run is 65,536 bytes, and the number is written here so that
/// changing it is a decision someone makes rather than a number that drifts.
///
/// The program asks for more than that and stops on the language's sentence, through the shared
/// fault entry: on the tree before this change the same program stopped with the allocator's own
/// words, `the heap is full`, which is the wrong sentence for a run that ended, and with no code.
#[test]
fn the_arena_this_target_gives_a_run_is_sixty_four_kilobytes() {
    assert_eq!(
        yev::native_arm64::HEAP_BYTES,
        65_536,
        "the arena is not the size this test pins"
    );
    let directory = scratch();
    // Every push grows the block where it lies, so this asks the arena for one block of
    // `24 + 8 * capacity` bytes, and the capacity doubles: 4,000 pushes take a block of 4,096 slots,
    // which is 32,792 bytes and fits, and the push after that asks for 8,192 slots, which is 65,560
    // bytes and does not. The failure is the growth's, not the arena's, which is why the number is
    // 4,096 and not 8,192.
    let source = |turns: usize| {
        format!(
            "var xs: List<Int64> = [];\nvar turn = 0;\nwhile (turn < {turns}) {{\n    xs = push(xs, turn);\n    turn = turn + 1;\n}}\nprint(len(xs));\n"
        )
    };
    let (status, written, said) = run_source(&source(4_000), &directory, "arena-4000");
    assert_eq!(
        status,
        Some(0),
        "4,000 pushes did not finish: {written} / {said}"
    );
    assert_eq!(written, "4000\n", "4,000 pushes printed something else");
    let (status, written, said) = run_source(&source(4_100), &directory, "arena-4100");
    assert_eq!(
        status,
        Some(1),
        "4,100 pushes did not stop the run: {written} / {said}"
    );
    assert_eq!(
        yev::native::memory_stop(&said).map(|(_, size, _)| size),
        Some(65_536),
        "the stop does not name the sixty-four kilobytes this target's arena holds: {said:?}"
    );
    assert!(
        said.contains("error[YEV5029]"),
        "the sentence does not carry the language's code: {said:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The remainder is written now, and this is the positive side of the refusal that used to stand
/// here: the emitted program divides for the quotient, takes the remainder with `msub`, and stops on
/// a zero divisor with the remainder's own sentence rather than the division's.
///
/// The program takes a parameter for the same reason the refusal test does: with constants the
/// folder answers `%` at compile time and the back end would never see the operation.
#[test]
fn a_remainder_is_emitted_and_stops_on_its_own_sentence() {
    let source = yev::Source::new(
        "remainder.yev",
        "fn f(x: Int64) -> Int64 { if (x == 0) { return 0; } return x % 2; }\nprint(f(7));\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let text = yev::native_arm64::assembly(&module).expect("it is written");
    assert!(text.contains("sdiv"), "the quotient is not divided for");
    assert!(text.contains("msub"), "the remainder is not taken");
    assert!(
        text.contains("yev_remainder_by_zero_stop"),
        "a remainder by zero does not reach the remainder's own stop"
    );
    assert!(
        text.contains("error[YEV4011]: remainder by zero"),
        "the stop does not carry the interpreter's sentence and code"
    );
}

/// A literal's length word is eight-aligned in the object, not merely aligned relative to the literal
/// before it: the address is read out of the object rather than inferred from the emitted text, and
/// `print("a")` is the program that puts it four bytes out when only the literals' own padding is
/// computed. Measured on the tree before the anchor: `yev_string_0` at 0x59c, four modulo eight.
#[test]
fn a_literal_is_eight_aligned_in_the_object() {
    for (name, program) in [
        ("one", "print(\"a\");\n"),
        (
            "parameter",
            "fn show(s: String) { print(s); }\nshow(\"a\");\n",
        ),
        ("two", "print(\"hi\");\nprint(\"there\");\n"),
    ] {
        let source = yev::Source::new("aligned.yev", program);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("it lowers");
        let assembly = yev::native_arm64::assembly(&module).expect("the emitter writes it");
        let parsed = yev::aarch64::parse(&assembly).expect("the assembler reads it");
        let object = yev::elf::object_for(yev::target::Machine::AArch64, &parsed)
            .expect("the object writer takes it");
        let symbols = yev::elf::symbols(&object).expect("the object's symbols are readable");
        // The correspondence first: the emitter's own byte count, over the text before the first
        // literal, has to equal the offset the assembler gives that literal. Alignment alone cannot
        // see a count that is wrong by a multiple of eight, which is the only kind of error the pad
        // could still have.
        let first = assembly
            .find("yev_string_0:")
            .expect("the assembly names its first literal");
        let counted = yev::native_arm64::section_bytes(&assembly[..first]);
        let literal = symbols
            .iter()
            .find(|symbol| symbol.name == "yev_string_0")
            .expect("the object holds the first literal");
        assert_eq!(
            counted as u64, literal.value,
            "{name}: the emitter counts {counted} bytes before the first literal and the object \
             places it at {:#x}",
            literal.value
        );
        let mut seen = 0;
        for symbol in symbols {
            if !symbol.name.starts_with("yev_string_") {
                continue;
            }
            seen += 1;
            assert_eq!(
                symbol.value % 8,
                0,
                "{}: `{}` is at {:#x}, which is {} modulo eight",
                name,
                symbol.name,
                symbol.value,
                symbol.value % 8
            );
        }
        assert!(
            seen > 0,
            "{name}: no literal was emitted, so the check is vacuous"
        );
    }
}

/// A handle that another name takes takes the handle with it (part 11 §11.5): the lowering emits a
/// `Copy` for it, and the program only prints the file's text if the descriptor survived the copy.
/// The test asserts the module really holds a `Copy`, so it cannot pass on a tree that stopped
/// emitting one.
#[test]
fn a_handle_taken_by_another_name_reads_the_file() {
    let directory = scratch();
    let path = directory.join("moved.txt");
    std::fs::write(&path, "hello from the file").expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet g = f;\nlet t = read_text(g);\nprint(t);\n",
        path.display()
    );
    let checked = yev::Source::new("copied.yev", source.clone());
    let compiled = yev::compile(&checked).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let copies = module
        .functions
        .iter()
        .flat_map(|function| function.blocks.iter())
        .flat_map(|block| block.insts.iter())
        .filter(|instruction| matches!(instruction, yev::yir::Inst::Copy { .. }))
        .count();
    let (status, written, said) = run_source(&source, &directory, "moved-handle");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        copies > 0,
        "the module holds no Copy, so this test would pass without the arm it is about"
    );
    // The interpreter is not the reference here: the program opens a file the test wrote
    // into its own scratch directory, and `yev::run_in` runs from a directory of its own, so it
    // stops with YEV4034 before printing. The literal is the file's contents and the line end
    // `print` writes.
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), "hello from the file\n", ""),
        "the handle did not survive the copy"
    );
}

/// A text through an inlined identity function: the optimiser emits a `Copy` for the argument and one
/// for the return, and the program prints the text only if both carry the text's kind with them. The
/// module assertion keeps it honest on a tree where the inliner stops firing.
#[test]
fn a_text_through_an_inlined_function_prints_the_text() {
    let directory = scratch();
    let path = directory.join("inlined.txt");
    std::fs::write(&path, "hello from the file").expect("the file is written");
    let source = format!(
        "fn id(s: String) -> String {{ return s; }}\nlet f = open(\"{}\");\nlet t = read_text(f);\n\
         print(id(t));\n",
        path.display()
    );
    let checked = yev::Source::new("copied.yev", source.clone());
    let compiled = yev::compile(&checked).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let copies = module
        .functions
        .iter()
        .flat_map(|function| function.blocks.iter())
        .flat_map(|block| block.insts.iter())
        .filter(|instruction| matches!(instruction, yev::yir::Inst::Copy { .. }))
        .count();
    let (status, written, said) = run_source(&source, &directory, "inlined-text");
    let _ = std::fs::remove_dir_all(&directory);
    assert!(
        copies > 0,
        "the module holds no Copy, so this test would pass without the arm it is about"
    );
    // The interpreter is not the reference here: the program opens a file the test wrote
    // into its own scratch directory, and `yev::run_in` runs from a directory of its own, so it
    // stops with YEV4034 before printing. The literal is the file's contents and the line end
    // `print` writes.
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), "hello from the file\n", ""),
        "the text did not survive the inlined copies"
    );
}

/// A text parameter prints the text: a literal and a text the program read are one representation
/// now - a pointer with the length in the eight bytes before it - so a callee reads the length of the
/// value it was given. Before this it printed the address as a number.
#[test]
fn a_text_parameter_prints_the_text() {
    let source = yev::Source::new(
        "text-parameter.yev",
        "fn show(s: String) { print(s); }\nshow(\"hi\");\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native_arm64::assembly(&module).expect("the emitter writes it");
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&assembly, "text-parameter", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(&source.text).as_str(), ""),
        "a text parameter is not the text it was given"
    );
}

/// A text the program read and then passed to a function prints the text: the two representations
/// are one now, so the value `read_text` answers and the value a parameter holds are the same shape.
#[test]
fn a_read_text_passed_to_a_function_prints_the_text() {
    let directory = scratch();
    let path = directory.join("passed.txt");
    std::fs::write(&path, "hello from the file").expect("the file is written");
    let source = format!(
        "fn show(s: String) {{ print(s); }}\nlet f = open(\"{}\");\nlet t = read_text(f);\n\
         show(t);\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "passed-text");
    let _ = std::fs::remove_dir_all(&directory);
    // The interpreter is not the reference here: the program opens a file the test wrote
    // into its own scratch directory, and `yev::run_in` runs from a directory of its own, so it
    // stops with YEV4034 before printing. The literal is the file's contents and the line end
    // `print` writes.
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), "hello from the file\n", ""),
        "a text read from a file and passed to a function is not the text"
    );
}

/// Each literal's bytes are padded so the next length word is eight-aligned: a word at an address
/// that is two modulo eight is read by an unaligned `ldr`, which works on this memory and is the
/// fragility the heap pad was added for. Two literals of length two and five need six and three bytes
/// of padding, and the assertion names those numbers rather than counting the emitted text.
#[test]
fn a_literal_is_padded_so_the_next_length_word_is_aligned() {
    let source = yev::Source::new("pads.yev", "print(\"hi\");\nprint(\"there\");\n");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native_arm64::assembly(&module).expect("the emitter writes it");
    assert!(
        assembly.contains("yev_string_0:\n    .quad 2\n    .ascii \"hi\"\n    .space 6\n"),
        "the first literal is not its word, its bytes and six bytes of padding:\n{assembly}"
    );
    assert!(
        assembly.contains("yev_string_1:\n    .quad 5\n    .ascii \"there\"\n    .space 3\n"),
        "the second literal is not its word, its bytes and three bytes of padding:\n{assembly}"
    );
}

/// A text parameter reaching `write_text`. A `File` cannot be a parameter - the resolver refuses it
/// with YEV3095, "a `File` is a resource, and a resource stays in the scope that opened it" - so the
/// handle is opened inside the function and the text is the thing that arrives across the call, which
/// is the operand the arm had no test for.
#[test]
fn a_text_parameter_is_written_to_a_file() {
    let directory = scratch();
    let path = directory.join("written.txt");
    let source = format!(
        "fn put(s: String) {{ let g = create(\"{}\"); write_text(g, s); }}\nput(\"hello\");\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "put-text");
    let read_back = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), "", ""),
        "writing a text parameter to a file did not run"
    );
    assert_eq!(
        read_back, "hello",
        "the file does not hold the text the parameter carried"
    );
}

/// Two text parameters added is joined by value rather than added as two pointers: the operands'
/// kinds are unknown to the emitter, so the routine reads both length words rather than the slots.
///
/// This was a refusal until text concatenation was written; the case it pinned is now the positive
/// assertion below it, which is where its coverage went.
#[test]
fn a_concatenation_of_two_text_parameters_is_joined() {
    let source = yev::Source::new(
        "cat.yev",
        "fn cat(a: String, b: String) { print(a + b); }\ncat(\"x\", \"y\");\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let text = yev::native_arm64::assembly(&module).expect("it is written");
    assert!(
        text.contains("bl yev_text_concat"),
        "a `+` on two texts does not reach the routine that joins them"
    );
}

/// A call's result is the callee's result type, and a text result is the same representation a text
/// parameter is: the callee answers a pointer with the length in front of it, so `print` writes the
/// text. Before this the address was printed as a number. The `if` matters - a single-block function
/// is inlined, and the inlined form is a different instruction path.
#[test]
fn a_returned_text_prints_the_text() {
    let source = yev::Source::new(
        "pick.yev",
        "fn pick(s: String, n: Int64) -> String { if (n == 0) { return s; } return \"other\"; }\nprint(pick(\"hi\", 0));\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("it lowers");
    let assembly = yev::native_arm64::assembly(&module).expect("the emitter writes it");
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&assembly, "returned-text", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(&source.text).as_str(), ""),
        "a returned text is not the text the callee answered"
    );
}

/// A write through a handle opened for reading stops the run: the kernel answers EBADF, and a run
/// that carried on would print the word after a write that never happened.
#[test]
fn a_write_through_a_handle_opened_for_reading_stops_the_run() {
    let directory = scratch();
    let path = directory.join("read-only.txt");
    std::fs::write(&path, "hello").expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nwrite_text(f, t);\nprint(\"done\");\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "write-through");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(1),
        "a write through a read-only handle did not stop the run: {written} / {said}"
    );
    assert_eq!(
        said,
        format!(
            "error[YEV4039]: `{}` was opened for reading, and this writes to it\n",
            path.display()
        ),
        "the stop is not the interpreter's sentence: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed after a write that failed: {written:?}"
    );
}

/// A frame larger than the immediate a `sub` takes is built in chunks that fit: six hundred calls,
/// each with its own constant and its own result, put the frame past the twelve-bit field, and the
/// program runs rather than being refused with a sentence about an operand count. The callee has an
/// `if` so it is not inlined, which is what keeps the six hundred constants in the caller.
#[test]
fn a_frame_past_the_immediate_is_built_in_chunks() {
    let mut program = String::from("fn f(n: Int64) { if (n == 0) { print(n); } }\n");
    for value in 0..600 {
        program.push_str(&format!("f({value});\n"));
    }
    let directory = scratch();
    let (status, written, said) = run_source(&program, &directory, "big-frame");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        (status, written.as_str(), said.as_str()),
        (Some(0), interpreted_text(&program).as_str(), ""),
        "a frame past the immediate is not built in chunks that fit"
    );
}

/// A scratch directory for one test, named for the test that asked for it.
///
/// Two tests that build a directory from the process id alone share one, and under a parallel test
/// run the loser executes the winner's program - which is a failure that reads like a compiler
/// defect and is a test defect. The name is the test's, so no two tests can share one by accident,
/// and a third test gets its own by calling this rather than by copying a neighbour.
fn scratch() -> common::Scratch {
    // The name comes from here, not from the caller: a caller-chosen name is two tests choosing the
    // same one, which is the defect this replaced. Each call takes the next number, so no two
    // directories can share a name whatever the tests are called.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    // The helper numbers its own directories now: `common::scratch` takes the next one, so this
    // counter is no longer what keeps two callers apart.
    let _ = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory = common::scratch();
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to run in");
    directory
}

/// Start one program under the runner and answer the status it exited with.
///
/// One site, so the suite's guard has one line to read: the program this starts is the one the
/// test built, and the runner is only how the machine gets to it.
/// Assemble, link and run a program written by a test, answering its status and its output.
fn run_assembly(text: &str, name: &str) -> (Option<i32>, String) {
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join(format!("program-{name}"));
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    (status, written)
}

/// The runner's output for one program. The marker is on this line because the program is a path a
/// variable names, and the guard that reads this suite allows one marked site per file, so both
/// `start` and `start_fully` come through here rather than each carrying their own.
fn run_runner(program: &std::path::Path) -> std::process::Output {
    Command::new(runner()) // guard: a program a variable names
        .arg(program)
        .output()
        .expect("the runner starts")
}

/// The runner's answer, with both streams: a refusal is written to the standard error and a program's
/// own output to the standard output, and a test that reads only one of them cannot tell a run that
/// said nothing from a run that said it in the other place.
fn start_fully(program: &std::path::Path) -> (Option<i32>, String, String) {
    let output = run_runner(program);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

/// Assemble, link and run a program written by the emitter, answering both streams.
fn run_assembly_fully(
    text: &str,
    name: &str,
    directory: &std::path::Path,
) -> (Option<i32>, String, String) {
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let path = directory.join(format!("program-{name}"));
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    start_fully(&path)
}

/// Compile a program, emit it, link it and run it, answering both streams.
/// What the interpreter answers for a program: the reference the emitted code is held to, and the
/// only one of the two that exists before the back end does. A golden typed into this file is a
/// number that can be wrong in the same direction as the code that produced it; this cannot be.
fn interpreted_text(source: &str) -> String {
    let directory = scratch();
    let mut output = Vec::new();
    yev::run_in(
        &yev::Source::new("interpreted.yev", source),
        &directory,
        &mut output,
    )
    .expect("the interpreter runs the program");
    let _ = std::fs::remove_dir_all(&directory);
    String::from_utf8(output).expect("the program writes text")
}

fn run_source(
    source: &str,
    directory: &std::path::Path,
    name: &str,
) -> (Option<i32>, String, String) {
    let source = yev::Source::new(format!("{name}.yev"), source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    run_assembly_fully(&text, name, directory)
}

fn start(program: &std::path::Path) -> (Option<i32>, String) {
    let output = run_runner(program);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
    )
}

/// A status that is not 0, so a program that does nothing cannot pass: the run reads what the
/// program asked for rather than the absence of a complaint.
#[test]
fn the_status_the_program_asks_for_is_the_status_it_exits_with() {
    let assembly = yev::aarch64::parse(
        ".text\n.globl _start\n_start:\n    mov x0, #7\n    mov x8, #93\n    svc #0\n",
    )
    .expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, _) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "the program exits with the status it asked for"
    );
}

/// A call, and the run is the judge: the routine it calls exits with 42, and the instruction after
/// the call would exit with 7. A branch whose offset is wrong lands in the wrong place or falls
/// through, and either way the status says so.
#[test]
fn a_call_reaches_the_routine_it_names() {
    let text = ".text\n.globl _start\n_start:\n    bl finish\n    mov x0, #7\n    mov x8, #93\n    svc #0\nfinish:\n    mov x0, #42\n    mov x8, #93\n    svc #0\n";
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, _) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(42),
        "the call reached the routine it named rather than falling through to the exit after it"
    );
}

/// The runtime can write: a program that asks for the write call and hands it a message the text
/// carries. The judge is stdout, which is the only thing that says the bytes arrived rather than
/// the call returning.
#[test]
fn the_runtime_writes_the_bytes_it_is_given() {
    let text = ".text\n.globl _start\n_start:\n    mov x0, #1\n    adr x1, message\n    mov x2, #3\n    bl yev_write\n    mov x0, #0\n    mov x8, #93\n    svc #0\nyev_write:\n    mov x8, #64\n    svc #0\n    ret\nmessage:\n    .ascii \"hi\\n\"\n";
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, out) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        out, "hi\n",
        "the bytes the program handed the write call arrived"
    );
    assert_eq!(status, Some(0), "and the program exited normally");
}

/// Two parameters: the second argument register, and the slot arithmetic that carries both.
///
/// The one-parameter case cannot catch a second slot landing on the first, a frame that is not a
/// multiple of sixteen at the call, or a slot offset the access size does not divide. This test
/// reads the emitted frame as well as running it, so the numbers are asserted rather than assumed.
#[test]
fn two_parameters_take_two_registers_and_two_slots() {
    let source = "fn show(a: Int64, b: Int64) { print(a); print(b); }\nshow(1, 2);\n";
    let source = yev::Source::new("two.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");

    // The frame is read from the function's own label rather than from the first `sub sp, sp, #`
    // in the file, which is the runtime's: a test that took the first one would be measuring
    // `yev_print_i64`'s frame and calling it this function's.
    let body = text
        .split("yev.show:")
        .nth(1)
        .expect("the emitted text has the callee");
    // The callee's own lines, up to the next function's label: a store in another function is a
    // different function's slot and says nothing about this frame.
    let mut callee = String::new();
    for line in body.lines() {
        // A line that starts a label with this function's own name is a label inside it - a block
        // or a comparison. Any other label at the start of a line is another function, and that is
        // where this one ends.
        if line.ends_with(':') && line.starts_with("yev.") && !line.starts_with("yev.show.") {
            break;
        }
        callee.push_str(line);
        callee.push('\n');
    }
    let body = callee;
    let frame_bytes: u64 = body
        .lines()
        .find_map(|line| line.trim().strip_prefix("sub sp, sp, #"))
        .expect("the callee opens a frame")
        .parse()
        .expect("the frame is a number");
    assert_eq!(
        frame_bytes % 16,
        0,
        "the frame keeps the stack sixteen-byte aligned: {frame_bytes}"
    );
    // Every slot the callee's own stores write, taken from the text rather than from literals in
    // this test: distinct, a multiple of the access size, and inside the frame it just opened.
    let mut slots: Vec<(u64, u64)> = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        // The parameter stores are the ones that write the registers the caller passed. The first
        // register is the block register every call writes, so a function of two parameters stores
        // the ones that arrived in x1 and x2. The constants the arms print are stored too, and they
        // are a different question.
        if !line.starts_with("str x1,") && !line.starts_with("str x2,") {
            continue;
        }
        let Some(at) = line.find("[sp, #") else {
            continue;
        };
        let offset: u64 = line[at + 6..]
            .trim_end_matches(']')
            .parse()
            .expect("the store's offset is a number");
        // The register as well as the slot: a store of the second parameter from the first
        // parameter's register passes every check on the offsets alone.
        let register: u64 = line
            .trim_start_matches("str x")
            .split(',')
            .next()
            .expect("the store names a register")
            .parse()
            .expect("the register is a number");
        slots.push((register, offset));
    }
    assert_eq!(
        slots.len(),
        2,
        "the two parameters are two stores: {slots:?}"
    );
    assert_ne!(slots[0].1, slots[1].1, "the two slots are different slots");
    // Each parameter's register reaches its own slot, in the order they arrive: x1 to the first and
    // x2 to the second, the first register being the block's. A store of both from x1 fails here
    // rather than only in the run.
    assert_eq!(
        (slots[0].0, slots[1].0),
        (1, 2),
        "the first parameter is stored from x1 and the second from x2: {slots:?}"
    );
    for (_, offset) in &slots {
        assert_eq!(
            offset % 8,
            0,
            "a slot offset is a multiple of the access size: {offset}"
        );
        assert!(
            offset + 8 <= frame_bytes,
            "the slot at {offset} is inside a frame of {frame_bytes}"
        );
        // The frame's first eight bytes are the link register, so a slot there would corrupt the
        // return the function is about to make.
        assert!(
            *offset >= 8,
            "the slot at {offset} is the link register's: the first slot is at 8"
        );
    }
    // In the order the parameters arrive, which is what catches a store that writes the second
    // parameter from the first parameter's register.
    assert!(
        slots[0].1 < slots[1].1,
        "the two parameters are stored in the order they arrive: {slots:?}"
    );

    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(written, "1\n2\n", "both parameters are printed, in order");
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
    );
}

/// A program that decides: a comparison, a branch on it, and two arms that print different things.
///
/// This is the first capability where the emitted code has more than one path through it, so the
/// assertion is that the right path is taken for values on both sides of the comparison.
#[test]
fn a_program_that_decides_prints_the_arm_it_took() {
    let source = "fn f(x: Int64) { if (x < 3) { print(1); } else { print(0); } }\nf(5);\nf(1);\n";
    let source = yev::Source::new("decide.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    // Five is not less than three, so the first call prints 0; one is, so the second prints 1.
    assert_eq!(
        written, "0\n1\n",
        "each call prints the arm its argument took"
    );
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
    );
}

/// Two functions that compare against the same constant, which is the case a label named after the
/// constant breaks: both emit the same comparison label and the assembler refuses the program.
#[test]
fn two_functions_comparing_against_the_same_number_link() {
    let source = "fn f(x: Int64) { if (x < 3) { print(1); } else { print(0); } }\nfn g(x: Int64) { if (x < 3) { print(2); } else { print(3); } }\nf(0);\ng(5);\n";
    let source = yev::Source::new("twice.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it, with no label defined twice");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        written, "1\n3\n",
        "each function prints the arm its own argument took"
    );
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
    );
}

/// A function named like a generated label links, which is the case a label in the program's own
/// namespace breaks: `show` emits a block label, and `show_b0` is a name a program may write.
#[test]
fn a_function_named_like_a_generated_label_links() {
    let source = "fn show(x: Int64) { if (x < 3) { print(1); } else { print(2); } }\nfn show_b0() { print(3); }\nshow(0);\nshow_b0();\n";
    let source = yev::Source::new("named.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it, with the program's own name left alone");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        written, "1\n3\n",
        "the block's arm and the second function both print"
    );
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
    );
}

/// The allocator hands out two regions that do not overlap, each with its own count in the eight
/// bytes before it, and a store through the second leaves the first alone.
///
/// The program is written here rather than emitted, because no language construct allocates on this
/// target yet: this is the routine the reader will call, held to what the run does with it. The
/// status is 7 when every check held and 1 when one did not, so a fall-through cannot pass.
#[test]
fn the_allocator_hands_out_two_regions_that_do_not_overlap() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::routines());
    text.push_str(&yev::native_arm64::allocator());
    text.push_str(&yev::native_arm64::fault());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   mov x0, #16\n\
         \x20   bl yev_alloc\n\
         \x20   mov x19, x0\n\
         \x20   mov x0, #16\n\
         \x20   bl yev_alloc\n\
         \x20   sub x2, x0, x19\n\
         \x20   sub x3, x2, #24\n\
         \x20   cbnz x3, yev_check_failed\n\
         \x20   mov x3, #5\n\
         \x20   str x3, [x0]\n\
         \x20   ldr x4, [x19]\n\
         \x20   cbnz x4, yev_check_failed\n\
         \x20   sub x6, x19, #8\n\
         \x20   ldr x5, [x6]\n\
         \x20   sub x5, x5, #16\n\
         \x20   cbnz x5, yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
    );
    // The strings and then the heap, both after the code: a string's bytes are not instructions, and
    // nine bytes of them between two instructions put the next one off its four-byte boundary - the
    // first run of this test was refused with a call reaching -245 bytes, which is not a word count.
    // A section directive switches the section every instruction after it belongs to, so a `.bss`
    // written before `_start` would put the entry in a section with no bytes at all.
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    text.push_str(&yev::native_arm64::opener_strings());
    text.push_str(&yev::native_arm64::heap());
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "the allocator's regions overlapped, its count word was wrong, or a store through one \
         region reached the other: {written}"
    );
}

/// A path longer than the heap has left stops the run with a message, instead of being copied past
/// the region - where the bytes it would overwrite are the allocator's own bump pointer, and every
/// allocation after that would be derived from the path.
///
/// The path is `MAX_ALLOCATION` bytes, one more than the buffer the allocator can answer, so the
/// bound is reached by one byte rather than by a great deal.
#[test]
fn a_path_longer_than_the_heap_has_left_is_refused() {
    let directory = scratch();
    let long = "a".repeat(yev::native_arm64::MAX_ALLOCATION);
    let source = format!("let out = open(\"{}\");\nprint(\"after\");\n", long);
    let source = yev::Source::new("long-path.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let (status, written, said) = run_assembly_fully(&text, "long-path", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(1),
        "a path longer than the heap did not stop the run: {written} / {said}"
    );
    assert!(
        said.contains("the path is longer than the heap has left"),
        "the refusal does not say what went wrong: {said:?}"
    );
    // And it names the path it could not take. Nothing opened before it, so a refusal that read the
    // copy buffer instead of the caller's path would print nothing here - which is how this read
    // green before the operand was fixed.
    assert!(
        said.contains(&long),
        "the refusal does not name the whole path it could not take: {said:?}"
    );
}

/// The heap runs out through many small opens rather than through one absurd path: every open costs
/// the path plus nine bytes and nothing is freed, so a short path reaches the end of the region.
///
/// The check is before the allocation, not after it, because the allocator writes the count word at
/// the block it answers: a block past the region would already have written over the bump pointer by
/// the time a later check could refuse it. The program opens `/dev/null` six hundred times, which is
/// more than the region can pay for, and the run must stop with the refusal rather than finish.
#[test]
fn many_small_opens_run_the_heap_out_and_the_run_stops() {
    // The accept side first: the region's own capacity in opens of a nine-byte path. A check that
    // refused early would fail here rather than pass quietly. Each descriptor is closed again, because
    // the process runs out of open files long before the region runs out of bytes - measured: 2730
    // leaked descriptors stopped the loop with "Too many open files (os error 24)" instead.
    // What the region pays for: each open of a nine-byte path costs the count word plus ten bytes
    // rounded up - twenty-four - so the region divided by twenty-four is how many fit, and the next
    // one must refuse. The numbers come from the constant rather than from a count measured once.
    let fits = (yev::native_arm64::HEAP_BYTES / 24) as u32;
    for (opens, expected) in [(fits, Some(0)), (fits + 1, Some(1))] {
        let mut text = String::from(".text\n");
        text.push_str(&yev::native_arm64::routines());
        text.push_str(&yev::native_arm64::allocator());
        text.push_str(&yev::native_arm64::fault());
        text.push_str(&yev::native_arm64::opener());
        text.push_str(&format!(
            ".globl _start\n_start:\n\
             \x20   mov x19, #{opens}\n\
             yev_open_loop:\n\
             \x20   adr x0, yev_one\n\
             \x20   mov x1, #9\n\
             \x20   mov x2, #0\n\
             \x20   bl yev_open\n\
             \x20   bl yev_close\n\
             \x20   sub x19, x19, #1\n\
             \x20   cbnz x19, yev_open_loop\n\
             \x20   mov x0, #0\n\
             \x20   mov x8, #93\n\
             \x20   svc #0\n"
        ));
        text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
        text.push_str(&yev::native_arm64::opener_strings());
        // The path last, after every instruction: nine bytes of text between two instructions put
        // the next one off its four-byte boundary, and this assembler has no directive that aligns
        // what follows. Measured before the move: the runtime's report could not be linked, because
        // its `bl` reached a name -2949 bytes away and a branch is counted in words.
        text.push_str("yev_one:\n    .ascii \"/dev/null\"\n");
        text.push_str(&yev::native_arm64::heap());
        let (status, written, said) = run_assembly_fully(&text, "heap-out", &scratch());
        assert_eq!(
            status, expected,
            "{opens} opens of a nine-byte path answered {status:?}: {written} / {said}"
        );
        if opens == fits + 1 {
            assert!(
                said.contains("the path is longer than the heap has left"),
                "the run stopped without saying the heap was out: {said:?}"
            );
            assert!(
                said.contains("/dev/null"),
                "the refusal does not name the path that was too long: {said:?}"
            );
        }
    }
}

/// A number the errno table does not name is written the way the x86 runtime writes it: "Unknown
/// error 999 (os error 999)" - the number before the parentheses, because the word is "Unknown
/// error" followed by the number rather than a sentence that stands alone.
///
/// No real call answers 999, so the routine is called with it directly: the point is the sentence, not
/// the call that would produce it, and the errnos the table does not name (EINVAL, ENFILE, EROFS) are
/// reachable in a real run.
#[test]
fn an_errno_the_table_does_not_name_is_written_with_its_number() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::routines());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   mov x0, #999\n\
         \x20   bl yev_write_errno\n\
         \x20   mov x0, #0\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
    );
    // The strings after the code: a string's bytes are not instructions, and nine bytes of them
    // between two instructions put the next one off its four-byte boundary.
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    text.push_str(&yev::native_arm64::opener_strings());
    // The storage the drain reads, last because it opens `.bss` and a string written after it would
    // be bytes in a section that holds only zeros.
    text.push_str(&yev::native_arm64::heap());
    let (status, written, said) = run_assembly_fully(&text, "unknown-errno", &scratch());
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        said, "Unknown error 999 (os error 999)\n",
        "an errno the table does not name is not the sentence the x86 runtime writes: {said:?}"
    );
}

/// A program reads a file and prints what it read: `open`, `read_text` through the handle, and the
/// text the reader answers printed as the bytes the file holds.
///
/// The file is the test's own, so what is compared is the file's contents and not a constant the test
/// also wrote into the program.
#[test]
fn a_program_reads_a_file_and_prints_what_it_read() {
    let directory = scratch();
    let path = directory.join("read-me.txt");
    std::fs::write(&path, "hello from the file").expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nprint(t);\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "read");
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "hello from the file\n",
        "the program did not print what the file holds: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A file of exactly the limit is read: the limit is what a read holds, not one byte less, and the
/// scratch is one byte longer than the limit so the two cases are told apart.
#[test]
fn a_file_of_exactly_the_limit_is_read() {
    let directory = scratch();
    let path = directory.join("exactly-the-limit.txt");
    let size = yev::native_arm64::READ_LIMIT;
    std::fs::write(&path, "y".repeat(size)).expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nprint(t);\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "exact");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "a file of exactly the limit was refused: {said}"
    );
    // The text and the line end `print` writes after it, which is part of what the program asked
    // for (part 16:55).
    assert_eq!(
        written.len(),
        size + 1,
        "the text is not the file's length: {} bytes",
        written.len()
    );
}

/// A second read that does not fit stops the run: nothing is freed, so two files of the limit cost
/// more than the region and the allocator's bound is what refuses the second, rather than a count
/// word written over the bump pointer and a text past the end of the region.
#[test]
fn a_second_read_that_does_not_fit_stops_the_run() {
    let directory = scratch();
    let path = directory.join("the-limit.txt");
    std::fs::write(&path, "z".repeat(yev::native_arm64::READ_LIMIT)).expect("the file is written");
    // The marker between the two reads is what tells a refusal of the second read from a refusal of
    // the first: a run where the first read is refused also exits 1 with the heap-full sentence and
    // prints nothing, so without the marker a bound that moved a block tighter is green.
    let source = format!(
        "let a = open(\"{}\");\nlet first = read_text(a);\nprint(\"first read\\n\");\n\
         let b = open(\"{}\");\nlet second = read_text(b);\nprint(second);\n",
        path.display(),
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "second-read");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(1),
        "a second read past the region did not stop the run: {written} / {said}"
    );
    assert!(
        yev::native::memory_stop(&said).is_some(),
        "the stop is not the heap-full sentence: {said:?}"
    );
    assert_eq!(
        written, "first read\n\n",
        "the first read did not succeed, or the second printed a text it could not have read whole: \
         {written:?}"
    );
}

/// The program this whole capability exists for: read one file, write it to another. `write_text`
/// takes a text the program read at run time - the pointer in its slot, the count in the eight bytes
/// before the bytes - so the copy is the language's own builtins end to end.
#[test]
fn a_program_copies_one_file_to_another() {
    let directory = scratch();
    let from = directory.join("copy-from.txt");
    let to = directory.join("copy-to.txt");
    std::fs::write(&from, "copied by the program").expect("the source is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nlet g = create(\"{}\");\nwrite_text(g, t);\n",
        from.display(),
        to.display()
    );
    let (status, written, said) = run_source(&source, &directory, "copy");
    let copied = std::fs::read_to_string(&to).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        copied, "copied by the program",
        "the second file does not hold what the first held: {copied:?}"
    );
}

/// A text the program read at run time is a pointer, and joining or comparing one is done by value:
/// both are written now, so this test asserts the routines they reach rather than the refusals it
/// used to make. A text and a value that is not a text is refused by the checker (`YEV3020`), so
/// there is no refusal left for this back end to make and a test of one could never fire.
#[test]
fn an_operation_on_a_read_text_joins_by_value() {
    for source in [
        "let f = open(\"/dev/null\");\nlet t = read_text(f);\nprint(t + \"x\");\n",
        "let f = open(\"/dev/null\");\nlet t = read_text(f);\nprint(\"x\" + t);\n",
    ] {
        let source = yev::Source::new("joined.yev", source);
        let compiled = yev::compile(&source).expect("the program is accepted");
        let module = yev::lower_optimised(&compiled).expect("the module lowers");
        let text = yev::native_arm64::assembly(&module).expect("it is written");
        assert!(
            text.contains("bl yev_text_concat"),
            "joining a text read at run time does not reach the routine that joins two texts"
        );
    }
}

/// A text read at run time compares by value: the emitted program walks the two length words and
/// then the bytes, so `t == "x"` asks the same question the interpreter answers.
#[test]
fn a_read_text_compares_by_value() {
    let source = yev::Source::new(
        "compare.yev",
        "let f = open(\"/dev/null\");\nlet t = read_text(f);\nprint(t == \"x\");\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("it is written");
    assert!(
        text.contains("bl yev_text_equal"),
        "the comparison does not reach the routine that compares two texts"
    );
}

/// A text built in a loop at the top level of a file grows in place, so the turns it gets out of the
/// heap are the heap's and not the copying join's: `n` turns of a two-byte piece reserve
/// `round8(2t)` on the turn that copies and nothing after it, and the last turn whose `round8(2t)`
/// fits in the region is the boundary.
///
/// Measured on tree `a41ea6ab`, before the file's own statements were analysed: 250 turns run and
/// 251 stop, which is the copying join's number - every turn allocated a fresh block and copied
/// everything built so far. Measured on this tree, where `lower_main` computes the in-place lists:
/// 32,764 turns run and print 65,528 bytes, 32,765 turns stop with the end of the arena's sentence and exit 1. The same
/// program inside a function reaches the same boundary, which is what says the two shapes are one
/// shape now. The heap is `HEAP_BYTES` - `READ_LIMIT` plus thirty-two kilobytes, 65,536 bytes,
/// against x86-64's 8 MiB `ARENA` - and it cannot be named further because `adr` reaches one
/// mebibyte and this assembler has no `adrp` (Q-23 in `docs/spec/OPEN-QUESTIONS.md`).
#[test]
fn a_text_built_in_a_loop_stops_where_this_targets_heap_ends() {
    let directory = scratch();
    let source = |turns: usize| {
        format!(
            "var built = \"\";\nvar turn = 0;\nwhile (turn < {turns}) {{\n    built = built + \"ab\";\n    turn = turn + 1;\n}}\nprint(built);\n"
        )
    };
    let (status, written, said) = run_source(&source(32_764), &directory, "heap-32764");
    assert_eq!(
        status,
        Some(0),
        "32,764 turns did not finish: {written} / {said}"
    );
    assert_eq!(
        written,
        format!("{}\n", "ab".repeat(32_764)),
        "32,764 turns did not print the text they built"
    );
    let (status, written, said) = run_source(&source(32_765), &directory, "heap-32765");
    assert_eq!(
        status,
        Some(1),
        "32,765 turns did not stop the run: {written} / {said}"
    );
    assert!(
        yev::native::memory_stop(&said).is_some(),
        "the run stopped with something other than the heap's sentence: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed part of a text it could not finish: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A text that grew in place leaves the arena where an allocation of the same size would have left
/// it: `yev_heap_next` is the grown block's end, `round8(length)` past the text's first byte, so
/// every block the allocator hands out afterwards is still eight-aligned.
///
/// The number is the boundary for a one-byte piece, which is the case that separates the rounded
/// bump pointer from the raw one: the last turn whose `round8(t)` fits in the 65,528 bytes between
/// the first block's bytes and the end of the region is `t = 65,528`. Measured on tree `6acf385`
/// with the growth in place: 65,528 turns run and print 65,528 bytes, 65,529 turns stop with
/// the end of the arena's sentence and exit 1. It is written inside a function for the reason the pin above gives: at
/// the top level the analysis never runs, so nothing grows there and this would measure the copying
/// join instead.
///
/// The rounding is what this test holds, and it holds it by a measurement rather than by a shape:
/// with the bump pointer left at the text's raw end, the next turn's block-end condition reads a
/// pointer short of the block's end, so the next append copies, and the boundary falls to under a
/// thousand turns - measured at 1,000 turns stopping with the end of the arena's sentence on the tree that dropped the
/// round-up.
#[test]
fn a_grown_text_leaves_the_arena_where_an_allocation_would_have() {
    let directory = scratch();
    let source = |turns: usize| {
        format!(
            "fn build(n: Int64) -> String {{\n    var out: String = \"\";\n    var i: Int64 = 0;\n    while (i < n) {{\n        out = out + \"a\";\n        i = i + 1;\n    }}\n    return out;\n}}\nprint(build({turns}));\n"
        )
    };
    let (status, written, said) = run_source(&source(65_528), &directory, "grow-65528");
    assert_eq!(
        status,
        Some(0),
        "65,528 one-byte turns did not finish: {written} / {said}"
    );
    assert_eq!(
        written,
        format!("{}\n", "a".repeat(65_528)),
        "65,528 one-byte turns did not print the text they built"
    );
    let (status, written, said) = run_source(&source(65_529), &directory, "grow-65529");
    assert_eq!(
        status,
        Some(1),
        "65,529 one-byte turns did not stop the run: {written} / {said}"
    );
    assert!(
        yev::native::memory_stop(&said).is_some(),
        "the run stopped with something other than the heap's sentence: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed part of a text it could not finish: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The gate: a join must not change the text on its left when the program still holds it.
///
/// The text is the last allocation - the literal on the right is in `.rodata`, not the arena - so a
/// back end that grows on the arena's condition alone grows it here, and `print(t)` then answers the
/// joined text instead of the text the file held. `in_place` is what says the left text is this
/// instruction's own, and this is the program that tells a back end which reads the field from one
/// that does not. Measured on the tree that ignored the field: `kept!` on both lines.
#[test]
fn a_join_does_not_change_the_text_the_program_still_holds() {
    let directory = scratch();
    let path = directory.join("held.txt");
    std::fs::write(&path, "kept").expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nlet j = t + \"!\";\nprint(j);\nprint(t);\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "held");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "kept!\nkept\n",
        "the join changed the text the program still holds: {written:?}"
    );
}

/// Two texts read from two files are two blocks, and joining them leaves both where they were: the
/// second text's block is allocated after the first's, so the first cannot be grown in place - its
/// block does not end at the arena's next block - and the join copies both sides into a fresh one.
///
/// This is the case the corpus could not hold. `a_join_of_two_texts_keeps_both_in_order` joins two
/// literals, which are in `.rodata` and never in the arena, and the loop case has one live text, so
/// no case in the suite had two heap texts alive across a join until this one and the one below.
#[test]
fn a_join_of_two_read_texts_keeps_the_second_one_whole() {
    let directory = scratch();
    let left = directory.join("left.txt");
    let right = directory.join("right.txt");
    std::fs::write(&left, "kept").expect("the left file is written");
    std::fs::write(&right, "second").expect("the right file is written");
    // Both files are opened before either is read, so the two texts are the last two allocations
    // and the right one's block starts where the left one's ends. An `open` copies its path into the
    // heap, so opening the second file between the two reads would put a block between them and the
    // case would say nothing about a join of adjacent texts.
    let source = format!(
        "let f = open(\"{}\");\nlet g = open(\"{}\");\nlet t = read_text(f);\nlet u = read_text(g);\nlet j = t + u;\nprint(t);\nprint(u);\nprint(j);\n",
        left.display(),
        right.display()
    );
    let (status, written, said) = run_source(&source, &directory, "two-reads");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "kept\nsecond\nkeptsecond\n",
        "the join changed one of the texts it was given: {written:?}"
    );
}

/// The sharp case, and the only shape that reaches the growing routine with something allocated after
/// the text it grows: a text the analysis has cleared, an empty text read after it, and an append.
///
/// The empty text's block is its count word alone, eight bytes, and it sits immediately after the
/// first text's block, so the first text's block ends eight bytes short of `yev_heap_next` - the
/// shape a growth condition that adds the count word back cannot tell from a text that is the last
/// allocation. Under that condition this program prints `kept!` for the first text, because the grow
/// writes its new length word and its appended byte into the empty text's block. Measured on the
/// tree that carried the condition, before `in_place` gated the routine: `kept!`, a blank line, then
/// `kept!`. The condition the tree has now reads `round8(length)`, which is exact for every producer
/// because the join and the slice ask the allocator for the length alone, so this program copies.
///
/// The first append after the binding copies - the analysis clears the appends after it, not it -
/// and that copy is what puts the text at the top of the arena where the second append could grow
/// it. The empty read is taken after that copy and before the second append, which is the only order
/// that puts an eight-byte block between a growable text and the top of the arena.
#[test]
fn a_join_after_an_empty_read_does_not_grow_into_it() {
    let directory = scratch();
    let full = directory.join("kept.txt");
    let empty = directory.join("empty.txt");
    std::fs::write(&full, "kept").expect("the full file is written");
    std::fs::write(&empty, "").expect("the empty file is written");
    let source = format!(
        "fn build() -> String {{\n    let f = open(\"{}\");\n    let g = open(\"{}\");\n    var built: String = read_text(f);\n    built = built + \"\";\n    let nothing: String = read_text(g);\n    built = built + \"ABCDE\";\n    print(built);\n    print(nothing);\n    return built;\n}}\nprint(build());\n",
        full.display(),
        empty.display()
    );
    let (status, written, said) = run_source(&source, &directory, "empty-read");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "keptABCDE\n\nkeptABCDE\n",
        "the join grew the first text into the empty text's block: {written:?}"
    );
}

/// The growing path, measured where the analysis clears it: a function that builds a text a piece at
/// a time appends to it in place from the second append on, so the turns a program gets out of the
/// heap are the heap's, not the copying join's.
///
/// The boundary is the same arithmetic the two pins below use - 65,536 less the first block's eight
/// bytes, and the last turn whose `round8(2t)` fits in that is 32,764 - but the first append copies,
/// because the analysis clears the appends after the first: the name's first write is the one that
/// may be another name's text, and the copy it makes is the name's own. Measured on tree `6acf385`
/// with the growth in place: 32,764 turns run and print 65,528 bytes, 32,765 turns stop with
/// `native::MEMORY`. The same program written at the top level of the file runs 246 turns and stops at
/// 247, which is the pin below and a hole in the lowering rather than in this routine: the file's
/// own statements are lowered by `lower_main`, which does not compute the in-place lists at all.
#[test]
fn a_text_built_in_a_function_grows_until_the_heap_ends() {
    let directory = scratch();
    let source = |turns: usize| {
        format!(
            "fn build(n: Int64) -> String {{\n    var out: String = \"\";\n    var i: Int64 = 0;\n    while (i < n) {{\n        out = out + \"ab\";\n        i = i + 1;\n    }}\n    return out;\n}}\nprint(build({turns}));\n"
        )
    };
    let (status, written, said) = run_source(&source(32_764), &directory, "grow-32764");
    assert_eq!(
        status,
        Some(0),
        "32,764 turns did not finish: {written} / {said}"
    );
    assert_eq!(
        written,
        format!("{}\n", "ab".repeat(32_764)),
        "32,764 turns did not print the text they built"
    );
    let (status, written, said) = run_source(&source(32_765), &directory, "grow-32765");
    assert_eq!(
        status,
        Some(1),
        "32,765 turns did not stop the run: {written} / {said}"
    );
    assert!(
        yev::native::memory_stop(&said).is_some(),
        "the run stopped with something other than the heap's sentence: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed part of a text it could not finish: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A struct on this target is its fields in the declaration's order, one slot each, and nothing
/// else: no block, no header, and the value's own slot is the first field's, so a field is an offset
/// and not a search. This is the reference's layout (`slots_of` in `compiler/src/native.rs`), which
/// is what makes a copy of a struct a copy of every slot.
///
/// The program computes a value after it builds the struct and prints that value too: a layout that
/// ran the struct's slots over the next value's would leave the first three prints right and the
/// fourth wrong, which is the failure the split of the work into two patches exists to catch.
#[test]
fn a_struct_is_its_fields_in_the_declaration_order() {
    let directory = scratch();
    let source = "struct P { x: Int64, y: Int64, z: Int64 }\nlet p = P(11, 22, 33);\nlet w = 7 * 6;\nprint(p.x);\nprint(p.y);\nprint(p.z);\nprint(w);\n";
    let (status, written, said) = run_source(source, &directory, "struct-slots");
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "11\n22\n33\n42\n",
        "the struct's slots and the value after it do not hold what the program put there: {written:?}"
    );
    // A field's kind is its declaration's type, so a text field prints as a text and a `Bool` as one
    // rather than as the number the slot holds.
    let source = "struct Q { name: String, ok: Bool }\nlet q = Q(\"kept\", true);\nprint(q.name);\nprint(q.ok);\n";
    let (status, written, said) = run_source(source, &directory, "struct-kinds");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "kept\ntrue\n",
        "a field did not print as its declared type: {written:?}"
    );
}

/// A struct crosses a call boundary in both directions, and neither side keeps a handle to the
/// other's slots: a parameter is a pointer the callee copies out of, and a result is a destination
/// pointer the caller passes and the callee copies into. A struct of twelve fields crosses the same
/// way a struct of two does, which is the reason for pointers rather than registers: the seam this
/// phase is building returns a twelve-field `Capabilities`.
///
/// Both functions loop, so neither is inlined and the boundary is really crossed - a call that the
/// optimiser folds into its caller would test the layout and not the convention. The value computed
/// after the call is printed last for the reason the layout test prints one: it is what a copy that
/// wrote over the next slot would change.
#[test]
fn a_struct_crosses_a_call_in_both_directions() {
    let directory = scratch();
    let source = "struct P { x: Int64, y: Int64 }\n\
fn add(p: P) -> Int64 {\n    var i: Int64 = 0;\n    while (i < 3) { i = i + 1; }\n    return p.x + p.y + i;\n}\n\
fn make(n: Int64) -> P {\n    var i: Int64 = 0;\n    while (i < n) { i = i + 1; }\n    return P(i, n * 2);\n}\n\
let p = P(30, 40);\nprint(add(p));\nprint(p.y);\n\
let q = make(5);\nlet w = 6 * 7;\nprint(q.x);\nprint(q.y);\nprint(w);\nprint(q.y + 1);\n";
    let (status, written, said) = run_source(source, &directory, "struct-call");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "73\n40\n5\n10\n42\n11\n",
        "a struct did not cross the call as a copy of its slots: {written:?}"
    );
}

/// A function is a value: a block holding the address to call, the name a report prints and that
/// name's length, and the call through it is a branch through the address in the block.
///
/// Two calls, one with no arguments and one with two, because the argument registers are the
/// caller's to fill and the callee's prologue is the same either way - the first says the block and
/// the branch work, the second says the arguments reach the callee through a call nobody could
/// resolve at compile time.
#[test]
fn a_function_is_a_value_and_a_call_through_one_reaches_it() {
    let directory = scratch();
    let source = "fn seven() -> Int64 { return 7; }\nfn add(a: Int64, b: Int64) -> Int64 { return a + b; }\n\
let g: () -> Int64 = seven;\nlet h: (Int64, Int64) -> Int64 = add;\nprint(g());\nprint(h(20, 22));\n";
    let (status, written, said) = run_source(source, &directory, "function-value");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "7\n42\n",
        "a call through a function value did not reach the function: {written:?}"
    );
}

/// An anonymous function is a function value with a count of captured slots after its name: with
/// none captured it is the same block a named function makes, and a call through it branches to it
/// like any other.
///
/// A closure that captures is called the same way, and the block is the hidden first parameter: the
/// body's prologue copies the captured slots out of it. The program below is the edge of that
/// convention rather than its breadth - one capture and one argument, both printed - because the
/// failure this catches is the boundary between the two being off by one: the argument would arrive
/// where the capture should be, and the print says so.
#[test]
fn an_anonymous_function_carries_its_captures_to_its_body() {
    let directory = scratch();
    let source = "fn apply(value: Int64, f: (Int64) -> Int64) -> Int64 { return f(value); }\n\
let triple = fn (x: Int64) -> Int64 { return x * 3; };\nprint(apply(4, triple));\n";
    let (status, written, said) = run_source(source, &directory, "closure");
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, "12\n",
        "a call through an anonymous function did not reach it: {written:?}"
    );
    // One capture and one argument, and both printed: the answer is the interpreter's, so a wrong
    // number here cannot agree with a wrong golden.
    let source = "let n: Int64 = 5;\n\
let show = fn (x: Int64) -> Int64 { print(n); print(x); return x; };\n\
print(show(41));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "capture");
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        (written.as_str(), expected.as_str()),
        (expected.as_str(), expected.as_str()),
        "a closure that captures printed something other than the interpreter's answer: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A file larger than the buffer stops the run instead of answering a text that is shorter than the
/// file: a program cannot tell a text of exactly the buffer's length from one cut at that length.
#[test]
fn a_file_larger_than_the_buffer_is_refused() {
    let directory = scratch();
    let path = directory.join("too-big.txt");
    let size = yev::native_arm64::READ_LIMIT + 1;
    std::fs::write(&path, "x".repeat(size)).expect("the file is written");
    let source = format!(
        "let f = open(\"{}\");\nlet t = read_text(f);\nprint(t);\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "too-big");
    assert_eq!(
        status,
        Some(1),
        "a file larger than the buffer did not stop the run: {written} / {said}"
    );
    // The whole line, because a prefix of it is what a length taken from the wrong constant still
    // satisfies: the first version of this test passed while the routine wrote eighty-eight bytes
    // of a thirty-five-byte sentence and the errno table spilled into it.
    assert_eq!(
        said,
        format!(
            "{}{}\n",
            yev::native::FILE_SIZE,
            yev::native_arm64::READ_LIMIT
        ),
        "the refusal is not YEV5034's sentence with this target's limit after it: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed part of a file it could not read whole: {written:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A program creates a file, writes a text through the handle, and the file the host reads back
/// holds exactly those bytes: `openat` with the flags `create` asks for, the path copied into the
/// heap with a zero after it, and `write` through the descriptor the kernel answered.
///
/// The path is the test's own and is written into the program, so two runs cannot write one file.
#[test]
fn a_program_creates_a_file_and_writes_what_it_is_given() {
    let directory = scratch();
    let path = directory.join("written.txt");
    let source = format!(
        "let out = create(\"{}\");\nwrite_text(out, \"hello\");\n",
        path.display()
    );
    let source = yev::Source::new("create.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let program = directory.join("program");
    std::fs::write(&program, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written, said) = start_fully(&program);
    let contents = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        contents, "hello",
        "the file does not hold what the program wrote: {contents:?}"
    );
}

/// A program that opens a file that is not there stops, names the path, and exits with a status that
/// is not 0 - it does not carry a negative number around as a descriptor.
#[test]
fn a_program_that_opens_a_missing_file_stops_naming_it() {
    let directory = scratch();
    let path = directory.join("not-there.txt");
    let source = format!(
        "let missing = open(\"{}\");\nprint(\"after\");\n",
        path.display()
    );
    let source = yev::Source::new("missing.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let text = yev::native_arm64::assembly(&module).expect("the emitter answers");
    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let program = directory.join("program");
    std::fs::write(&program, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written, said) = start_fully(&program);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(1),
        "a run that could not open the file did not stop with a status of its own: {written} / {said}"
    );
    assert!(
        said.contains(&format!("cannot open `{}`", path.display())),
        "the refusal does not name the path it could not open: {said:?}"
    );
    assert!(
        said.contains("No such file or directory (os error 2)"),
        "the refusal is not the interpreter's sentence, word and parentheses: {said:?}"
    );
    assert!(
        said.ends_with('\n'),
        "the refusal does not end its line, so it runs into whatever is printed next: {said:?}"
    );
    assert!(
        !written.contains('2') && !written.contains("cannot"),
        "part of the refusal went to the standard output: {written:?}"
    );
    assert!(
        !written.contains("after"),
        "the program went on after a failed open: {written}"
    );
}

/// The largest block the allocator can answer stays inside the region: its last byte is below
/// `yev_heap_end`, so the count word that follows the region is not the program's to write.
///
/// The size is `MAX_ALLOCATION`, which is the region less the count word: the largest block that
/// fits. The other side of that boundary is a test of its own - the region's own size is refused
/// with the heap-full sentence - because a block of `HEAP_BYTES` would put its bytes over
/// `yev_heap_next` and the bound is what stops it.
#[test]
fn the_largest_block_stays_inside_the_region() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::routines());
    text.push_str(&yev::native_arm64::allocator());
    text.push_str(&yev::native_arm64::fault());
    text.push_str(&format!(
        ".globl _start\n_start:\n\
         \x20   mov x0, #{}\n\
         \x20   bl yev_alloc\n\
         \x20   movz x2, #{}\n\
         \x20   movk x2, #{}, lsl #16\n\
         \x20   add x2, x0, x2\n\
         \x20   adr x1, yev_heap_end\n\
         \x20   cmp x2, x1\n\
         \x20   b.hi yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
        yev::native_arm64::MAX_ALLOCATION,
        yev::native_arm64::MAX_ALLOCATION & 0xFFFF,
        yev::native_arm64::MAX_ALLOCATION >> 16
    ));
    // The runtime's strings last: a string's bytes are not instructions, and text placed between
    // two instructions puts the next one off its four-byte boundary - the linker's own words, from
    // a first version of this that put them in the middle.
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    text.push_str(&yev::native_arm64::opener_strings());
    text.push_str(&yev::native_arm64::heap());
    let (status, written) = run_assembly(&text, "largest");
    assert_eq!(
        status,
        Some(7),
        "the largest block reached past the region, or the region is smaller than its constant: \
         {written}"
    );
}

/// The other side of the allocator's boundary: the region's own size is refused, with the sentence
/// the allocator writes, because a block of that many bytes would put its own bytes over
/// `yev_heap_next`. The largest block that fits is accepted by the test above; this is the size that
/// does not, and the two together pin the exact-fit rule from both sides.
#[test]
fn an_allocation_of_the_region_is_refused() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::routines());
    text.push_str(&yev::native_arm64::allocator());
    text.push_str(&yev::native_arm64::fault());
    text.push_str(&format!(
        ".globl _start\n_start:\n\
         \x20   movz x0, #{}\n\
         \x20   movk x0, #{}, lsl #16\n\
         \x20   bl yev_alloc\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
        yev::native_arm64::HEAP_BYTES & 0xFFFF,
        yev::native_arm64::HEAP_BYTES >> 16
    ));
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    text.push_str(&yev::native_arm64::opener_strings());
    text.push_str(&yev::native_arm64::heap());
    let directory = scratch();
    let (status, written, said) = run_assembly_fully(&text, "region-size", &directory);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(1),
        "an allocation of the whole region was answered instead of refused: {written}"
    );
    assert!(
        yev::native::memory_stop(&said).is_some(),
        "the stop is not the heap-full sentence: {said:?}"
    );
    assert!(
        written.is_empty(),
        "the program printed something before the refusal: {written:?}"
    );
}

/// A size that is not a multiple of eight does not misalign the next block: the advance is rounded
/// up to eight, so every pointer the allocator answers is aligned.
///
/// Measured before the rounding: sizes 3, 8 and 8 answered 0x403008, 0x403013 and 0x403023, and every
/// allocation after the first inherited the three bytes.
#[test]
fn a_size_that_is_not_a_multiple_of_eight_does_not_misalign_the_next() {
    let mut text = String::from(".text\n");
    text.push_str(&yev::native_arm64::routines());
    text.push_str(&yev::native_arm64::allocator());
    text.push_str(&yev::native_arm64::fault());
    text.push_str(
        ".globl _start\n_start:\n\
         \x20   mov x0, #3\n\
         \x20   bl yev_alloc\n\
         \x20   mov x0, #8\n\
         \x20   bl yev_alloc\n\
         \x20   mov x4, #8\n\
         \x20   udiv x3, x0, x4\n\
         \x20   mul x3, x3, x4\n\
         \x20   cmp x3, x0\n\
         \x20   b.ne yev_check_failed\n\
         \x20   mov x0, #7\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n\
         yev_check_failed:\n\
         \x20   mov x0, #1\n\
         \x20   mov x8, #93\n\
         \x20   svc #0\n",
    );
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    text.push_str(&yev::native_arm64::opener_strings());
    text.push_str(&yev::native_arm64::heap());
    let (status, written) = run_assembly(&text, "alignment");
    assert_eq!(
        status,
        Some(7),
        "a three-byte allocation misaligned the next block: {written}"
    );
}

/// Code in `.text` reaches a name in `.bss` with `adr`, and the store it makes there is still
/// there when it reads it back: the region a program writes into is addressed the way it addresses
/// its own strings, and it is writable at run time.
///
/// The status is the value the program stored and loaded, and it is not 0, so a run that fell
/// through to the exit without storing cannot pass.
#[test]
fn code_reaches_a_bss_region_with_adr_and_the_store_survives() {
    let text = ".globl _start\n_start:\n    adr x0, yev_heap\n    mov x1, #7\n    str x1, [x0]\n    ldr x2, [x0]\n    mov x0, x2\n    mov x8, #93\n    svc #0\n.bss\nyev_heap:\n    .space 16\n";
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = scratch();
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let (status, written) = start(&path);
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(7),
        "the value stored into .bss was not the value read back: {written}"
    );
}

/// Every scratch directory in this file comes from `scratch`, and `scratch` names it itself.
///
/// Two tests sharing a directory make the loser execute the winner's program under a parallel run -
/// a failure that reads like a compiler defect. A helper that takes the name from its caller only
/// moves the choice, so this one takes nothing: the name is a counter, and no two calls can agree.
#[test]
fn every_scratch_directory_comes_from_a_helper_that_names_it() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("aarch64_program.rs");
    let source = std::fs::read_to_string(&path).expect("this test reads its own file");
    assert!(
        source.contains("fn scratch()"),
        "the helper takes no name: a name a caller chooses is a name two callers can share"
    );
    let mut in_helper = false;
    let mut offenders: Vec<String> = Vec::new();
    // The search is built at run time so that this test's own line does not match itself, which is
    // the only reason a skip would be needed - and a skip is a hole an offender can hide in.
    let needle = concat!("temp_", "dir(");
    for (number, line) in source.lines().enumerate() {
        if line.starts_with("fn scratch(") {
            in_helper = true;
        } else if in_helper && line == "}" {
            in_helper = false;
        } else if !in_helper && line.contains(needle) {
            offenders.push(format!("{}: {}", number + 1, line.trim()));
        }
    }
    assert!(
        offenders.is_empty(),
        "these lines build a directory outside the helper:\n{}",
        offenders.join("\n")
    );
}

/// A closure that captures two values: the copy is unrolled over the count, and a count of two is
/// the first case where the loop's second step can land in the wrong slot without the first
/// showing it.
#[test]
fn a_closure_that_captures_two_values_prints_both() {
    let directory = scratch();
    let source = "let a: Int64 = 7;\n\
let b: Int64 = 9;\n\
let f = fn (x: Int64) -> Int64 { print(a); print(b); print(x); return x; };\n\
print(f(5));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "two-captures");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a closure that captures two values printed something other than the interpreter's answer"
    );
}

/// A closure whose body answers a struct: the block register takes the first one and the caller's
/// slots take the second, which is the one combination where the two compete for a register.
#[test]
fn a_closure_that_answers_a_struct_writes_every_slot() {
    let directory = scratch();
    let source = "struct Pair { left: Int64, right: Int64 }\n\
let n: Int64 = 3;\n\
let make = fn (x: Int64) -> Pair { return Pair(n, x); };\n\
let p = make(4);\n\
print(p.left);\n\
print(p.right);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "struct-answer");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a closure answering a struct wrote something other than the interpreter's answer"
    );
}

/// The device capability seam of part 32 §32.1, as `docs/mobile/api.md` names it:
/// `fn capabilities() -> Capabilities` answers a struct whose twelve fields are function values, a
/// program calls three of them through the value it got back, and the codes are the ones the stub
/// adapter answers. It needs the struct return, the function values in the fields and the call
/// through a field at once, which is why it is the interface rather than a shape.
#[test]
fn the_device_answers_its_capabilities_through_the_seam() {
    let directory = scratch();
    let source = "struct Capabilities {\n\
    camera: () -> Int64,\n\
    media: () -> Int64,\n\
    audio: () -> Int64,\n\
    video: () -> Int64,\n\
    location: () -> Int64,\n\
    maps: () -> Int64,\n\
    sensors: () -> Int64,\n\
    nearby: () -> Int64,\n\
    biometric: () -> Int64,\n\
    contacts: () -> Int64,\n\
    files: () -> Int64,\n\
    haptics: () -> Int64,\n\
}\n\
fn stub_camera() -> Int64 { return 0 - 101; }\n\
fn stub_media() -> Int64 { return 0 - 102; }\n\
fn stub_audio() -> Int64 { return 0 - 103; }\n\
fn stub_video() -> Int64 { return 0 - 104; }\n\
fn stub_location() -> Int64 { return 0 - 105; }\n\
fn stub_maps() -> Int64 { return 0 - 106; }\n\
fn stub_sensors() -> Int64 { return 0 - 107; }\n\
fn stub_nearby() -> Int64 { return 0 - 108; }\n\
fn stub_biometric() -> Int64 { return 0 - 109; }\n\
fn stub_contacts() -> Int64 { return 0 - 110; }\n\
fn stub_files() -> Int64 { return 0 - 111; }\n\
fn stub_haptics() -> Int64 { return 0 - 112; }\n\
fn stub_adapter() -> Capabilities {\n\
    return Capabilities(stub_camera, stub_media, stub_audio, stub_video, stub_location, \
stub_maps, stub_sensors, stub_nearby, stub_biometric, stub_contacts, stub_files, stub_haptics);\n\
}\n\
fn capabilities() -> Capabilities { return stub_adapter(); }\n\
let c = capabilities();\n\
print(c.camera());\n\
print(c.media());\n\
print(c.files());\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "capabilities");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "the seam answered something other than the interpreter's answer"
    );
}

/// The same named function called both directly and through a value. The block register is written
/// on both paths, so both calls put the argument in the same register; with the shift written on
/// only one of them the second line answers a number plus a heap pointer and the first still answers
/// what it should, which is why one line is not enough.
#[test]
fn the_same_function_answers_whether_it_is_named_or_reached_through_a_value() {
    let directory = scratch();
    let source = "fn inc(x: Int64) -> Int64 { return x + 1; }\n\
print(inc(1));\n\
let f = inc;\n\
print(f(1));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "both-paths");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a named function answered differently through a value than when named"
    );
}

/// The parameter ceiling the block register costs: seven parameters arrive, and the eighth is
/// refused and the refusal names it. Nine is already refused elsewhere in this file; that test holds
/// "far past the ceiling", and this one holds the ceiling itself, because a second hidden register
/// is cheap to add and nothing else counts them.
#[test]
fn seven_parameters_arrive_and_the_eighth_is_refused_by_name() {
    let directory = scratch();
    let mut params = Vec::new();
    let mut arguments = Vec::new();
    for index in 0..7 {
        params.push(format!("p{index}: Int64"));
        arguments.push(format!("{}", index + 1));
    }
    let source = format!(
        "fn seven({}) -> Int64 {{ return p6; }}\nprint(seven({}));\n",
        params.join(", "),
        arguments.join(", ")
    );
    let expected = interpreted_text(&source);
    let (status, written, said) = run_source(&source, &directory, "seven-parameters");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "seven parameters did not run: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "seven parameters did not answer the seventh argument"
    );
    let mut params = Vec::new();
    let mut arguments = Vec::new();
    for index in 0..8 {
        params.push(format!("p{index}: Int64"));
        arguments.push(format!("{}", index + 1));
    }
    let source = yev::Source::new(
        "eight-parameters.yev",
        format!(
            "fn eight({}) -> Int64 {{ return p7; }}\nprint(eight({}));\n",
            params.join(", "),
            arguments.join(", ")
        ),
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let refusal = yev::native_arm64::assembly(&module).expect_err("the eighth is refused");
    assert!(
        refusal.message.contains("parameter 7"),
        "the refusal does not name the parameter it refused: {refusal:?}"
    );
}

/// A wide result through a value, paired with the same function called by name, printing both
/// fields both ways: the destination pointer takes the second register on both paths, and the
/// direct calls say whether both formulas are right or only one of them is. This is the only shape
/// where the direct caller's register arithmetic and the through-a-value caller's are held to the
/// same callee with the destination pointer set and arguments present - the seam test has the
/// destination pointer with no arguments, and the struct-answering closure has arguments with a
/// lifted callee and a capture. If the two paths disagree by one register only when the destination
/// pointer is set, nothing else in this file would see it.
#[test]
fn a_wide_result_answers_the_same_through_a_value_as_by_name() {
    let directory = scratch();
    let source = "struct Pair { left: Int64, right: Int64 }\n\
fn make(a: Int64, b: Int64) -> Pair { return Pair(a, b); }\n\
let p = make(3, 4);\n\
print(p.left);\n\
print(p.right);\n\
let f = make;\n\
let q = f(5, 6);\n\
print(q.left);\n\
print(q.right);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "wide-through-value");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a wide result answered something other than the interpreter's answer"
    );
}

/// `int_text` writes the decimal digits of a whole number, held to the interpreter over the values
/// whose digits are the shapes that go wrong: zero, one digit, a run of them, a negative, and the
/// largest one there is. The last line joins the answer to two texts, because a text this back end
/// builds has to be a text like any other - its length in the eight bytes in front of its bytes.
#[test]
fn int_text_writes_the_digits_the_interpreter_writes() {
    let directory = scratch();
    let source = "print(int_text(0));\n\
print(int_text(7));\n\
print(int_text(1234));\n\
print(int_text(0 - 56));\n\
print(int_text(9223372036854775807));\n\
print(int_text(0 - 9223372036854775807 - 1));\n\
print(\"x\" + int_text(42) + \"y\");\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "int-text");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "`int_text` wrote something other than the interpreter's digits"
    );
}

/// The bootstrap's own capability seam, emitted and run: `bootstrap/mobile/capability.yev` asks the
/// device for its capabilities, calls every field through the value it got back and prints one line
/// per capability. This is the file, not a copy of it, so the difference it records is the one
/// between the interface working and the file compiling - both of which it now does.
#[test]
fn the_bootstrap_capability_file_answers_its_report_on_the_arm() {
    let directory = scratch();
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../bootstrap/mobile/capability.yev");
    let source = std::fs::read_to_string(&path).expect("the capability seam is readable");
    let expected = interpreted_text(&source);
    let (status, written, said) = run_source(&source, &directory, "capability-file");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the capability seam did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "the capability seam's report is not the interpreter's"
    );
    // The comparison above is to the interpreter's own answer, so a stub that answered something
    // else would move that answer with it and leave the comparison green. The report itself is
    // pinned here: twelve lines, and the codes -101 through -112 in the table's order, which is what
    // the row says the seam answers.
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(
        lines.len(),
        12,
        "the seam's report is twelve lines, one per capability: {written:?}"
    );
    // Each line whole, not only at its tail: a capability whose name changed while its code kept
    // its place would leave the comparison above green, because the comparison is to the
    // interpreter's answer and that answer moves with the stub. The names are the seam's own, in the
    // table's order, so the pin holds a line and not half of one.
    let names = [
        "camera",
        "media",
        "audio",
        "video",
        "location",
        "maps",
        "sensors",
        "nearby",
        "biometric",
        "contacts",
        "files",
        "haptics",
    ];
    for (line, (name, code)) in lines.iter().zip(names.iter().zip(101..=112)) {
        assert_eq!(
            *line,
            format!("{name} -{code}"),
            "a capability line is not the name and the code the table gives it: {line:?}"
        );
    }
}

/// An enum and a `match` that destructures it: the case is the tag at the value's own slot and its
/// fields after it, the test is the tag against the case's position in the declaration, and the
/// field of a case is the slot at that position. The third case has no field, so the widest case is
/// what gives the enum its width and a case of the other shape leaves the rest of the slots alone.
#[test]
fn an_enum_matches_by_its_tag_and_destructures_its_fields() {
    let directory = scratch();
    let source = "enum Shape {\n\
    Circle(radius: Int64),\n\
    Square(side: Int64),\n\
    Dot,\n\
}\n\
fn area(shape: Shape) -> Int64 {\n\
    match shape {\n\
        when Circle(radius) { return 3 * radius * radius; }\n\
        when Square(side) { return side * side; }\n\
        when Dot { return 0; }\n\
    }\n\
}\n\
print(area(Circle(2)));\n\
print(area(Square(5)));\n\
print(area(Dot));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "enum-match");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "an enum and its `match` answered something other than the interpreter's answer"
    );
}

/// An optional is the tag and then the value's slots: `some` writes one and the value after it,
/// `none` writes zero, and the fallback reads the tag before it reads the value. The program prints
/// a present value and an absent one, so a tag read from the wrong slot or a value copied from the
/// tag's own slot shows in the answer.
#[test]
fn an_optional_is_its_tag_and_the_value_after_it() {
    let directory = scratch();
    let source = "let present: ?Int64 = some(41);\n\
let absent: ?Int64 = none;\n\
print(present ?? 0);\n\
print(absent ?? 0);\n\
let seven: ?Int64 = some(7);\n\
print((seven ?? 0) * 2);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "optional");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "an optional answered something other than the interpreter's answer"
    );
}

/// A range is the number it starts at and the number it stops below, in the slots after its own, so
/// a second walk reads them again rather than consuming them. The program walks one range twice and
/// walks a second one to a total, so a bound read from the wrong slot shows as a wrong walk rather
/// than as a crash.
#[test]
fn a_range_is_walked_and_its_bounds_are_read_again() {
    let directory = scratch();
    let source = "let r = range(0, 3);\n\
for (i in r) { print(i); }\n\
for (i in r) { print(i); }\n\
var total = 0;\n\
for (n in range(1, 5)) { total = total + n; }\n\
print(total);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "range");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a range answered something other than the interpreter's answer"
    );
}

/// A field read off a parameter and off a copy, printed. Before the type map these two printed
/// nothing: the arm knew a value's declaration only when this function had built it, so a field of
/// a parameter or of a copy arrived with no kind and the print was refused by name. The declaration
/// supplies the kind now, and this is the run that holds it - the corpus holds neither shape, so
/// without this the widening would be held by the pass alone.
#[test]
fn a_field_of_a_parameter_and_of_a_copy_prints() {
    let directory = scratch();
    let source = "struct Pair { left: Int64, right: String }\n\
fn show(pair: Pair) -> Unit {\n\
    print(pair.left);\n\
    print(pair.right);\n\
    return;\n\
}\n\
let a = Pair(7, \"seven\");\n\
show(a);\n\
let b = a;\n\
print(b.right);\n\
print(b.left);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "fields");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a field of a parameter or of a copy printed something other than the interpreter's answer"
    );
}

/// An element read out of a list of text is a text, and one read out of a list of floats is a
/// float. The `At` arm used to end its representation match with `_ => Int`, so an element of a
/// list of text was recorded as an integer and `print(texts[0])` printed the pointer as a number:
/// not a refusal and not a gap, a program answering something false. The list arrives three ways -
/// built here, taken as a parameter and answered by a call - because the representation of an
/// element is the element type's whatever the list came from.
#[test]
fn an_element_of_a_list_prints_as_its_own_type() {
    let directory = scratch();
    let source = "fn second(items: List<String>) -> String { return items[1]; }\n\
fn first(items: List<String>) -> String { return items[0]; }\n\
let texts: List<String> = [\"alpha\", \"beta\"];\n\
print(texts[0]);\n\
print(second(texts));\n\
print(first([\"gamma\", \"delta\"]));\n\
let numbers: List<Float64> = [1.5, 2.25];\n\
print(numbers[0] + numbers[1]);\n\
print(numbers[1] - numbers[0]);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "list-elements");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "an element of a list printed as something other than its own type"
    );
}

/// Three shapes a list's element type reaches, each held to the interpreter: a text element of a
/// list taken as a parameter, a float element of a list taken as a parameter, and a conversion of a
/// float element. Before the element's representation came from its own type, the first printed the
/// pointer as a number, the second printed the bit pattern as a number, and the third refused with
/// a sentence about conversions when the fault was the representation.
#[test]
fn a_list_taken_as_a_parameter_keeps_its_element_type() {
    let directory = scratch();
    let source = "fn show_texts(items: List<String>) -> Unit {\n\
    print(items[0]);\n\
    print(items[1]);\n\
    return;\n\
}\n\
fn show_values(values: List<Float64>) -> Unit {\n\
    print(values[0]);\n\
    return;\n\
}\n\
fn truncate(values: List<Float64>) -> Int64 { return values[0] as Int64; }\n\
show_texts([\"a\", \"b\"]);\n\
show_values([1.5]);\n\
print(truncate([1.75]));\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "list-parameters");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a list taken as a parameter lost its element type"
    );
}

/// A tuple inside a tuple: the outer tuple's second element starts at the offset the first one
/// takes, so a position read has to count the widths before it rather than the positions. The
/// program reads both inner tuples, so an offset counted in positions shows as a wrong number.
#[test]
fn a_tuple_inside_a_tuple_reads_by_its_offsets() {
    let directory = scratch();
    let source = "let nested = ((1, 2), (3, 4));\n\
print(nested.0.1);\n\
print(nested.1.0);\n\
let flat = (7, \"seven\", true);\n\
print(flat.0);\n\
print(flat.1);\n\
print(flat.2);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "tuples");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a tuple answered something other than the interpreter's answer"
    );
}

/// A list prints as the interpreter prints one: its values in order, between brackets, separated
/// by a comma and a space. The empty list prints as two brackets, and a list printed beside another
/// value keeps the space `print` writes between its arguments. The expected text is the
/// interpreter's, so a list written any other way fails here.
#[test]
fn a_list_prints_as_its_values_between_brackets() {
    let directory = scratch();
    let source = "let numbers: List<Int64> = [3, 4, 5];\n\
print(numbers);\n\
let empty: List<Int64> = [];\n\
print(empty);\n\
let one: List<Int64> = [7];\n\
print(one);\n\
print(numbers, empty);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "list_print");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a list printed something other than the interpreter's text"
    );
}

/// Every block the runtime allocates is written with exactly the bytes it asked for. The list arm
/// was not: it allocated `16 + 8 * len` and wrote `24 + 8 * len`, so the next allocation's count
/// word landed on the last value. This keeps two blocks of each kind alive at once - two joined
/// texts, two lists, and a text built after the lists - and prints all of them, so a block that
/// overruns its own bytes shows as a corrupted neighbour rather than as a number nobody checks.
#[test]
fn two_blocks_of_each_kind_alive_at_once_keep_their_values() {
    let directory = scratch();
    // The joined texts are built in a loop, so the join happens at run time: a `var` initialised
    // from two literals is folded by the optimiser and never reaches the runtime routine that
    // allocates the joined block.
    let source = "var built = \"\";\n\
var turn = 0;\n\
while (turn < 20) {\n\
    built = built + \"ab\";\n\
    turn = turn + 1;\n\
}\n\
let one: List<Int64> = [1, 2, 3];\n\
let two: List<Int64> = [4, 5, 6];\n\
var after = built + \"!\";\n\
print(built, after);\n\
print(one, two);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "blocks");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a block written past its own bytes corrupted the block built beside it"
    );
}

/// The float shapes the corpus does not hold, printed against the interpreter's text. Three of them
/// are the shapes that break a buffer rather than a rounding rule: the smallest denormal renders as
/// 326 characters, the largest double as 309 digits, and `1e20` as twenty-one digits with no point.
/// `float_state` sizes each decimal buffer at 900 bytes and the rendered text at 1200, and nothing
/// in the corpus printed a shape anywhere near those, so nothing would have noticed a buffer that
/// was short by a byte on a shape no case reached.
#[test]
fn the_float_shapes_the_corpus_does_not_hold_print_as_the_interpreter_prints_them() {
    let directory = scratch();
    let source = "print(0.1 + 0.2);\n\
print(1.0 / 3.0);\n\
print(1e20);\n\
print(5e-324);\n\
print(1.7976931348623157e308);\n\
print(9007199254740993.0);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "float_shapes");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a float printed something other than the interpreter's text"
    );
}

/// The agreements the corpus does not hold, and the two places a copy of the reference can be wrong
/// on this arm: a `Bool` key, whose slot has to compare as a word; the miss answer, which is -1 in a
/// sixty-four-bit register and would be 0xFFFFFFFF in a thirty-two-bit one; and the entry stride,
/// which only a map of several entries with values shows. The comparison is called both ways round,
/// because `yev_map_equal` is symmetric and the corpus only ever calls it one way: the property was
/// held by an argument and not by a run.
#[test]
fn a_set_of_bools_a_shared_prefix_and_a_comparison_both_ways_round() {
    let directory = scratch();
    let source = "let flags: Set<Bool> = [true, true, false];\n\
print(len(flags));\n\
print(has(flags, true));\n\
print(has(flags, false));\n\
let numbers: Set<Int64> = [1, 1, 2];\n\
print(len(numbers));\n\
print(has(numbers, 1));\n\
print(has(numbers, 3));\n\
let words: Set<String> = [\"abc\", \"abd\", \"aBc\"];\n\
print(len(words));\n\
print(has(words, \"abd\"));\n\
print(has(words, \"abe\"));\n\
let ages = [\"sam\": 31, \"ada\": 36];\n\
let same = [\"ada\": 36, \"sam\": 31];\n\
print(ages == same);\n\
print(same == ages);\n\
print(has(ages, \"ada\"));\n\
print(has(ages, \"zoe\"));\n\
let big = [\"a\": 1, \"b\": 2, \"c\": 3, \"d\": 4];\n\
print(len(big));\n\
print(get(big, \"c\") ?? 0);\n\
print(get(big, \"zz\") ?? 9);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "map_agreements");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a set or a map answered something other than the interpreter's answer"
    );
}

/// The key shapes the corpus still does not hold: a text key that differs only in length, a map
/// keyed by a `Bool`, and two texts that share a suffix rather than a prefix. All three are answered
/// by the same comparison - the length words, then the bytes - so this is the run that says the
/// comparison is right on the shapes the corpus reaches with none.
#[test]
fn keys_that_differ_only_in_length_and_keys_that_are_bools() {
    let directory = scratch();
    let source = "let texts: Set<String> = [\"ab\", \"abc\", \"ab\"];\n\
print(len(texts));\n\
print(has(texts, \"ab\"));\n\
print(has(texts, \"abc\"));\n\
print(has(texts, \"abcd\"));\n\
let suffixes: Set<String> = [\"xbc\", \"abc\", \"bbc\"];\n\
print(len(suffixes));\n\
print(has(suffixes, \"abc\"));\n\
print(has(suffixes, \"zbc\"));\n\
let flags = [true: 1, false: 2];\n\
print(len(flags));\n\
print(has(flags, true));\n\
print(get(flags, true) ?? 0);\n\
print(get(flags, false) ?? 0);\n\
let other = [false: 2, true: 1];\n\
print(flags == other);\n";
    let expected = interpreted_text(source);
    let (status, written, said) = run_source(source, &directory, "key_shapes");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        written, expected,
        "a key shape answered something other than the interpreter's answer"
    );
}

/// `write_bytes` on this target: the bytes a program gives are the bytes the file holds, all 256 of
/// them, with nothing between them and nothing added.
#[test]
fn the_bytes_a_program_writes_are_the_bytes_it_wrote() {
    let directory = scratch();
    let path = directory.join("bytes.bin");
    let source = format!(
        "let out = create(\"{}\");\nwrite_bytes(out, [0, 127, 128, 195, 255, 10]);\nprint(\"written\");\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "bytes");
    let bytes = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        status,
        Some(0),
        "the program did not finish: {written} / {said}"
    );
    assert_eq!(
        bytes,
        vec![0u8, 127, 128, 195, 255, 10],
        "the file does not hold the bytes the program wrote: {bytes:?}"
    );
}

/// A value that is not a byte stops the run before it is written, with the interpreter's own
/// sentence and the number the run actually had, and the file holds nothing.
#[test]
fn a_program_stops_on_a_value_that_is_not_a_byte() {
    let directory = scratch();
    let path = directory.join("refused.bin");
    let source = format!(
        "let out = create(\"{}\");\nwrite_bytes(out, [0, 256]);\nprint(\"written\");\n",
        path.display()
    );
    let (status, written, said) = run_source(&source, &directory, "refused");
    let bytes = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(status, Some(1), "the run did not stop: {written} / {said}");
    assert!(
        said.contains("error[YEV4079]") && said.contains("256 is not one"),
        "the stop does not name the value the run had: {said:?}"
    );
    assert!(
        bytes.is_empty(),
        "a refused run wrote bytes anyway: {bytes:?}"
    );
}

/// A write the file does not take names the file on this target too. The path is kept by descriptor
/// when the file is opened, because the failure path has only the descriptor: the sentence is the
/// interpreter's, word for word, and the same one x86-64 writes.
#[test]
fn a_write_the_file_does_not_take_names_the_file_on_the_arm() {
    let directory = scratch();
    let source = "let f = open(\"/dev/null\");\nwrite_text(f, \"x\");\nprint(\"carried on\");\n";
    let (status, written, said) = run_source(source, &directory, "refused-write");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(status, Some(1), "the run did not stop: {written} / {said}");
    assert_eq!(written, "", "it printed anyway");
    assert_eq!(
        said, "error[YEV4039]: `/dev/null` was opened for reading, and this writes to it\n",
        "the stop is not the interpreter's sentence"
    );
}

/// The same stop on this target: a program that would hold more files open than the tables have
/// entries stops with `YEV4082` rather than recording a descriptor past their end.
#[test]
fn a_run_that_would_name_more_files_than_it_has_room_for_stops_on_the_arm() {
    let directory = scratch();
    let path = directory.join("many.txt");
    let mut source_text = String::new();
    for index in 0..257 {
        source_text.push_str(&format!("let f{index} = create(\"{}\");\n", path.display()));
    }
    source_text.push_str("print(\"all open\");\n");
    let (status, written, said) = run_source(&source_text, &directory, "no-room");
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(status, Some(1), "the run did not stop: {written} / {said}");
    assert_eq!(written, "", "it printed anyway");
    assert_eq!(
        said,
        "error[YEV4082]: this run can name 256 open files, and this open is one past the table\n",
        "the stop is not the sentence the tables' size is stated with"
    );
}
