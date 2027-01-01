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
        "518 of the corpus's 557 programs",
        "459 of the 557 programs",
        "1030 scopes",
        "848 bindings",
        "3571 uses",
        "344 items",
        "over all 459 cases the pass answers",
        "344 item lines",
        "it read 838 for as long as the comparison covered 450 of them",
        "848 binding lines",
        "all 459 of those cases",
        "the checker's target is written down after it",
        "269 of them over the 259",
        "151 lines over the 102 of the 295 programs",
        "a named follow-on item and not a gap in that form",
        "no type line the form does not",
        "the 43 of the 259 refusals",
        "the checker in YEV is `bootstrap/checker/check.yev`",
        "sixteen of the twenty-two codes over the forty-three cases",
        "1030 scopes, 848 bindings and 3560 reads",
        "118 of the form's 151 lines",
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
            document(name).contains("529 of the 552"),
            "{name} does not say `529 of the 552`, which is what Stage 0 lexes"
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

/// The row of `ROADMAP.md` whose first column is this phase.
fn phase_row(number: u32) -> String {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    let opening = format!("| {number} |");
    text.lines()
        .find(|line| line.starts_with(&opening))
        .unwrap_or_else(|| panic!("the roadmap has a phase-{number} row"))
        .to_string()
}

/// The front page says where the build is, and no phase it has finished reads as unfinished.
///
/// `README.md`'s status block and the state column of `ROADMAP.md`'s table are the two sentences a
/// reader takes the state of the build from. They drifted apart from the tree once already - the
/// front page called the checker in YEV unbuilt after it answered five codes, and phase 14 was
/// marked in progress in a row whose own last sentence said nothing in it was unbuilt - so the
/// sentences that say where the build is are held here, and the ones that stopped being true are
/// required to be gone.
#[test]
fn the_front_page_says_where_the_build_is() {
    let readme = document("README.md");
    for claim in [
        "Phases 0 to 12 and phase 14 are done",
        "phase 13 is partly built",
        "the checker in YEV answers sixteen of the",
        "- phase 14, the debugger and the developer tools, is done",
    ] {
        assert!(
            readme.contains(claim),
            "README does not say `{claim}`, which is what the tree carries"
        );
    }
    for stale in [
        "phase 14 is in",
        "the debugger itself and the other tools",
        "the checker itself, the lowering, the fixed point",
        "the checker in YEV answers seven of the",
        "the lowering, the back end, the fixed point and the clean rebuild are not",
    ] {
        assert!(
            !readme.contains(stale),
            "README still says `{stale}`, which stopped being true of the tree"
        );
    }
    let fourteen = phase_row(14);
    assert!(
        fourteen.contains("| done, and this is what the tree carries of it:"),
        "the phase-14 row does not read done, and every part it names is built"
    );
    assert!(
        !fourteen.contains("| in progress,"),
        "the phase-14 row still reads in progress"
    );
}
