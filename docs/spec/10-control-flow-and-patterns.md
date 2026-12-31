# 10 — Control flow, pattern matching and iteration

**Status:** normative. **Merged from:** Draft §10, §10.1, §10.2.

## 10.1 The forms

The language includes `if` and `else` as a statement and as an expression, `match`
and `when` for matching, `for`, `while` and `loop` for repetition, `break` and
`continue` with an optional label, `guard` for early exit, `defer` for resource
cleanup, and `try` and `catch` for thrown errors.

**How this compiler reads the forms above.** The sentence is the language's, and this records where
the implementation stands beside it: `if` is carried as a statement only. The AST has no `if`
expression, and the parser refuses one with `YEV2004` rather than reading it. Nothing in the rule
above changes; what is missing is the implementation of a form the rule names.

A `defer` runs its block when the enclosing scope exits, and two blocks one scope deferred run
last in, first out: the block written last runs first. The statements of a program are a scope of
their own, so a `defer` written among them runs as the program ends.

## 10.2 Exhaustive matching

**YEV-FLOW-01.** The compiler MUST verify that a match covers every case of an
`enum` and of a closed type.
**YEV-FLOW-02.** Matching MUST support conditions, guards and value extraction.
**YEV-FLOW-03.** Unreachable branches MUST be rejected, and duplicate patterns MUST
produce a warning.

**How this compiler reads the three rules above.** A `match` arm is a `when`, a
pattern, an optional guard in parentheses and a block. Three consequences follow, and
each has a diagnostic and a conformance case:

- An arm whose guard may fail covers nothing: a case counts as covered only when an
  unguarded arm matches it (`YEV3039`).
- An arm that a wildcard, a binding, or an earlier unguarded arm for the same case
  has already covered can never run, and is rejected (`YEV3036`).
- The pair that is a duplicate pattern, and warns (`YEV3047`), is a guarded arm
  followed by an unguarded one for the same case: the guard can send a value on to the
  second arm, so both can run, and the program is accepted. Two guarded arms for one
  case are a different thing: neither covers the case, so the match is not exhaustive
  (`YEV3039`).

A bare name in a pattern is read against the matched type: when it is a case of that
enum it is the case, and any other name binds the value. That rule is what lets a
field-less case be written `when Red` without a second spelling for a binding.

## 10.3 Iteration and iterators

**YEV-FLOW-04.** Every iterable type MUST implement the `Iterable` and `Iterator`
protocols.
**YEV-FLOW-05.** The standard library MUST support lazy sequences and generators,
so that transformation chains do not create unnecessary intermediate collections.

### The protocols as this bootstrap carries them

`Iterable<T>` is a trait with one type parameter and one method, `fn items(value: Self)
-> List<T>`, which answers the value's elements in their order. A program declares it
where it needs it, `trait Iterable<T> { fn items(value: Self) -> List<T>; }`, because
this bootstrap has no standard library to declare it once for every program; when there
is one (part 20) the declaration moves there and nothing else about the protocol
changes. A type implements it for
one element type, `extension Numbers: Iterable<Int64>`, and a generic function that needs
the elements asks for it in a clause, `where C: Iterable<Int64>`. The collection types
the language builds implement it for their own element type: `List<T>` and its second
spelling `Vector<T>`, `Array<T, N>` and `Set<T>` for `T`, `Range` for `Int64`, and
`Map<K, V>` for `K`, because a map is iterated over its keys. `for (item in value)` walks
a value whose type implements `Iterable<T>` and walks it through that method, so a type a
program declares is iterated the way a list is, and `for (item in value)` walks it
through that method, so a type a program declares is walked the way a list is. A `for`
over a type that implements no `Iterable` is refused by `YEV3035`, which names the type
and the types it does walk; a `for` over a type parameter whose clause grants no
`Iterable<T>` is refused by `YEV3087`, which names the parameter and the clause it lacks.

`Iterator<T>` is stated and not built: a cursor that answers `next` has to advance, and
advancing means a receiver a method can change. This bootstrap has no borrow, so a method
receives its receiver by value; a `next` written against it would advance a copy and
answer the same element forever, which is a lie about the name rather than an iterator.
`Iterator<T>` therefore arrives with the phase that builds references, and `Iterable<T>`
carries iteration until then.

## 10.4 The implemented subset

The bootstrap compiler implements `if`, `else if` and `else`, `while`, `loop`,
`break`, `continue`, blocks, `return`, and the `match` of §10.2 with guards,
destructuring, exhaustiveness checking, unreachable-arm rejection and the duplicate
pattern warning. `for (item in iterable)` walks a `List<T>` and its second spelling
`Vector<T>`, an `Array<T, N>`, a `Set<T>`, a `Map<K, V>` over its keys, and a `Range`;
a range is walked one number at a time and is never built into a list, which is the part
of YEV-FLOW-05 that exists.

A pattern reads a `struct`, a `record`, an `enum` case and a tuple, and it does not read the
two containers the language builds in: `?T` and `Result<T, E>` have no case a `match` can
write, so `when some(value)`, `when none`, `when ok(value)` and `when Ok(value)` are each
refused (`YEV3037`), and `when ?` is not a pattern at all (`YEV2008`). That is the remainder
of YEV-FLOW-01, and it waits for the phase that builds patterns rather than being claimed
here. What a program uses today: `?? <default>` to read a `?T`, `?` to pass a `Result`'s
error along, `==` to branch on either, since equality holds for both containers (part 07
§7.9), and `when _` for the arm that takes what is left.

A `loop` cannot fall through. Its only ways out are `return`, which leaves the
function, and `break`, which leaves the loop, so a function whose body ends in a `loop`
that contains no `break` returns, and the return analysis treats it that way
(`YEV3024` is not raised). A `while` is treated as able to fall through, because its
condition is checked before its first turn.

What does not exist, and is not claimed here: `Iterator<T>`, for the reason §10.3
states, and with it the rest of YEV-FLOW-05. A transformation chain that answers a
collection needs one of two things this bootstrap has neither of: a cursor that advances
through a sequence, which is `Iterator<T>` and waits for borrows, or a collection that
grows, and no builtin appends to a list, so a `List<T>` a program holds is the one it
built. `for (item in value)` over a `Range` still walks one number at a time and builds no
list, which is the part of YEV-FLOW-05 that exists. A transformation chain is built
**eagerly** and is called eager: `map` and `filter` are ordinary functions a program
writes over a `List<T>` with `push` (part 07 §7.2), so a `map` runs its body once per
element, immediately, in the order of the list, and answers a new list, and a chain of
two of them builds the intermediate list. Nothing in the bootstrap claims otherwise, and
the lazy forms arrive with `Iterator<T>` in the phase that builds borrows. `guard` and `defer` are built (§10.1): a guard's `else` has to leave the function, and a
scope runs what it deferred as it exits. A `defer` block reads its names when the scope
exits, so it sees the scope's last values, while an anonymous function captures its names
as copies when it is written (part 08 §8.5). The two are different on purpose: a `defer` is
the last thing the scope runs, and a closure is a value created at the line that writes it. A `for` loop over a type that implements no
`Iterable` is refused (`YEV3035`), and a `for` over a type parameter whose clause grants
no `Iterable<T>` is refused by `YEV3087`.
