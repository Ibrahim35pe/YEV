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

/// The stage paragraph's case count is the corpus's, derived rather than quoted.
///
/// The paragraph says how many conformance cases reach a module and how many of those are compiled.
/// The two compiled numbers are pinned in `compiler/tests/aarch64_correspondence.rs`; the corpus's
/// size is the directory, so a case that is added or removed without the sentence moving fails here.
#[test]
fn the_stage_paragraph_counts_the_corpus_the_tree_holds() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let cases = std::fs::read_dir(&directory)
        .expect("the corpus is readable")
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            matches!(
                entry.path().extension().and_then(|value| value.to_str()),
                Some("yev" | "notutf8")
            )
        })
        .count();
    assert!(
        text.contains(&format!("of {cases} conformance cases")),
        "the stage paragraph does not say `of {cases} conformance cases`, which is what the corpus \
         holds"
    );
    assert!(
        text.contains("the arm's documented answer rather than"),
        "the stage paragraph does not say the arm's refusals are its documented answer, which is \
         what they are"
    );
}

#[test]
fn the_phase_thirteen_cell_names_what_the_tree_measures() {
    let cell = phase_thirteen();
    for claim in [
        "524 of the corpus's 563 programs",
        "465 of the 563 programs",
        "1036 scopes",
        "863 bindings",
        "3634 uses",
        "348 items",
        "over all 465 cases the pass answers",
        "348 item lines",
        "it read 838 for as long as the comparison covered 450 of them",
        "863 binding lines",
        "all 465 of those cases",
        "the checker's target is written down after it",
        "269 of them over the 259",
        "151 lines over the 102 of the 304 programs",
        "a named follow-on item and not a gap in that form",
        "no type line the form does not",
        "the 52 of the 220 refusals the checker decides",
        "the corpus's own ledger of refusals",
        "24 the lexer's, 16 the parser's, 220 the checker's and 68 a run's",
        "the checker in YEV is `bootstrap/checker/check.yev`",
        "the other 168 named as unclaimed",
        "so the 56 cases it names come from two sets",
        "this cell should quote that test rather than restate it",
        "sixteen of the twenty-two codes over the fifty-six cases",
        "1036 scopes, 863 bindings and 3634 reads",
        "118 of the form's 151 lines",
        // A guard that quotes sentences is a guard on wording: every number inside prose is
        // unguarded until something computes it. This list was green while the cell said 43
        // claimed and 181 unclaimed for five rows of checker work, because those numbers sat in
        // sentences nobody had quoted - so a number the cell restates is a number the checker's own
        // test should own and this cell should quote.
        // The sentences below were the places the guard did not reach, and each of them went stale
        // while the list above stayed green: the resolver's case count said 454 and the form's said
        // 452, the checker's accepted programs said 295 and 291, its table guard said 97, and two
        // read counts said 3544 and 3560. A cell that can be wrong in the sentences the list does
        // not quote is a guard with a hole in the shape of the thing it was built for, so every
        // number the cell states about this tree is now quoted here.
        "over all 465, the same number the form writes over the same 465 cases",
        "465 of those cases, 3634 reads",
        "151 lines over the 102 of the 304 programs",
        "over the 304 programs the compiler accepts",
        "over the 465 cases the resolver answers, 1036 scopes, 863 bindings and 3634 reads",
        "over all 102 cases that carry a table",
    ] {
        assert!(
            cell.contains(claim),
            "the phase-13 cell does not say `{claim}`, which is what the tree measures"
        );
    }
    // The two counts the cell's sentences are written around are derived from the tree rather than
    // quoted: the corpus is the directory, so a case that is added or removed without the cell
    // moving fails here without this list having to name the number it moved.
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/conformance/cases");
    let entries: Vec<std::path::PathBuf> = std::fs::read_dir(&corpus)
        .expect("the corpus is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    let is = |path: &std::path::Path, extension: &str| {
        path.extension().and_then(|value| value.to_str()) == Some(extension)
    };
    let programs = entries.iter().filter(|path| is(path, "yev")).count();
    assert!(
        cell.contains(&format!("of the corpus's {programs} programs")),
        "the phase-13 cell does not say `of the corpus's {programs} programs`, which is the number \
         of `.yev` files the corpus holds"
    );
    assert!(
        cell.contains(&format!(
            "covers all {} of the corpus's {programs} programs that Stage 0 answers",
            programs - 39
        )),
        "the phase-13 cell does not say `covers all {} of the corpus's {programs} programs that \
         Stage 0 answers`: the parser covers the programs Stage 0 does not refuse, and the cell \
         says 39 are refused",
        programs - 39
    );
    // What this guard cannot hold, named rather than left to look checked: the numbers that are the
    // record of an earlier measurement rather than a claim about this tree - `838 ... for as long as
    // the comparison covered 450 of them`, `2167 in 142`, `1935 in 123 programs`, `62 of 62` - the
    // section and row numbers, and the codes. A sentence like those is history, and a guard that
    // demanded it would make the record unable to say what it used to be.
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
        "three of its seven steps are built",
    ] {
        assert!(
            !text.contains(stale),
            "the roadmap still says `{stale}`, which stopped being true of the tree"
        );
    }
    for claim in [
        "the checker in YEV answering the whole of",
        "four of its seven steps have something built",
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
        "phase 15 is in progress with its acceptance",
        "no longer shells out to the host's `as` and then",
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

/// The row of `ROADMAP.md` whose first column is this number.
fn row(number: &str) -> String {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    let prefix = format!("| {number} |");
    text.lines()
        .find(|line| line.starts_with(&prefix))
        .unwrap_or_else(|| panic!("the roadmap has a row {number}"))
        .to_string()
}

/// How a count is written when it is written as a word, which is how this cell writes the small ones.
fn word(n: usize) -> String {
    const WORDS: [&str; 21] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
    ];
    WORDS
        .get(n)
        .map(|word| (*word).to_string())
        .unwrap_or_else(|| n.to_string())
}

