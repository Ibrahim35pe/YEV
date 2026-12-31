//! The readiness report (part 25 §25.1, YEV-PLAT-10).
//!
//! A release must not be described as ready until a readiness report for its platform exists and
//! passes. This module writes that report for the eight platforms the matrix names, and the only
//! line it can verify is the one it can build and run on this machine: a platform whose binary
//! this tree did not build and run here is not ready, whatever the packaging needs may be.

use std::path::Path;

use crate::diagnostic::{Diagnostic, Phase};
use crate::span::Span;

/// One line of a readiness report: what was checked, and whether it passed.
pub struct Line {
    /// The requirement the line answers, or `None` for a line this tree's own verification
    /// supplies rather than a numbered clause.
    pub requirement: Option<&'static str>,
    /// What was checked, in words.
    pub check: String,
    /// Whether the check passed on this machine.
    pub passed: bool,
}

/// A platform in the matrix, with the requirement its packaging needs and what this machine is
/// missing for it.
pub struct Platform {
    pub name: &'static str,
    /// The numbered clause that governs the platform's outputs.
    pub requirement: &'static str,
    /// What the packaging needs that this tree cannot supply here, in words.
    pub missing: &'static str,
}

/// The eight platforms of part 25 §25.1, in the order the matrix names them.
pub const PLATFORMS: &[Platform] = &[
    Platform {
        name: "android",
        requirement: "YEV-PLAT-01",
        missing: "the Android SDK and NDK, a system bridge, a signing key, and a device to test on",
    },
    Platform {
        name: "ios",
        requirement: "YEV-PLAT-03",
        missing: "Xcode, the Apple SDK, a signing identity, and provisioning",
    },
    Platform {
        name: "windows",
        requirement: "YEV-PLAT-05",
        missing: "a back end for the target and a code-signing identity for distribution",
    },
    Platform {
        name: "macos",
        requirement: "YEV-PLAT-03",
        missing: "the Apple toolchain and SDK, a signing identity, and notarisation",
    },
    Platform {
        name: "linux",
        requirement: "YEV-PLAT-05",
        missing: "",
    },
    Platform {
        name: "web",
        requirement: "YEV-PLAT-07",
        missing: "a WebAssembly back end and a browser to run the output in",
    },
    Platform {
        name: "server",
        requirement: "YEV-PLAT-07",
        missing: "a deployment target to run the service on, with its observability",
    },
    Platform {
        name: "embedded",
        requirement: "YEV-PLAT-05",
        missing: "a device SDK and a device to test on",
    },
];

/// The platform named `name`, or `None` when it is not one of the eight.
pub fn platform(name: &str) -> Option<&'static Platform> {
    PLATFORMS.iter().find(|platform| platform.name == name)
}

/// The names of the eight platforms, for a refusal that has to name them.
pub fn platform_names() -> Vec<&'static str> {
    PLATFORMS.iter().map(|platform| platform.name).collect()
}

/// The tree a report is about, measured in the directory it is produced in: a report cannot name
/// its own tree, because writing the name would change it, so the tree is read rather than taken
/// from whoever asked.
pub struct Measured {
    /// The commit `HEAD` points at.
    pub commit: String,
    /// The tree that commit carries.
    pub hash: String,
    /// How many paths the working tree has changed, which is how many ways the report is about
    /// something other than the commit it names.
    pub dirty: usize,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| format!("git did not run: {error}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The commit, the tree and the number of changed paths, read from `dir`.
pub fn measure(dir: &Path) -> Result<Measured, String> {
    let commit = git(dir, &["rev-parse", "HEAD"])?;
    let hash = git(dir, &["rev-parse", "HEAD^{tree}"])?;
    let status = git(dir, &["status", "--porcelain"])?;
    let dirty = status
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();
    Ok(Measured {
        commit,
        hash,
        dirty,
    })
}

/// The report for `name`, checked against this machine and against the tree it was produced in.
/// `asked` is the commit the caller says the report is about; when it names one and the tree
/// measured in `dir` is a different commit, the report is refused rather than printed, because a
/// report that measured one tree while claiming another is the defect this line exists to stop.
pub fn report(
    name: &str,
    asked: Option<&str>,
    dir: &Path,
    probe: &dyn Fn() -> Result<String, String>,
) -> Result<(Measured, Vec<Line>), Diagnostic> {
    let measured = measure(dir).map_err(|why| refusal_unmeasured(&why))?;
    if let Some(asked) = asked {
        if !asked.is_empty() && asked != measured.commit {
            return Err(refusal_tree_mismatch(asked, &measured));
        }
    }
    let mut lines = Vec::new();
    lines.push(Line {
        requirement: None,
        check: format!(
            "the tree measured here is `{}` (tree `{}`)",
            measured.commit, measured.hash
        ),
        passed: true,
    });
    if measured.dirty > 0 {
        lines.push(Line {
            requirement: None,
            check: format!(
                "the working tree has {} changed path(s), so this report is about more than the commit it names",
                measured.dirty
            ),
            passed: false,
        });
    }
    let Some(platform) = platform(name) else {
        lines.push(Line {
            requirement: None,
            check: format!(
                "`{name}` is not one of the eight platforms: {}",
                platform_names().join(", ")
            ),
            passed: false,
        });
        return Ok((measured, lines));
    };
    if platform.missing.is_empty() {
        // The one platform this machine can answer for: the program is built and run here.
        match probe() {
            Ok(what) => lines.push(Line {
                requirement: Some(platform.requirement),
                check: what,
                passed: true,
            }),
            Err(why) => lines.push(Line {
                requirement: Some(platform.requirement),
                check: why,
                passed: false,
            }),
        }
    } else {
        lines.push(Line {
            requirement: Some(platform.requirement),
            check: format!(
                "{} needs what this machine does not have: {}",
                platform.name, platform.missing
            ),
            passed: false,
        });
    }
    Ok((measured, lines))
}

/// The report as text, with its first line saying whether the platform is ready.
pub fn text(name: &str, commit: &str, lines: &[Line]) -> String {
    let ready = lines.iter().all(|line| line.passed);
    let mut out = format!(
        "readiness: {name} on {commit}\nready: {}\n",
        if ready { "yes" } else { "no" }
    );
    for line in lines {
        let requirement = match line.requirement {
            Some(requirement) => format!("{requirement} "),
            None => String::new(),
        };
        out.push_str(&format!(
            "  {}: {requirement}{}\n",
            if line.passed {
                "verified"
            } else {
                "unverified"
            },
            line.check
        ));
    }
    out
}

/// A release is not described as ready without a passing report (YEV-PLAT-10).
pub fn refusal_without_report() -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        "YEV6029",
        "a release is not described as ready without a passing readiness report: name a platform with `--readiness <platform>` and the tree it is about with `--tree <commit>`",
        Span { start: 0, end: 0 },
    )
}

