//! The merged component catalogue of part 19 §19.2, counted rather than claimed (YEV-UI-02): every
//! component the specification names is either delivered by the library or named as not delivered,
//! and a component named as delivered has the function that provides it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the compiler crate lives inside the repository")
        .to_path_buf()
}

/// The component names in §19.2's table, in the order the table writes them, one per name.
fn catalogue() -> Vec<String> {
    let spec = fs::read_to_string(root().join("docs/spec/19-user-interface.md"))
        .expect("the specification is readable");
    let start = spec.find("## 19.2").expect("§19.2 is in the part");
    let end = spec
        .find("**YEV-UI-02.**")
        .expect("the requirement follows the table");
    let mut names: Vec<String> = Vec::new();
    for line in spec[start..end].lines() {
        if !line.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        if cells.len() < 2 || cells[0].trim() == "Category" {
            continue;
        }
        for name in cells[1].split(',') {
            let name = name.trim().trim_matches('`');
            if !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric())
                && !names.iter().any(|known| known == name)
            {
                names.push(name.to_string());
            }
        }
    }
    names
}

/// The catalogue file: component, status, and the library function that provides it.
fn delivered() -> BTreeMap<String, (String, String)> {
    let text = fs::read_to_string(root().join("docs/bootstrap/ui-catalog.txt"))
        .expect("the catalogue file is readable");
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("helper ") {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(
            parts.len(),
            3,
            "a catalogue line is `<name> <status> <function>`: {line}"
        );
        assert!(
            parts[1] == "delivered" || parts[1] == "not-delivered",
            "the status is `delivered` or `not-delivered`: {line}"
        );
        let previous = out.insert(
            parts[0].to_string(),
            (parts[1].to_string(), parts[2].to_string()),
        );
        assert!(previous.is_none(), "`{}` is named twice", parts[0]);
    }
    out
}

/// The delivered components in the order the catalogue file writes them.
///
/// The map `delivered` is sorted by name, so it cannot say what order the file is in, and the order
/// is the whole of the assertion below: a row that names another row's function keeps every name in
/// the file and changes which node answers for which component.
fn delivered_in_order() -> Vec<String> {
    let text = fs::read_to_string(root().join("docs/bootstrap/ui-catalog.txt"))
        .expect("the catalogue file is readable");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("helper ") {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 3 && parts[1] == "delivered" {
            out.push(parts[0].to_string());
        }
    }
    out
}

/// The function each delivered component is provided by, in the order the file writes them.
fn delivered_functions_in_order() -> Vec<String> {
    let text = fs::read_to_string(root().join("docs/bootstrap/ui-catalog.txt"))
        .expect("the catalogue file is readable");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("helper ") {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 3 && parts[1] == "delivered" {
            out.push(parts[2].to_string());
        }
    }
    out
}

/// The helper lines of the catalogue: functions the library has that are not components.
fn helpers() -> Vec<String> {
    let text = fs::read_to_string(root().join("docs/bootstrap/ui-catalog.txt"))
        .expect("the catalogue file is readable");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("helper ") {
            out.push(name.trim().to_string());
        }
    }
    out
}

/// Every file in the library directory, in name order, as one text.
///
/// The guard walks the directory rather than one file. A second file that delivered a component the
/// catalogue calls not delivered was invisible to the version of this test that read `tree.yev`
/// alone, which is the same one-directional shape the catalogue test had before: the file was held
/// to the spec, and the directory was not held to the file.
fn library_text() -> String {
    let directory = root().join("bootstrap/ui");
    let mut files: Vec<PathBuf> = fs::read_dir(&directory)
        .expect("the library directory is there")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|other| other.to_str()) == Some("yev"))
        .collect();
    files.sort();
    let mut text = String::new();
    for path in files {
        text.push_str(&fs::read_to_string(&path).expect("the library file is readable"));
        text.push('\n');
    }
    text
}

/// Every function the library declares is named in the catalogue, as a delivered component's
/// function or as a helper. This is the direction the file was missing: without it, a component can
/// be named as not delivered while the library delivers it, and the catalogue still passes.
#[test]
fn every_function_in_the_library_is_in_the_catalogue() {
    let library = library_text();
    let mut named: Vec<String> = delivered()
        .values()
        .filter(|(status, _)| status == "delivered")
        .map(|(_, function)| function.clone())
        .collect();
    named.extend(helpers());
    let mut unnamed: Vec<String> = Vec::new();
    for line in library.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("fn ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !named.iter().any(|known| known == &name) {
            unnamed.push(name);
        }
    }
    assert!(
        unnamed.is_empty(),
        "the library declares functions the catalogue does not name, as a component or a helper: {unnamed:?}"
    );
}

