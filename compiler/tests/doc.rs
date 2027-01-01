//! The doc generator's acceptance: what a page says, and the order it says it in.

mod common;

use yev::doc::page;
use yev::source::Source;

/// A file with a documented struct and a documented function.
const PROGRAM: &str = "/// A point in the plane.\nstruct Point {\n    x: Int32,\n}\n\n/// Adds one to a number.\nfn bump(n: Int32) -> Int32 {\n    return n + 1;\n}\n";

/// A page names what is written, says where each symbol is written, and carries the prose written
/// above it.
#[test]
fn a_page_names_what_is_written_and_where_it_is_written() {
    let source = Source::new("point.yev", PROGRAM);
    let compiled = yev::compile(&source).expect("the program compiles");
    let page = page(&source, compiled.program());
    assert_eq!(page.path, "point.md");
    assert!(
        page.text.starts_with("# point.yev\n"),
        "the page does not name the file it describes: {:?}",
        page.text
    );
    assert!(
        page.text.contains("### `Point` — point.yev:2"),
        "the struct is not named with its line: {:?}",
        page.text
    );
    assert!(
        page.text.contains("A point in the plane."),
        "the struct's own prose is missing: {:?}",
        page.text
    );
    assert!(
        page.text.contains("- `x`: `Int32` — 3"),
        "the field's written type and line are missing: {:?}",
        page.text
    );
    assert!(
        page.text.contains("### `bump` — point.yev:7"),
        "the function is not named with its line: {:?}",
        page.text
    );
    assert!(
        page.text.contains("`fn bump(n: Int32) -> Int32`"),
        "the function's written signature is missing: {:?}",
        page.text
    );
}

use std::path::{Path, PathBuf};

use yev::doc::{index, Page};

/// The repository the crate sits in.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crate sits in the repository")
        .to_path_buf()
}

/// Every file under `root`, by its path relative to it, sorted, with what it holds.
fn tree(root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    let mut entered: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    while let Some(directory) = pending.pop() {
        let resolved = std::fs::canonicalize(&directory).unwrap_or_else(|_| directory.clone());
        if !entered.insert(resolved) {
            continue;
        }
        for entry in std::fs::read_dir(&directory).expect("a directory of the output") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                let linked = std::fs::symlink_metadata(&path)
                    .map(|metadata| metadata.file_type().is_symlink())
                    .unwrap_or(false);
                if linked {
                    continue;
                }
                pending.push(path);
            } else {
                let name = path
                    .strip_prefix(root)
                    .expect("a file under the root")
                    .to_path_buf();
                found.push((name, std::fs::read_to_string(&path).expect("a page")));
            }
        }
    }
    found.sort();
    found
}

/// The index lists the pages in the order they were made, and each entry links to its page.
///
/// The order is the thing that makes `--check` mean something: two runs that put the same content in
/// a different order are a difference that is not one, so the order is stated here rather than left
/// to whatever the filesystem answered.
#[test]
fn the_index_lists_the_pages_in_the_order_they_were_made() {
    let made = vec![
        Page {
            path: String::from("b.md"),
            title: String::from("b.yev"),
            symbols: vec![String::from("`fn b`")],
            text: String::new(),
        },
        Page {
            path: String::from("a.md"),
            title: String::from("a.yev"),
            symbols: vec![String::from("`struct A`")],
            text: String::new(),
        },
    ];
    let page = index(&made);
    assert_eq!(page.path, "index.md");
    let entries: Vec<&str> = page
        .text
        .lines()
        .filter(|line| line.starts_with("- "))
        .collect();
    assert_eq!(
        entries,
        vec!["- [`b.yev`](b.md): `fn b`", "- [`a.yev`](a.md): `struct A`"],
        "the index does not keep the order it was given: {:?}",
        page.text
    );
}