/// The tree asked for is not the tree the report measured (YEV-PLAT-10): a report about one tree
/// that claims another is worth nothing, so this is refused before anything is printed.
pub fn refusal_tree_mismatch(asked: &str, measured: &Measured) -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        "YEV6031",
        format!(
            "the readiness report asked for tree `{asked}`, and this report was measured in `{}` (tree `{}`): a report is about the tree it measured",
            measured.commit, measured.hash
        ),
        Span { start: 0, end: 0 },
    )
}

/// The tree could not be read at all (YEV-PLAT-10): a report with no tree is a report about
/// nothing.
pub fn refusal_unmeasured(why: &str) -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        "YEV6032",
        format!(
            "the readiness report cannot name the tree it is about, because the tree could not be read here: {why}"
        ),
        Span { start: 0, end: 0 },
    )
}

/// A report that does not pass names the line that failed (YEV-PLAT-10).
pub fn refusal_not_ready(name: &str, line: &Line) -> Diagnostic {
    Diagnostic::new(
        Phase::Lower,
        "YEV6030",
        format!(
            "the readiness report for `{name}` does not pass: {}{}",
            line.requirement
                .map(|requirement| format!("{requirement} "))
                .unwrap_or_default(),
            line.check
        ),
        Span { start: 0, end: 0 },
    )
}

/// A small program built and run on this machine, for the platform whose binary this tree can
/// produce. `yev` is the compiler binary to run: the report verifies the compiler it ships with,
/// not a claim about it.
pub fn probe_linux(yev: &Path) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("yev-readiness-{}", std::process::id()));
    let outcome = probe_linux_in(yev, &dir);
    // The directory is the probe's own and goes with it. Left behind, every `yev release --readiness`
    // left a directory and a built binary in the temporary directory of the machine it measured, which
    // is a report about a tree quietly filling the disk it runs on.
    let _ = std::fs::remove_dir_all(&dir);
    outcome
}

/// The probe itself, in a directory the caller made and the caller removes.
fn probe_linux_in(yev: &Path, dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("no directory to build in: {error}"))?;
    let source = dir.join("probe.yev");
    std::fs::write(&source, "let x: Int64 = 40 + 2;\n")
        .map_err(|error| format!("no source to build: {error}"))?;
    let binary = dir.join("probe.bin");
    let build = std::process::Command::new(yev)
        .arg("build")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .map_err(|error| format!("the build did not run: {error}"))?;
    if !build.status.success() {
        return Err(format!(
            "the build failed: {}",
            String::from_utf8_lossy(&build.stderr).trim()
        ));
    }
    let run = std::process::Command::new(&binary)
        .output()
        .map_err(|error| format!("the binary did not run: {error}"))?;
    if run.status.code() != Some(0) {
        return Err(format!(
            "the binary exited {:?}: {}",
            run.status.code(),
            String::from_utf8_lossy(&run.stderr).trim()
        ));
    }
    // The path is not named: the directory is removed before this sentence is read, and a report that
    // names a file it has deleted sends its reader to look for something that is not there. What the
    // sentence reports is that the probe ran, which is what the readiness claim rests on.
    Ok(format!(
        "a program was built with `{}` and run, exit 0, in a directory of its own",
        yev.display()
    ))
}