/// How many lines a block holds: the ones between a line that opens it and its closing brace.
fn fields(path: &std::path::Path, opens: &str) -> usize {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|_| panic!("{} is there", path.display()));
    let mut inside = false;
    let mut count = 0;
    for line in text.lines() {
        if !inside {
            if line.starts_with(opens) {
                inside = true;
            }
            continue;
        }
        if line.trim() == "}" {
            break;
        }
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with("//") {
            count += 1;
        }
    }
    count
}

/// How many `#[test]` functions a file holds.
fn tests_in(path: &std::path::Path) -> usize {
    std::fs::read_to_string(path)
        .unwrap_or_else(|_| panic!("{} is there", path.display()))
        .lines()
        .filter(|line| line.trim() == "#[test]")
        .count()
}

/// The phase-17 row is the one describing work in flight, so its numbers are claims about this tree
/// and every one of them that can be counted is counted here rather than quoted.
///
/// This is a test of its own rather than more assertions inside the phase-13 test: that test exists
/// to hold that cell, and a test whose name says thirteen cannot hold seventeen without its name
/// becoming a lie.
#[test]
fn the_phase_seventeen_cell_names_what_the_tree_measures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let cell = row("17");
    let mobile = root.join("bootstrap/mobile");
    let files: Vec<std::path::PathBuf> = std::fs::read_dir(&mobile)
        .expect("the mobile directory is readable")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|value| value.to_str()) == Some("yev"))
        .collect();
    let lines: usize = files
        .iter()
        .map(|path| {
            std::fs::read_to_string(path)
                .expect("a mobile file is readable")
                .lines()
                .count()
        })
        .sum();
    let capabilities = fields(&mobile.join("capability.yev"), "struct Capabilities {");
    let states = fields(&mobile.join("permission.yev"), "enum Permission {");
    let mobile_tests: usize = [
        "adapter",
        "api",
        "capabilities",
        "data",
        "lifecycle",
        "permissions",
    ]
    .iter()
    .map(|name| tests_in(&root.join(format!("compiler/tests/mobile_{name}.rs"))))
    .sum();
    let aarch64_tests: usize = ["encoding", "print", "program"]
        .iter()
        .map(|name| tests_in(&root.join(format!("compiler/tests/aarch64_{name}.rs"))))
        .sum();
    for claim in [
        format!("{} capabilities", word(capabilities)),
        format!("{} states", word(states)),
        format!("{} cases", capabilities * states),
        format!("{} files", word(files.len())),
        format!("{lines} lines"),
        format!("{} tests over", word(mobile_tests)),
        format!("{aarch64_tests} tests over `compiler/tests/aarch64_"),
    ] {
        assert!(
            cell.contains(&claim),
            "the phase-17 cell does not say `{claim}`, which is what the tree measures"
        );
    }
    // The sentences this guard cannot hold, named so the row can be read knowing which parts are
    // checked: the eighteen interfaces of part 32 §32.7 and the paragraph of `docs/mobile/api.md`
    // that says none is implemented, the list of what is not built, and Q-07 and Q-26, which are
    // the specification's own questions and not numbers about this tree. They are prose, and a guard
    // that quoted them would pass on a day when the thing they describe had changed.
}

