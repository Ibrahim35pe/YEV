# 30 — Official references

**Status:** normative. **Merged from:** Draft §30 and the reference list added by
Draft §31; Mobile §20.

These are official documents or original project references used to extract patterns
and constraints. Documentation changes as languages and platforms evolve, so every
reference MUST be re-verified when the YEV 1.0 specification is fixed.

## 30.1 Languages and compilers

- [R1] Rust — Understanding Ownership: https://doc.rust-lang.org/book/ch04-00-understanding-ownership.html
- [R2] Rust — Packages, Crates, and Modules: https://doc.rust-lang.org/book/ch07-00-managing-growing-projects-with-packages-crates-and-modules.html
- [R3] Rust — Error Handling: https://doc.rust-lang.org/book/ch09-00-error-handling.html
- [R4] Rust — Generic Types, Traits, and Lifetimes: https://doc.rust-lang.org/book/ch10-00-generics.html
- [R5] Swift — Concurrency: https://docs.swift.org/swift-book/LanguageGuide/Concurrency.html
- [R6] Swift — Error Handling: https://docs.swift.org/latest/documentation/the-swift-programming-language/errorhandling/
- [R7] Swift — Generics: https://docs.swift.org/latest/documentation/the-swift-programming-language/generics/
- [R8] Kotlin — Packages and Imports: https://kotlinlang.org/docs/packages.html
- [R9] Kotlin — Coroutines Overview: https://kotlinlang.org/docs/coroutines-overview.html
- [R10] Kotlin Multiplatform — Expected and Actual Declarations: https://kotlinlang.org/docs/multiplatform-expect-actual.html
- [R11] Go — Language Specification: https://go.dev/ref/spec
- [R12] Go — Effective Go, Concurrency: https://go.dev/doc/effective_go
- [R13] Microsoft — C# Programming Concepts: https://learn.microsoft.com/en-us/dotnet/csharp/programming-guide/
- [R14] Microsoft — the async keyword: https://learn.microsoft.com/en-us/dotnet/csharp/language-reference/keywords/async
- [R15] TypeScript — Handbook, Generics: https://www.typescriptlang.org/docs/handbook/generics.html
- [R16] TypeScript — Handbook, Classes and Modules: https://www.typescriptlang.org/docs/handbook/2/classes.html
- [R17] Oracle — Java Language Specification, Packages and Modules: https://docs.oracle.com/en/java/javase/26/docs/specs/jls26.pdf
- [R18] Oracle — Java Language Specification, Exceptions: https://docs.oracle.com/en/java/javase/26/docs/specs/jls/jls-11.html
- [R19] Python — Official Documentation: https://docs.python.org/3/
- [R20] LLVM — Language Reference Manual: https://www.llvm.org/docs/LangRef.html
- [R24] Swift Package Manager — Documentation: https://www.swift.org/documentation/package-manager/
- [R25] Cargo — Manifest Format: https://doc.rust-lang.org/cargo/reference/manifest.html

## 30.2 Platforms and binaries

- [R21] Android Developers — NDK Concepts: https://developer.android.com/ndk/guides/concepts
- [R22] Apple Developer — Development Process: https://developer.apple.com/documentation/technologyoverviews/development-process
- [R23] Apple Developer — Xcode: https://developer.apple.com/documentation/xcode
- [R26] Android Developers — Android ABIs: https://developer.android.com/ndk/guides/abis
- [R27] Linux Foundation — System V ABI, AMD64 Supplement: https://refspecs.linuxfoundation.org/elf/x86_64-SysV-psABI.pdf
- [R28] Microsoft Learn — x64 Calling Convention: https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention
- [R29] DWARF Debugging Information Format Committee — DWARF Version 5: https://dwarfstd.org
- [R30] Apple Developer — Xcode Build System: https://developer.apple.com/documentation/xcode/build-system
- [R31] Apple Developer — Installing the Command Line Tools: https://developer.apple.com/documentation/xcode/installing-the-command-line-tools

## 30.3 Mobile

- [M1] Android Developers — Application fundamentals: https://developer.android.com/guide/components/fundamentals
- [M2] Android Developers — Processes and app lifecycle: https://developer.android.com/guide/components/activities/process-lifecycle
- [M3] Android Developers — Compose UI testing: https://developer.android.com/develop/ui/compose/testing
- [M4] Android Developers — App signing: https://developer.android.com/studio/publish/app-signing
- [M5] Apple Developer — Managing your app life cycle: https://developer.apple.com/documentation/uikit/managing-your-app-s-life-cycle
- [M6] Apple Developer — Background Tasks: https://developer.apple.com/documentation/backgroundtasks
- [M7] Apple Developer — Using background tasks to update your app: https://developer.apple.com/documentation/uikit/using-background-tasks-to-update-your-app
- [M8] Apple Developer — Configuring background execution modes: https://developer.apple.com/documentation/xcode/configuring-background-execution-modes
- [M9] Apple Developer — Privacy manifest files: https://developer.apple.com/documentation/bundleresources/privacy-manifest-files
- [M10] Apple Developer — Xcode Distribution: https://developer.apple.com/documentation/xcode/distribution
- [M11] Apple Developer — Accessibility fundamentals: https://developer.apple.com/documentation/swiftui/accessibility-fundamentals
- [M12] OWASP — MASVS: https://mas.owasp.org/MASVS
- [M13] OWASP — MASTG: https://mas.owasp.org/MASTG

**Note on the references.** Referring to these documents does not mean YEV depends
on another language or another framework as the developer's source language. They
are the record of the platform constraints and the engineering practice that this
design answers to.