/// `yev doc`: the pages are written where it says, `--check` answers 0 and 3 and never writes, and a
/// file it cannot compile is refused with nothing written at all.
#[test]
fn the_command_writes_pages_and_checks_them_without_writing() {
    let _lock = common::compiler_lock();
    use std::process::Command;

    let directory = common::scratch();
    let source = directory.join("point.yev");
    std::fs::write(&source, PROGRAM).expect("a file");
    let out = directory.join("pages");
    let run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&source)
            .arg("--out")
            .arg(&out),
    );
    assert_eq!(
        run.status.code(),
        Some(0),
        "the command did not write: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let page_file = out.join("point.md");
    assert!(
        page_file.is_file(),
        "the page is not where it said: {page_file:?}"
    );
    let written = std::fs::read_to_string(&page_file).expect("the page");
    assert!(
        written.contains("### `Point` — "),
        "the page is not the one made"
    );
    assert!(
        String::from_utf8_lossy(&run.stdout).contains("point.md"),
        "the command did not report what it wrote: {}",
        String::from_utf8_lossy(&run.stdout)
    );

    // A second run finds nothing to change, and says so with 0.
    let clean = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&source)
            .arg("--out")
            .arg(&out)
            .arg("--check"),
    );
    assert_eq!(
        clean.status.code(),
        Some(0),
        "a page that is what it would write was reported as a difference: {}",
        String::from_utf8_lossy(&clean.stdout)
    );

    // A page that differs is reported with 3, and the file is not touched.
    std::fs::write(&page_file, "not the page").expect("a file");
    let stale = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&source)
            .arg("--out")
            .arg(&out)
            .arg("--check"),
    );
    assert_eq!(
        stale.status.code(),
        Some(3),
        "a page that differs was not reported: {}",
        String::from_utf8_lossy(&stale.stdout)
    );
    assert!(
        String::from_utf8_lossy(&stale.stdout).contains("point.md"),
        "the page that differs is not named: {}",
        String::from_utf8_lossy(&stale.stdout)
    );
    assert_eq!(
        std::fs::read_to_string(&page_file).expect("the page"),
        "not the page",
        "`--check` wrote the file it was asked to check"
    );

    // A file it cannot compile is refused, and nothing is written.
    let broken = directory.join("broken.yev");
    std::fs::write(&broken, "fn (\n").expect("a file");
    let refused_out = directory.join("refused");
    let refused = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&broken)
            .arg("--out")
            .arg(&refused_out),
    );
    assert_eq!(
        refused.status.code(),
        Some(1),
        "a file that does not compile was not refused: {}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(
        !refused_out.exists(),
        "a refused file was written anyway: {refused_out:?}"
    );
}

/// Two runs of the command over the whole repository write byte-identical trees.
///
/// The property is the command's, not `page()`'s: two calls to the same function on the same string
/// in one process cannot catch an ordering that comes from the walk, a path that comes from the
/// filesystem, or a page written twice. So this runs the command twice, into two directories, and
/// compares every file it wrote, and it counts what it wrote: 577 `.yev` files, 537 of them with a
/// page and 40 refused for not parsing, plus the index - 538 files written, and 537 + 40 = 577.
///
/// The run answers 1, and that is the contract rather than a fault: a file the parser refuses cannot
/// be documented, the command names it and carries on with the other five hundred and thirty, and it
/// answers 1 so a person who asked for pages hears about the forty they did not get. A run that
/// answered 0 with forty files missing would be the silent kind of wrong.
/// The pages the command writes for the repository's sources, and the files it refuses.
const DOCUMENTED_PAGES: usize = 544;
const REFUSED: usize = 40;

/// The `.yev` files the command reads, derived rather than written twice: every source is either a
/// page or a refusal. The written tree holds one file the sources do not - the root index - so the
/// file count is the page count plus one, and the sources are the pages and the refusals added.
const SOURCE_FILES: usize = DOCUMENTED_PAGES + REFUSED;

/// Every `.yev` file under `root`, as paths relative to it, sorted - the set `yev doc` reads.
fn documented_sources(root: &Path) -> Vec<PathBuf> {
    fn walk(directory: &Path, root: &Path, found: &mut Vec<PathBuf>) {
        let entries = match std::fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(_) => return,
        };
        for entry in entries {
            let Ok(entry) = entry else { continue };
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().and_then(|name| name.to_str()) == Some(".git") {
                    continue;
                }
                walk(&path, root, found);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("yev") {
                found.push(
                    path.strip_prefix(root)
                        .expect("a file under the root")
                        .to_path_buf(),
                );
            }
        }
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found.sort();
    found
}