/// The named gap under the table describes the routine the tree has, not the one an earlier draft
/// of the paragraph imagined.
///
/// The first version of that section said the x86-64 back end grows a text "when the text's bytes
/// end where the arena's allocation ends" and named the check `end == yev_heap`. That check is the
/// list's in-place push, not the text's: a text carries a capacity word in front of its length, the
/// room is written by the join that reserves it, and the runtime never compares a text's end to the
/// heap. A gap that names the wrong mechanism is worse than no gap, because the next person builds
/// the wrong thing from it.
/// A count written the way the roadmap writes the thousands: with commas between groups of three.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The section that names the arm's text join says what the tree's join does: the two routines and
/// what chooses between them, the arena's three questions, the sizing rule that makes the first one
/// answerable, the two shapes that still copy, and the turn counts that measure where the difference
/// lands.
///
/// The counts are derived here rather than quoted, because a guard that quotes a number cannot be
/// wrong about the number: the heap's size and the eight bytes of a block's count word come from
/// `native_arm64`, the piece comes from the corpus case itself, and the two reservations are the
/// copying join's `round8(t * piece)` accumulated over the turns and the growing one's
/// `round8(t * piece)` for the last turn. The tests in `aarch64_program` pin the same numbers
/// against the machine.
#[test]
fn the_named_gap_describes_the_join_that_exists() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../ROADMAP.md"))
        .expect("the roadmap is there");
    let start = text
        .find("## The arm's text join, and the two cases it still copies")
        .expect("the roadmap names the arm's text join");
    let section = &text[start..];
    let section = &section[..section.find("\n## ").unwrap_or(section.len())];
    for claim in [
        "yev_text_concat",
        "yev_text_append",
        "yev_text_grow",
        "yev_text_join_room",
        "capacity at `-16`",
        "`in_place`",
        "`yev_heap_next`",
        "`lower_main`",
        "a_text_built_in_a_function_grows_until_the_heap_ends",
        "a_text_built_in_a_loop_stops_where_this_targets_heap_ends",
        "a_grown_text_leaves_the_arena_where_an_allocation_would_have",
    ] {
        assert!(
            section.contains(claim),
            "the section on the arm's text join does not say `{claim}`, which is what the tree does"
        );
    }
    assert!(
        !section.contains("the check `end == yev_heap`"),
        "the section still names the check `end == yev_heap` as the reference's, which is the \
         list's in-place push and not the text's growth"
    );
    // The join grows now, so a sentence that says it always allocates is a sentence about an earlier
    // tree. This is the failure the section was written to avoid, in the other direction.
    for stale in [
        "always allocates",
        "has neither half",
        "copies both of them into a fresh block",
    ] {
        assert!(
            !section.contains(stale),
            "the section on the arm's text join still says `{stale}`, which the growth made untrue"
        );
    }
    // The corpus case appends one literal inside its loop, and the piece is that literal. What this
    // assumes, named so that a red here is read before the case is changed: the case's loop body
    // holds exactly one line that appends a quoted literal, that literal is the piece, and the piece
    // divides the room between the first block's bytes and the end of the region. A case that
    // appends two literals, appends a value, or appends a piece that does not divide the room is not
    // a case this derivation holds - it is not a wrong number in the roadmap, and the fix is to
    // re-derive the boundary from the case's own shape rather than to adjust the number here.
    let case = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/conformance/cases/a_text_built_a_piece_at_a_time_in_a_loop.yev"),
    )
    .expect("the corpus case is there");
    let appends: Vec<&str> = case.lines().filter(|line| line.contains("+ \"")).collect();
    assert_eq!(
        appends.len(),
        1,
        "the case appends {} quoted literals, and this derivation assumes exactly one: {:?}",
        appends.len(),
        appends
    );
    let piece = appends[0]
        .split('"')
        .nth(1)
        .expect("the appended literal is quoted")
        .len();
    assert!(piece > 0, "the case appends an empty piece");
    let room = yev::native_arm64::HEAP_BYTES - 8;
    // The copying join reserves `round8(t * piece)` on every turn, so the region runs out when their
    // sum passes what is left; the growing join reserves it once per turn and never copies.
    let mut spent = 0;
    let mut copying = 0;
    while spent + ((copying + 1) * piece).div_ceil(8) * 8 <= room {
        copying += 1;
        spent += (copying * piece).div_ceil(8) * 8;
    }
    let growing = room / piece;
    assert_eq!(growing * piece, room, "the piece does not divide the room");
    assert!(
        section.contains(&format!("runs {} turns", thousands(growing))),
        "the section does not say that a two-byte piece grows to {} turns, which is what the heap \
         and the reservation give",
        thousands(growing)
    );
    // The copying shape's boundary is measured by the test and not derived here: the sum this
    // models - one reservation of `round8(t * piece)` per turn - comes out three turns above what
    // the machine does, so the model is missing something in the emitted loop and a guard built on
    // it would be a second copy of an answer nobody has checked. The number is pinned by
    // `a_text_built_in_a_loop_stops_where_this_targets_heap_ends`, which runs it.
    let _ = copying;
    assert!(
        section.contains(&format!("one-byte piece at {}", thousands(room))),
        "the section does not say that a one-byte piece stops at {} turns",
        thousands(room)
    );
}
