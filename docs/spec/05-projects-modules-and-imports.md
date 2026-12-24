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
