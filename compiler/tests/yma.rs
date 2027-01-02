//! YMA, held to the back end's own output (part 31 §31.3).
//!
//! Four things are checked here, and each one is watched failing before it lands:
//!
//! 1. The mnemonic set of the assembler's table is exactly the mnemonic set the back end emits. It
//!    is compared in both directions: a mnemonic the emitter gains and the table lacks is a break,
//!    and one the table accepts and the emitter never writes is surface that will be wrong later.
//! 2. Every instruction the back end emits parses, and the length the table gives it is the length
//!    the host assembler gives it. `tests/yma-lengths.txt` is the measured side: every distinct
//!    instruction line the emitter produced on the corpus, each assembled with `as --64` and
//!    measured with `objcopy -O binary --only-section=.text`, recorded with its byte count. A line
//!    whose operand is a label cannot be assembled alone, so the generator substitutes the symbol and
//!    leaves it undefined: the assembler emits the near form with a relocation against it, which is
//!    the count YMA fixes, and unlike a target placed at a fixed distance the method has no
//!    distance limit at all. `tools/yma-lengths.sh` regenerates the file from the emitter, so the
//!    numbers can be re-measured after a change to it.
//! 3. Each refusal is a case of its own: an unknown mnemonic, operands no form takes, an unknown
//!    register, an unknown directive and a line that is none of the three.
//! 4. Every measured line's bytes, and the fields a name in it reaches, are written down in
//!    `tests/yma-cases.txt` and `tests/yma-bytes.txt`, one case a line, so that the assembler
//!    written in YEV is held to this one over the whole set rather than over the cases someone
//!    thought of. The lengths are the host assembler's; the bytes are this repository's.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use yev::source::Source;

fn cases() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<PathBuf> = std::fs::read_dir(&directory)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|other| other.to_str()),
                Some("yev" | "notutf8")
            )
        })
        .collect();
    cases.sort();
    cases
}

/// Every assembly the back end writes over the corpus, and the cases it refuses.
fn emitted() -> Vec<String> {
    let mut assemblies = Vec::new();
    for path in cases() {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let text = match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => continue,
        };
        let source = Source::new(path.to_string_lossy().to_string(), text);
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(_) => continue,
        };
        let module = match yev::lower_optimised(&compiled) {
            Ok(module) => module,
            Err(_) => continue,
        };
        if let Ok(assembly) = yev::native::assembly(&module) {
            assemblies.push(assembly);
        }
    }
    assemblies
}

/// The mnemonics an assembly text writes, in the order they appear.
fn mnemonics_of(assembly: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in assembly.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('.') || line.ends_with(':')
        {
            continue;
        }
        let mut words = line.split_whitespace();
        let first = match words.next() {
            Some(word) => word,
            None => continue,
        };
        if first == "rep" {
            if let Some(next) = words.next() {
                found.insert(next.to_string());
            }
            continue;
        }
        found.insert(first.to_string());
    }
    found
}

/// The mnemonic set the assembler accepts, read from its own table.
fn accepted() -> BTreeSet<String> {
    yev::yma::mnemonics()
        .iter()
        .map(|name| name.to_string())
        .collect()
}

#[test]
fn the_assembler_accepts_exactly_the_mnemonics_the_back_end_emits() {
    let mut emitted_mnemonics = BTreeSet::new();
    let assemblies = emitted();
    assert!(!assemblies.is_empty(), "the corpus emits something");
    for assembly in &assemblies {
        emitted_mnemonics.extend(mnemonics_of(assembly));
    }
    // The set is the union over the profiles the back end has, not the corpus alone: a debug build
    // with a watch writes `lahf` and `sahf` around the hook, so a table without them refuses a
    // build the back end produces. One program is emitted with a watch for that reason.
    emitted_mnemonics.extend(mnemonics_of(&watched()));
    let accepted = accepted();
    let missing: Vec<&String> = emitted_mnemonics.difference(&accepted).collect();
    let extra: Vec<&String> = accepted.difference(&emitted_mnemonics).collect();
    assert!(
        missing.is_empty(),
        "the back end emits mnemonics the assembler does not accept: {missing:?}"
    );
    assert!(
        extra.is_empty(),
        "the assembler accepts mnemonics the back end never emits: {extra:?}"
    );
}

