//! Where a slot's bytes begin, and that the places are the object's own.
//!
//! The debug file will carry `at <slot> <offset> <bytes>` lines, and the offsets come from the one
//! pass that places the bytes: the emitter writes a `.L<function>_s<slot>:` label before each slot's
//! first byte, and `elf::object_with_labels` reports where each landed. These guards ask `readelf`
//! rather than the writer, so what they hold is the object a debugger would read.

use std::path::PathBuf;
use std::process::Command;

use yev::source::Source;

/// A directory of this test's own, so two cases cannot see each other's files.
fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("yev-slots-{name}"));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("a directory of its own");
    path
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

/// A program with a loop, a branch and a call, so the text holds jumps in both directions.
const LOOPS: &str = r#"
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

print(int_text(classify(10)));
"#;

/// Every slot label's offset, in the order the object placed them.
fn offsets(labels: &[yev::elf::PlacedLabel], function: &str) -> Vec<u64> {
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
    found.into_iter().map(|(_, offset)| offset).collect()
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
    let directory = directory("symbols");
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
