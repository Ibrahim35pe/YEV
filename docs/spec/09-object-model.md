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

**The implemented subset.** Phase 3 implements `struct`, `record` and `enum` of the
table above. Phase 4 adds `extension` with inherent methods (YEV-OBJ-11) and `trait`
with explicit implementations (YEV-OBJ-09, YEV-OBJ-10): an
`extension Type { fn name(receiver: Type, ...) }` declares a method, `value.name(args)`
calls it with the value on the left of the dot as the first parameter, a field the
struct has is read before a method of the same name, and `YEV3060` to `YEV3064` refuse
an extension of a type that does not exist, a method with no receiver, a receiver of
the wrong type, a duplicate method, and a call on a type that has no such method.
`trait Show { fn show(value: Self) -> String; }` declares the methods a type may
implement, `extension Point: Show { ... }` implements them, and a call on a value whose
type implements the trait reaches its method. A trait method has no body yet, and a
trait is not yet a type a value can be held as: both arrive with the function surface. A `struct` and a `record` are the same thing to
this compiler: a value with named fields of declared types, built by field name or in
order, read with `.`, and checked for a field that does not exist (`YEV3046`) or one
that a construction leaves unfilled (`YEV3042`). An `enum` is a closed set of cases,
each of which may carry named fields; `match` reads them, and the compiler refuses a
`match` that leaves a case out (`YEV3039`). `class`, `interface`, `trait`,
`actor` and `union` do not exist yet: `union` waits for the safety
controls YEV-OBJ-01 requires, and the other four arrive with Phase 4, which builds the
traits and interfaces that give them their meaning.

**A builtin's name is taken.** Two sets of names belong to the language, and no
declaration may take one of them (`YEV3043`), because a compiler that picked one
reading silently would type the program one way and run it another:

- the builtin functions `print`, `some`, `ok`, `err`, `range`, `len`, `get`, `has`,
  `keys`, `values`, `subsequence`, `push`, `text_length`, `text_slice`, `text_byte`,
  `spawn`, `join`, `cancel`, `await`, `group`, `spawn_in`, `join_group`, `cancel_group`,
  `group_live`, `open`, `create`, `read_text` and `write_text`, which a
  function, a type or a case may not be named after;
- the builtin type names `Bool`, `String`, `Unit`, `Option`, `Result`, `List`,
  `Array`, `Range`, `File`, `Task`, `TaskGroup` and the numeric types of part 07 §7.1, which a
  function, a type or a case may not be named after either: `fn Int64` is refused for the same
  reason `struct Int64` is.

The collision is refused where the declaration is read, which removes the whole class
rather than settling one order of preference.

### Methods, traits and extensions: the rules the build follows

YEV-OBJ-09 to YEV-OBJ-13 are built: a `trait` declares method signatures with `Self`,
`extension Type: Trait` implements them, a call resolves to the type's own method first
and a trait's second, and the refusals are `YEV3065` to `YEV3071`. A generic function whose
`where` clause asks for a trait is built, and a trait may take type parameters, so a
clause can name them (`where C: Iterable<Int64>`, part 10 §10.3). What is not built is a
trait method with a body (a default implementation) and a trait as a type a value can be
held as; both are stated here as arriving with the function surface. The rules are written in full so that the
code has one answer per question instead of one per file.

**YEV-OBJ-09 (what a trait declares).** A `trait` declares a set of methods, each a
name, a receiver and a signature, and no storage. The bootstrap's traits carry no
bodies; a default implementation is a later rule and is not claimed here. `Self` in a
signature is the type that implements the trait, so a trait's method can take and
return the implementing type without a type parameter.

**YEV-OBJ-10 (satisfaction is explicit).** A type satisfies a trait only through a
declared implementation, `extension Type: Trait { ... }`, which gives every method the
trait declares, with the signature the trait declares. Satisfaction is never inferred
from methods that happen to share a name: a call's meaning must not depend on which
methods a type happens to have. The case this decides: a type with a function called
`show` and no `extension Type: Show` does not satisfy `Show`, and a call that needs
`Show` is refused.

**YEV-OBJ-11 (inherent methods).** `extension Type { ... }`, with no trait named,
adds methods to the type itself. A method is called on a value of the type,
`value.name(arguments)`, and its receiver is the value on the left of the `.`. The case
this decides: `extension Int64 { fn doubled(value: Int64) -> Int64 }` makes
`5.doubled()` an `Int64` of `10`.

