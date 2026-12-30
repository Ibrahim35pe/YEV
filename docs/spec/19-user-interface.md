# 19 — Applications and the YEV UI

**Status:** normative. **Merged from:** Draft §19, §19.1–§19.5; Mobile §5 (UI and
layout, state, navigation, animation, accessibility), §3.2 (the interface model).

## 19.1 The philosophy of the interface

The developer describes the component tree, the data and the state. YEV offers a
declarative framework for building interfaces in the same source language, and the
interface engine turns it into native elements or drawing layers according to the
platform's capability and the product's requirements.

**YEV-UI-01.** The interface description MUST be YEV source. A developer MUST NOT
have to write the interface in another language or in a separate markup language
that the compiler does not check.

## 19.2 The standard components

The two source documents give overlapping component catalogues. The merged
catalogue is below; a component that appears in only one document is kept, and no
component is dropped.

| Category | Components |
| --- | --- |
| Layout | `Column`, `Row`, `Stack`, `Grid`, `Flow`, `Wrap`, `Spacer`, `Divider`, `ScrollView`, `Scroll`, `Overlay`, `SafeArea` |
| Text | `Text`, `RichText`, `Label`, `SelectableText`, `Icon`, `Badge` |
| Input | `Button`, `TextField`, `Input`, `TextArea`, `SecureField`, `Toggle`, `Switch`, `Checkbox`, `Radio`, `RadioGroup`, `Slider`, `Picker`, `DatePicker`, `TimePicker`, `SearchField`, `Form`, `ValidationMessage`, `KeyboardHandling` |
| Display | `Image`, `Video`, `Canvas`, `Progress`, `Chart`, `MapView`, `Avatar`, `EmptyState`, `LoadingState` |
| Interaction | `Gesture`, `DragArea`, `DropZone`, `Menu`, `ContextMenu`, `Tooltip` |
| Navigation | `NavigationStack`, `TabBar`, `TabView`, `NavigationBar`, `AppBar`, `Drawer`, `Route`, `Sheet`, `BottomSheet`, `Dialog`, `Toast`, `Snackbar` |
| Containers | `Card`, `Panel`, `List`, `LazyList`, `Table`, `Collection` |
| System | `StatusBar`, `SafeArea`, `KeyboardAvoidance`, `Window`, `AppLifecycle` |
| Customisation | `Theme`, `DesignTokens`, `Typography`, `ColorScheme`, `DynamicType`, `DarkMode` |

**YEV-UI-02.** A component that exists in one document's catalogue MUST NOT be
removed because the other document's catalogue is shorter. The catalogue above is
the union; the implementation may deliver it in stages, and each stage MUST state
what it delivered.

## 19.3 Reactive state

YEV provides `state` for mutable state, `computed` for computed values, `binding`
for binding input components, and event handlers for events.

**YEV-UI-03.** Only the affected part MUST be updated, with lifecycle tracking and
verification that resources that are no longer needed are not retained.

```yev
application ExampleApp {
    target android, ios

    screen Home {
        state count: Int = 0
        computed title: String = "Count: {count}"

        layout Column {
            Text(title)
            Button("Increase") { count += 1 }
        }
    }
}
```

The example above illustrates the proposed YEV interface syntax. It is not a
running program.

No compiler in this tree reads that syntax: the checker has no `application` keyword, the parser has
no `screen` or `layout` form, and the lowering has no instruction for either. Phase 16's decision,
recorded in §19.7, is that YEV-UI-01's "YEV source" is held in the sense that the interface is values
and functions written in the language; this syntax becomes specified when this part defines it, and
a parser written before that would be a claim about a document that does not exist.

## 19.4 Design and theming

- A `Theme` system for colours, fonts, spacing and shapes.
- Support for light mode, dark mode and high contrast.
- Responsive design by screen size, density and orientation.
- RTL support and languages written right to left.
- Customisation of base components and of application-specific components.
- Live interface preview in YEV Studio once the preview engine exists.

## 19.5 Performance and user experience

**YEV-UI-04.** The system MUST provide virtualisation for long lists by default,
computed image caching, precise state updates, lazy loading, and frame-performance
indicators.
**YEV-UI-05.** A full rebuild of the tree MUST NOT be imposed on every state
change.

## 19.6 The mobile interface requirements

The mobile extension document adds requirements that bind the mobile target.

**YEV-UI-06.** The layout engine MUST adapt to screen sizes, pixel densities,
screen orientation, keyboard panels and safe-area insets, and MUST support dynamic
measurement, text resizing and system settings.
**YEV-UI-07.** The state engine MUST support local state, shared state, derived
state, one-directional data flow, and state bound to the interface, and it MUST
prevent unnecessary updates.
**YEV-UI-08.** Navigation MUST support hierarchical, tabbed and stacked
navigation and multi-step flows; parameter and result passing with clear types;
deep links, universal links and app links under system verification; back
handling, gesture behaviour and navigation history; and saving and restoring
navigation state after the process is stopped or the screen is recreated, where
the platform allows it.
**YEV-UI-09.** The animation and graphics engine MUST respect reduced-motion
settings, energy and thermal limits, and MUST allow quality reduction under
resource pressure. It MUST NOT be presented as a standalone game engine.
**YEV-UI-10.** Every visible element MUST carry a name, a role, a value and a state
that assistive technology can understand. Accessibility MUST include screen
readers, voice control, switch access, text magnification, contrast, focus order,
custom element labels and announced error states.
**YEV-UI-11.** Accessibility tests MUST NOT rely on pixels alone; they MUST test
the semantics tree and whether interaction is possible.

## 19.7 The implemented subset

The compiler has no interface engine: no framework, no state engine, no navigation and no
renderer, and the only output a program makes is text on standard output. What this stage delivers
is a library of values rather than an engine, and this paragraph said "There is no interface
framework, no state" until stage 16, while `bootstrap/ui/state.yev` and `bootstrap/ui/tree.yev` were
in the tree: the sentence was about the compiler and read as being about the library.

**What phase 16 holds, and the alternative it declines.** YEV-UI-01 says the interface MUST be YEV
source, and two readings of that are possible: the interface is written in a syntax this part
defines - the proposed form of §19.3 - or it is written as values and functions in the language,
with the component tree a value the program builds. The first reading needs this part to define the
syntax before anything can read it, and no compiler in this tree does; the second is the one phase
16 builds, because it can be held by tests from this tree today. The alternative is named here so it
is not lost: if this syntax is defined, a parser, a checker rule, a lowering and a formatter rule
follow it, and the component library keeps the values it has. What phase 16 delivers of the
catalogue in §19.2 - 80 entries, 79 distinct names, because `SafeArea` appears under two categories -
is stated as a list in `docs/bootstrap/ui-catalog.txt` rather than as a count - this paragraph
pointed at a list "under YEV-UI-02", and there is no list under YEV-UI-02; the requirement is four
sentences and no table - and the engines of part 18 that an interface needs are the twenty §18.1
names as not built. This part is Phase 16 in
[../ROADMAP.md](../../ROADMAP.md).

**What "delivered" means in that list.** A component is delivered when a library function answers
its tag: `column_tag()` answers `"Column"`, which is a name a tree can carry and the render can
print, and not behaviour. No delivered component lays out, styles or handles input; the catalogue's
third column names the function so that the difference is readable rather than implied.
