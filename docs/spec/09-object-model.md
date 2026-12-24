# 09 — The object model

**Status:** normative. **Merged from:** Draft §9, §9.1–§9.3.

## 9.1 Declaration forms

| Form | Meaning | Use |
| --- | --- | --- |
| `struct` | A value type, preferably small or immutable. | Data, values and structures. |
| `class` | A reference type with identity and a lifecycle. | Objects with state and sharing. |
| `record` | A data type focused on value, comparison and conversion. | Transfer models and results. |
| `enum` | A closed set of cases that may carry data. | States, results and choices. |
| `interface` | A behavioural contract that does not impose a data representation. | Separating the implementation from its use. |
| `trait` | A unit of composable behaviour with generic constraints. | Behaviour reuse and resolving type constraints. |
| `extension` | Adds functions or computed properties to an existing type. | Enriching an API without inheritance. |
| `actor` | An isolated object that owns state and a message channel. | Safe concurrency. |
| `union` | A low-level type for shared storage. | ABI and FFI interfaces; requires safety controls. |

**YEV-OBJ-01.** `union` MUST require explicit safety controls and MUST NOT be
usable in ordinary application code without them.

## 9.2 Inheritance and composition

**YEV-OBJ-02.** Class inheritance MUST be single, to reduce the complexity of the
inheritance order. Behavioural composition MUST use traits and interfaces.
**YEV-OBJ-03.** Composition MUST be the default pattern when building new
behaviour.
**YEV-OBJ-04.** A class MAY be `final`, `abstract` or `sealed`.
**YEV-OBJ-05.** Visibility levels MUST be explicit, and fields MUST be private by
default.
**YEV-OBJ-06.** The language MUST support constructors, initialisers and
destructors, limited under RAII rules, and MUST NOT depend on a destructor for the
timing of asynchronous operations.
**YEV-OBJ-07.** Annotations and attributes MUST be supported for describing
declarations, generating code and verification.

## 9.3 Properties of types

The language supports properties with getters and setters, computed properties,
lazy properties, static members, companion namespaces, constrained operator
methods, and data validation when the type is created through explicit
initialisers.

**YEV-OBJ-08.** A type that validates its data MUST NOT be constructible in an
invalid state. Validation belongs in the initialiser, not in the caller.

## 9.4 The implemented subset

The bootstrap compiler implements none of this part: a program is functions,
variables and control flow. Data structures arrive with Phase 3 in
[../ROADMAP.md](../../ROADMAP.md), and the rest of the object model with Phase 4.
