//! A project: its manifest, and the names its modules answer to (part 05 §5.6).
//!
//! A project is a directory with a `yev.toml` in it. The bootstrap reads exactly two
//! keys and refuses every other one, because a key this compiler does not use is a
//! promise nobody keeps. A module is one file, named by its path under the source root
//! with the separators written as dots.

use std::path::{Path, PathBuf};

use crate::diagnostic::{Diagnostic, Phase};
use crate::source::Source;
use crate::span::Span;

/// What a `yev.toml` says, as far as this compiler reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The package's name.
    pub name: String,
    /// The source file the build starts from, as the manifest writes it.
    pub entry: String,
}

/// Read the manifest in a directory.
pub fn read_manifest(directory: &Path) -> Result<Manifest, Diagnostic> {
    let path = directory.join("yev.toml");
    let text = std::fs::read_to_string(&path).map_err(|error| {
        Diagnostic::new(
            Phase::Parse,
            "YEV2016",
            format!(
                "cannot read `{}`: {error}; a project is a directory with a `yev.toml` in it",
                path.display()
            ),
            Span::new(0, 0),
        )
    })?;
    let source = Source::new(path.display().to_string(), text);
    parse_manifest(&source)
}

/// Read a manifest's text.
pub fn parse_manifest(source: &Source) -> Result<Manifest, Diagnostic> {
    let mut name: Option<(String, Span)> = None;
    let mut entry: Option<(String, Span)> = None;
    let mut offset = 0usize;
    for line in source.text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2017",
                "a line of `yev.toml` is `key = \"value\"`".to_string(),
                Span::new(start, start + line.trim_end().len()),
            ));
        };
        let key = key.trim();
        let value = value.trim();
        let quoted = value.starts_with('"') && value.ends_with('"') && value.len() >= 2;
        if !quoted {
            return Err(Diagnostic::new(
                Phase::Parse,
                "YEV2019",
                format!("`{key}` takes a value in double quotes, as in `{key} = \"...\"`"),
                Span::new(start, start + line.trim_end().len()),
            ));
        }
        let value = value[1..value.len() - 1].to_string();
        let span = Span::new(start, start + line.trim_end().len());
        match key {
            "name" => name = Some((value, span)),
            "entry" => entry = Some((value, span)),
            other => {
                return Err(Diagnostic::new(
                    Phase::Parse,
                    "YEV2015",
                    format!(
                        "`{other}` is not a key this compiler reads: `yev.toml` declares `name` and `entry`, and a key it does not use is a promise nobody keeps"
                    ),
                    span,
                ))
            }
        }
    }
    let Some((name, name_span)) = name else {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2018",
            "`yev.toml` declares no `name`".to_string(),
            Span::new(0, 0),
        ));
    };
    let Some((entry, _)) = entry else {
        return Err(Diagnostic::new(
            Phase::Parse,
            "YEV2020",
            "`yev.toml` declares no `entry`, so the build does not know where to start".to_string(),
            name_span,
        ));
    };
    Ok(Manifest { name, entry })
}

/// The name a module answers to: its path under the source root, with dots between the
/// directories and the extension dropped.
pub fn module_name(root: &Path, file: &Path) -> Option<String> {
    let relative = file.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for part in relative.components() {
        parts.push(part.as_os_str().to_string_lossy().to_string());
    }
    let last = parts.pop()?;
    let last = last.strip_suffix(".yev")?;
    parts.push(last.to_string());
    Some(parts.join("."))
}

/// The file a module name answers to.
pub fn module_path(root: &Path, name: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in name.split('.') {
        path.push(part);
    }
    path.set_extension("yev");
    path
}
