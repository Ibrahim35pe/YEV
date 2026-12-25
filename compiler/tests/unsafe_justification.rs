//! YEV-MEM-09: every `unsafe` block carries a written justification.
//!
//! A YEV program cannot reach unsafe code in this bootstrap: the language reserves the
//! word `unsafe` and has no construct that uses it, and there are no raw pointers to
//! reach through. The rule still has a subject — the compiler's own Rust — so this test
//! holds it there: every `unsafe` block or function in `compiler/src` must carry a
//! `// SAFETY:` line saying what it relies on, and a block that does not is a failure.

use std::fs;
use std::path::{Path, PathBuf};

/// Every Rust source file under `compiler/src`.
fn sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).expect("the directory is readable") {
            let path = entry.expect("a readable entry").path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    found.sort();
    found
}

/// Whether a line opens an `unsafe` construct, as opposed to naming the word.
fn opens_unsafe(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with("//") {
        return false;
    }
    ["unsafe {", "unsafe fn ", "unsafe impl", "unsafe extern"]
        .iter()
        .any(|form| line.contains(form))
}

#[test]
fn every_unsafe_construct_carries_a_justification() {
    let sources = sources();
    assert!(
        sources.len() > 10,
        "the scan found {} files, which is too few to be the compiler",
        sources.len()
    );
    let mut missing = Vec::new();
    let mut justified = 0usize;
    for path in &sources {
        let text = fs::read_to_string(path).expect("a source file is readable");
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !opens_unsafe(line) {
                continue;
            }
            // The justification is written above the block, at most three lines up so a
            // long comment cannot justify an unrelated block further down.
            let start = index.saturating_sub(3);
            let above = &lines[start..index];
            if above.iter().any(|line| line.contains("// SAFETY:")) {
                justified += 1;
            } else {
                missing.push(format!("{}:{}", path.display(), index + 1));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "these `unsafe` constructs have no `// SAFETY:` line above them: {missing:?}"
    );
    // The count is printed so a run says what it found rather than only what it did not.
    println!(
        "{justified} `unsafe` constructs carry a justification, in {} files",
        sources.len()
    );
}

#[test]
fn the_scan_recognises_what_it_must() {
    // A guard that cannot see an `unsafe` construct would pass on a repository full of
    // them, so the forms it looks for are checked here.
    assert!(opens_unsafe("    unsafe { std::ptr::read(pointer) };"));
    assert!(opens_unsafe("pub unsafe fn go() {}"));
    assert!(opens_unsafe("unsafe impl Send for Marker {}"));
    assert!(!opens_unsafe("    \"unsafe\","));
    assert!(!opens_unsafe("    // unsafe { not code }"));
}