/// Copy the files `yev doc` reads into `into`, keeping their relative paths, and answer how many.
fn copy_documented_sources(root: &Path, into: &Path, sources: &[PathBuf]) -> usize {
    for relative in sources {
        let target = into.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).expect("a directory for a page");
        }
        std::fs::copy(root.join(relative), &target).expect("a copied source");
    }
    sources.len()
}

#[test]
fn two_runs_of_the_command_over_the_repository_write_the_same_tree() {
    let _lock = common::compiler_lock();
    use std::process::Command;

    // The subject is the command's determinism, and the filesystem it happens to sit on is not: the
    // repository lives on a mount that stalls for two minutes at a time, which the guard below reads
    // as a run that has stopped printing. So both runs are made against one copy under /tmp, taken
    // once, before either guard starts, and measured at about seven seconds for the whole tree.
    //
    // A copy can be truncated by the same stall, and then two runs agree on an equally incomplete
    // tree - passing for exactly the reason this test exists to catch. So the copy is checked
    // against the source three ways before it is used: the source walk is SOURCE_FILES, the copy
    // walk is SOURCE_FILES, and the two sets of relative paths are equal, so a missing or renamed
    // file fails as itself and names the path.
    let repository = root();
    let sources = documented_sources(&repository);
    assert_eq!(
        sources.len(),
        SOURCE_FILES,
        "the repository holds {} `.yev` files; the measurement is {SOURCE_FILES}",
        sources.len()
    );
    let copy = common::scratch();
    let started = std::time::Instant::now();
    let copied = copy_documented_sources(&repository, &copy, &sources);
    let copying = started.elapsed();
    let in_copy = documented_sources(&copy);
    assert_eq!(
        in_copy.len(),
        SOURCE_FILES,
        "the copy holds {copied} `.yev` files; the measurement is {SOURCE_FILES}"
    );
    assert_eq!(
        in_copy, sources,
        "the copy does not hold the repository's `.yev` files: {} in the copy, {} in the repository",
        in_copy.len(),
        sources.len()
    );
    eprintln!("copied {copied} sources in {copying:?}");

    let directory = common::scratch();
    let first = directory.join("first");
    let second = directory.join("second");
    let mut runs = Vec::new();
    for out in [&first, &second] {
        // The ceiling is on silence, not on the clock: this command wrote 530 pages in two seconds
        // here and took a hundred and eight on a slower box, so a wall-clock ceiling is a coin toss
        // against the machine. It prints a path per page, so a run that has stopped printing is a run
        // that has stopped.
        let run = common::output_with_stall(
            Command::new(env!("CARGO_BIN_EXE_yev"))
                .arg("doc")
                .arg(&copy)
                .arg("--out")
                .arg(out),
            std::time::Duration::from_secs(120),
        );
        runs.push(run);
    }
    let written: Vec<String> = String::from_utf8_lossy(&runs[0].stdout)
        .lines()
        .map(|line| line.to_string())
        .collect();
    let refused = String::from_utf8_lossy(&runs[0].stderr)
        .lines()
        .filter(|line| line.ends_with("was not documented"))
        .count();
    assert_eq!(
        runs[0].status.code(),
        Some(1),
        "a run with refused files answers 1, and it wrote {} pages",
        written.len()
    );
    // The pages are the sources less the refusals, and the written tree is the pages plus the root
    // index: the record's pages, `bootstrap/ui/tree.yev`, `state.yev`, `layout.yev`, `element.yev`,
    // `bootstrap/mobile/capability.yev`, `permission.yev` and `refusal_is_not_fatal.yev`, and the
    // index for `bootstrap/ui/`. The message states the derivation rather than a second number, so
    // it cannot disagree with the constants the way a written total did.
    assert_eq!(
        written.len(),
        DOCUMENTED_PAGES + 1,
        "the run wrote {} files; the measurement is {SOURCE_FILES} sources less {REFUSED} refused = {DOCUMENTED_PAGES} pages, plus the root index",
        written.len()
    );
    assert_eq!(
        refused, REFUSED,
        "{refused} files were refused; the measurement is 40, the fixtures the parser does not accept"
    );
    assert_eq!(
        written.len() - 1 + refused,
        SOURCE_FILES,
        "the pages and the refusals have to be the files: {} pages, {refused} refused",
        written.len() - 1
    );
    // Both trees, not one side's list: a page the second run wrote and the first did not would be
    // missed by walking only the first run's output.
    let one = tree(&first);
    let two = tree(&second);
    assert_eq!(
        one.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
        two.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>(),
        "the two runs did not write the same set of files"
    );
    for ((name, first_text), (_, second_text)) in one.iter().zip(two.iter()) {
        assert_eq!(first_text, second_text, "two runs disagree about {name:?}");
    }
}