/// A line the back end writes, in YMA.
///
/// The translation is `yev::dialect::to_yma`, the one `yev build` calls, and not a copy of it: the
/// measured table below is then the text the build path reads, so a line whose meaning changes there
/// changes here and the host's lengths are what catch it. This file kept a copy of the translation
/// until the encoding table needed the same text twice; the copy and the module answered the same
/// 2,159 measured lines, and the copy is gone.
fn to_yma(line: &str) -> String {
    yev::dialect::to_yma(&format!("{line}\n"))
        .trim()
        .to_string()
}

/// The measured side: every distinct instruction the emitter wrote, with what the host assembler
/// said it costs.
fn measured() -> Vec<(usize, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/yma-lengths.txt");
    let text = std::fs::read_to_string(&path).expect("the measured lengths are there");
    let mut measured = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let (bytes, instruction) = line
            .split_once('\t')
            .expect("a byte count and an instruction");
        measured.push((
            bytes.parse::<usize>().expect("a byte count"),
            instruction.to_string(),
        ));
    }
    measured
}

#[test]
fn every_line_the_emitter_writes_is_in_the_measured_table() {
    // The table is what decides how many bytes a line takes, and until this case existed nothing
    // compared the table against the lines the emitter actually writes: the cases beside it walk the
    // table, so a line the table has never seen was measured by nobody and refused by nothing. A
    // construct added to the emitter without running `tools/yma-lengths.sh` landed here as a
    // segfault through the YEV linker, which is how this case came to be written.
    //
    // Both directions, because one of them is a floor rather than a guard. Looking the emitter's
    // lines up in the table catches a line the table has never seen and says nothing about a line in
    // the table that no case emits: such a line is measured by nobody, decides bytes for nobody, and
    // stays there through every green run. One did - a line no case writes sat in the table for the
    // whole of phase 13, and only regenerating the file showed it. So the table is also held to the
    // emitter: every line it holds is a line some case writes.
    let measured_rows = measured();
    let known: BTreeSet<String> = measured_rows.iter().map(|(_, line)| line.clone()).collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut missing: BTreeMap<String, String> = BTreeMap::new();
    for path in cases() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let source = Source::new(path.to_string_lossy().to_string(), text);
        let Ok(compiled) = yev::compile(&source) else {
            continue;
        };
        let Ok(module) = yev::lower_optimised(&compiled) else {
            continue;
        };
        let Ok(assembly) = yev::native::assembly(&module) else {
            continue;
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        for line in assembly.lines() {
            let line = line.trim();
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with('.')
                || line.ends_with(':')
            {
                continue;
            }
            seen.insert(line.to_string());
            if !known.contains(line) {
                missing
                    .entry(line.to_string())
                    .or_insert_with(|| name.clone());
            }
        }
    }
    assert!(
        missing.is_empty(),
        "the back end writes lines the measured table does not hold, so nothing decides how many \
         bytes they take. Each is named with a case that produced it; run `tools/yma-lengths.sh` \
         and commit the file with the change:\n{missing:#?}"
    );
    let unused: BTreeMap<String, usize> = measured_rows
        .into_iter()
        .filter(|(_, line)| !seen.contains(line))
        .map(|(bytes, line)| (line, bytes))
        .collect();
    assert!(
        unused.is_empty(),
        "the measured table holds lines no case emits, so they are measured by nobody and decide \
         bytes for nobody. Run `tools/yma-lengths.sh` to regenerate the table from the emitter and \
         commit the file with the change:\n{unused:#?}"
    );
}

