//! `yev_print_i64` on AArch64, assembled by this repository's own assembler, linked by its own
//! linker, and run.
//!
//! The integer routine is where a wrong immediate or a wrong register width stops being a status
//! and becomes text, so the assertion is the exact bytes the program wrote, one value at a time, so
//! a failure names the value that failed. The exit status is asserted separately: a routine that
//! writes the right digits and exits with the wrong status is still broken.

#[path = "common/mod.rs"]
mod common;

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

/// Where a runner for this target can be, and a loud failure when there is none.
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

/// Assemble, link and run one program, and answer its status and the bytes it wrote.
fn run(text: &str, _name: &str) -> (Option<i32>, String) {
    let assembly = yev::aarch64::parse(text).expect("the assembler reads the program");
    let object = yev::elf::object_for(Machine::AArch64, &assembly).expect("the object writer");
    let read = yev::linker::open_for(Machine::AArch64, &object, "the object")
        .expect("the linker reads it back");
    let binary = yev::linker::link_for(Machine::AArch64, &[read], &["the object".to_string()])
        .expect("the linker links it");
    let directory = common::scratch();
    std::fs::create_dir_all(&directory).expect("a directory to run in");
    let path = directory.join("program");
    std::fs::write(&path, &binary).expect("the program is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("the program is marked runnable");
    }
    let output = Command::new(runner()) // guard: a program a variable names
        .arg(&path)
        .output()
        .expect("the runner starts");
    let _ = std::fs::remove_dir_all(&directory);
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).to_string(),
    )
}

/// The runtime's routines with a `_start` that loads one value, prints it and exits 7.
fn program(load: &str) -> String {
    let mut text = yev::native_arm64::routines();
    text.push_str(".globl _start\n_start:\n");
    text.push_str(load);
    text.push_str("    bl yev_print_i64\n");
    text.push_str("    mov x0, #7\n");
    text.push_str("    mov x8, #93\n");
    text.push_str("    svc #0\n");
    // The write routine's own sentence, because a write that fails stops the run with it: this
    // program is hand-written, so the string `routines()` refers to is this test's to emit.
    text.push_str(&format!(
        "yev_cannot_write:\n    .ascii {}\n",
        yev::yma::ascii_literal(yev::native_arm64::CANNOT_WRITE)
    ));
    text.push_str(&yev::native_arm64::runtime_strings(&module_with_no_spawns()));
    // The storage the runtime's own drain reads: the queue's tables are in `heap()`, and a program
    // that emits the code without them is a program that does not link.
    text.push_str(&yev::native_arm64::heap());
    text
}

#[test]
fn the_integer_routine_writes_the_digits_of_each_value() {
    // Zero, a single digit, two digits, the two signs of one digit, a value with a zero digit in
    // it, the largest value, and the smallest one - which is the case a `neg` that overflows gets
    // wrong: `-(-2^63)` is not representable, so a routine that negates it in place leaves it
    // negative and prints a minus sign in front of a magnitude it does not have.
    let cases: [(&str, &str, &str); 8] = [
        ("zero", "    mov x0, #0\n", "0"),
        ("one-digit", "    mov x0, #7\n", "7"),
        ("two-digits", "    mov x0, #42\n", "42"),
        ("minus-one", "    mov x0, #1\n    neg x0, x0\n", "-1"),
        ("minus-ninety", "    mov x0, #90\n    neg x0, x0\n", "-90"),
        ("a-zero-digit", "    mov x0, #1000\n", "1000"),
        (
            "the-largest",
            "    movz x0, #65535\n    movk x0, #65535, lsl #16\n    movk x0, #65535, lsl #32\n    movk x0, #32767, lsl #48\n",
            "9223372036854775807",
        ),
        (
            "the-smallest",
            "    movz x0, #32768, lsl #48\n",
            "-9223372036854775808",
        ),
    ];
    for (name, load, expected) in cases {
        let (status, written) = run(&program(load), name);
        assert_eq!(
            written, expected,
            "the value `{name}` is written as its digits"
        );
        assert_eq!(
            status,
            Some(7),
            "the program `{name}` exits with the status it asked for"
        );
    }
}
