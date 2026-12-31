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
    let directory = std::env::temp_dir().join(format!("yev-aarch64-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory to run in");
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
    let directory =
        std::env::temp_dir().join(format!("yev-aarch64-runtime-{}", std::process::id()));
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
        let directory =
            std::env::temp_dir().join(format!("yev-aarch64-emitted-{}", std::process::id()));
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
        let directory =
            std::env::temp_dir().join(format!("yev-aarch64-call-{}", std::process::id()));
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
    let directory = std::env::temp_dir().join(format!("yev-aarch64-status-{}", std::process::id()));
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
    let directory = std::env::temp_dir().join(format!("yev-aarch64-call-{}", std::process::id()));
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
    let directory = std::env::temp_dir().join(format!("yev-aarch64-write-{}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("a directory to run in");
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
        .split("yev_show:")
        .nth(1)
        .expect("the emitted text has the callee");
    // The callee's own lines, up to the next function's label: a store in another function is a
    // different function's slot and says nothing about this frame.
    let mut callee = String::new();
    for line in body.lines() {
        if line.starts_with("yev_") && line.ends_with(':') {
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
    let mut slots: Vec<u64> = Vec::new();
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
        slots.push(offset);
    }
    assert_eq!(
        slots.len(),
        2,
        "the two parameters are two stores: {slots:?}"
    );
    assert_ne!(slots[0], slots[1], "the two slots are different slots");
    for offset in &slots {
        assert_eq!(
            offset % 8,
            0,
            "a slot offset is a multiple of the access size: {offset}"
        );
        assert!(
            offset + 8 <= frame_bytes,
            "the slot at {offset} is inside a frame of {frame_bytes}"
        );
    }

    let assembly = yev::aarch64::parse(&text).expect("the assembler reads what it wrote");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("it assembles");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = std::env::temp_dir().join(format!("yev-aarch64-two-{}", std::process::id()));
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
    assert_eq!(written, "12", "both parameters are printed, in order");
    assert_eq!(
        status,
        Some(0),
        "and the program exits with the status it asked for"
    );
}
