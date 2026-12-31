//! Where a slot's bytes begin, and that the places are the object's own.
//!
//! The debug file will carry `at <slot> <offset> <bytes>` lines, and the offsets come from the one
//! pass that places the bytes: the emitter writes a `.L<function>_s<slot>:` label before each slot's
//! first byte, and `elf::object_with_labels` reports where each landed. These guards ask `readelf`
//! rather than the writer, so what they hold is the object a debugger would read.
use std::path::Path;

use std::path::PathBuf;
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

use yev::source::Source;

/// A directory of this test's own, so two cases cannot see each other's files.
///
/// It takes no name. The claim that catches a duplicate lives in `common`, at the one place every
/// helper asks for a path, so this file does not keep a second registry that only covers its own
/// callers - the failure CI hit (`directory()` asked for twice) is caught there for every
/// file, including a name that arrives through a variable.
fn directory() -> common::Scratch {
    common::scratch()
}

/// The text the emitter writes for a program.
fn emitted(source: &str) -> String {
    let source = Source::new("slots.yev", source);
    let compiled = yev::compile(&source).expect("the program is accepted");
    let module = yev::lower_optimised(&compiled).expect("the module lowers");
    yev::native::assembly(&module).expect("the module is emitted")
}

/// The object, and where every `.L` label landed while it was written.
fn placed(text: &str) -> (Vec<u8>, Vec<yev::elf::PlacedLabel>) {
    let text = yev::dialect::to_yma(text);
    let assembly = yev::yma::parse(&text).expect("the emitted text is YMA");
    yev::elf::object_with_labels(&assembly).expect("the object is written")
}

/// A program with a loop, a branch, a `match` and a call, so the text holds jumps in both
/// directions and a dispatch on a case.
const LOOPS: &str = r#"
enum Sign {
    Negative,
    Zero,
    Positive,
}

fn sign_of(n: Int64) -> Int64 {
    var s: Sign = Zero;
    if (n > 0) {
        s = Positive;
    } else {
        if (n < 0) {
            s = Negative;
        }
    }
    match s {
        when Negative { return -1; }
        when Zero { return 0; }
        when Positive { return 1; }
    }
}

fn classify(n: Int64) -> Int64 {
    var total: Int64 = 0;
    var i: Int64 = 0;
    while (i < n) {
        if (i % 2 == 0) {
            total = total + i;
        } else {
            total = total - 1;
        }
        i = i + 1;
    }
    return total;
}

print(int_text(sign_of(classify(10))));
"#;

/// Every slot label, as the slot number and the offset it was placed at, in slot order.
fn placed_slots(labels: &[yev::elf::PlacedLabel], function: &str) -> Vec<(usize, u64)> {
    let prefix = format!(".L{function}_s");
    let mut found: Vec<(usize, u64)> = labels
        .iter()
        .filter(|(name, _, _)| name.starts_with(&prefix))
        .filter_map(|(name, section, offset)| {
            // Only the text is measured: a label elsewhere would not describe an instruction.
            if *section != 0 {
                return None;
            }
            let slot: usize = name[prefix.len()..].parse().ok()?;
            Some((slot, *offset))
        })
        .collect();
    found.sort_by_key(|(slot, _)| *slot);
    found
}

/// Every slot label's offset, in the order the object placed them.
fn offsets(labels: &[yev::elf::PlacedLabel], function: &str) -> Vec<u64> {
    placed_slots(labels, function)
        .into_iter()
        .map(|(_, offset)| offset)
        .collect()
}

/// The slot a stop at an address resolves to.
///
/// Several slots can share one address: a `phi` emits no instruction, so its label sits exactly
/// where the next slot's does. A stop is a place where an instruction begins, and the instruction
/// that begins at a shared address is the last slot's, so that is the answer. The object agrees:
/// its line table has one entry for the address and it belongs to that instruction.
fn resolve(placed: &[(usize, u64)], address: u64) -> Option<usize> {
    placed
        .iter()
        .filter(|(_, offset)| *offset == address)
        .map(|(slot, _)| *slot)
        .next_back()
}

