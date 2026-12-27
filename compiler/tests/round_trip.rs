//! The round trip the phase's acceptance sentence asks for: back end, YMA, the YEV assembler's own
//! object, the host's linker, and a program that answers what the interpreter answers.
//!
//! This is the test that tells whether the object writer is right for programs rather than for the
//! cases it was written against. The object is YEV's; only `ld` is the host's, because the linker is
//! the next increment (part 31 §31.4).
//!
//! The text the back end writes today is the host's spelling - `%rax`, `$4`, `-8(%rbp)` - and YMA is
//! not: its operands are the manual's order and its registers carry no sigil. The translation below is
//! that difference and nothing else, and it exists because the emitter writes the host's spelling
//! until the increment that replaces `as`. It is a stopgap with an owner, stated here rather than
//! hidden: when the emitter writes YMA, this file loses a function.

use std::path::{Path, PathBuf};
use std::process::Command;

use yev::source::Source;

/// How long one program the round trip built may run before it is stopped and reported.
///
/// The interpreter finishes every case in the corpus in milliseconds; ten seconds is far past any of
/// them and short enough that a program that loops costs ten seconds rather than the suite's whole
/// timeout.
const DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

/// The corpus: every program the conformance suite runs.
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

/// What a program answered: its output, its stop, and its exit status.
#[derive(PartialEq, Eq, Debug)]
struct Answer {
    output: String,
    stopped: String,
    status: i32,
}

