//! The public record and the build agree.
//!
//! `ROADMAP.md`'s phase-13 cell says what the tree carries of the phase, and a cell that names numbers
//! the tests no longer measure is the file saying something untrue about the tree - the same class of
//! defect as a test that names a boundary it cannot see. So the numbers this file's other tests pin are
//! required here as well, in the cell that claims them, and the sentences that were true of an earlier
//! tree are required to be gone.

use std::path::Path;

/// The phase-13 cell of `ROADMAP.md`: the row whose first column is 13.
fn phase_thirteen() -> String {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    text.lines()
        .find(|line| line.starts_with("| 13 |"))
        .expect("the roadmap has a phase-13 row")
        .to_string()
}

#[test]
fn the_phase_thirteen_cell_names_what_the_tree_measures() {
    let cell = phase_thirteen();
    for claim in [
        "509 of the corpus's 548 cases",
        "450 of the 548 cases",
        "1010 scopes",
        "838 bindings",
        "3517 uses",
        "339 items",
        "over all 450 cases the pass answers",
        "339 item lines",
        "838 binding lines",
        "all 450 of those cases",
        "the checker's target is written down after it",
        "269 of them over the 259",
        "143 lines over the 97 of the 289 cases",
        "a named follow-on item and not a gap in that form",
        "the 40 of the 259 refusals",
        "the checker in YEV is `bootstrap/checker/check.yev`",
        "seven of the twenty-two codes over the thirteen cases",
    ] {
        assert!(
            cell.contains(claim),
            "the phase-13 cell does not say `{claim}`, which is what the tree measures"
        );
    }
}

#[test]
fn the_phase_thirteen_cell_does_not_describe_an_earlier_tree() {
    let cell = phase_thirteen();
    for stale in [
        "365 of the corpus's 545",
        "230 of the 545",
        "`Expr::Cast`, `Expr::Fallback`",
        "a type that is not a plain name, a `where` clause, a contract or a generic function",
        "the first section of that form, the items a file declares",
        "answers the first section of that form",
        "450 file scopes",
        "278 of the 450 cases",
        "293 of the 450 cases",
        "296 of the 450 cases",
        "310 of the 450 cases",
        "318 of the 450 cases",
        "416 of the 450 cases",
        "428 of the 450 cases",
    ] {
        assert!(
            !cell.contains(stale),
            "the phase-13 cell still says `{stale}`, which stopped being true of the tree"
        );
    }
}

/// A document the phase's numbers are written in, by its path from the repository root.
fn document(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name))
        .unwrap_or_else(|_| panic!("{name} is there"))
}

#[test]
fn the_bootstrap_documents_count_the_same_corpus() {
    // Two documents say how many of the corpus Stage 0 lexes, and the corpus grew by three cases when
    // stated boundaries became watched ones. A count that did not move with it is the same defect as
    // the cell above.
    for name in ["docs/bootstrap/parser.md", "docs/bootstrap/tokens.md"] {
        assert!(
            document(name).contains("525 of the 548"),
            "{name} does not say `525 of the 548`, which is what Stage 0 lexes"
        );
        assert!(
            !document(name).contains("522 of the 545"),
            "{name} still says `522 of the 545`, which stopped being true when the corpus grew"
        );
    }
}

/// The roadmap's prose does not call a built part unbuilt.
///
/// The phase-13 cell and the paragraph under it are read by people deciding whether the phase is
/// done, and a paragraph that lists the parser in YEV as not built after the parser in YEV landed is
/// the same defect as a cell that names a number the tests no longer measure. The parser and the
/// checker are the two the tree has, so the paragraph names neither as missing.
#[test]
fn the_roadmap_does_not_call_a_built_part_unbuilt() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    for stale in [
        "the parser in YEV; the checker in YEV,",
        "only its first two steps are built",
    ] {
        assert!(
            !text.contains(stale),
            "the roadmap still says `{stale}`, which stopped being true of the tree"
        );
    }
    for claim in [
        "the checker in YEV answering the whole of",
        "three of its seven steps are built",
    ] {
        assert!(
            text.contains(claim),
            "the roadmap does not say `{claim}`, which is what the tree carries"
        );
    }
}
