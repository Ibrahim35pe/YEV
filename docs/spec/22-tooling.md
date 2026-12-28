# 22 — The command line, YEV Studio and the tooling contract

**Status:** normative. **Merged from:** Draft §22, §22.1–§22.3; Mobile §11 (mobile
development tools).

## 22.1 The YEV command line

| Command | Purpose |
| --- | --- |
| `yev new` | Create a project, a package or an application from an official template. |
| `yev init` | Initialise a project in an existing directory. |
| `yev build` | Build the project for a given target. |
| `yev run` | Build and run the program or the application. |
| `yev test` | Run the tests. |
| `yev add` and `yev remove` | Add or remove a dependency from the project. |
| `yev update` | Update the dependencies within their constraints. |
| `yev lock` | Resolve dependencies and update the lock file. |
| `yev package` | Assemble a distributable package. |
| `yev publish` | Publish a package to the registry after checks and signing. |
| `yev format` | Format the source files. |
| `yev lint` | Analyse style and likely defects. |
| `yev doc` | Generate documentation. |
| `yev check` | Check types and ownership without producing a final artefact. |
| `yev clean` | Delete temporary build outputs. |
| `yev doctor` | Diagnose tool, SDK and platform configuration. |
| `yev profile` | Run the performance tools. |
| `yev inspect` | Show ABI, package and dependency information. |
| `yev generate` | Generate bindings, resource files or derived code. |
| `yev sign` | Sign outputs or packages under a trusted policy. |

**YEV-TOOL-01.** Every command above MUST exist in the official tool, and every
command that produces an artefact MUST report what it produced and where.

## 22.2 YEV Studio

- A multi-file editor with syntax highlighting, semantic analysis and completion.
- Navigation to a symbol's definition, its references, and the module hierarchy.
- A visual interface designer and a live preview once the UI Engine is complete.
- An interactive debugger with breakpoints, variable inspection and asynchronous
  flow.
- A viewer for packages, dependencies, licences and vulnerabilities.
- A performance, memory, frame and network profiler.
- Signing and build management for Android and iOS through the official tools.
- Project templates, code generators and API documentation generation.

## 22.3 Formatting and analysis tools

**YEV-TOOL-02.** There MUST be one official formatter, or a standard configuration
format, and lint rules with severities and per-project settings, so that formatting
cannot differ between editors.
**YEV-TOOL-03.** Diagnostic messages MUST be linkable to a line, a column, an error
code and a suggested fix where that is possible.

## 22.4 The mobile tools

The mobile extension document specifies the tools a mobile developer needs. Their
functions bind the mobile pipeline in part [32](32-mobile-platform.md).

| Tool | Functions |
| --- | --- |
| YEV Studio Mobile | Projects, screens, resource management, preview, build log, Android and iOS settings. |
| YEV Formatter | One formatting for the source and for the interface description files. |
| YEV Linter | Quality, security, correct permission use and lifecycle rules. |
| YEV Language Server | Completion, definitions, references, errors, symbols, renaming. |
| YEV Debugger | Breakpoints, variables, call stack, task and event monitoring. |
| YEV Profiler | CPU, memory, GPU, frame time, network and energy consumption. |
| YEV Memory Inspector | Live objects, leaks, image and resource sizes, retention cycles. |
| YEV UI Test Engine | Interface element tests, the semantics tree, navigation and interaction. |
| YEV Device Farm | Running tests on emulators and real devices across a version matrix. |
| YEV Snapshot Tester | Visual interface comparison with bounded difference thresholds, not as a substitute for behavioural tests. |
| YEV Fuzzer | Generating random input for the analyser, the serialisation interfaces and file handling. |
| YEV Crash Diagnostics | Optional, de-identified crash reports with explicit consent. |
| YEV Documentation Engine | API documentation, interface component documentation and permission requirements. |

**YEV-TOOL-04.** A tool MUST NOT be described as complete because its name appears
in this table. Each tool needs a behavioural description, tests, documented
constraints, platform adapters and compatibility reports, as part
[27](27-milestones-and-acceptance.md) requires.

## 22.5 The implemented subset

The bootstrap compiler provides `yev run`, `yev check`, `yev build`, `yev ydi`,
`yev format`, `yev debug`, `yev --version` and `yev --help`, and three inspection
commands that show what the front end made of a file: `yev tokens`, `yev metadata`
and `yev derive`. `yev build` reads a directory as a project and writes one program
from its modules. It has no linter, no language server and no package commands.

Two of the tools this part names are built and are Phase 14 in
[../ROADMAP.md](../../ROADMAP.md): the formatter, whose behaviour is
[format.md](../format.md), and the debugger, which debugs the interpreter and whose
behaviour is [debugger.md](../debugger.md).

Everything else this part names is not built: the linter, the language server, the
profiler, the memory inspector, the documentation engine, the test runner and YEV
Studio, none of which the tool answers to; and the package commands, which are
Phase 7.