/// The lines the text holds between one slot's label and the next, so a slot that emitted nothing
/// can be told from one that emitted an instruction.
fn between(text: &str, function: &str, first: usize, second: usize) -> Vec<String> {
    let open = format!(".L{function}_s{first}:");
    let close = format!(".L{function}_s{second}:");
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.trim() == open {
            inside = true;
            continue;
        }
        if line.trim() == close {
            break;
        }
        if inside {
            lines.push(line.trim().to_string());
        }
    }
    lines
}

/// A slot's bytes are measured from its own label to the next one, so the offsets the writer reports
/// have to climb: two slots at one offset that are not a `phi` would mean a slot with no place.
#[test]
fn a_slots_offsets_climb_in_the_order_the_slots_have() {
    let text = emitted(LOOPS);
    let (_, labels) = placed(&text);
    let offsets = offsets(&labels, "yev_classify");
    assert!(
        offsets.len() > 5,
        "the program has more than five slots, and {} were reported",
        offsets.len()
    );
    for pair in offsets.windows(2) {
        assert!(
            pair[1] >= pair[0],
            "slot offsets climb: {} came after {}",
            pair[1],
            pair[0]
        );
    }
    assert!(
        offsets.last() > offsets.first(),
        "the last slot is past the first"
    );
}

/// The claim that lets a local label stay out of the symbol table: nothing names one in a
/// relocation. A jump to a `.L` label is resolved inside the writer, and if that ever stopped being
/// true the object would be built with a symbol the table does not carry.
#[test]
fn no_local_label_is_a_symbol_or_a_relocation() {
    let text = emitted(LOOPS);
    let (bytes, _) = placed(&text);
    let directory = directory();
    let object = directory.join("program.o");
    std::fs::write(&object, &bytes).expect("the object is written");

    let symbols = Command::new("readelf")
        .arg("--syms")
        .arg(&object)
        .output()
        .expect("readelf runs");
    let symbols = String::from_utf8_lossy(&symbols.stdout);
    // A slot label's name ends in `_s` and a number; nothing else in the text does.
    let is_slot = |name: &str| {
        name.starts_with(".L")
            || name.rsplit_once("_s").is_some_and(|(_, number)| {
                !number.is_empty() && number.chars().all(|character| character.is_ascii_digit())
            })
    };
    let named: Vec<&str> = symbols
        .lines()
        .filter(|line| {
            // A symbol line's name is its last field.
            line.split_whitespace().last().map(is_slot).unwrap_or(false)
        })
        .collect();
    assert!(
        named.is_empty(),
        "no slot label is a symbol, and these are: {named:?}"
    );

    let relocations = Command::new("readelf")
        .arg("--relocs")
        .arg(&object)
        .output()
        .expect("readelf runs");
    let relocations = String::from_utf8_lossy(&relocations.stdout);
    let local: Vec<&str> = relocations
        .lines()
        .filter(|line| line.contains(".L"))
        .collect();
    assert!(
        local.is_empty(),
        "no relocation names a local label, and these do: {local:?}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// A `.L` name is placed once. Two slots with one name would make the map describe two places with
/// one number, so the writer refuses the second rather than keeping the last.
#[test]
fn a_local_label_written_twice_is_refused() {
    let text = "    .text\n.Ltwice:\n    push rbp\n.Ltwice:\n    ret\n";
    let assembly = yev::yma::parse(text).expect("the text parses");
    let refused = yev::elf::object(&assembly).expect_err("the second label is refused");
    assert!(
        refused.message.contains(".Ltwice"),
        "the refusal names the label: {}",
        refused.message
    );
}

/// A function that does the same work with `n` statements and the same control flow, so two
/// programs can differ in instruction count and not in block count.
fn straight(name: &str, statements: usize) -> String {
    let mut body = String::new();
    for step in 0..statements {
        body.push_str(&format!("    total = total + n + {step};\n"));
    }
    format!(
        "fn {name}(n: Int64) -> Int64 {{\n    var total: Int64 = 0;\n{body}    return total;\n}}\n\nprint(int_text({name}(1)));\n"
    )
}

/// The claim that a local label stays out of the symbol table is worth something only if the
/// symbol table does not grow with the number of slots. A program with more branches grows its
/// symbol count through the basic-block labels, which are symbols by convention, so the two
/// programs here have the same block structure and differ only in how many instructions one block
/// holds: the slots climb and the symbols do not.
#[test]
fn the_symbol_count_does_not_grow_with_the_slots() {
    let mut counts = Vec::new();
    for statements in [20usize, 40] {
        let text = emitted(&straight("count", statements));
        let (bytes, labels) = placed(&text);
        let slots = labels
            .iter()
            .filter(|(name, _, _)| name.starts_with(".Lyev_count_s"))
            .count();
        let directory = directory();
        let object = directory.join("program.o");
        std::fs::write(&object, &bytes).expect("the object is written");
        let symbols = Command::new("readelf")
            .arg("--syms")
            .arg(&object)
            .output()
            .expect("readelf runs");
        let symbols = String::from_utf8_lossy(&symbols.stdout);
        let symbols = symbols
            .lines()
            .filter(|line| line.trim_start().starts_with(|c: char| c.is_ascii_digit()))
            .count();
        let _ = std::fs::remove_dir_all(&directory);
        counts.push((statements, slots, symbols));
    }
    let (first_statements, first_slots, first_symbols) = counts[0];
    let (second_statements, second_slots, second_symbols) = counts[1];
    assert!(
        second_slots > first_slots,
        "{second_statements} statements have more slots than {first_statements}: {second_slots} against {first_slots}"
    );
    assert_eq!(
        second_symbols, first_symbols,
        "the symbol table is the same for {first_statements} and {second_statements} statements"
    );
}

/// A shared offset resolves to the slot whose instruction begins there, and the slots it shares
/// with emitted nothing. Held with the addresses named, so a change in how a `phi` is emitted shows
/// up here as a failure rather than as a different answer.
#[test]
fn a_shared_offset_resolves_to_the_slot_that_begins_there() {
    let text = emitted(LOOPS);
    let (_, labels) = placed(&text);
    let slots = placed_slots(&labels, "yev_classify");
    let mut shared: Vec<(u64, Vec<usize>)> = Vec::new();
    for (slot, offset) in &slots {
        match shared.last_mut() {
            Some((address, group)) if address == offset => group.push(*slot),
            _ => shared.push((*offset, vec![*slot])),
        }
    }
    let mut checked = 0;
    for (address, group) in &shared {
        if group.len() < 2 {
            continue;
        }
        checked += 1;
        let answer = resolve(&slots, *address).expect("the address has a slot");
        assert_eq!(
            answer,
            *group.last().expect("the group has a slot"),
            "a stop at {address:#x} resolves to the last slot at that address, and {group:?} share it"
        );
        for pair in group.windows(2) {
            let lines = between(&text, "yev_classify", pair[0], pair[1]);
            assert!(
                lines.iter().all(|line| line.is_empty()
                    || line.starts_with('.')
                    || line.ends_with(':')),
                "slot {} shares its offset with slot {} because it emitted no instruction, and it holds {lines:?}",
                pair[0],
                pair[1]
            );
        }
        let last = *group.last().expect("the group has a slot");
        let after = between(&text, "yev_classify", last, last + 1);
        assert!(
            after
                .iter()
                .any(|line| !line.is_empty() && !line.starts_with('.') && !line.ends_with(':')),
            "the last slot at {address:#x} begins an instruction, and its text holds {after:?}"
        );
    }
    assert!(
        checked > 0,
        "the program has a `phi`, so at least one address is shared: {shared:?}"
    );
}

/// Every symbol a file's table carries, by name.
fn symbols_of(path: &Path) -> std::collections::HashMap<String, u64> {
    let dump = Command::new("readelf")
        .arg("--syms")
        .arg(path)
        .output()
        .expect("readelf runs");
    let dump = String::from_utf8_lossy(&dump.stdout);
    let mut symbols = std::collections::HashMap::new();
    for line in dump.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 || !fields[0].ends_with(':') {
            continue;
        }
        let value = u64::from_str_radix(fields[1], 16).unwrap_or(0);
        symbols.insert(fields[7].to_string(), value);
    }
    symbols
}

/// Linking does not move a slot inside its function.
///
/// The offsets the file carries are function-relative, and a debugger stops at an address in the
/// linked program, so the map only survives if `ld` places a function's bytes exactly where the
/// object put them relative to that function's first byte. That is true of every linker that does
/// not relax or reorder inside a section, and this is the measurement rather than the assumption.
#[test]
fn the_linked_program_places_every_slot_where_the_object_did() {
    let text = emitted(LOOPS);
    let directory = directory();
    let source = directory.join("program.s");
    std::fs::write(&source, &text).expect("the text is written");
    let object = directory.join("program.o");
    let assembled = Command::new("as")
        .arg("-L")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as accepted the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    let binary = directory.join("program");
    let linked = Command::new("ld")
        .arg("-o")
        .arg(&binary)
        .arg(&object)
        .output()
        .expect("ld runs");
    assert!(
        linked.status.success(),
        "ld linked the object: {}",
        String::from_utf8_lossy(&linked.stderr)
    );

    let object_symbols = symbols_of(&object);
    let binary_symbols = symbols_of(&binary);
    let mut compared = 0;
    let mut moved = Vec::new();
    for (name, at) in &object_symbols {
        let Some((function, slot)) = name
            .strip_prefix(".L")
            .and_then(|rest| rest.rsplit_once("_s"))
        else {
            continue;
        };
        let Some(object_base) = object_symbols.get(function) else {
            continue;
        };
        let (Some(binary_at), Some(binary_base)) =
            (binary_symbols.get(name), binary_symbols.get(function))
        else {
            moved.push(format!("{name}: the linked program has no symbol for it"));
            continue;
        };
        compared += 1;
        let in_object = at.wrapping_sub(*object_base);
        let in_binary = binary_at.wrapping_sub(*binary_base);
        if in_object != in_binary {
            moved.push(format!(
                "{name} (slot {slot}): {in_object:#x} from the function in the object, {in_binary:#x} in the linked program"
            ));
        }
    }
    if compared == 0 {
        let mut names: Vec<&String> = object_symbols.keys().take(10).collect();
        names.sort();
        let locals: Vec<&String> = object_symbols
            .keys()
            .filter(|name| name.starts_with(".L"))
            .take(5)
            .collect();
        let classify: Vec<&String> = object_symbols
            .keys()
            .filter(|name| name.contains("classify"))
            .collect();
        panic!(
            "no slots compared; object symbols {names:?}; local {locals:?}; classify {classify:?}"
        );
    }
    assert!(
        compared > 20,
        "the comparison reached {compared} slots: {moved:?}"
    );
    assert!(
        moved.is_empty(),
        "{} of {compared} slots moved when the object was linked: {:?}",
        moved.len(),
        moved.iter().take(6).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The compiler's own reader and `readelf` agree on the object `as` writes.
///
/// The reader exists so the compiler does not depend on the tool it is replacing. Two readers of one
/// file must agree name for name and value for value, and `readelf` is the one that was written by
/// somebody else.
#[test]
fn the_object_reader_agrees_with_readelf() {
    let text = emitted(LOOPS);
    let directory = directory();
    let source = directory.join("program.s");
    std::fs::write(&source, &text).expect("the text is written");
    let object = directory.join("program.o");
    let assembled = Command::new("as")
        .arg("-L")
        .arg("-o")
        .arg(&object)
        .arg(&source)
        .output()
        .expect("as runs");
    assert!(
        assembled.status.success(),
        "as accepted the text: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );

    let bytes = std::fs::read(&object).expect("the object is read");
    let ours = yev::elf::symbols(&bytes).expect("the reader reads it");
    let theirs = symbols_of(&object);
    let mut checked = 0;
    for symbol in &ours {
        if symbol.name.is_empty() {
            continue;
        }
        let Some(value) = theirs.get(&symbol.name) else {
            continue;
        };
        checked += 1;
        assert_eq!(
            symbol.value, *value,
            "{} names {value:#x} for readelf and {:#x} for the compiler",
            symbol.name, symbol.value
        );
    }
    assert!(
        checked > 50,
        "the two readers agree on {checked} symbols, and the object carries more"
    );

    let refused = yev::elf::symbols(b"not an object").expect_err("a text is not an object");
    assert!(
        refused.contains("ELF"),
        "the refusal says what is wrong: {refused}"
    );
    let _ = std::fs::remove_dir_all(&directory);
}

/// The slots of a function cover its bytes with no gap and no overlap.
///
/// A slot's bytes run from its own label to the next, and the last one runs to the label the
/// emitter writes after the epilogue, so the sum of the gaps is the function's code and nothing in
/// it is undescribed. This is the coverage rule the debug file's `at` lines will be held to, checked
/// first on the compiler's own placement.
#[test]
fn the_slots_cover_the_function_with_no_gap_and_no_overlap() {
    let text = emitted(LOOPS);
    let (_, labels) = placed(&text);
    for function in ["yev_sign_of", "yev_classify", "yev_main"] {
        let slots = placed_slots(&labels, function);
        assert!(
            slots.len() > 3,
            "{function} has more than three slots, and {} were reported",
            slots.len()
        );
        let end = labels
            .iter()
            .find(|(name, _, _)| name == &format!(".L{function}_end"))
            .map(|(_, _, offset)| *offset)
            .unwrap_or_else(|| panic!("{function} has an end label: {labels:?}"));
        let first = slots[0].1;
        let mut covered = 0;
        for pair in slots.windows(2) {
            assert!(
                pair[1].1 >= pair[0].1,
                "{function}: slot {} starts at {:#x} and slot {} at {:#x}",
                pair[0].0,
                pair[0].1,
                pair[1].0,
                pair[1].1
            );
            covered += pair[1].1 - pair[0].1;
        }
        covered += end - slots.last().expect("a slot").1;
        assert_eq!(
            covered,
            end - first,
            "{function}: the slots cover {covered:#x} bytes and the function is {:#x}",
            end - first
        );
        assert!(end > first, "{function}: the end is past the first slot");
    }
}

/// Every slot of every program the back end accepts is where the assembler put it.
///
/// This is the check the whole increment rests on: the file's offsets come from the object's
/// symbols, and this reads the same symbols back and compares them slot by slot, for every function
/// of every case the back end accepts. One program would be a sample; the corpus is a measurement.
///
/// The set is held rather than floored. A case the back end does not accept is outside this check by
/// construction, and a case it does accept is measured or named: the number of programs measured is
/// held to the number of cases the back end accepted, so a case that stops being measured - because
/// the host assembler refused it or its object could not be read - fails here with its name instead
/// of leaving the sweep under a floor.
#[test]
fn every_slot_in_the_corpus_is_where_the_assembler_put_it() {
    let directory = directory();
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut slots = 0usize;
    let mut functions = 0usize;
    let mut programs = 0usize;
    // The cases the back end accepted, which is the set this check claims: every one of them is
    // measured, and the count below is what says so.
    let mut accepted = 0usize;
    let mut disagreements: Vec<String> = Vec::new();
    let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&cases)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yev"))
        .collect();
    cases.sort();
    for path in cases {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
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
        accepted += 1;
        let source_path = directory.join(format!("{name}.s"));
        let object_path = directory.join(format!("{name}.o"));
        std::fs::write(&source_path, &assembly).expect("the text is written");
        let assembled = Command::new("as")
            .arg("-L")
            .arg("-o")
            .arg(&object_path)
            .arg(&source_path)
            .output()
            .expect("as runs");
        if !assembled.status.success() {
            disagreements.push(format!(
                "{name}: the host assembler refused the text: {}",
                String::from_utf8_lossy(&assembled.stderr)
                    .lines()
                    .next()
                    .unwrap_or("")
            ));
            continue;
        }
        let bytes = match std::fs::read(&object_path) {
            Ok(bytes) => bytes,
            Err(reason) => {
                disagreements.push(format!("{name}: the object could not be read: {reason}"));
                continue;
            }
        };
        let symbols = match yev::elf::symbols(&bytes) {
            Ok(symbols) => symbols,
            Err(reason) => {
                disagreements.push(format!("{name}: {reason}"));
                continue;
            }
        };
        let value = |wanted: &str| {
            symbols
                .iter()
                .find(|symbol| symbol.name == wanted)
                .map(|symbol| symbol.value)
        };
        let placed = match yev::ydi::places(&object_path, &module) {
            Ok(placed) => placed,
            Err(reason) => {
                disagreements.push(format!("{name}: {reason}"));
                continue;
            }
        };
        programs += 1;
        for (function, ats) in &placed {
            functions += 1;
            let label = yev::native::label(function);
            let Some(base) = value(&label) else {
                disagreements.push(format!("{name}: no symbol `{label}`"));
                continue;
            };
            let Some(end) = value(&format!(".L{label}_end")) else {
                disagreements.push(format!("{name}: no end label for `{label}`"));
                continue;
            };
            for (slot, offset, _) in ats {
                slots += 1;
                let wanted = format!(".L{label}_s{slot}");
                match value(&wanted) {
                    Some(their) if their - base == *offset => {}
                    Some(their) => disagreements.push(format!(
                        "{name}: {wanted} is {:#x} in the file and {:#x} in the object",
                        offset,
                        their - base
                    )),
                    None => disagreements.push(format!("{name}: the object has no `{wanted}`")),
                }
            }
            // The end label is where the function's code stops, and nothing else in the text
            // section sits between the last slot and it: a symbol there would mean the last slot
            // swallowed code that is not its own.
            let last = ats.last().map(|(_, offset, bytes)| offset + *bytes as u64);
            if let Some(last) = last {
                assert_eq!(
                    base + last,
                    end,
                    "{name}: the slots of `{label}` end at {:#x} and the end label is {end:#x}",
                    base + last
                );
                for symbol in &symbols {
                    if symbol.section == 0
                        && symbol.name.starts_with(".L")
                        && symbol.value > base + last
                        && symbol.value < end
                    {
                        disagreements.push(format!(
                            "{name}: `{}` sits between the last slot of `{label}` and its end",
                            symbol.name
                        ));
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert_eq!(
        programs, accepted,
        "every case the back end accepts is measured: {accepted} were accepted and {programs} were \
         measured, over {functions} functions and {slots} slots"
    );
    assert!(
        disagreements.is_empty(),
        "{} disagreements over {slots} slots in {programs} programs: {:?}",
        disagreements.len(),
        disagreements.iter().take(5).collect::<Vec<_>>()
    );
    println!("{slots} slots in {functions} functions of {programs} programs agree with `as -L`");
}

/// Where the instructions begin in the object, and how long each is, read from a stream the labels
/// cannot resynchronize.
///
/// `objdump -d` starts a fresh line at every symbol it is given, so an address that is a label's is
/// reported as an instruction start whatever the bytes there are: a label placed two bytes inside an
/// instruction still comes back as a start, and the property "every slot begins at an instruction"
/// would be true by construction. Stripping the symbols first removes the resynchronization: the
/// decoder then walks the section from its first byte and every address it reports is one it found
/// in the bytes. The copy is stripped, not the object, so the symbols this test compares against are
/// still there.
fn instruction_stream(path: &Path, directory: &std::path::Path) -> Vec<(u64, usize)> {
    let stripped = directory.join("stripped.o");
    let copied = Command::new("objcopy")
        .arg("--strip-all")
        .arg(path)
        .arg(&stripped)
        .output()
        .expect("objcopy runs");
    assert!(
        copied.status.success(),
        "objcopy could not strip a copy: {}",
        String::from_utf8_lossy(&copied.stderr)
    );
    let dump = Command::new("objdump")
        .arg("-d")
        .arg(&stripped)
        .output()
        .expect("objdump runs");
    let dump = String::from_utf8_lossy(&dump.stdout);
    let mut stream = Vec::new();
    for line in dump.lines() {
        let trimmed = line.trim_start();
        let Some((address, rest)) = trimmed.split_once(':') else {
            continue;
        };
        if address.is_empty() || !address.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        // An instruction line carries bytes; a label line carries nothing after the colon.
        if rest.trim().is_empty() || rest.trim_start().starts_with('<') {
            continue;
        }
        let Ok(start) = u64::from_str_radix(address, 16) else {
            continue;
        };
        // The bytes column is everything before the mnemonic, two hex digits per byte.
        let bytes = rest
            .split_whitespace()
            .take_while(|word| word.len() == 2 && word.chars().all(|c| c.is_ascii_hexdigit()))
            .count();
        stream.push((start, bytes));
    }
    stream
}

fn hold_slots_to_instructions(
    name: &str,
    places: &[(usize, u64, usize)],
    base: u64,
    end: u64,
    stream: &[(u64, usize)],
) -> Vec<String> {
    let mut complaints = Vec::new();
    let begins = |address: u64| stream.iter().any(|(start, _)| *start == address);
    for (slot, offset, bytes) in places {
        let address = base + offset;
        if !begins(address) {
            complaints.push(format!(
                "{name}: slot {slot} starts at {address:#x}, which is not an instruction"
            ));
        }
        if *bytes == 0 {
            continue;
        }
        if !begins(address + *bytes as u64) {
            complaints.push(format!(
                "{name}: slot {slot} ends at {:#x}, which is inside an instruction",
                address + *bytes as u64
            ));
        }
    }
    let first = places.first().map(|(_, offset, _)| *offset).unwrap_or(0);
    let covered: u64 = places.iter().map(|(_, _, bytes)| *bytes as u64).sum();
    if base + first + covered != end {
        complaints.push(format!(
            "{name}: the slots cover {covered:#x} bytes from {first:#x} and the end label is {:#x}",
            end - base
        ));
    }
    complaints
}

#[test]
fn every_slot_begins_at_an_instruction() {
    let directory = directory();
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&cases)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yev"))
        .collect();
    cases.sort();
    let mut programs = 0usize;
    let mut slots = 0usize;
    let mut complaints = Vec::new();
    for path in cases.into_iter().take(200) {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else {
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
        let source_path = directory.join(format!("{name}.s"));
        let object_path = directory.join(format!("{name}.o"));
        std::fs::write(&source_path, &assembly).expect("the text is written");
        let assembled = Command::new("as")
            .arg("-L")
            .arg("-o")
            .arg(&object_path)
            .arg(&source_path)
            .output()
            .expect("as runs");
        if !assembled.status.success() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&object_path) else {
            continue;
        };
        let Ok(symbols) = yev::elf::symbols(&bytes) else {
            continue;
        };
        let value = |wanted: &str| {
            symbols
                .iter()
                .find(|symbol| symbol.name == wanted)
                .map(|symbol| symbol.value)
        };
        let Ok(placed) = yev::ydi::places(&object_path, &module) else {
            continue;
        };
        let stream = instruction_stream(&object_path, &directory);
        programs += 1;
        for (function, ats) in &placed {
            let label = yev::native::label(function);
            let (Some(base), Some(end)) = (value(&label), value(&format!(".L{label}_end"))) else {
                continue;
            };
            slots += ats.len();
            complaints.extend(hold_slots_to_instructions(
                &format!("{name}/{function}"),
                ats,
                base,
                end,
                &stream,
            ));
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(programs > 20, "the check reached {programs} programs");
    assert!(
        complaints.is_empty(),
        "{} complaints over {slots} slots in {programs} programs: {:?}",
        complaints.len(),
        complaints.iter().take(5).collect::<Vec<_>>()
    );
    println!(
        "{slots} slots in {programs} programs begin at an instruction and tile their function"
    );
}

/// How many slot labels the two assemblers place differently, held to the record's own sentence.
///
/// The record says why the file reads the object at all: `as` relaxes a branch it can reach and the
/// compiler's own assembler does not, so a label's offset is not the same under the two. This
/// measures that over the corpus the cross-check reaches and holds the record's numbers to the
/// measurement, so the sentence cannot drift from the corpus it describes — the same discipline as
/// the frame word's offset, applied to a count instead of a constant.
#[test]
fn the_record_states_how_many_slot_labels_the_two_assemblers_place_differently() {
    let directory = directory();
    let cases_directory =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let mut cases: Vec<std::path::PathBuf> = std::fs::read_dir(&cases_directory)
        .expect("the corpus is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "yev"))
        .collect();
    cases.sort();
    let mut programs = 0usize;
    let mut labels = 0usize;
    let mut differing = 0usize;
    for path in cases {
        let name = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&path) else {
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
        // Where the compiler's own assembler puts each label: a running sum of the lengths it
        // computed for the forms the text uses, reset at each function's symbol. The text has to be
        // in YMA's spelling for its reader, which is the same translation the round-trip test uses.
        let yma = yev::dialect::to_yma(&assembly);
        let parsed = match yev::yma::parse(&yma) {
            Ok(parsed) => parsed,
            Err(error) => {
                println!("PARSE-FAIL {name}: {}: {}", error.code, error.message);
                continue;
            }
        };
        let mut mine: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
        let mut offset = 0u64;
        for item in &parsed.items {
            match item {
                yev::yma::Item::Label { name: label, .. } => {
                    if label.starts_with(".L") {
                        mine.insert(label.clone(), offset);
                    } else {
                        offset = 0;
                    }
                }
                yev::yma::Item::Instruction(instruction) => offset += instruction.length as u64,
                yev::yma::Item::Directive(_) => {}
            }
        }
        let source_path = directory.join(format!("{name}.s"));
        let object_path = directory.join(format!("{name}.o"));
        std::fs::write(&source_path, &assembly).expect("the text is written");
        let assembled = Command::new("as")
            .arg("-L")
            .arg("-o")
            .arg(&object_path)
            .arg(&source_path)
            .output()
            .expect("as runs");
        if !assembled.status.success() {
            continue;
        }
        programs += 1;
        let placed = match yev::ydi::places(&object_path, &module) {
            Ok(placed) => placed,
            Err(_) => continue,
        };
        for (function, ats) in &placed {
            let label = yev::native::label(function);
            // The offsets are compared from each function's first slot, so the prologue, which the
            // two assemblers count from different labels, cancels.
            let Some((_, their_first, _)) = ats.first() else {
                continue;
            };
            let Some(mine_first) = mine.get(&format!(".L{label}_s1")) else {
                continue;
            };
            for (slot, their, _) in ats {
                let Some(my) = mine.get(&format!(".L{label}_s{slot}")) else {
                    continue;
                };
                labels += 1;
                if their - their_first != my - mine_first {
                    differing += 1;
                }
            }
        }
    }
    // The record's sentence is the expectation, so the numbers and the prose cannot drift apart: a
    // corpus that grows, or an encoder that stops placing a branch where it did, changes one of the
    // three and fails here rather than leaving a stale number in the record.
    let record = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ydi.md"),
    )
    .expect("the record is there");
    let sentence = record
        .lines()
        .skip_while(|line| !line.starts_with("- Why the file reads the object at all"))
        .take(4)
        .collect::<Vec<&str>>()
        .join(" ");
    let stated: Vec<usize> = sentence
        .split(|character: char| !character.is_ascii_digit())
        .filter(|word| !word.is_empty())
        .filter_map(|word| word.parse().ok())
        .collect();
    assert_eq!(
        stated.first().copied(),
        Some(labels),
        "the record states the slot labels this run counts: {sentence}"
    );
    assert!(
        stated.contains(&programs) && stated.contains(&differing),
        "the record states the programs and the labels that differ: {sentence} counts {programs} \
         programs, {labels} labels and {differing} that differ"
    );
}

/// The claim is what catches a name that arrives through a variable, which the gate's literal check
/// cannot see: a second ask for one path fails, and the failure names both places that asked.
#[test]
fn a_path_asked_for_twice_fails_and_names_both_places() {
    let first = common::scratch_path("claimed-twice");
    // A second place, not a second ask from this one: two call sites are what the claim refuses.
    fn another_place() -> PathBuf {
        common::scratch_path("claimed-twice")
    }
    let failed = std::panic::catch_unwind(another_place);
    let message = match failed {
        Ok(_) => panic!(
            "a path asked for twice was handed out twice: {}",
            first.display()
        ),
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
            .expect("the failure carries its message"),
    };
    assert!(
        message.contains("is asked for from two places"),
        "the failure does not say what went wrong: {message}"
    );
    let places = message.matches("slots.rs:").count();
    assert_eq!(
        places, 2,
        "the failure does not name both places it was asked for: {message}"
    );
}
