# 02 — Prior art: the reference languages and platforms

**Status:** normative. **Merged from:** Draft §2, §2.1.

Official documentation of languages, compiler projects and application platforms
was reviewed for this design. The purpose of the review is not to copy any one
language's syntax, but to extract proven principles and turn them into consistent
decisions inside YEV.

| Reference | Documented, useful capability | The YEV decision |
| --- | --- | --- |
| Rust | Ownership and borrowing, custom types, traits, modules, `Result`, tests, iterators [R1]–[R4] | Borrow the compile-time safety, the sum types, the traits and the explicit errors, without imposing full ownership complexity on every user. |
| Swift | Structured concurrency and actors, throwable errors, generics, package management [R5]–[R7] | Adopt `async`/`await`, tasks and actors, and declared error effects. |
| Kotlin | Package system and imports, type aliases, coroutines, common and platform declarations [R8]–[R10] | Clear imports with `alias`, lightweight concurrency, and `common`/`platform` interfaces with platform-specific implementations kept separate. |
| Go | Packages, interfaces, explicit types, goroutines and channels [R11]–[R12] | Adopt channels for task communication with a lightweight scheduler and behavioural interfaces. |
| C# | Object-oriented and functional programming, generics, LINQ, `async`/`await` [R13]–[R14] | Provide unified collection transformations and queries, and multi-paradigm support. |
| TypeScript | Modules, generics, type narrowing, classes, conditional types, decorators [R15]–[R16] | Take type inference, pattern matching and type generation, while keeping types at compile time. |
| Java | Modules, packages, export control, dependencies, exceptions [R17]–[R18] | Separate the module from the package, and define the public API surface precisely. |
| Python | Readability, standard library, optional types, packaging [R19] | Keep the syntax brief and provide high-level tools, without making types dynamically typed by default. |
| LLVM | SSA intermediate representation, transformation passes, multi-stage optimisation, code-generator support [R20] | Own the language's interface and YEV's own intermediate representation, with an LLVM back end as a practical starting point for code generation only. See part [31](31-independence-and-native-toolchain.md), which decides the permanent position. |
| Android NDK | A native application can bundle native libraries with the Android layer, ABI settings and the APK package [R21] | Build native components with a documented bridge to the system frameworks; do not assume a native library alone is enough for every application. |
| Apple Xcode | Apple's official environment for project management, building, running, testing, distribution and signing [R22]–[R23] | Integrate YEV with the Apple toolchain and Xcode when building for iOS; never bypass the platform's requirements. |

## 2.1 The conclusion drawn from the comparison

A feature is not useful merely because another language has it. It has to fit the
rest of the system.

**YEV-ART-01.** YEV MUST NOT combine every memory model, every exception model and
every concurrency model at once. It chooses one primary model and offers
compatibility interfaces where they are needed.

This is the rule that parts [11](11-memory-and-ownership.md),
[12](12-errors-and-contracts.md) and [13](13-concurrency.md) implement: one
ownership model, one primary error model with a declared alternative, and one
structured concurrency model.
