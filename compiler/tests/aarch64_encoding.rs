//! Each encoding pinned to the architecture manual, because there is no host assembler for this
//! target to compare bytes against.

#[test]
fn movz_takes_its_bytes_from_the_manual() {
    // C6.2.202 MOVZ: sf=1 opc=10 100101 hw=00 imm16 Rd
    //   1101 0010 100 imm16(16) Rd(5)  ->  0xD2800000 | imm16 << 5 | Rd
    assert_eq!(yev::aarch64::movz_x(0, 0), 0xD280_0000);
    assert_eq!(yev::aarch64::movz_x(8, 93), 0xD280_0BA8);
    // Field by field, so a reader can check the shift rather than trust it: 93 = 0x5D, and
    // 0x5D << 5 = 0xBA0, and Rd 8 sets the bottom three bits.
    assert_eq!(0x5Du32 << 5, 0xBA0);
    assert_eq!(0xD280_0000u32 | 0xBA0 | 8, 0xD280_0BA8);
}

#[test]
fn svc_takes_its_bytes_from_the_manual() {
    // C6.2.245 SVC: 11010100 000 imm16 00001  ->  0xD4000001 | imm16 << 5
    assert_eq!(yev::aarch64::svc(0), 0xD400_0001);
}

#[test]
fn the_exit_program_is_three_words_in_the_order_the_kernel_expects() {
    let text = yev::aarch64::exit_program(0);
    assert_eq!(text.len(), 12);
    assert_eq!(&text[0..4], &[0x00, 0x00, 0x80, 0xD2]); // mov x0, #0
    assert_eq!(&text[4..8], &[0xA8, 0x0B, 0x80, 0xD2]); // mov x8, #93
    assert_eq!(&text[8..12], &[0x01, 0x00, 0x00, 0xD4]); // svc #0
}
