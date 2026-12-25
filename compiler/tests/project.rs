//! The project manifest and the names a module answers to (part 05 §5.6).
//!
//! These live here rather than beside the code because the diagnostics test reads the
//! compiler's sources for the messages each code reports, and a test that names a code
//! beside an example string is not a message.

use std::path::Path;

use yev::project::{module_name, module_path, parse_manifest, Manifest};
use yev::Source;

fn manifest(text: &str) -> Result<Manifest, yev::Diagnostic> {
    parse_manifest(&Source::new("yev.toml", text))
}

#[test]
fn a_manifest_declares_a_name_and_an_entry() {
    let read = manifest("name = \"my-app\"\nentry = \"src/main.yev\"\n").expect("a manifest");
    assert_eq!(
        read,
        Manifest {
            name: "my-app".to_string(),
            entry: "src/main.yev".to_string(),
        }
    );
}

#[test]
fn a_manifest_ignores_comments_and_blank_lines() {
    let read = manifest("# a comment\n\nname = \"x\"\nentry = \"main.yev\"\n").expect("a manifest");
    assert_eq!(read.name, "x");
}

#[test]
fn a_key_this_compiler_does_not_read_is_refused() {
    let diagnostic =
        manifest("name = \"x\"\nentry = \"m.yev\"\nversion = \"0.1.0\"\n").expect_err("a refusal");
    assert_eq!(diagnostic.code, "YEV2015");
    assert!(diagnostic.message.contains("`version`"));
}

#[test]
fn a_missing_name_or_entry_is_refused() {
    assert_eq!(
        manifest("entry = \"m.yev\"\n").expect_err("a refusal").code,
        "YEV2018"
    );
    assert_eq!(
        manifest("name = \"x\"\n").expect_err("a refusal").code,
        "YEV2020"
    );
}

#[test]
fn a_value_that_is_not_quoted_is_refused() {
    assert_eq!(
        manifest("name = x\nentry = \"m.yev\"\n")
            .expect_err("a refusal")
            .code,
        "YEV2019"
    );
}

#[test]
fn a_module_is_named_by_its_path() {
    let root = Path::new("/p/src");
    assert_eq!(
        module_name(root, Path::new("/p/src/domain/User.yev")),
        Some("domain.User".to_string())
    );
    assert_eq!(
        module_name(root, Path::new("/p/src/main.yev")),
        Some("main".to_string())
    );
    assert_eq!(module_name(root, Path::new("/p/other/User.yev")), None);
    assert_eq!(
        module_path(root, "domain.User"),
        Path::new("/p/src/domain/User.yev").to_path_buf()
    );
}