**YEV-OBJ-12 (what a call resolves to).** A method call resolves against the type of
the value it is written on, in this order: a method that type declares itself, then a
method of a trait the type implements. A method the type declares itself wins over a
trait's method of the same name, because the type's own declaration is the narrower
promise; the case this decides is a type with an inherent `show` and an `extension
Type: Show` beside it, where `value.show()` is the inherent one. Two traits that both
declare the method and are both implemented by the type, with no inherent method
between them, is ambiguous and refused rather than settled by declaration order. A
method the type has no candidate for is refused before the program runs, naming the
type and the method.

**YEV-OBJ-13 (an implementation is checked where it is written).** An implementation
that leaves a method out, gives one the wrong signature, or implements a trait the
type already implements, is refused where the `extension` is written, not at a call
site. Two inherent methods with one name are refused the same way.

**YEV-OBJ-14 (`sealed`).** A `sealed` trait may be implemented only in the unit that
declares it. The bootstrap compiles one file, and one file is one unit, so a sealed
trait and an unsealed one have no case that tells them apart yet: the compiler refuses
`sealed` with a diagnostic that says it needs the module system, rather than accept a
keyword that changes nothing. This rule is stated here so that the phase that brings
modules has the rule and not a decision.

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

The bootstrap compiler implements the `struct`, `record` and `enum` forms of the table
in §9.1, a `trait` declaration and an `extension` implementation, with the refusals
§9.1 lists (YEV-OBJ-09 to YEV-OBJ-13). `class`, `interface`, `actor` and `union` do not
exist, so the rules of §9.2 and §9.3 are stated and not built: `union` waits for the
safety controls YEV-OBJ-01 requires, and a class waits for the inheritance and
visibility rules that give it its meaning. `sealed` is a keyword before a `trait` and refused anywhere else (`YEV2046`, part
[05](05-projects-modules-and-imports.md) §5.6), and a trait method with a body waits for
the function surface. Which rule each case proves is recorded in
[`conformance/README.md`](conformance/README.md).

The three text builtins are the whole of what the language itself does with a `String`:
`text_length(text: String) -> Int64` counts its bytes, `text_slice(text: String, from:
Int64, to: Int64) -> String` answers the bytes between two positions, and `text_byte(text:
String, position: Int64) -> Int64` answers one byte as a number from 0 to 255. They name
their unit, as YEV-TYPE-01 asks. A `String` is UTF-8 (part [07](07-types-and-values.md)
§7.1), so a slice that falls between the two bytes of one character is refused
(`YEV4051`) rather than answered with half a character, and a position outside the text is
refused too (`YEV4050`, `YEV4052`). A position a program computes is checked when it runs;
a first argument that is not a `String` is refused when the program is checked (`YEV3128`,
`YEV3129`, `YEV3130`).

`int_text(number: Int64) -> String` answers the decimal digits of a number, and it is the one
builtin that goes the other way: text out of a number, for a program that writes a number into
text. Its magnitude is taken as an unsigned value rather than as a positive `Int64`, so every
value of the type converts, the smallest one included: `int_text(-9223372036854775807 - 1)`
answers `-9223372036854775808` instead of stopping. That value is written as a subtraction
because the literal of its magnitude is outside `Int64` and the parser refuses it, which is the
same reason the language has no literal for it. An argument that is not an `Int64` is refused
when the program is checked (`YEV3168`).

`float_text(number: Float64) -> String` answers a float in the form the bootstrap comparison
stands on, and that form is measured rather than chosen: it is Rust's `{:?}`, because
`yev tokens` writes the token stream with it and the comparison is line against line. So the
rule is the measured one - the shortest digits that read back as the same value, a decimal
point with a zero after it on an integral value (`1.0`, not `1`), the plain form for a
magnitude at least `1e-4` and below `1e16`, and outside that range the exponent form: one digit
before the point, the rest after it when there are more, then `e` and the exponent in decimal
with no `+` and no leading zeros. The digits are the same either way, so the two forms are one
rendering with the point in a different place. Both forms are held against `{:?}` on a table of
the values at the edges, and on the corpus's own payloads. An argument that is not a `Float64` is refused when the program is checked
(`YEV3169`).
