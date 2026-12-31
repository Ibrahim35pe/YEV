//! A program that only exits, through this repository's own assembler, object writer and linker,
//! and then actually run.
//!
//! This is the smoke test for the target. There is no host assembler for AArch64 on this machine,
//! so every step from the text to the bytes is the repository's own code, and the only thing that
//! can say whether the chain is sound is running what it produced.

use std::process::Command;

use yev::target::Machine;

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
        ("print(0);\n", "0"),
        ("print(42);\n", "42"),
        ("print(\"hello\");\n", "hello"),
        ("print(\"a b\");\n", "a b"),
        ("print(\"tab\\there\");\n", "tab\there"),
        ("print(\"no\u{a0}break\");\n", "no\u{a0}break"),
        ("print(true);\n", "true"),
        ("print(false);\n", "false"),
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
        ("fn show(x: Int64) { print(x); }\nshow(42);\n", "42"),
        ("fn show(x: Int64) { print(x); }\nshow(0);\n", "0"),
        (
            "fn add(a: Int64, b: Int64) -> Int64 { return a + b; }\nprint(add(1, 2));\n",
            "3",
        ),
        (
            "fn twice(x: Int64) -> Int64 { return x + x; }\nprint(twice(21));\n",
            "42",
        ),
        (
            "fn mul(a: Int64, b: Int64) -> Int64 { return a * b; }\nprint(mul(6, 7));\n",
            "42",
        ),
        (
            "fn sub(a: Int64, b: Int64) -> Int64 { return a - b; }\nprint(sub(50, 8));\n",
            "42",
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
    // Two values: the integer routine's digit loop ends with its working register at zero, so the
    // second call would print a zero rather than the second value. Refused, with the count.
    let source = yev::Source::new("two.yev", "print(1, 2);\n");
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert!(
        refused.message.contains("print of 2 values") && refused.message.contains("prints one"),
        "the refusal says how many values and what the back end has: {}",
        refused.message
    );

    // A parameter this back end cannot pass: the first eight go in registers and the rest on the
    // stack, and the refusal names the parameter rather than silently dropping it.
    let source = yev::Source::new(
        "nine.yev",
        "fn f(a: Int64, b: Int64, c: Int64, d: Int64, e: Int64, g: Int64, h: Int64, i: Int64, j: Int64) { print(a); }\nf(1, 2, 3, 4, 5, 6, 7, 8, 9);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let refused = yev::native_arm64::assembly(&module).expect_err("it is refused");
    assert!(
        refused.message.contains("parameter 8") && refused.message.contains("on the stack"),
        "the refusal names the parameter and what it would need: {}",
        refused.message
    );
}

/// A scratch directory for one test, named for the test that asked for it.
///
/// Two tests that build a directory from the process id alone share one, and under a parallel test
/// run the loser executes the winner's program - which is a failure that reads like a compiler
/// defect and is a test defect. The name is the test's, so no two tests can share one by accident,
/// and a third test gets its own by calling this rather than by copying a neighbour.
fn scratch() -> std::path::PathBuf {
    // The name comes from here, not from the caller: a caller-chosen name is two tests choosing the
    // same one, which is the defect this replaced. Each call takes the next number, so no two
    // directories can share a name whatever the tests are called.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let directory =
        std::env::temp_dir().join(format!("yev-aarch64-{}-{number}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory to run in");
    directory
}

/// Start one program under the runner and answer the status it exited with.
///
/// One site, so the suite's guard has one line to read: the program this starts is the one the
/// test built, and the runner is only how the machine gets to it.
fn start(program: &std::path::Path) -> (Option<i32>, String) {
    let output = Command::new(runner()) // guard: a program a variable names
        .arg(program)
        .output()
        .expect("the runner starts");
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
        // The parameter stores are the ones that write the registers the caller passed, x0 and x1.
        // The constants the arms print are stored too, and they are a different question.
        if !line.starts_with("str x0,") && !line.starts_with("str x1,") {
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
    // Each parameter's register reaches its own slot, in the order they arrive: x0 to the first and
    // x1 to the second. A store of both from x0 fails here rather than only in the run.
    assert_eq!(
        (slots[0].0, slots[1].0),
        (0, 1),
        "the first parameter is stored from x0 and the second from x1: {slots:?}"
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
    assert_eq!(written, "12", "both parameters are printed, in order");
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
    assert_eq!(written, "01", "each call prints the arm its argument took");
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
        written, "13",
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
        written, "13",
        "the block's arm and the second function both print"
    );
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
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