/// The interpreter's answer, run in a directory of its own the way the conformance suite runs a case.
fn interpreted(source: &Source, name: &str) -> Answer {
    let directory = std::env::temp_dir().join(format!("yev-round-interpreted-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("a directory of its own is creatable");
    let mut output = Vec::new();
    let stopped = yev::run_in(source, &directory, &mut output)
        .err()
        .map(|diagnostic| format!("error[{}]: {}\n", diagnostic.code, diagnostic.message))
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    Answer {
        output: String::from_utf8(output).expect("UTF-8"),
        status: if stopped.is_empty() { 0 } else { 1 },
        stopped,
    }
}

/// One operand of the host's spelling, as YMA writes it.
fn operand(text: &str) -> String {
    let text = text.trim().trim_start_matches('*');
    if let Some(register) = text.strip_prefix('%') {
        return register.to_string();
    }
    if let Some(immediate) = text.strip_prefix('$') {
        return immediate.to_string();
    }
    if let Some(open) = text.find('(') {
        let displacement = &text[..open];
        let inner = text[open + 1..].trim_end_matches(')');
        let parts: Vec<&str> = inner.split(',').collect();
        let base = parts.first().copied().unwrap_or("");
        let index = parts.get(1).copied().unwrap_or("");
        let scale = parts.get(2).copied().unwrap_or("");
        let mut out = String::from("[");
        if base == "rip" {
            out.push_str("rip");
            if !displacement.is_empty() {
                out.push('+');
                out.push_str(displacement);
            }
        } else {
            out.push_str(base.trim_start_matches('%'));
            if !index.is_empty() {
                out.push('+');
                out.push_str(index.trim_start_matches('%'));
                if !scale.is_empty() {
                    out.push('*');
                    out.push_str(scale);
                }
            }
            if !displacement.is_empty() {
                if displacement.starts_with('-') {
                    out.push_str(displacement);
                } else {
                    out.push('+');
                    out.push_str(displacement);
                }
            }
        }
        out.push(']');
        return out;
    }
    text.to_string()
}

/// A directive's arguments, with the sigils off: `.cfi_offset %rbp, -16` reads `rbp, -16`.
fn directive_arguments(text: &str) -> String {
    text.split(',')
        .map(|part| part.trim().trim_start_matches('%').trim_start_matches('$'))
        .collect::<Vec<&str>>()
        .join(", ")
}

/// The whole text, in YMA.
fn to_yma(assembly: &str) -> String {
    let mut out = String::new();
    for line in assembly.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('.') {
            // `.section .text.yev_runtime,"ax",@progbits` keeps its arguments as they are: the
            // parser reads the flags as a quoted string and the type as a type. `.ascii` does too,
            // because its argument is one quoted text and a comma inside it is part of the text.
            if let Some(rest) = trimmed.strip_prefix(".section ") {
                out.push_str(&format!("    .section {rest}\n"));
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix(".ascii ") {
                out.push_str(&format!("    .ascii {rest}\n"));
                continue;
            }
            let name = trimmed.split_whitespace().next().unwrap_or(trimmed);
            let rest = trimmed[name.len()..].trim();
            if rest.is_empty() {
                out.push_str(&format!("    {name}\n"));
            } else {
                out.push_str(&format!("    {name} {}\n", directive_arguments(rest)));
            }
            continue;
        }
        if trimmed.ends_with(':') {
            out.push_str(&format!("{trimmed}\n"));
            continue;
        }
        let (mnemonic, rest) = match trimmed.split_once(char::is_whitespace) {
            Some((mnemonic, rest)) => (mnemonic, rest.trim()),
            None => (trimmed, ""),
        };
        if mnemonic == "rep" {
            out.push_str(&format!("    rep {rest}\n"));
            continue;
        }
        let mut operands: Vec<String> = Vec::new();
        let mut depth = 0;
        let mut start = 0;
        for (index, character) in rest.char_indices() {
            match character {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    operands.push(operand(&rest[start..index]));
                    start = index + 1;
                }
                _ => {}
            }
        }
        if !rest.is_empty() {
            operands.push(operand(&rest[start..]));
        }
        operands.reverse();
        if operands.is_empty() {
            out.push_str(&format!("    {mnemonic}\n"));
        } else {
            out.push_str(&format!("    {mnemonic} {}\n", operands.join(", ")));
        }
    }
    out
}

/// Builds one case through the YEV assembler and the host's linker, and runs it.
fn round_trip(name: &str, assembly: &str) -> Result<Answer, String> {
    let directory = std::env::temp_dir().join(format!("yev-round-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let text = to_yma(assembly);
    let parsed = yev::yma::parse(&text).map_err(|diagnostic| {
        format!(
            "the assembler refused the text: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let object = yev::elf::object(&parsed).map_err(|diagnostic| {
        format!(
            "the object was refused: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let object_path = directory.join("program.o");
    let binary_path = directory.join("program");
    std::fs::write(&object_path, &object).map_err(|error| error.to_string())?;
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary_path)
        .arg(&object_path)
        .output()
        .map_err(|error| format!("ld did not run: {error}"))?;
    if !linked.status.success() {
        return Err(format!(
            "ld refused the object: {}",
            String::from_utf8_lossy(&linked.stderr)
        ));
    }
    let output_path = directory.join("stdout");
    let stopped_path = directory.join("stderr");
    let mut child = spawn_with_its_own_files(&binary_path, &directory, &output_path, &stopped_path)
        .map_err(|error| format!("the program did not run: {error}"))?;
    // A broken encoder can make a program loop, and `Command::output()` waits for a loop forever:
    // the run would sit until the suite's own timeout with nothing printed about the case that
    // started it. The deadline turns that into an answer that differs from the interpreter's, which
    // is a difference this test reports by name.
    let started = std::time::Instant::now();
    let mut overran = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= DEADLINE => {
                overran = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(5)),
            Err(error) => return Err(format!("the program could not be waited for: {error}")),
        }
    };
    let output = std::fs::read_to_string(&output_path).unwrap_or_default();
    let stopped = std::fs::read_to_string(&stopped_path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    if overran {
        return Ok(Answer {
            output,
            stopped: format!(
                "{}the program was still running after {} s and was stopped",
                stopped,
                DEADLINE.as_secs()
            ),
            status: -1,
        });
    }
    Ok(Answer {
        output,
        stopped,
        status: status.and_then(|status| status.code()).unwrap_or(-1),
    })
}

/// Every case the back end emits, built through YEV's own object and run, against the interpreter.
#[test]
fn every_case_the_back_end_emits_round_trips_through_the_yev_assembler() {
    let mut checked = 0;
    let mut unexpected: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for path in cases() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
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
        let assembly = match yev::native::assembly(&module) {
            Ok(assembly) => assembly,
            Err(_) => continue,
        };
        match round_trip(&name, &assembly) {
            Ok(answer) => {
                checked += 1;
                let expected = interpreted(&source, &name);
                if answer != expected {
                    unexpected.push(format!(
                        "{name}: expected {expected:?}, the round trip answered {answer:?}"
                    ));
                }
            }
            Err(reason) => refused.push(format!("{name}: {reason}")),
        }
    }
    assert!(
        checked > 100,
        "the round trip reached {checked} cases and refused {}:\n{}",
        refused.len(),
        refused.join("\n")
    );
    assert!(
        refused.is_empty(),
        "{} cases the back end emits were refused by the assembler or the linker:\n{}",
        refused.len(),
        refused.join("\n")
    );
    assert!(
        unexpected.is_empty(),
        "{} of {checked} cases did not answer what the interpreter answers:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

/// What a dump says about a text's frames, with the addresses dropped.
///
/// An address cannot be compared between the two objects: YMA fixes the near width of every branch
/// and the host shortens one when it can, so the same instruction stands at a different address in
/// each. What does not move is what the description says: the CIE's header - its augmentation, its
/// two alignment factors, the return-address column and the augmentation data - and, per function,
/// the rules in the order the function's description changes them. The header matters as much as the
/// rows: every row of a table whose return-address column is the wrong register says something else,
/// and the rows alone would look identical.
#[derive(PartialEq, Eq, Debug)]
struct Frames {
    /// Each CIE's header fields, in the order the dump prints them.
    cies: Vec<Vec<String>>,
    /// Each FDE's rules, with the CIE it belongs to named by that CIE's position in the dump.
    functions: Vec<(usize, Vec<String>)>,
}

/// The frames a `readelf --debug-dump=frames-interp` dump describes.
///
/// A CIE's whole header is one line - `00000000 0000000000000014 00000000 CIE "zR" cf=1 df=-8
/// ra=16` - and it is read as it stands, because `ra` and the augmentation are what every row below
/// it is read against.
fn rules(dump: &str) -> Frames {
    let mut cies: Vec<Vec<String>> = Vec::new();
    let mut offsets: Vec<u64> = Vec::new();
    let mut functions: Vec<(usize, Vec<String>)> = Vec::new();
    for line in dump.lines() {
        let trimmed = line.trim_start();
        let fields: Vec<&str> = trimmed.split_whitespace().collect();
        if fields.len() >= 4 && fields[3] == "CIE" {
            // `00000000 0000000000000014 00000000 CIE "zR" cf=1 df=-8 ra=16`
            let offset = u64::from_str_radix(fields[0], 16).unwrap_or(0);
            offsets.push(offset);
            cies.push(vec![fields[4..].join(" ")]);
            continue;
        }
        if let Some(position) = trimmed.find(" FDE cie=") {
            let after = &trimmed[position + " FDE cie=".len()..];
            let digits: String = after
                .chars()
                .take_while(|character| character.is_ascii_hexdigit())
                .collect();
            let cie = u64::from_str_radix(&digits, 16).unwrap_or(0);
            let index = offsets
                .iter()
                .position(|offset| *offset == cie)
                .unwrap_or(usize::MAX);
            functions.push((index, Vec::new()));
            continue;
        }
        let is_row = trimmed.len() > 16
            && trimmed[..16].chars().all(|c| c.is_ascii_hexdigit())
            && trimmed.as_bytes().get(16) == Some(&b' ');
        if is_row {
            let rest = trimmed[16..].trim();
            if let Some(last) = functions.last_mut() {
                last.1.push(rest.to_string());
            }
        }
    }
    Frames { cies, functions }
}

/// The frames of a text, built by YEV's assembler, and the frames of the same text built by the
/// host's: the CIE header and the rule sequence of every function, compared.
#[test]
fn every_emitted_text_describes_its_frames_the_way_the_host_describes_them() {
    let mut compared = 0;
    let mut differences = Vec::new();
    for path in cases() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let text = match std::fs::read_to_string(&path) {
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
        let assembly = match yev::native::assembly(&module) {
            Ok(assembly) => assembly,
            Err(_) => continue,
        };
        match frames(&name, &assembly) {
            Ok((ours, theirs)) => {
                compared += 1;
                if ours != theirs {
                    let header = ours
                        .cies
                        .iter()
                        .zip(&theirs.cies)
                        .position(|(ours, theirs)| ours != theirs);
                    let at = ours
                        .functions
                        .iter()
                        .zip(&theirs.functions)
                        .position(|(ours, theirs)| ours != theirs);
                    differences.push(format!(
                        "{name}: the two objects describe {} and {} functions, first difference at \
                         {at:?}; {} and {} CIEs, first difference at {header:?}",
                        ours.functions.len(),
                        theirs.functions.len(),
                        ours.cies.len(),
                        theirs.cies.len()
                    ));
                }
            }
            Err(reason) => differences.push(format!("{name}: {reason}")),
        }
    }
    assert!(
        compared > 100,
        "the comparison reached {compared} texts:\n{}",
        differences.join("\n")
    );
    assert!(
        differences.is_empty(),
        "{} of {compared} texts describe their frames differently:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

/// The frame rules of one emitted text, through both assemblers and the same linker.
fn frames(name: &str, assembly: &str) -> Result<(Frames, Frames), String> {
    let directory = std::env::temp_dir().join(format!("yev-frames-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let ours_object = directory.join("ours.o");
    let ours_binary = directory.join("ours");
    let their_source = directory.join("theirs.s");
    let their_object = directory.join("theirs.o");
    let their_binary = directory.join("theirs");
    let text = to_yma(assembly);
    let parsed = yev::yma::parse(&text)
        .map_err(|diagnostic| format!("the assembler refused the text: {}", diagnostic.code))?;
    let object = yev::elf::object(&parsed)
        .map_err(|diagnostic| format!("the object was refused: {}", diagnostic.code))?;
    std::fs::write(&ours_object, &object).map_err(|error| error.to_string())?;
    std::fs::write(&their_source, assembly).map_err(|error| error.to_string())?;
    let assembled = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&their_object)
        .arg(&their_source)
        .output()
        .map_err(|error| format!("as did not run: {error}"))?;
    if !assembled.status.success() {
        return Err(format!(
            "as refused the text: {}",
            String::from_utf8_lossy(&assembled.stderr)
        ));
    }
    for (from, to) in [(&ours_object, &ours_binary), (&their_object, &their_binary)] {
        let linked = Command::new("ld")
            .arg("-o")
            .arg(to)
            .arg(from)
            .output()
            .map_err(|error| format!("ld did not run: {error}"))?;
        if !linked.status.success() {
            return Err(format!(
                "ld refused an object: {}",
                String::from_utf8_lossy(&linked.stderr)
            ));
        }
    }
    let _ = &their_source;
    let dumped = |binary: &PathBuf| -> Result<Frames, String> {
        let dump = Command::new("readelf")
            .arg("--debug-dump=frames-interp")
            .arg(binary)
            .output()
            .map_err(|error| format!("readelf did not run: {error}"))?;
        Ok(rules(&String::from_utf8_lossy(&dump.stdout)))
    };
    let ours = dumped(&ours_binary)?;
    let theirs = dumped(&their_binary)?;
    let _ = std::fs::remove_dir_all(&directory);
    Ok((ours, theirs))
}

/// Builds one case through the YEV assembler and the YEV linker, and runs it.
///
/// This is the phase's acceptance sentence: the object is this assembler's, the executable is this
/// linker's, and the only thing on the host's side is the kernel that runs the program.
fn linked_by_yev(name: &str, assembly: &str) -> Result<Answer, String> {
    let directory = std::env::temp_dir().join(format!("yev-acceptance-{name}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let text = to_yma(assembly);
    let parsed = yev::yma::parse(&text).map_err(|diagnostic| {
        format!(
            "the assembler refused the text: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let object = yev::elf::object(&parsed).map_err(|diagnostic| {
        format!(
            "the object was refused: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let read = yev::linker::open(&object, &format!("{name}.o")).map_err(|diagnostic| {
        format!(
            "the linker refused the object: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let binary = yev::linker::link(&[read], &[format!("{name}.o")]).map_err(|diagnostic| {
        format!(
            "the link was refused: {}: {}",
            diagnostic.code, diagnostic.message
        )
    })?;
    let binary_path = directory.join("program");
    std::fs::write(&binary_path, &binary).map_err(|error| error.to_string())?;
    let mut permissions = std::fs::metadata(&binary_path)
        .map_err(|error| error.to_string())?
        .permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    std::fs::set_permissions(&binary_path, permissions).map_err(|error| error.to_string())?;
    let output_path = directory.join("stdout");
    let stopped_path = directory.join("stderr");
    let mut child = spawn_with_its_own_files(&binary_path, &directory, &output_path, &stopped_path)
        .map_err(|error| format!("the program did not run: {error}"))?;
    let started = std::time::Instant::now();
    let mut overran = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= DEADLINE => {
                overran = true;
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(5)),
            Err(error) => return Err(format!("the program could not be waited for: {error}")),
        }
    };
    let output = std::fs::read_to_string(&output_path).unwrap_or_default();
    let stopped = std::fs::read_to_string(&stopped_path).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&directory);
    if overran {
        return Ok(Answer {
            output,
            stopped: format!(
                "{}the program was still running after {} s and was stopped",
                stopped,
                DEADLINE.as_secs()
            ),
            status: -1,
        });
    }
    Ok(Answer {
        output,
        stopped,
        status: status.and_then(|status| status.code()).unwrap_or(-1),
    })
}

/// How many cases the back end emits today.
///
/// This is the number the acceptance sentence is held to. When the corpus grows and more cases reach
/// the back end, raise it: the point of pinning it is that a case which stops being emitted, or
/// starts being refused, is a named failure rather than a smaller run that still passes.
const EMITTED: usize = 115;

/// The phase's acceptance sentence: every case the back end emits, assembled by this assembler,
/// linked by this linker, and run, answering what the interpreter answers.
#[test]
fn every_case_the_back_end_emits_runs_linked_by_the_yev_linker() {
    let mut emitted = 0;
    let mut checked = 0;
    let mut unexpected: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for path in cases() {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        // A case that stops before the back end is named rather than dropped: the corpus holds
        // programs that are refused on purpose, so the set that reaches the emitter is a fact about
        // the compiler that this test pins instead of one it accepts.
        let stopped = |skipped: &mut Vec<String>, at: &str| skipped.push(format!("{name}: {at}"));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                stopped(&mut skipped, "not readable");
                continue;
            }
        };
        let source = Source::new(path.to_string_lossy().to_string(), text);
        let compiled = match yev::compile(&source) {
            Ok(compiled) => compiled,
            Err(_) => {
                stopped(&mut skipped, "refused by the front end");
                continue;
            }
        };
        let module = match yev::lower_optimised(&compiled) {
            Ok(module) => module,
            Err(_) => {
                stopped(&mut skipped, "refused by the lowering");
                continue;
            }
        };
        let assembly = match yev::native::assembly(&module) {
            Ok(assembly) => assembly,
            Err(_) => {
                stopped(&mut skipped, "refused by the back end");
                continue;
            }
        };
        emitted += 1;
        match linked_by_yev(&name, &assembly) {
            Ok(answer) => {
                checked += 1;
                let expected = interpreted(&source, &name);
                if answer != expected {
                    unexpected.push(format!(
                        "{name}: expected {expected:?}, the linked program answered {answer:?}"
                    ));
                }
            }
            Err(reason) => refused.push(format!("{name}: {reason}")),
        }
    }
    assert_eq!(
        emitted, EMITTED,
        "the back end emits {emitted} cases and this test pins {EMITTED}: when the corpus grows and \
         more cases reach the back end, raise EMITTED; when it shrinks, the cases that stopped are \
         the defect. The {} cases that stopped before the emitter:\n{}",
        skipped.len(),
        skipped.join("\n")
    );
    assert_eq!(
        checked,
        emitted,
        "{} of {emitted} cases the back end emits were refused:\n{}",
        refused.len(),
        refused.join("\n")
    );
    assert!(
        unexpected.is_empty(),
        "{} of {checked} cases did not answer what the interpreter answers:\n{}",
        unexpected.len(),
        unexpected.join("\n")
    );
}

/// The number of times a spawn that the kernel refuses as "text file busy" is tried again.
///
/// The refusal is not an answer from the program: it is the kernel saying the file was open for
/// writing at the instant of the exec. The suite runs its cases in threads of one process, and a
/// `fork` in one thread inherits the descriptors another thread holds for the moment before its own
/// `exec`, so two cases can collide over a binary neither of them shares. Retrying is the fix, with
/// the reason here rather than a sleep for its own sake; the descriptor closes when the other
/// child execs, which is microseconds.
const BUSY_ATTEMPTS: usize = 50;

/// Starts a program with its output going to files of its own, retrying a busy executable.
fn spawn_with_its_own_files(
    binary: &std::path::Path,
    directory: &std::path::Path,
    output: &std::path::Path,
    stopped: &std::path::Path,
) -> std::io::Result<std::process::Child> {
    let mut attempts = 0;
    loop {
        // The files are created and closed here, so the only descriptor open when the exec happens
        // is the program's own.
        let output_file = std::fs::File::create(output)?;
        let stopped_file = std::fs::File::create(stopped)?;
        match Command::new(binary)
            .current_dir(directory)
            .stdout(output_file)
            .stderr(stopped_file)
            .spawn()
        {
            Ok(child) => return Ok(child),
            Err(error) if error.raw_os_error() == Some(26) && attempts < BUSY_ATTEMPTS => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(error) => return Err(error),
        }
    }
}