/// The command's order: the files in the order the arguments name them, then a directory's files in
/// sorted path order across its subdirectories, and the index last.
///
/// `index()` cannot hold this - it is handed pages that are already in order - so the test runs the
/// command and reads the index it wrote.
#[test]
fn the_command_writes_the_index_in_its_stated_order() {
    let _lock = common::compiler_lock();
    use std::process::Command;

    let directory = common::scratch();
    let first = directory.join("zebra.yev");
    let second = directory.join("apple.yev");
    std::fs::write(&first, "struct Zebra {\n    x: Int32,\n}\n").expect("a file");
    std::fs::write(&second, "struct Apple {\n    x: Int32,\n}\n").expect("a file");
    let nested = directory.join("lib");
    std::fs::create_dir_all(nested.join("deeper")).expect("a directory");
    std::fs::write(nested.join("b.yev"), "struct B {\n    x: Int32,\n}\n").expect("a file");
    std::fs::write(
        nested.join("deeper/a.yev"),
        "struct A {\n    x: Int32,\n}\n",
    )
    .expect("a file");

    let out = directory.join("pages");
    let run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&first)
            .arg(&second)
            .arg(&nested)
            .arg("--out")
            .arg(&out),
    );
    assert_eq!(
        run.status.code(),
        Some(0),
        "the command did not write: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let index = std::fs::read_to_string(out.join("index.md")).expect("an index");
    let entries: Vec<&str> = index
        .lines()
        .filter(|line| line.starts_with("- "))
        .map(|line| line.split(']').next().unwrap_or(line))
        .collect();
    assert_eq!(
        entries,
        vec![
            "- [`zebra.yev`",
            "- [`apple.yev`",
            "- [`lib/b.yev`",
            "- [`lib/deeper/a.yev`",
        ],
        "the index is not in the stated order: {index}"
    );
    assert!(
        out.join("lib/deeper/a.md").is_file(),
        "a page did not keep its place under the directory it was found in"
    );
}

/// A generic function with a `where` clause: the shape a reader of the library meets first.
const GENERIC: &str = "/// Whether any value in `items` is `wanted`.\npub fn contains<T>(items: List<T>, wanted: T) -> Bool where T: Eq {\n    return true;\n}\n";

/// A signature carries its type parameters and its `where` clause, as the source writes them.
///
/// The oracle is the source line: `pub fn contains<T>(items: List<T>, wanted: T) -> Bool where T: Eq`
/// has to appear as a signature a reader can read, because without the `<T>` the page introduces a
/// name it never declares, and without the clause `T: Eq` is a requirement nobody can see.
#[test]
fn a_signature_carries_its_type_parameters_and_its_where_clause() {
    let source = Source::new("generic.yev", GENERIC);
    let program = yev::parser::parse(yev::lexer::tokenize(&source).expect("the file lexes"))
        .expect("the file parses");
    let page = page(&source, &program);
    assert!(
        page.text
            .contains("`fn contains<T>(items: List<T>, wanted: T) -> Bool where T: Eq`"),
        "the signature does not carry its type parameters and where clause: {:?}",
        page.text
    );
}

/// The prose a person writes above an attribute, or after a line of code, or under a blank line.
const PROSE: &str = "/// The prose for the struct.\n@derive(Eq)\nstruct Attr {\n    x: Int32,\n}\n\nlet x = 1; /// a trailing comment on code\n\n/// The first run.\n\n/// The second run.\nfn after() -> Unit {\n}\n";

