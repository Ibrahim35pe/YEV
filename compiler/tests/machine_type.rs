//! The machine number is a value the writers read, not a constant each of them writes.

use yev::target::Machine;

#[test]
fn the_object_header_carries_the_machine_it_was_asked_for() {
    let text = ".text\n.globl main\nmain:\n    ret\n";
    let assembly = yev::yma::parse(text).expect("it parses");
    let x86 = yev::elf::object(&assembly).expect("an x86-64 object");
    assert_eq!(u16::from_le_bytes([x86[18], x86[19]]), 62, "EM_X86_64");
    let arm = yev::elf::object_for(Machine::AArch64, &assembly).expect("an AArch64 object");
    assert_eq!(u16::from_le_bytes([arm[18], arm[19]]), 183, "EM_AARCH64");
    // Everything else about the two files is the same shape: the machine number is the only field
    // that moved, which is what makes it a value rather than a second code path.
    assert_eq!(x86.len(), arm.len());
    assert_eq!(&x86[..18], &arm[..18]);
    assert_eq!(&x86[20..], &arm[20..]);
}

#[test]
fn the_reader_refuses_an_object_built_for_another_machine_and_says_which() {
    let text = ".text\n.globl main\nmain:\n    ret\n";
    let assembly = yev::yma::parse(text).expect("it parses");
    let x86 = yev::elf::object(&assembly).expect("an x86-64 object");
    // Read as x86-64: accepted, which is the control.
    yev::linker::open(&x86, "the object").expect("an x86-64 object read as x86-64");
    // Read as AArch64: refused, and the sentence names both machines.
    let refused = yev::linker::open_for(Machine::AArch64, &x86, "the object")
        .expect_err("an x86-64 object read as AArch64");
    let sentence = format!("{refused:?}");
    assert!(
        sentence.contains("62") && sentence.contains("183") && sentence.contains("AArch64"),
        "the refusal names what it found and what it links: {sentence}"
    );
}
