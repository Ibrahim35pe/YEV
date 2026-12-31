//! What a target is, in the one place the writers read it from.
//!
//! The machine number was written as a literal in two files - once in the object writer and once in
//! the linker - and checked as a literal in a third place. A second target would have made that
//! three copies of a number that has to agree, which is the same shape of defect the syscall seam
//! was built to remove: a fact stated in as many places as it is used.

/// A machine this compiler can write a file for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    X86_64,
    AArch64,
}

impl Machine {
    /// The `e_machine` number the ELF header carries: `EM_X86_64` 62, `EM_AARCH64` 183.
    pub fn number(self) -> u16 {
        match self {
            Machine::X86_64 => 62,
            Machine::AArch64 => 183,
        }
    }

    /// The name a diagnostic uses.
    pub fn name(self) -> &'static str {
        match self {
            Machine::X86_64 => "x86-64",
            Machine::AArch64 => "AArch64",
        }
    }
}
