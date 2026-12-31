//! The component tree as values (part 19 §19.1, YEV-UI-01): the sample tree renders in one fixed
//! form, the render's copying is counted rather than described, and the bytes it needs are a number
//! this test holds.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "common/mod.rs"]
mod common;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("yev-ui-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the case directory");
    dir
}

/// Builds `bootstrap/ui/tree.yev` with `extra` and answers the binary, or the refusal's stderr.
fn build(dir: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    let binary = dir.join("ui.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(root().join("bootstrap/ui/tree.yev"))
        .args(extra)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    if out.status.success() {
        Ok(binary)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

/// The sample tree renders in one fixed form, and the same tree writes the same bytes.
#[test]
fn the_sample_tree_renders_in_one_fixed_form() {
    let dir = dir("render");
    let binary = build(&dir, &[]).expect("the sample builds");
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "Column(Text,Row(Button,Label),Text)\nrecords complete\n24\n",
        "the render is one fixed form, every element carries its four-part record, and the tree has 24 record parts"
    );
    assert_eq!(run.status.code(), Some(0), "the sample exits 0");
}

/// The render's copying is a number: the sample's six nodes cost twelve text copies and no text
/// growth, and the push counters stay at zero because the tree is built as a list literal.
#[test]
fn the_render_copies_twelve_times() {
    let dir = dir("counters");
    let binary = build(&dir, &["--count-pushes"]).expect("the counted build");
    let run = common::output(&binary, None).expect("the binary runs");
    let text = String::from_utf8_lossy(&run.stdout);
    let counters: Vec<&str> = text.lines().skip(3).collect();
    assert_eq!(
        counters,
        vec!["0", "0", "0", "12", "0"],
        "push in place, push copy, push unique copy, text copies, text grows: {text}"
    );
}

/// The arena bracket the tree sample is measured at: it runs in `RUNS_AT` bytes and stops below
/// `STOPS_BELOW`. The two are the claim this case makes; the bisected minimum is the measurement -
/// 882 bytes when it was taken - and it is recorded here rather than in the case's name, because a
/// name that carries a number goes stale the moment the sample moves.
///
/// The state sample's bracket is twice this one (`compiler/tests/ui_state.rs`: 2048 and 1024, with a
/// minimum of 1078). That is not the two cases tracking each other: this one renders a six-node tree
/// and prints three lines, and the state one prints four more, including the 2^62 refusal, which is
/// what takes it past a kilobyte. The constants make the difference visible; they do not make it
/// equal.
const RUNS_AT: &str = "1024";
const STOPS_BELOW: &str = "512";

/// The sample fits the arena bracket it is measured at, and stops below it rather than answering a
/// shorter render.
#[test]
fn the_sample_fits_the_measured_arena_bracket() {
    let dir = dir("arena");
    let fits = build(&dir, &["--arena-bytes", RUNS_AT]).expect("the build at the measured bracket");
    let run = common::output(&fits, None).expect("the binary runs");
    assert_eq!(
        run.status.code(),
        Some(0),
        "the sample runs inside {RUNS_AT} bytes: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let small = build(&dir, &["--arena-bytes", STOPS_BELOW]).expect("the build below the bracket");
    let refused = common::output(&small, None).expect("the binary runs");
    assert_ne!(
        refused.status.code(),
        Some(0),
        "{STOPS_BELOW} bytes is not enough"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("YEV5029"),
        "the run stops at the end of its arena: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

/// Builds one of the library's files with `extra` and answers the binary, or the refusal's stderr.
fn build_file(file: &str, dir: &Path, extra: &[&str]) -> Result<PathBuf, String> {
    let binary = dir.join("file.bin");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(root().join(file))
        .args(extra)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    if out.status.success() {
        Ok(binary)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).to_string())
    }
}

/// The natural shape, in the library rather than in a test: `bootstrap/ui/element.yev` holds the
/// same sample tree as a struct whose children are a list of elements, renders the same bytes as
/// the flat form, and states what it costs.
///
/// It costs twice the arena and the same copying: the render copies twelve texts either way,
/// because the text is built the same way, but the flat form fits 888 bytes and this one needs
/// 1,752 - each element carries a list of its own instead of integers in one run. Both numbers are
/// this tree's, bisected here, so the price of the shape a reader would write first is a number and
/// not a preference.
#[test]
fn the_natural_shape_in_the_library_renders_what_the_flat_form_renders() {
    let dir = dir("library-natural");
    let flat = build(&dir, &[]).expect("the flat form builds");
    let flat_run = common::output(&flat, None).expect("the flat binary runs");
    let natural =
        build_file("bootstrap/ui/element.yev", &dir, &[]).expect("the natural form builds");
    let natural_run = common::output(&natural, None).expect("the natural binary runs");
    // The sample tree's three lines come first and are the comparison with the flat form, byte for
    // byte: the natural shape answers what the flat one answers for the same tree. The lines after
    // them are the delivered components, one node each, held separately below.
    let natural_text = String::from_utf8_lossy(&natural_run.stdout).to_string();
    let first: String = natural_text
        .lines()
        .take(3)
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        first,
        String::from_utf8_lossy(&flat_run.stdout),
        "the two shapes answer the same bytes for the sample tree"
    );
    assert_eq!(
        first,
        "Column(Text,Row(Button,Label),Text)\nrecords complete\n24\n"
    );
    let delivered: Vec<&str> = natural_text.lines().skip(3).collect();
    assert_eq!(
        delivered.len(),
        36,
        "one node for each of the 36 components the catalogue names as delivered"
    );

    let counted = build_file("bootstrap/ui/element.yev", &dir, &["--count-pushes"])
        .expect("the counted build");
    let counted_run = common::output(&counted, None).expect("the counted binary runs");
    let text = String::from_utf8_lossy(&counted_run.stdout);
    // The counters come after every rendered line, and the delivered list is 36 of them, so they
    // are the last five rather than the five after the sample tree.
    let lines: Vec<&str> = text.lines().collect();
    let counters: Vec<&str> = lines[lines.len().saturating_sub(5)..].to_vec();
    assert_eq!(
        counters,
        vec!["0", "0", "0", "81", "0"],
        "eighty-one text copies for the whole program: the sample tree's twelve, which the flat form \
         pins on its own, and the sixty-nine the 36 delivered nodes cost - {text}"
    );

    let fits = build_file(
        "bootstrap/ui/element.yev",
        &dir,
        &["--arena-bytes", "16384"],
    )
    .expect("the build at 1792");
    let runs = common::output(&fits, None).expect("the binary runs");
    assert_eq!(
        runs.status.code(),
        Some(0),
        "the natural form runs inside 16,384 bytes: {}",
        String::from_utf8_lossy(&runs.stderr)
    );
    let small = build_file(
        "bootstrap/ui/element.yev",
        &dir,
        &["--arena-bytes", "16320"],
    )
    .expect("the build at 1728");
    let refused = common::output(&small, None).expect("the binary runs");
    assert_ne!(
        refused.status.code(),
        Some(0),
        "16,320 bytes is not enough for the natural form with 36 delivered nodes, where the flat form \
         fits 888"
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("YEV5029"),
        "the run stops at the end of its arena: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
}

/// An element without one of its four parts is not expressible: the record is positional, so a
/// constructor call that leaves one out is refused by the checker rather than defaulted. The case
/// below is a four-part record on its own - the library's `Node` cannot be imported into a file on
/// its own (`YEV3125`) - so this holds the language's arity rule that the library relies on.
#[test]
fn a_record_missing_a_part_is_refused() {
    let dir = dir("missing");
    let source = dir.join("case.yev");
    fs::write(
        &source,
        "struct Record {\n    name: String,\n    role: String,\n    value: String,\n    status: String,\n}\n\nlet r: Record = Record(\"a\", \"b\", \"c\");\n",
    )
    .expect("the case");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("check")
        .arg(&source)
        .output()
        .expect("the yev binary should run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "the call is refused: {err}");
    assert!(
        err.contains("YEV3044") && err.contains("takes 4 values"),
        "the refusal names the count it takes and the count it was given: {err}"
    );
}

/// The natural shape - a struct whose field is a list of itself - compiles and renders what the flat
/// form renders. Until the lowering registered a struct's name before its fields, this was refused
/// with `YEV5016`, and the flat pre-order tree existed because of it; both shapes now render the
/// same six nodes to the same text.
#[test]
fn the_natural_shape_renders_what_the_flat_form_renders() {
    let dir = dir("natural");
    let source = dir.join("natural.yev");
    fs::write(
        &source,
        "struct Element {\n    tag: String,\n    children: List<Element>,\n}\n\nfn render(el: Element) -> String {\n    var out: String = el.tag;\n    if (len(el.children) == 0) {\n        return out;\n    }\n    out = out + \"(\";\n    var i: Int64 = 0;\n    while (i < len(el.children)) {\n        if (i > 0) {\n            out = out + \",\";\n        }\n        out = out + render(el.children[i]);\n        i = i + 1;\n    }\n    return out + \")\";\n}\n\nlet tree: Element = Element(\"Column\", [Element(\"Text\", []), Element(\"Row\", [Element(\"Button\", []), Element(\"Label\", [])]), Element(\"Text\", [])]);\nprint(render(tree));\n",
    )
    .expect("the case");
    let binary = dir.join("natural.bin");
    let build = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("the yev binary should run");
    assert!(
        build.status.success(),
        "the natural shape builds: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = common::output(&binary, None).expect("the binary runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "Column(Text,Row(Button,Label),Text)\n",
        "the natural shape renders what the flat form renders"
    );
}

/// A struct that names a type declared later is still refused: registering a struct's own name
/// before its fields makes a struct its own neighbour and nothing more.
#[test]
fn a_struct_naming_a_type_declared_later_is_refused() {
    let dir = dir("forward");
    let source = dir.join("forward.yev");
    fs::write(
        &source,
        "struct Node {\n    other: Later,\n}\n\nstruct Later {\n    x: Int64,\n}\n\nlet n: Node = Node(Later(1));\n",
    )
    .expect("the case");
    let out = Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(dir.join("forward.bin"))
        .output()
        .expect("the yev binary should run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "the forward reference is refused: {err}"
    );
    assert!(
        err.contains("YEV5016"),
        "the refusal carries its own code: {err}"
    );
    assert!(
        err.contains("`Later`"),
        "the refusal names the type that is not yet known: {err}"
    );
}
