//! AArch64 instruction encodings.
//!
//! There is no assembler for this target on the machine this is built on - `as` is x86-64 only and
//! no `aarch64-linux-gnu-as` is installed - so the repository's own encoder is the only way to
//! produce an AArch64 binary at all. That makes every encoding here a claim with nothing behind it
//! but the architecture manual: there is no host tool whose bytes these can be compared against.
//!
//! So each one is pinned by a test that states the bytes and says where they come from in the
//! manual, field by field. A wrong encoding is then caught by a test that runs nothing, and the
//! runner only has to confirm that the ones already derived are the ones that work.

/// A 32-bit AArch64 instruction word, as it goes into `.text` little-endian.
pub type Word = u32;

/// `MOVZ Xd, #imm16` - move a 16-bit immediate into a register, zeroing the rest.
///
/// The encoding (ARM ARM, C6.2.202 `MOVZ`): `sf` 1 for 64-bit, `opc` 10, `100101`, `hw` 00,
/// `imm16`, `Rd`.
pub fn movz_x(register: u8, immediate: u16) -> Word {
    0xD280_0000 | (u32::from(immediate) << 5) | u32::from(register)
}

/// `SVC #imm16` - supervisor call.
///
/// The encoding (ARM ARM, C6.2.245 `SVC`): `11010100 000` `imm16` `00001`.
pub fn svc(immediate: u16) -> Word {
    0xD400_0001 | (u32::from(immediate) << 5)
}

/// The three instructions a program that only exits is made of, on Linux: the status in `x0`, the
/// call's number in `x8` (`__NR_exit`, 93), and the call.
pub fn exit_program(status: u16) -> Vec<u8> {
    let mut text = Vec::with_capacity(12);
    for word in [movz_x(0, status), movz_x(8, 93), svc(0)] {
        text.extend_from_slice(&word.to_le_bytes());
    }
    text
}