/// Every component the specification names is in the file exactly once, and the file names nothing
/// the specification does not: a count of delivered components is worth nothing if the denominator
/// can drift.
#[test]
fn every_component_in_the_catalogue_is_answered() {
    let spec = catalogue();
    assert_eq!(
        spec.len(),
        79,
        "§19.2 names 79 distinct components: {spec:?}"
    );
    let file = delivered();
    let missing: Vec<&String> = spec
        .iter()
        .filter(|name| !file.contains_key(*name))
        .collect();
    assert!(
        missing.is_empty(),
        "the catalogue file leaves out {missing:?}"
    );
    let extra: Vec<&String> = file.keys().filter(|name| !spec.contains(*name)).collect();
    assert!(
        extra.is_empty(),
        "the catalogue file names what §19.2 does not: {extra:?}"
    );
}

/// A component named as delivered has the function that provides it, in the library, and a component
/// named as not delivered has none: the list cannot claim more than the file does.
#[test]
fn a_delivered_component_has_its_function() {
    let library = library_text();
    let mut delivered_count = 0;
    for (name, (status, function)) in delivered() {
        let marker = format!("fn {function}(");
        let present = library.contains(&marker);
        if status == "delivered" {
            assert!(
                present,
                "`{name}` is named as delivered, and `{marker}` is not in the library"
            );
            delivered_count += 1;
        } else {
            assert!(
                !present,
                "`{name}` is named as not delivered, and `{marker}` is in the library"
            );
        }
    }
    assert_eq!(
        delivered_count, 36,
        "36 of the 79 are delivered, and the count moves when the library does"
    );
}

/// Every delivered component is the node the render names at its own position.
///
/// This is the assertion the count cannot make, and the second version of it, because the first was
/// a floor: it asked whether each delivered row's function was named somewhere in the render, and a
/// swap of two rows' functions kept every name in it and passed. A swap preserves the set; it
/// changes which node answers for which component. So the comparison is by position - the render
/// prints one line per node of `delivered`, the list is written in the catalogue's order, and the
/// k-th line must begin with the k-th delivered component's own name. The names come from the file
/// rather than from a constant here, so a row that moves or changes is a failure rather than a
/// silent agreement with a copy of itself.
#[test]
fn every_delivered_component_is_the_node_the_render_names_at_its_own_position() {
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_yev"))
        .arg("run")
        .arg(root().join("bootstrap/ui/element.yev"))
        .output()
        .expect("the yev binary should run");
    assert!(
        run.status.success(),
        "the library runs: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let rendered = String::from_utf8_lossy(&run.stdout).to_string();
    // The sample tree's three lines come first, and the delivered list follows it.
    let lines: Vec<&str> = rendered.lines().skip(3).collect();
    let names = delivered_in_order();
    assert_eq!(
        lines.len(),
        names.len(),
        "the render prints one line per delivered component: {} lines for {} rows",
        lines.len(),
        names.len()
    );
    for (position, (line, name)) in lines.iter().zip(names.iter()).enumerate() {
        // A node with no children renders as its own name, and a node with children as `Name(...)`.
        let expected = format!("{name}(");
        assert!(
            *line == name.as_str() || line.starts_with(&expected),
            "line {} of the render is `{line}`, and the catalogue's delivered component {} is \
             `{name}`: a delivered row answers for its own node, not another's",
            position + 4,
            position + 1
        );
    }
    // The render alone cannot say which function built a node, so the list that produces it is read
    // as source: the k-th entry of `delivered` must call the function the catalogue names for the
    // k-th component, or that function's own helper - `stack_tag` is reached through `stack`, and
    // every container row is of that shape. A row that names another row's function fails here,
    // which is the swap the membership test could not see.
    let library = fs::read_to_string(root().join("bootstrap/ui/element.yev"))
        .expect("the library file is readable");
    let list_start = library
        .find("let delivered: List<Element> = [")
        .expect("the delivered list is in the library");
    let list_end = library[list_start..]
        .find("];")
        .expect("the delivered list ends")
        + list_start;
    let block = &library[list_start..list_end];
    let body = &block[block.find('[').expect("the list opens") + 1..];
    let entries: Vec<&str> = body
        .lines()
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    assert_eq!(
        entries.len(),
        names.len(),
        "one entry per delivered component"
    );
    let functions = delivered_functions_in_order();
    for (position, (entry, (name, function))) in entries
        .iter()
        .zip(names.iter().zip(functions.iter()))
        .enumerate()
    {
        let helper = function.strip_suffix("_tag").unwrap_or(function);
        assert!(
            entry.contains(&format!("{function}(")) || entry.contains(&format!("{helper}(")),
            "entry {} of `delivered` is `{entry}`, and the catalogue says `{name}` is provided by \
             `{function}`: a delivered row names the function that builds its own node",
            position + 1
        );
    }
}
