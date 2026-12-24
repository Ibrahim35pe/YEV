# 14 — Metaprogramming, macros, reflection and generation

**Status:** normative. **Merged from:** Draft §14, §14.1–§14.4; Mobile §4.2 (meta
programming), §4.5 (reflection, serialisation, Unicode, localisation).

## 14.1 Attributes and annotations

YEV supports annotations and attributes on modules, functions, types, fields and
parameters. They are used for verification, code generation, service binding and
resource description.

**YEV-META-01.** Standard attributes MUST have a defined meaning and MUST be
verified at compile time wherever that is possible.

## 14.2 Macros

**YEV-META-02.** The language MUST support hygienic macros that run at compile
time, with limits on time and memory and an isolated name context that prevents
accidental collisions.
**YEV-META-03.** A macro MUST NOT reach the network or the machine's files freely
during the build without a declared permission inside a build plugin.

## 14.3 Reflection

Reflection exposes metadata about the types, fields and functions that are
requested, and it MAY be reduced or disabled in a release build.

**YEV-META-04.** Reflection MUST NOT break performance optimisation, and it MUST
NOT force every application to embed all metadata.

## 14.4 Generation

YEV supports `derive` and code generation for compatibility interfaces,
serialisation, comparison and documentation.

**YEV-META-05.** Generated results MUST be inspectable, cacheable and
reproducible.

## 14.5 The mobile requirements

The mobile extension document adds requirements that bind the mobile pipeline and
are good rules for every target.

**YEV-META-06.** Macro units MUST have defined inputs and outputs, MUST be
inspectable, MUST be limited in resources and time, and MUST NOT make a network
connection or read the user's secrets during compilation.
**YEV-META-07.** Compile-time constants MUST be usable to fix platform and version
configuration.
**YEV-META-08.** Constraints MUST prevent unbounded generation and the
introduction of hidden dependencies.
**YEV-META-09.** The static analyser MUST examine the source, the mobile IR and the
dependencies for expected defects: using an interface that requires a permission
without checking it, updating the interface from a context that is not allowed,
leaking a resource, ignoring an error result, an unencrypted network connection,
or using an API that is not available on the targeted system version.

**Reflection, serialisation and text.**

- Reflection MUST be limited and safe, exposing only the type and field
  descriptions that are allowed, and it MUST be possible to disable or reduce it
  in a production build.
- Serialisation MUST use explicitly emitted schemas, data versions, size and depth
  limits, and safe handling of untrusted data.
- Text handling MUST be unified for normalization, comparison and text direction,
  with support for right-to-left scripts, mixed Arabic text, text shaping and
  emoji.
- Localisation MUST manage translations, plurals, gender and multiple forms, and
  time, number and currency formatting by region.

**YEV-META-10.** Deserialising untrusted data MUST enforce a size limit, a depth
limit and a schema. It MUST reject data that does not match the schema rather than
silently dropping fields.

## 14.6 The implemented subset

The bootstrap compiler has no annotations, no macros and no reflection. This part
is Phase 10 in [../ROADMAP.md](../../ROADMAP.md).
