# 05 — Files, projects, modules and imports

**Status:** normative. **Merged from:** Draft §5, §5.1–§5.5.

## 5.1 File types and extensions

| Extension or file | Meaning | Notes |
| --- | --- | --- |
| `.yev` | A YEV source file. | Contains a module or declarations belonging to one. |
| `yev.toml` | The project manifest. | Identity, version, targets, dependencies, features. |
| `yev.lock` | The dependency lock. | Exact versions and content fingerprints for every dependency. |
| `.yevi` | A module or library interface. | Public API declarations, separate from the implementation where needed. |
| `.yepkg` | A distributed YEV package. | Sources or binary files, data and a signature. |
| `.yevo` | An intermediate object file. | A back-end output; it need not be distributable on its own. |
| `.yevmod` | A built module. | Describes the ABI interface, dependencies and symbols. |
| `.yres` | An identified resource. | Images, fonts, audio and data files that pass through the build's resource pipeline. |
| `yev.workspace` | A multi-package workspace. | Groups several packages and sets shared policies. |

**YEV-FILE-01.** A file's extension determines its role. A source file MUST be
UTF-8 encoded text.

## 5.2 The recommended project structure

```text
MyProduct/
  yev.toml
  yev.lock
  src/
    app.yev
    domain/
    data/
    ui/
    platform/
  resources/
  tests/
  benchmarks/
  docs/
  native/
  build/
```

**YEV-FILE-02.** The layout above is a recommendation, not a requirement. What is
required is that the manifest declares the entry point, the targets and the
resources, so a project can be built without depending on directory names.

## 5.3 Packages, modules and namespaces

A **package** is the unit of distribution and version management. A **module** is
the unit of compilation and organisation. A **workspace** groups packages. A
**namespace** organises names.

**YEV-FILE-03.** These concepts MUST NOT be conflated. A package may contain
several modules, and a module may depend on modules from other packages.

## 5.4 Import rules

YEV supports single imports, grouped imports, aliased imports, re-export, importing
a whole module, selective symbol imports, and imports conditional on the target
platform.

```yev
import yev.collections.List
import yev.net.{HttpClient, Request, Response}
import yev.graphics as gfx
import my.app.domain.User as AppUser
export import my.library.public_api

platform android {
    import yev.platform.android.BiometricAuth
}

platform ios {
    import yev.platform.ios.BiometricAuth
}
```

**YEV-FILE-04.** A wildcard import MUST be available only in a narrow scope, MUST
warn about name collisions, and MUST NOT be the default.
**YEV-FILE-05.** Every import MUST be explicit. There MUST be no implicit
import-everything (see YEV-PRIN-02).

## 5.5 Dependency resolution

**YEV-FILE-06.** Module names MUST resolve through qualified, declared paths. The
success of a build MUST NOT depend on the order of files.
**YEV-FILE-07.** Dependency cycles between packages MUST be rejected in the first
release. Limited internal relationships between the modules of one package are
allowed under a non-cyclic order.
**YEV-FILE-08.** Visibility MUST be expressed with `pub`, `internal`,
`protected` and `private`, with a stable public interface.
**YEV-FILE-09.** A name conflict on import MUST be reported, and resolved by an
`alias` or a qualified name.
**YEV-FILE-10.** Ordinary imports MUST NOT be implemented as dynamic loading at
run time. Dynamic loading belongs to authorised plugin interfaces.

## 5.6 What Phase 7 builds

A project is a directory with a `yev.toml` in it. The bootstrap reads exactly two
keys and refuses every other key rather than accepting a file it only half understands:
`name`, the package's name, and `entry`, the source file the build starts from. A key
this compiler does not use is a promise nobody keeps, so an unknown key is a diagnostic
and not a warning.

The manifest's format is one `key = "value"` per line. A comment is a line of its own,
starting with `#`; a `#` after a closing quote is not stripped from the value, and a value
that is not quoted text is refused (YEV2019). A key written twice is refused rather than
the later line winning (YEV2022), for the same reason a name bound twice in a program is
refused: a file that says two things about one key has not said which one it means. `name`
is checked as a package name, a letter followed by letters, digits, `-` and `_` (YEV2023),
and `entry` is checked before anything is built from it: it is a path relative to
`yev.toml`, it stays inside the project, it is under `src/`, it names a `.yev` file that
exists, and that file's name is a module name (YEV2024, YEV2027, YEV2030). An entry that
would leave the project is refused for the same reason an unknown key is: this reader
does not accept a promise it cannot keep.

**A module is one file.** Its name is its path under `src/`, with the separators
written as dots: `src/domain/User.yev` is the module `domain.User`. That is the mapping
YEV-FILE-06 needs in a compiler that compiles one module at a time, and it is the whole
of it: there is no second way to name a module, so a name always resolves to one file.