#[test]
fn every_instruction_the_back_end_emits_parses_and_costs_what_the_host_says() {
    let measured = measured();
    assert!(
        measured.len() > 1_400,
        "the measured set is the whole emitted instruction set, and it is {} lines",
        measured.len()
    );
    let mut wrong = Vec::new();
    for (bytes, line) in &measured {
        let text = to_yma(line);
        let assembly = match yev::yma::parse(&text) {
            Ok(assembly) => assembly,
            Err(diagnostic) => {
                wrong.push(format!("`{line}` -> `{text}`: {}", diagnostic.message));
                continue;
            }
        };
        let instruction = match assembly.items.first() {
            Some(yev::yma::Item::Instruction(instruction)) => instruction,
            _ => {
                wrong.push(format!("`{line}` -> `{text}`: no instruction"));
                continue;
            }
        };
        if instruction.length != *bytes {
            wrong.push(format!(
                "`{line}` -> `{text}`: the table says {} bytes and the host assembler says {bytes}",
                instruction.length
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} instructions disagree:\n{}",
        wrong.len(),
        measured.len(),
        wrong.join("\n")
    );
}

/// A refusal names the line it is wrong on.
fn refusal(text: &str) -> yev::diagnostic::Diagnostic {
    yev::yma::parse(text).expect_err("it is refused")
}

#[test]
fn a_mnemonic_this_target_does_not_have_is_refused_by_name() {
    let diagnostic = refusal("    movq2 rax, rbx\n");
    assert_eq!(diagnostic.code, yev::yma::UNKNOWN_MNEMONIC);
    assert!(
        diagnostic.message.contains("movq2"),
        "the message names the mnemonic: {}",
        diagnostic.message
    );
    assert_eq!((diagnostic.span.start, diagnostic.span.end), (4, 9));
}

#[test]
fn operands_no_form_takes_are_refused_with_the_operands_named() {
    // `mov` has no form that moves a 64-bit register into an 8-bit one.
    let diagnostic = refusal("    mov al, rax\n");
    assert_eq!(diagnostic.code, yev::yma::OPERAND_KINDS);
    assert!(
        diagnostic.message.contains("mov"),
        "the message names the mnemonic: {}",
        diagnostic.message
    );
}

#[test]
fn a_register_this_target_does_not_have_is_refused() {
    let diagnostic = refusal("    mov rax, rbz\n");
    assert_eq!(diagnostic.code, yev::yma::UNKNOWN_REGISTER);
    assert!(
        diagnostic.message.contains("rbz"),
        "the message names the register: {}",
        diagnostic.message
    );
}

#[test]
fn a_directive_this_assembler_does_not_know_is_refused() {
    let diagnostic = refusal("    .globl2 yev_main\n");
    assert_eq!(diagnostic.code, yev::yma::UNKNOWN_DIRECTIVE);
    assert!(
        diagnostic.message.contains(".globl2"),
        "the message names the directive: {}",
        diagnostic.message
    );
}

#[test]
fn a_line_that_is_none_of_the_three_is_refused() {
    let diagnostic = refusal("    mov rax rbx\n");
    assert_eq!(diagnostic.code, yev::yma::MALFORMED_LINE);
}

#[test]
fn the_instruction_a_line_is_written_on_is_kept() {
    let assembly =
        yev::yma::parse("// a comment\n\n    push rbp\n    mov rbp, rsp\n").expect("it parses");
    let lines: Vec<usize> = assembly
        .items
        .iter()
        .map(|item| match item {
            yev::yma::Item::Instruction(instruction) => instruction.line,
            _ => 0,
        })
        .collect();
    assert_eq!(lines, vec![3, 4]);
}

/// The bytes the host assembler writes for a text of instructions, all of them in one file and one
/// section, in the order they are given.
///
/// The lines are assembled together rather than one at a time because the question is the bytes and
/// not the count: one `as` and one `objcopy` answer for the whole set, and the answer is the run of
/// bytes the same lines produce in a program.
fn host_bytes(lines: &[String]) -> Vec<u8> {
    let directory = common::scratch();
    let source = directory.join("all.s");
    let object = directory.join("all.o");
    let binary = directory.join("all.bin");
    let mut text = String::from("    .text\n");
    for line in lines {
        text.push_str("    ");
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&source, text).expect("the source is writable");
    let assembled = std::process::Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused the set: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let copied = std::process::Command::new("objcopy")
        .arg("-O")
        .arg("binary")
        .arg("--only-section=.text")
        .arg(&object)
        .arg(&binary)
        .output()
        .expect("objcopy runs");
    assert!(copied.status.success(), "objcopy refused the set");
    let bytes = std::fs::read(&binary).expect("the binary is there");
    let _ = std::fs::remove_dir_all(&directory);
    bytes
}

/// Whether an instruction's operand is a label rather than a number, which is what decides whether
/// the host can assemble the line on its own.
fn operand_is_a_label(line: &str) -> bool {
    let mut words = line.split_whitespace();
    let mnemonic = words.next().unwrap_or("");
    let operand = words.next().unwrap_or("");
    if !(mnemonic == "call" || mnemonic.starts_with('j')) {
        return false;
    }
    operand
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '.')
        || operand
            .strip_suffix('f')
            .or_else(|| operand.strip_suffix('b'))
            .is_some_and(|number| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
}

/// The line the host is asked for: a line whose operand is a label cannot be assembled on its own,
/// because the label is not there, so the generator substitutes a name and leaves it undefined. The
/// assembler then emits the near form with a relocation against the name, which is the count and the
/// bytes YMA fixes, and unlike a target placed at a fixed distance the method has no distance limit
/// at all.
fn host_line(line: &str) -> String {
    if operand_is_a_label(line) {
        let mnemonic = line.split_whitespace().next().unwrap_or("");
        format!("{mnemonic} target_here")
    } else {
        line.to_string()
    }
}

/// Every instruction the back end emits, encoded by YEV and by the host, compared byte for byte.
///
/// The length comparison next door asks how many bytes a line takes; this one asks which bytes, which
/// is the question an encoder has to answer and the one a length can agree with while the encoding is
/// wrong: an opcode with its register field in the wrong place, a REX bit on the wrong operand or a
/// displacement written at the wrong width all keep the count and change the instruction.
///
/// The measured set is the same 2,159 lines `tests/yma-lengths.txt` records, so the table the encoder
/// reads is the table the host has already checked, and the comparison is the host's own bytes rather
/// than a second reading of the same rule.
#[test]
fn every_instruction_the_back_end_emits_encodes_to_the_bytes_the_host_writes() {
    let measured = measured();
    let mut lines: Vec<String> = Vec::new();
    let mut mine: Vec<u8> = Vec::new();
    let mut starts: Vec<(usize, String)> = Vec::new();
    for (bytes, line) in &measured {
        let text = to_yma(line);
        let assembly = yev::yma::parse(&text).unwrap_or_else(|diagnostic| {
            panic!("`{line}` -> `{text}` is refused: {}", diagnostic.message)
        });
        let instruction = match assembly.items.first() {
            Some(yev::yma::Item::Instruction(instruction)) => instruction,
            _ => panic!("`{line}` -> `{text}` is not an instruction"),
        };
        let encoded = yev::yma::encode(instruction);
        assert_eq!(
            encoded.bytes.len(),
            *bytes,
            "`{line}` -> `{text}`: the encoder writes {} bytes and the host assembler wrote {bytes}",
            encoded.bytes.len()
        );
        starts.push((mine.len(), format!("{line}` -> `{text}")));
        mine.extend_from_slice(&encoded.bytes);
        lines.push(host_line(line));
    }
    let host = host_bytes(&lines);
    assert_eq!(
        mine.len(),
        host.len(),
        "the two encodings are the same length in total"
    );
    if mine != host {
        let first = mine
            .iter()
            .zip(&host)
            .position(|(mine, host)| mine != host)
            .expect("a difference");
        let (start, line) = starts
            .iter()
            .rev()
            .find(|(start, _)| *start <= first)
            .expect("the line the byte belongs to");
        let offset = first - start;
        panic!(
            "the encodings differ at byte {first}, which is byte {offset} of `{line}`:\n\
             the encoder wrote {}\nthe host wrote     {}",
            hex(&mine[*start..(start + 12).min(mine.len())]),
            hex(&host[*start..(start + 12).min(host.len())])
        );
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<String>>()
        .join(" ")
}

/// What the host assembler says one instruction costs, measured here rather than recorded: the
/// shapes below are the ones the length rule covers that the corpus does not happen to contain, so
/// there is no emitted line to measure them from and the host is asked directly.
fn host_length(att: &str) -> usize {
    let directory = common::scratch();
    let source = directory.join("one.s");
    let object = directory.join("one.o");
    let binary = directory.join("one.bin");
    std::fs::write(&source, format!("    .text\n    .globl f\nf:\n    {att}\n"))
        .expect("the source is writable");
    let assembled = std::process::Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as refused `{att}`: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let copied = std::process::Command::new("objcopy")
        .arg("-O")
        .arg("binary")
        .arg("--only-section=.text")
        .arg(&object)
        .arg(&binary)
        .output()
        .expect("objcopy runs");
    assert!(copied.status.success(), "objcopy refused `{att}`");
    let bytes = std::fs::metadata(&binary)
        .expect("the binary is there")
        .len() as usize;
    let _ = std::fs::remove_dir_all(&directory);
    bytes
}

#[test]
fn the_length_rule_knows_the_forms_the_corpus_does_not_contain() {
    // The accumulator has a form with no ModRM byte, and a 32-bit `imul` has a form of its own.
    // None of these lines is in the corpus today, and each one would be refused or mis-measured by
    // a rule that only knew the shapes the corpus happens to use.
    for line in [
        "add $0x1234, %rax",
        "sub $0x1234, %rax",
        "cmp $0x1234, %eax",
        "add $0x12, %al",
        "imul $0x1234, %rax",
        "and $0x1234, %eax",
        // The same byte value in both spellings: `0x80` and `-128` are one byte, and a byte
        // operation takes either.
        "add $0x80, %al",
        "add $-128, %al",
        // Four bytes in a 32-bit destination take the whole 32-bit range, spelled either way.
        "xor $0x80, %eax",
        "xor $0xff, %eax",
        "xor $0x100, %eax",
        // A value that would be sign-extended into a different number takes the form that carries
        // all eight bytes instead of being truncated.
        "mov $0xffffffff, %rax",
        // The one-byte form is chosen by whether the low byte sign-extends back to the value, and
        // not by whether the value looks small: `0xffffffff` is `-1` in four bytes, so the one-byte
        // form writes it, and `0xffffff7f` is not, so the four-byte form writes it.
        "add $0xffffffff, %eax",
        "add $0xffffff80, %eax",
        "add $0xffffff7f, %eax",
        "xor $0xffffffff, %eax",
    ] {
        let text = to_yma(line);
        let assembly = yev::yma::parse(&text).unwrap_or_else(|diagnostic| {
            panic!("`{line}` -> `{text}` is refused: {}", diagnostic.message)
        });
        let instruction = match assembly.items.first() {
            Some(yev::yma::Item::Instruction(instruction)) => instruction,
            _ => panic!("`{line}` -> `{text}` is not an instruction"),
        };
        let host = host_length(line);
        assert_eq!(
            instruction.length, host,
            "`{line}` -> `{text}`: the table says {} bytes and the host assembler says {host}",
            instruction.length
        );
    }
}

#[test]
fn an_immediate_too_wide_for_the_form_is_refused() {
    // The machine has no form for these, so encoding them would truncate a value the program wrote.
    for (line, value) in [
        ("cmpb [rax], 0x1234", "4660"),
        ("add al, 0x1234", "4660"),
        ("add al, 0x100", "256"),
        ("movq [rax], 0x123456789", "4886718345"),
        ("movq [rax], -0x80000001", "-2147483649"),
    ] {
        let diagnostic = refusal(line);
        assert_eq!(
            diagnostic.code,
            yev::yma::IMMEDIATE_WIDTH,
            "`{line}` is refused as {} and not as an immediate that does not fit",
            diagnostic.code
        );
        assert!(
            diagnostic.message.contains(value),
            "the message names the value: {}",
            diagnostic.message
        );
    }
}

#[test]
fn a_wide_immediate_moves_in_the_ten_byte_form() {
    // The same value the row above refuses for a slot moves into a register, in the form that
    // carries all eight bytes.
    let assembly = yev::yma::parse("mov rax, 0x123456789").expect("it parses");
    let instruction = match assembly.items.first() {
        Some(yev::yma::Item::Instruction(instruction)) => instruction,
        _ => panic!("it is an instruction"),
    };
    assert_eq!(instruction.length, host_length("mov $0x123456789, %rax"));
}

/// The distinct instruction lines the back end writes over the corpus, with the byte count the host
/// assembler gives each one. This is what `tools/yma-lengths.sh` runs to rewrite the measured file,
/// so the numbers can be re-measured after a change to the emitter instead of being taken on trust.
#[test]
#[ignore = "rewrites tests/yma-lengths.txt; run it through tools/yma-lengths.sh"]
fn regenerate_the_measured_lengths() {
    use std::collections::BTreeSet;
    let mut lines: BTreeSet<String> = BTreeSet::new();
    for assembly in emitted() {
        for line in assembly.lines() {
            let line = line.trim();
            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with('.')
                || line.ends_with(':')
            {
                continue;
            }
            lines.insert(line.to_string());
        }
    }
    let mut measured: Vec<(usize, String)> = Vec::new();
    for line in lines {
        let mnemonic = line.split_whitespace().next().unwrap_or("");
        let operand = line.split_whitespace().nth(1).unwrap_or("");
        let count = if matches!(mnemonic, "call") || mnemonic.starts_with('j') {
            let target_is_a_label =
                operand.chars().next().is_some_and(|first| {
                    first.is_ascii_alphabetic() || first == '_' || first == '.'
                }) || operand
                    .strip_suffix('f')
                    .or_else(|| operand.strip_suffix('b'))
                    .is_some_and(|number| {
                        !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
                    });
            if target_is_a_label {
                host_length(&format!("{mnemonic} target_here"))
            } else {
                host_length(&line)
            }
        } else {
            host_length(&line)
        };
        measured.push((count, line));
    }
    measured.sort();
    let mut text = String::new();
    for (count, line) in measured {
        text.push_str(&format!("{count}\t{line}\n"));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/yma-lengths.txt");
    std::fs::write(&path, text).expect("the measured file is writable");
}

/// One program's text as a watch makes the back end write it.
fn watched() -> String {
    let source = Source::new(
        "watch.yev",
        "fn f(a: Int64) -> Int64 { return a + 1; }\nvar n = f(1);\nprint(n);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    yev::native::assembly_with_watches(&module, None, &[], &["n".to_string()])
        .expect("a program with a watched variable is emitted")
        .text
}

#[test]
fn a_watch_on_a_name_with_no_slot_is_refused_by_name() {
    // A name whose value is never placed in the frame has nothing to watch. The build used to skip
    // it, which left the caller waiting for a stop that could never come; the refusal is the
    // lowering's own code, because it is the same fact the lowering refuses for a name kept in a
    // register.
    let source = Source::new(
        "watch-none.yev",
        "var n = 1;\nwhile (n < 3) { n = n + 1; }\nprint(n);\n",
    );
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    let diagnostic = yev::native::assembly_with_watches(&module, None, &[], &["n".to_string()])
        .expect_err("a watch on a name with no slot is refused");
    assert_eq!(diagnostic.code, "YEV5028", "{}", diagnostic.message);
    assert!(
        diagnostic.message.contains("has no slot to watch"),
        "the refusal says what is missing: {}",
        diagnostic.message
    );
}

/// The assembler's answer for every line of the measured table, as the two files the YEV assembler
/// is held to.
///
/// `tests/yma-cases.txt` is the input: one line a case, in the spelling YMA reads. The measured table
/// beside it is in the emitter's spelling, and `dialect::to_yma` is the translation the build path
/// uses, so a case here is the line this assembler is handed rather than the line the emitter wrote.
/// `tests/yma-bytes.txt` is the answer: the bytes the instruction encodes to, in hex, then a tab,
/// then the fields a name in it reaches as `offset:type:symbol:addend`, one case a line.
///
/// These are the bytes `every_instruction_the_back_end_emits_encodes_to_the_bytes_the_host_writes`
/// already holds to the host assembler's, case for case, so the table is not a second reading of the
/// same rule: it is that comparison written down where a second implementation can be held to it. The
/// table exists for the YEV assembler, which writes the same bytes or the difference is named here,
/// one case a line.
///
/// Regenerate with `YEV_BLESS=1 cargo test --test yma`, and read the diff: a line that moves is a
/// byte every YEV-built binary is made of.
struct Case {
    line: String,
    bytes: Vec<u8>,
    fixups: Vec<(usize, u32, String, i64)>,
}

/// The relocation type a field takes, as the number the ELF carries: the three names
/// `linker::relocation_name` prints, so the table says what the linker will patch.
fn relocation(kind: yev::yma::FixupKind) -> u32 {
    use yev::yma::FixupKind;
    match kind {
        FixupKind::Absolute64 => yev::elf::R_X86_64_64,
        FixupKind::PcRelative32 => yev::elf::R_X86_64_PC32,
        FixupKind::Plt32 => yev::elf::R_X86_64_PLT32,
        other => panic!("a case carries a field of a kind this table has no number for: {other:?}"),
    }
}

/// One measured line, read: the YMA text, and the instruction the assembler reads from it.
fn read_case(line: &str) -> (String, yev::yma::Instruction) {
    let text = to_yma(line);
    let assembly = match yev::yma::parse(&format!("{text}\n")) {
        Ok(assembly) => assembly,
        Err(diagnostic) => panic!("`{text}` does not parse: {}", diagnostic.message),
    };
    assert_eq!(
        assembly.items.len(),
        1,
        "`{text}` is one line and reads as {} items",
        assembly.items.len()
    );
    let instruction = match assembly.items.first() {
        Some(yev::yma::Item::Instruction(instruction)) => instruction.clone(),
        _ => panic!("`{text}` is not an instruction"),
    };
    (text, instruction)
}

fn encoding_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (length, line) in measured() {
        let (text, instruction) = read_case(&line);
        let encoded = yev::yma::encode(&instruction);
        assert_eq!(
            encoded.bytes.len(),
            length,
            "`{text}` encodes to {} bytes where the host assembler measured {length}",
            encoded.bytes.len()
        );
        cases.push(Case {
            line: text,
            bytes: encoded.bytes,
            fixups: encoded
                .fixups
                .iter()
                .map(|fixup| {
                    (
                        fixup.offset,
                        relocation(fixup.kind),
                        fixup.symbol.clone(),
                        fixup.addend,
                    )
                })
                .collect(),
        });
    }
    cases
}

fn case_text(cases: &[Case]) -> String {
    let mut text = String::from(
        "# Every instruction line the back end writes, one a case: the input the assembler reads, in\n\
         # the spelling YMA takes. The bytes it answers are in tests/yma-bytes.txt, and the host `as`\n\
         # measured the length of every line here (tools/yma-lengths.sh).\n\
         #\n\
         # Ten of these lines are the fault path's, and they entered by a different door than the\n\
         # rest: `mov $79, %rdx`, `mov yev_heap(%rip), %rdi`, `lea yev_arena(%rip), %rax`,\n\
         # `sub %rax, %rdi`, `call yev_fault_number`, `lea yev_memory_of(%rip), %rsi`,\n\
         # `lea yev_memory_size(%rip), %rsi`, `mov $7, %rdx`, `lea yev_memory_newline(%rip), %rsi`\n\
         # and `jnz yev_fault_number_loop`. No program in the 151-case conformance corpus exhausts\n\
         # the arena, so the sweep over that corpus never emitted them: a path that only runs on\n\
         # failure is the path with no coverage. They were measured with the same host `as` as every\n\
         # other line, on the tree that first wrote the numbers YEV5029 reports.\n\
         #\n\
         # A case settles a line's bytes and its length, not its relocation: the lines with a zero\n\
         # displacement encode the same bytes whatever fixup the encoder attaches, and the fixup is\n\
         # held by the object tests and the end-to-end join instead.\n",
    );
    for case in cases {
        text.push_str(&case.line);
        text.push('\n');
    }
    text
}

fn bytes_text(cases: &[Case]) -> String {
    let mut text = String::from(
        "# The bytes the assembler writes for every line of tests/yma-cases.txt, one case a line:\n\
         # the instruction's bytes in hex, then a tab, then the fields a name in it reaches as\n\
         # `offset:type:symbol:addend`. The type is the number the ELF carries, and\n\
         # `linker::relocation_name` prints its name.\n\
         # Write it with\n\
         #   YEV_BLESS=1 cargo test --test yma\n",
    );
    for case in cases {
        let bytes: Vec<String> = case
            .bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let fixups: Vec<String> = case
            .fixups
            .iter()
            .map(|(offset, kind, symbol, addend)| format!("{offset}:{kind}:{symbol}:{addend}"))
            .collect();
        text.push_str(&format!("{}\t{}\n", bytes.join(" "), fixups.join(" ")));
    }
    text
}

#[test]
fn every_case_encodes_to_the_bytes_the_table_records() {
    let cases = encoding_cases();
    assert!(
        cases.len() > 2_000,
        "the encoding table covers the measured set, and it is {} lines",
        cases.len()
    );
    let written_cases = case_text(&cases);
    let written_bytes = bytes_text(&cases);
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let cases_path = directory.join("yma-cases.txt");
    let bytes_path = directory.join("yma-bytes.txt");
    if std::env::var_os("YEV_BLESS").is_some() {
        std::fs::write(&cases_path, &written_cases).expect("the cases are writable");
        std::fs::write(&bytes_path, &written_bytes).expect("the bytes are writable");
        return;
    }
    let stored_cases = std::fs::read_to_string(&cases_path).expect("the cases are there");
    let stored_bytes = std::fs::read_to_string(&bytes_path).expect("the bytes are there");
    assert_eq!(
        stored_cases, written_cases,
        "the cases are not the lines this table was written from: regenerate with `YEV_BLESS=1 \
         cargo test --test yma` and read the diff"
    );
    let now: Vec<&str> = written_bytes
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let before: Vec<&str> = stored_bytes
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(
        now.len(),
        before.len(),
        "the table holds {} cases and this tree encodes {}: regenerate with `YEV_BLESS=1 cargo test \
         --test yma` and say in the commit what moved",
        before.len(),
        now.len()
    );
    let differ: Vec<String> = now
        .iter()
        .zip(before.iter())
        .enumerate()
        .filter(|(_, (now_line, before_line))| now_line != before_line)
        .map(|(index, (now_line, before_line))| {
            format!("case {index}: this tree `{now_line}`, the table `{before_line}`")
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {} cases encode to different bytes than the table records:\n{}",
        differ.len(),
        now.len(),
        differ
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<String>>()
            .join("\n")
    );
}

/// The reader's answer for every case: what each line is made of, with no bytes in it.
///
/// `tests/yma-reads.txt` records, one case a line, the mnemonic, whether the line carries a prefix,
/// then each operand as the reader classified it: a register's name, width and number; an
/// immediate's value; a name; or a memory operand's base, index, scale, displacement and symbol in
/// that order, with `-` where one is absent.
///
/// The encoding table beside it cannot say this. A line read as the wrong register, the wrong
/// displacement or the wrong scale can still encode to bytes another case in the table holds, and
/// the reader would have no guard of its own: this is that answer, and the reader written in YEV
/// prints the same line or the difference is named here, case for case.
fn read_operand(operand: &yev::yma::Operand) -> String {
    match operand {
        yev::yma::Operand::Register(register) => format!(
            "R:{}/{}/{}",
            register.name,
            width_name(register.width),
            register.index
        ),
        yev::yma::Operand::Immediate(value) => format!("I:{value}"),
        yev::yma::Operand::Symbol(name) => format!("S:{name}"),
        yev::yma::Operand::Memory(memory) => format!(
            "M:{}/{}/{}/{}/{}",
            memory.base.map(|register| register.name).unwrap_or("-"),
            memory.index.map(|register| register.name).unwrap_or("-"),
            memory.scale,
            memory.displacement,
            memory.symbol.as_deref().unwrap_or("-")
        ),
    }
}

fn width_name(width: yev::yma::Width) -> &'static str {
    match width {
        yev::yma::Width::W8 => "w8",
        yev::yma::Width::W16 => "w16",
        yev::yma::Width::W32 => "w32",
        yev::yma::Width::W64 => "w64",
        yev::yma::Width::Xmm => "xmm",
    }
}

fn reading(instruction: &yev::yma::Instruction) -> String {
    let mut line = format!(
        "{}|p={}",
        instruction.mnemonic,
        instruction.prefix.unwrap_or("-")
    );
    for operand in &instruction.operands {
        line.push('|');
        line.push_str(&read_operand(operand));
    }
    line
}

fn readings() -> Vec<String> {
    measured()
        .into_iter()
        .map(|(_, line)| {
            let (_, instruction) = read_case(&line);
            reading(&instruction)
        })
        .collect()
}

fn reads_text(readings: &[String]) -> String {
    let mut text = String::from(
        "# How the assembler reads every line of tests/yma-cases.txt, one case a line:\n\
         # `<mnemonic>|p=<prefix or ->|` then one field an operand, in the order the line writes\n\
         # them. A register is `R:<name>/<width>/<number>`, an immediate `I:<value>`, a name\n\
         # `S:<name>`, and a memory operand `M:<base>/<index>/<scale>/<displacement>/<symbol>`\n\
         # with `-` where one is absent. A rip-relative operand has no base and carries its name.\n\
         # Write it with\n\
         #   YEV_BLESS=1 cargo test --test yma\n",
    );
    for line in readings {
        text.push_str(line);
        text.push('\n');
    }
    text
}

#[test]
fn every_case_reads_as_the_table_records() {
    let readings = readings();
    assert!(
        readings.len() > 2_000,
        "the reading table covers the measured set, and it is {} lines",
        readings.len()
    );
    let written = reads_text(&readings);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("yma-reads.txt");
    if std::env::var_os("YEV_BLESS").is_some() {
        std::fs::write(&path, &written).expect("the reading table is writable");
        return;
    }
    let stored = std::fs::read_to_string(&path).expect("the reading table is there");
    let now: Vec<&str> = written
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let before: Vec<&str> = stored
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    assert_eq!(
        now.len(),
        before.len(),
        "the table holds {} cases and this tree reads {}: regenerate with `YEV_BLESS=1 cargo test \
         --test yma` and say in the commit what moved",
        before.len(),
        now.len()
    );
    let differ: Vec<String> = now
        .iter()
        .zip(before.iter())
        .enumerate()
        .filter(|(_, (now_line, before_line))| now_line != before_line)
        .map(|(index, (now_line, before_line))| {
            format!("case {index}: this tree `{now_line}`, the table `{before_line}`")
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {} cases read differently than the table records:\n{}",
        differ.len(),
        now.len(),
        differ
            .iter()
            .take(10)
            .cloned()
            .collect::<Vec<String>>()
            .join("\n")
    );
}