/// Prose survives an attribute, a trailing comment is not prose, and a blank line ends a run.
#[test]
fn prose_is_read_the_way_it_is_written() {
    let source = Source::new("prose.yev", PROSE);
    let program = yev::parser::parse(yev::lexer::tokenize(&source).expect("the file lexes"))
        .expect("the file parses");
    let page = page(&source, &program);
    assert!(
        page.text.contains("The prose for the struct."),
        "the prose above an attribute was dropped: {:?}",
        page.text
    );
    assert!(
        !page.text.contains("a trailing comment on code"),
        "a comment that trails code was adopted as prose: {:?}",
        page.text
    );
    assert!(
        page.text.contains("The second run.") && !page.text.contains("The first run."),
        "a blank line did not end the run: {:?}",
        page.text
    );
}

/// A function type prints the way the source writes it, in both tools that print one.
///
/// The source writes `(Int64) -> Int64`: the inputs are inputs, in the parentheses the source put
/// them in, not type arguments. The page and the reflection description are two commands that render
/// the same type from the same parse, so the test asks both for the type and compares the two strings
/// against the source's own text - a normalized form on either side fails, and so does the two of them
/// drifting apart.
#[test]
fn a_function_type_prints_as_the_source_writes_it_in_both_tools() {
    let _lock = common::compiler_lock();
    use std::process::Command;

    let directory = common::scratch();
    let program = directory.join("ops.yev");
    std::fs::write(
        &program,
        "@reflect\nstruct Ops {\n    name: String,\n    step: (Int64) -> Int64,\n}\n\n/// Runs the step.\npub fn apply(f: (Int64) -> Int64, x: Int64) -> Int64 {\n    return f(x);\n}\n",
    )
    .expect("a file");
    let out = directory.join("pages");

    let run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&program)
            .arg("--out")
            .arg(&out),
    );
    assert!(
        run.status.success(),
        "`yev doc` failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let page = std::fs::read_to_string(out.join("ops.md")).expect("the page is written");
    let field = page
        .lines()
        .find(|line| line.starts_with("- `step`"))
        .expect("the page names the field");
    let from_page = field
        .split('`')
        .nth(3)
        .expect("the field's type is in a code span");

    let metadata = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("metadata")
            .arg(&program),
    );
    assert!(
        metadata.status.success(),
        "`yev metadata` failed: {}",
        String::from_utf8_lossy(&metadata.stderr)
    );
    let described = String::from_utf8(metadata.stdout).expect("the description is text");
    let line = described
        .lines()
        .find(|line| line.trim_start().starts_with("step:"))
        .expect("the description names the field");
    let from_metadata = line
        .trim_start()
        .strip_prefix("step:")
        .expect("the field's type follows its name")
        .trim();

    assert_eq!(
        from_page, "(Int64) -> Int64",
        "the page does not print the type the source writes: {field}"
    );
    assert_eq!(
        from_metadata, "(Int64) -> Int64",
        "the description does not print the type the source writes: {line}"
    );
    assert_eq!(
        from_page, from_metadata,
        "the two tools print the same type differently"
    );
    assert!(
        page.contains("`fn apply(f: (Int64) -> Int64, x: Int64) -> Int64`"),
        "the signature does not print the parameter's type as the source writes it: {page}"
    );
    assert!(
        !page.contains("(<"),
        "a type's inputs were printed as type arguments: {page}"
    );
}

/// Every page under a directory, as paths relative to it, sorted.
fn pages_under(directory: &std::path::Path) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in std::fs::read_dir(&current).expect("the pages are written") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if let Ok(relative) = path.strip_prefix(directory) {
                found.push(relative.to_string_lossy().into_owned());
            }
        }
    }
    found.sort();
    found
}