The mapping is one-to-one by construction rather than by a check. A module name is a chain
of plain identifiers (YEV2030), so the only file that answers to `a.b.c` is `a/b/c.yev`,
and a file whose own name holds a dot, such as `a/b.c.yev`, is not a module at all
(YEV2028): the dots in a name are directories, and a file name is one identifier. A rule
refusing two files that share a name would therefore be a rule nothing could reach, and
what is written here is the shape of the mapping that makes it so.

**What a module exports is what says `pub`.** `pub fn`, `pub struct`, `pub enum`,
`pub trait` and `pub extension` are reachable from another module; everything else is
private to its own. **Nothing is hidden yet.** The keyword is parsed and recorded, and a
private declaration in another module is still reachable, because the check that refuses
it arrives with the rewrite that gives each module its own names; until then this
paragraph describes what `pub` will mean and not what this build does, and the ROADMAP
says the same. `internal` and `protected` are refused with a diagnostic naming the
phase that brings them, because a visibility level with nothing to hide from would be a
word that changes nothing (YEV-FILE-08 states the full set; this phase carries the two
that mean something when the unit of compilation is a file).

**An import names what it brings in.** Three forms, and no fourth:

- `import domain.User;` brings the module, whose public declarations are then written
  `User.Point` and `User.describe`;
- `import domain.User.{Point, describe};` brings those names into this module, and a
  name that arrives twice is refused (YEV-FILE-09) rather than resolved by order;
- `import domain.User as U;` brings the module under another name.

A wildcard import does not exist here. YEV-FILE-04 says it must not be the default and
must warn about collisions; a bootstrap that has no wildcard has nothing to warn about,
and adding one to satisfy a sentence about warnings would be the wrong trade.

The source tree and the entry are read as files, so a symbolic link where one is expected
is refused rather than followed (YEV2035): `src/a/loop -> src` would make one file answer
to a name for every turn of the loop, and a link out of `src/` would put a module's file
outside the project, which is the one-name-one-file rule undone.

A case of an enum carries its module's name like every other declaration, so two modules
may each declare `Red`, and a case is reached from another module by importing its name.
A bare name in a pattern is a case when it names one and a binding otherwise, which is
decided where the module's cases are known.

An import names a module of the project: one that names nothing the project holds is
refused before anything is resolved through it (YEV2033), because a name that resolves to
no file is not a name this build can answer for.

**A cycle between modules is refused** (YEV-FILE-07), with the cycle named, because a
compiler that read the files in whatever order it found them would answer differently
from one that read them in another. The order the build reads them in is decided by the
names alone, so the same modules in the same project are built in the same order however
the files are laid out on disk.

**`sealed` becomes real here.** A `sealed trait` may be implemented only in the module
that declares it, and an implementation anywhere else is refused (YEV-OBJ-14). Until
this phase one file was one unit, so `sealed` was refused outright with `YEV1025`; with
modules there is a unit to compare against, so the keyword does what it says and
`YEV1025` is retired.

**The build runs a project.** `yev run <dir>` and `yev check <dir>` read the manifest,
read every module under `src/`, and run the entry module's top-level statements with every
module's declarations in scope; a diagnostic in a module names that module's file and its
own line, not the entry file's, and a panic's stack names the file of each call when the
program is made of more than one. `yev run <file>` still reads one file, and a file
that imports anything is refused there (`YEV3125`) because there is no project to resolve
the name in.

**A program's entry point is its statements, not a `main`.** The top-level statements of the file
are what runs, and a function named `main` is never called: a program that declares one is telling its
author the opposite, and one made of nothing but that function would run to completion and print
nothing, so a `main` is refused wherever it is declared with `YEV3167`, in the checker, at the
declaration, which is the same answer from `yev run` and from `yev lower`. A function the author wants
under that name costs a rename, and the trap costs a program that does nothing while exiting 0. A file
that declares types and functions and runs no statements is a different case and is allowed: nothing
in it claims to run, so checking it is a legitimate thing to do and running it does nothing.

**`pub` reaches methods and signatures too.** A method of an extension that does not say
`pub` is reachable only in the module that declares it: a call from another module is
refused (YEV3126), because the module that wrote the extension travels with it into method
resolution. A declaration that says `pub` may name only types that say `pub` in its
signature, refused at the declaration that broke it (YEV3127), so `pub` means reachable at
both ends of one signature rather than only at the end the caller reads.

What this does not reach: a private extension that implements a `pub` trait. That call
resolves as a trait method rather than as a method of the extension, and nothing in that
path knows which module wrote the extension, so it is reachable from another module. It is
written here rather than fixed quietly, and the ROADMAP says the same.

**What this phase does not claim.** No `yev.lock`, no package registry, no version
solving, no `.yepkg`, no workspace, no conditional platform imports, and no
reproducible-build claim. Each is a promise that a command in this repository would have
to prove, and none of them has one yet: what the build does is resolve the modules of one
project and report what it read.
