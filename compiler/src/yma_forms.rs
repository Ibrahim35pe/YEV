// The forms table: every instruction this target has, the operand kinds each form takes, the bytes
// its opcode is written with, and how its operands reach the encoding (part 31 §31.3).
//
// Each form here is a shape the back end emitted on some program in the corpus, and the bytes it
// encodes to are measured against the host assembler by `compiler/tests/yma.rs`. A form nobody emits
// is surface that will be wrong later, so the test compares the mnemonic sets in both directions.
//
// `opcode` is the instruction's own bytes: a mandatory prefix is part of it (`addsd` begins with
// `f2`), because the prefix is what makes the opcode mean what the mnemonic says. The `rep` of
// `rep stosq` is not here: it is the line's prefix and the encoder writes it in front of REX.
//
// `shape` says where the operands go, and it is the architecture's answer rather than a convention:
// the integer operations read their destination from the r/m field and the SSE operations read it
// from the register field, so `add rax, rsi` and `addsd xmm0, xmm1` are encoded with the operands in
// opposite fields even though both lines are written destination first.

/// Every form, sorted by mnemonic.
const FORMS: &[Form] = &[
    Form { mnemonic: "add", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x81], shape: Shape::Group(0), wide: true, immediate: Immediate::I8OrI32Signed },
    Form { mnemonic: "add", kinds: &[Kind::R32, Kind::Imm], opcode: &[0x81], shape: Shape::Group(0), wide: false, immediate: Immediate::I8OrI32 },
    Form { mnemonic: "add", kinds: &[Kind::R8, Kind::Imm], opcode: &[0x80], shape: Shape::Group(0), wide: false, immediate: Immediate::I8 },
    Form { mnemonic: "add", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x03], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "add", kinds: &[Kind::R32, Kind::R32], opcode: &[0x01], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "add", kinds: &[Kind::R64, Kind::R64], opcode: &[0x01], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "addsd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x58], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "and", kinds: &[Kind::R32, Kind::Imm], opcode: &[0x81], shape: Shape::Group(4), wide: false, immediate: Immediate::I8OrI32 },
    Form { mnemonic: "and", kinds: &[Kind::R64, Kind::R64], opcode: &[0x21], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "and", kinds: &[Kind::R8, Kind::R8], opcode: &[0x20], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "call", kinds: &[Kind::Sym], opcode: &[0xe8], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "call", kinds: &[Kind::Mem64], opcode: &[0xff], shape: Shape::Unary(2), wide: false, immediate: Immediate::None },
    Form { mnemonic: "cmp", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x81], shape: Shape::Group(7), wide: true, immediate: Immediate::I8OrI32Signed },
    Form { mnemonic: "cmp", kinds: &[Kind::R32, Kind::Imm], opcode: &[0x81], shape: Shape::Group(7), wide: false, immediate: Immediate::I8OrI32 },
    Form { mnemonic: "cmp", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x3b], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "cmp", kinds: &[Kind::R32, Kind::R32], opcode: &[0x39], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "cmp", kinds: &[Kind::R64, Kind::R64], opcode: &[0x39], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "cmpb", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0x80], shape: Shape::Group(7), wide: false, immediate: Immediate::I8 },
    Form { mnemonic: "cmpl", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0x81], shape: Shape::Group(7), wide: false, immediate: Immediate::I8OrI32 },
    Form { mnemonic: "cmpq", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0x83], shape: Shape::Group(7), wide: true, immediate: Immediate::I8Signed },
    Form { mnemonic: "cqto", kinds: &[], opcode: &[0x99], shape: Shape::Plain, wide: true, immediate: Immediate::None },
    Form { mnemonic: "cvtsi2sd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x2a], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "cvttsd2si", kinds: &[Kind::R64, Kind::Xmm], opcode: &[0xf2, 0x0f, 0x2c], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "dec", kinds: &[Kind::R32], opcode: &[0xff], shape: Shape::Unary(1), wide: false, immediate: Immediate::None },
    Form { mnemonic: "dec", kinds: &[Kind::R64], opcode: &[0xff], shape: Shape::Unary(1), wide: true, immediate: Immediate::None },
    Form { mnemonic: "div", kinds: &[Kind::R64], opcode: &[0xf7], shape: Shape::Unary(6), wide: true, immediate: Immediate::None },
    Form { mnemonic: "divsd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x5e], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "idiv", kinds: &[Kind::R64], opcode: &[0xf7], shape: Shape::Unary(7), wide: true, immediate: Immediate::None },
    Form { mnemonic: "imul", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x6b], shape: Shape::Reg, wide: true, immediate: Immediate::I8Signed },
    Form { mnemonic: "imul", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x69], shape: Shape::Reg, wide: true, immediate: Immediate::I32Signed },
    Form { mnemonic: "imul", kinds: &[Kind::R64, Kind::R64, Kind::Imm], opcode: &[0x6b], shape: Shape::Reg, wide: true, immediate: Immediate::I8Signed },
    Form { mnemonic: "imul", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x0f, 0xaf], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "imul", kinds: &[Kind::R64, Kind::R64], opcode: &[0x0f, 0xaf], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "inc", kinds: &[Kind::R32], opcode: &[0xff], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "inc", kinds: &[Kind::R64], opcode: &[0xff], shape: Shape::Unary(0), wide: true, immediate: Immediate::None },
    Form { mnemonic: "incb", kinds: &[Kind::Mem64], opcode: &[0xfe], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "ja", kinds: &[Kind::Sym], opcode: &[0x0f, 0x87], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jae", kinds: &[Kind::Sym], opcode: &[0x0f, 0x83], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jb", kinds: &[Kind::Sym], opcode: &[0x0f, 0x82], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jbe", kinds: &[Kind::Sym], opcode: &[0x0f, 0x86], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "je", kinds: &[Kind::Sym], opcode: &[0x0f, 0x84], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jg", kinds: &[Kind::Sym], opcode: &[0x0f, 0x8f], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jl", kinds: &[Kind::Sym], opcode: &[0x0f, 0x8c], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jle", kinds: &[Kind::Sym], opcode: &[0x0f, 0x8e], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jmp", kinds: &[Kind::Sym], opcode: &[0xe9], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jne", kinds: &[Kind::Sym], opcode: &[0x0f, 0x85], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jns", kinds: &[Kind::Sym], opcode: &[0x0f, 0x89], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jnz", kinds: &[Kind::Sym], opcode: &[0x0f, 0x85], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jo", kinds: &[Kind::Sym], opcode: &[0x0f, 0x80], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jp", kinds: &[Kind::Sym], opcode: &[0x0f, 0x8a], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "js", kinds: &[Kind::Sym], opcode: &[0x0f, 0x88], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "jz", kinds: &[Kind::Sym], opcode: &[0x0f, 0x84], shape: Shape::Plain, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "lea", kinds: &[Kind::R32, Kind::Mem64], opcode: &[0x8d], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "lea", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x8d], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R32, Kind::Imm], opcode: &[0xb8], shape: Shape::PlusRegister, wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "mov", kinds: &[Kind::R64, Kind::Imm], opcode: &[0xc7], shape: Shape::Group(0), wide: true, immediate: Immediate::I32Signed },
    // A value that does not fit in four bytes moves in the ten-byte form, which has no ModRM byte.
    Form { mnemonic: "mov", kinds: &[Kind::R64, Kind::Imm], opcode: &[0xb8], shape: Shape::PlusRegister, wide: true, immediate: Immediate::I64 },
    Form { mnemonic: "mov", kinds: &[Kind::R8, Kind::Imm], opcode: &[0xb0], shape: Shape::PlusRegister, wide: false, immediate: Immediate::I8 },
    Form { mnemonic: "mov", kinds: &[Kind::R32, Kind::Mem64], opcode: &[0x8b], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x8b], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R8, Kind::Mem64], opcode: &[0x8a], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::Mem64, Kind::R32], opcode: &[0x89], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R32, Kind::R32], opcode: &[0x89], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::Mem64, Kind::R64], opcode: &[0x89], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R64, Kind::R64], opcode: &[0x89], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::Mem64, Kind::R8], opcode: &[0x88], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "mov", kinds: &[Kind::R8, Kind::R8], opcode: &[0x88], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "movabs", kinds: &[Kind::R64, Kind::Imm], opcode: &[0xb8], shape: Shape::PlusRegister, wide: true, immediate: Immediate::I64 },
    Form { mnemonic: "movb", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0xc6], shape: Shape::Group(0), wide: false, immediate: Immediate::I8 },
    Form { mnemonic: "movl", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0xc7], shape: Shape::Group(0), wide: false, immediate: Immediate::I32 },
    Form { mnemonic: "movq", kinds: &[Kind::Mem64, Kind::Imm], opcode: &[0xc7], shape: Shape::Group(0), wide: true, immediate: Immediate::I32Signed },
    Form { mnemonic: "movq", kinds: &[Kind::R64, Kind::Xmm], opcode: &[0x66, 0x0f, 0x7e], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "movsd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x10], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "movsd", kinds: &[Kind::Mem64, Kind::Xmm], opcode: &[0xf2, 0x0f, 0x11], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "movzbl", kinds: &[Kind::R32, Kind::Mem64], opcode: &[0x0f, 0xb6], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "movzbq", kinds: &[Kind::R64, Kind::R8], opcode: &[0x0f, 0xb6], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "mulsd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x59], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "neg", kinds: &[Kind::R32], opcode: &[0xf7], shape: Shape::Unary(3), wide: false, immediate: Immediate::None },
    Form { mnemonic: "neg", kinds: &[Kind::R64], opcode: &[0xf7], shape: Shape::Unary(3), wide: true, immediate: Immediate::None },
    Form { mnemonic: "or", kinds: &[Kind::R32, Kind::R32], opcode: &[0x09], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "or", kinds: &[Kind::R64, Kind::R64], opcode: &[0x09], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "or", kinds: &[Kind::R8, Kind::R8], opcode: &[0x08], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "pop", kinds: &[Kind::R64], opcode: &[0x58], shape: Shape::PlusRegister, wide: false, immediate: Immediate::None },
    Form { mnemonic: "push", kinds: &[Kind::R64], opcode: &[0x50], shape: Shape::PlusRegister, wide: false, immediate: Immediate::None },
    Form { mnemonic: "pushq", kinds: &[Kind::Mem64], opcode: &[0xff], shape: Shape::Unary(6), wide: false, immediate: Immediate::None },
    Form { mnemonic: "ret", kinds: &[], opcode: &[0xc3], shape: Shape::Plain, wide: false, immediate: Immediate::None },
    Form { mnemonic: "setb", kinds: &[Kind::R8], opcode: &[0x0f, 0x92], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setbe", kinds: &[Kind::R8], opcode: &[0x0f, 0x96], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "sete", kinds: &[Kind::R8], opcode: &[0x0f, 0x94], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setl", kinds: &[Kind::R8], opcode: &[0x0f, 0x9c], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setle", kinds: &[Kind::R8], opcode: &[0x0f, 0x9e], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setne", kinds: &[Kind::R8], opcode: &[0x0f, 0x95], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setnp", kinds: &[Kind::R8], opcode: &[0x0f, 0x9b], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "setp", kinds: &[Kind::R8], opcode: &[0x0f, 0x9a], shape: Shape::Unary(0), wide: false, immediate: Immediate::None },
    Form { mnemonic: "shl", kinds: &[Kind::R64, Kind::Imm], opcode: &[0xc1], shape: Shape::Group(4), wide: true, immediate: Immediate::I8OrNone },
    Form { mnemonic: "shl", kinds: &[Kind::R32, Kind::Cl], opcode: &[0xd3], shape: Shape::Unary(4), wide: false, immediate: Immediate::None },
    Form { mnemonic: "shr", kinds: &[Kind::R32, Kind::Imm], opcode: &[0xc1], shape: Shape::Group(5), wide: false, immediate: Immediate::I8OrNone },
    Form { mnemonic: "shr", kinds: &[Kind::R64, Kind::Imm], opcode: &[0xc1], shape: Shape::Group(5), wide: true, immediate: Immediate::I8OrNone },
    Form { mnemonic: "shr", kinds: &[Kind::R32, Kind::Cl], opcode: &[0xd3], shape: Shape::Unary(5), wide: false, immediate: Immediate::None },
    Form { mnemonic: "stosq", kinds: &[], opcode: &[0xab], shape: Shape::Plain, wide: true, immediate: Immediate::None },
    Form { mnemonic: "sub", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x81], shape: Shape::Group(5), wide: true, immediate: Immediate::I8OrI32Signed },
    Form { mnemonic: "sub", kinds: &[Kind::R32, Kind::Imm], opcode: &[0x81], shape: Shape::Group(5), wide: false, immediate: Immediate::I8OrI32 },
    // The emitter subtracts a slot from a register when it folds a difference of two values
    // (`sub -120(%rbp), %rax`), and the encoder had no such form: `add` and `cmp` take a memory
    // operand and `sub` did not. Found by walking every line the emitter writes for the corpus and
    // asking the encoder to parse it.
    Form { mnemonic: "sub", kinds: &[Kind::R64, Kind::Mem64], opcode: &[0x2b], shape: Shape::Reg, wide: true, immediate: Immediate::None },
    Form { mnemonic: "sub", kinds: &[Kind::R32, Kind::R32], opcode: &[0x29], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "sub", kinds: &[Kind::R64, Kind::R64], opcode: &[0x29], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "subsd", kinds: &[Kind::Xmm, Kind::Mem64], opcode: &[0xf2, 0x0f, 0x5c], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "syscall", kinds: &[], opcode: &[0x0f, 0x05], shape: Shape::Plain, wide: false, immediate: Immediate::None },
    // The watch hooks save and restore the flags with `lahf`/`sahf`: the emitter writes them in a
    // debug build, and a mnemonic the back end emits that this table lacks is a build the own
    // assembler refuses.
    Form { mnemonic: "lahf", kinds: &[], opcode: &[0x9f], shape: Shape::Plain, wide: false, immediate: Immediate::None },
    Form { mnemonic: "sahf", kinds: &[], opcode: &[0x9e], shape: Shape::Plain, wide: false, immediate: Immediate::None },
    Form { mnemonic: "test", kinds: &[Kind::R32, Kind::R32], opcode: &[0x85], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "test", kinds: &[Kind::R64, Kind::R64], opcode: &[0x85], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "test", kinds: &[Kind::R8, Kind::R8], opcode: &[0x84], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "ucomisd", kinds: &[Kind::Xmm, Kind::Xmm], opcode: &[0x66, 0x0f, 0x2e], shape: Shape::Reg, wide: false, immediate: Immediate::None },
    Form { mnemonic: "xor", kinds: &[Kind::R32, Kind::Imm], opcode: &[0x81], shape: Shape::Group(6), wide: false, immediate: Immediate::I8OrI32 },
    Form { mnemonic: "xor", kinds: &[Kind::Al, Kind::Imm], opcode: &[0x34], shape: Shape::Plain, wide: false, immediate: Immediate::I8 },
    // `Inst::Not` emits `xor $1, %rax`, so the 64-bit form with an eight-bit immediate is needed
    // today and not when bitwise operators land: the host assembles that line as `48 83 f0 01`, the
    // group form with the short immediate, and this row is what makes the encoder answer the same.
    Form { mnemonic: "xor", kinds: &[Kind::R64, Kind::Imm], opcode: &[0x83], shape: Shape::Group(6), wide: true, immediate: Immediate::I8Signed },
    Form { mnemonic: "xor", kinds: &[Kind::R32, Kind::R32], opcode: &[0x31], shape: Shape::Rm, wide: false, immediate: Immediate::None },
    Form { mnemonic: "xor", kinds: &[Kind::R64, Kind::R64], opcode: &[0x31], shape: Shape::Rm, wide: true, immediate: Immediate::None },
    Form { mnemonic: "xorpd", kinds: &[Kind::Xmm, Kind::Xmm], opcode: &[0x66, 0x0f, 0x57], shape: Shape::Reg, wide: false, immediate: Immediate::None },
];