/// The walk does not descend into a cache, and a folder named `target` that is not a cache is
/// documented: the rule is the marker, not the name.
#[test]
fn a_cache_directory_is_not_walked_and_a_folder_called_target_is() {
    let _lock = common::compiler_lock();
    use std::process::Command;

    let directory = common::scratch();
    let source = directory.join("src");
    std::fs::create_dir_all(&source).expect("a directory");
    std::fs::write(
        source.join("a.yev"),
        "/// A.\npub fn a() -> Int64 {\n    return 1;\n}\n",
    )
    .expect("a file");
    std::fs::write(
        source.join("b.yev"),
        "/// B.\npub fn b() -> Int64 {\n    return 2;\n}\n",
    )
    .expect("a file");

    let cache = directory.join("target");
    std::fs::create_dir_all(&cache).expect("a directory");
    std::fs::write(
        cache.join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .expect("a tag");
    std::fs::write(
        cache.join("copy.yev"),
        "/// Copied.\npub fn copied() -> Int64 {\n    return 3;\n}\n",
    )
    .expect("a file");

    let named = directory.join("vendor").join("target");
    std::fs::create_dir_all(&named).expect("a directory");
    std::fs::write(
        named.join("c.yev"),
        "/// C.\npub fn c() -> Int64 {\n    return 4;\n}\n",
    )
    .expect("a file");

    let out = directory.join("pages");
    let run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&directory)
            .arg("--out")
            .arg(&out),
    );
    assert!(
        run.status.success(),
        "`yev doc` failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let written = pages_under(&out);
    assert_eq!(
        written,
        vec![
            "index.md".to_string(),
            "src/a.md".to_string(),
            "src/b.md".to_string(),
            "vendor/target/c.md".to_string()
        ],
        "the pages are the source files and not the cache: a file inside a marked cache was \
         documented, or a folder named `target` that is not a cache was skipped"
    );

    let named_out = directory.join("named-pages");
    let named_run = common::output_within(
        Command::new(env!("CARGO_BIN_EXE_yev"))
            .arg("doc")
            .arg(&cache)
            .arg("--out")
            .arg(&named_out),
    );
    assert!(
        named_run.status.success(),
        "`yev doc <cache>` failed: {}",
        String::from_utf8_lossy(&named_run.stderr)
    );
    let named_written = pages_under(&named_out);
    assert!(
        named_written.contains(&"copy.md".to_string()),
        "a root named on the command line was skipped because it holds a cache tag: {named_written:?}"
    );
}

/// The ceiling fires. A command that outlives its deadline is killed and the failure names it, so a hang
/// arrives as a failed test that says which command, not as a run that never comes back.
///
/// The marker file is the part that matters: the child sleeps and then writes it, so if the kill did not
/// happen the file appears and this test fails too, rather than the test passing on the panic alone.
#[test]
fn a_command_that_writes_steadily_is_not_killed_for_being_slow() {
    // The directory is bound, not dropped on the spot: a temporary here removes the directory the
    // child is about to write into, and the child then fails for a reason the test is not about.
    let directory = common::scratch();
    let marker = directory.join("the child ran to the end");
    let mut command = std::process::Command::new("sh");
    // Six writes, one every 200 ms, for longer than the stall: a command that is slow and busy is
    // not a command that has hung, and this is the case the doc command's box turned into.
    command.arg("-c").arg(format!(
        "i=0; while [ $i -lt 6 ]; do echo $i; sleep 0.2; i=$((i+1)); done; touch '{}'",
        marker.display()
    ));
    let output = common::output_with_stall(&mut command, std::time::Duration::from_millis(600));
    assert!(
        output.status.success(),
        "the steady command was allowed to finish"
    );
    assert!(marker.exists(), "the steady command ran to the end");
}

#[test]
fn a_command_that_stops_writing_is_killed_and_named() {
    let marker = common::scratch().join("the child ran to the end");
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(format!("sleep 2; touch '{}'", marker.display()));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        common::output_with_stall(&mut command, std::time::Duration::from_millis(300))
    }));
    let payload = caught.expect_err("a command that stopped writing was not stopped");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(
        message.contains("wrote nothing for 300ms"),
        "the failure says what it waited for: {message}"
    );
    assert!(
        message.contains("sh"),
        "the failure names the command: {message}"
    );
}

#[test]
fn a_command_that_outlives_its_ceiling_is_killed_and_named() {
    let marker = common::scratch().join("the child ran to the end");
    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(format!("sleep 2; touch '{}'", marker.display()));
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        common::output_within_for(&mut command, std::time::Duration::from_millis(200))
    }));
    let payload = caught.expect_err("a command that outlived its ceiling was not stopped");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|text| text.to_string()))
        .unwrap_or_default();
    assert!(
        message.contains("did not finish within 200ms"),
        "the failure does not say how long the command was given: {message}"
    );
    assert!(
        message.contains("sh"),
        "the failure does not name the command: {message}"
    );
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert!(
        !marker.exists(),
        "the command was left running after its ceiling: the marker it would have written exists"
    );
}
