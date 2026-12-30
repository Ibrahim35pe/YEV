# Which components this library delivers, and why the rest are not

**A decision, with a reason per component.** `docs/bootstrap/ui-catalog.txt` names all 79 components of
part 19 §19.2 and says which are delivered, and it has never said why one is not. Without that the
list is a count rather than a claim: a reader cannot tell a component the library cannot express from
one nobody has written yet. This document states one rule, applies it to all 79, and names the
components whose status would change under the other rule a reader might expect.

**The stage is not closed.** This is the decision that opens item 7's second half. The deliveries it
names are the work, and the stage closes when they are in and the final review has run.

## The rule

**The library delivers the whole of what a component shows, in text and structure, and a value the
reader sets is not in the tree, so it is not delivered.**

That is the principle, and the three clauses below are how it is applied - each refuses a different
thing, and each can be checked against the tree and the render:

- **the library builds it as a node** - a container whose content is its children, or a leaf whose
  content is one text or nothing. `bootstrap/ui/element.yev` has exactly those two constructors.
- **the render shows it from the tree alone** - `render_text` reads the node and writes what is there,
  with nothing else running.
- **what it shows does not wait** - not for an event that puts content in, not for a host the program
  runs inside, not for a drawing surface.

The distinction that decides the borderline, in two sentences: a component shows either **a value the
reader sets through a control** - a text field, a slider, a picker, a toggle - or **children the tree
holds**. For the second kind the reader's action picks which children, and the tree shows that
selection, which is the whole of what the state looks like; for the first the value itself is what it
shows, and the value is not in the tree.

The rule is deliberately not "can a function return the component's name": every one of the 79 could
have a `fn x_tag()` today, and that would be 79 lines of nothing.

## The reasons

Seven reasons, and every not-delivered component carries exactly one. The table below has eight rows;
the last is the delivered count, which is a state and not a reason.

| Reason | Components |
| --- | --- |
| `needs-an-event` | 12 |
| `needs-an-input` | 14 |
| `needs-a-host` | 5 |
| `needs-a-drawing` | 2 |
| `needs-an-engine` | 3 |
| `needs-a-router` | 1 |
| `needs-a-theme` | 6 |
| - | 5 delivered |

What each reason means, and what would change it:

- **`needs-an-event`** - what it shows is not in the tree until something happens: a click, a hover, a
  presentation, a raise. A `Menu` is structure and text, and it is still not deliverable, because the
  tree that shows it does not exist until an event makes it. What would change it: an event model in
  the language, which is the same question as events in general and not a UI question.
- **`needs-an-input`** - what it shows is a value the reader set: text typed into a field, a toggle's
  position, a slider's number. A separate reason from `needs-an-event` because it needs more than
  events: the language would have to carry the value too, and the library would have to read it back.
- **`needs-a-host`** - it is a surface the program runs inside rather than a node in a tree.
- **`needs-a-drawing`** - what it shows is drawn: pixels, a canvas. A text render has no drawing.
- **`needs-an-engine`** - it needs one of the engines part 18 names, and §18.3 says none exists.
- **`needs-a-router`** - a mapping from a name to a destination, not a node.
- **`needs-a-theme`** - a token set or a policy, and no render in this library reads one.

## The 79, one row each

| Component | Category (§19.2) | Status | Why |
| --- | --- | --- | --- |
| `Column` | Layout | delivered | a container; the render shows its children |
| `Row` | Layout | delivered | a container |
| `Stack` | Layout | expressible | a container |
| `Grid` | Layout | expressible | a container |
| `Flow` | Layout | expressible | a container |
| `Wrap` | Layout | expressible | a container |
| `Spacer` | Layout | expressible | a leaf with nothing in it; the render shows a gap |
| `Divider` | Layout | expressible | a leaf with nothing in it; the render shows a line |
| `ScrollView` | Layout | expressible | a container; it shows children and the tree holds which are in view |
| `Scroll` | Layout | expressible | a container |
| `Overlay` | Layout | expressible | a container |
| `SafeArea` | Layout | expressible | a container with an inset value |
| `Text` | Text | delivered | a leaf; the render shows its text |
| `RichText` | Text | expressible | a leaf whose content is text with spans |
| `Label` | Text | delivered | a leaf; the render shows its text |
| `SelectableText` | Text | needs-an-event | the selection is an event, and without it the node shows the same text a `Text` does |
| `Icon` | Text | expressible | a glyph is a character: the render shows it as text |
| `Badge` | Text | expressible | a leaf; a count or a word |
| `Button` | Input | delivered | a leaf; the render shows its label, and the click is not part of what it shows |
| `TextField` | Input | needs-an-input | what it shows is the value typed into it, and the language carries no input |
| `Input` | Input | needs-an-input | what it shows is the value typed into it |
| `TextArea` | Input | needs-an-input | what it shows is the value typed into it |
| `SecureField` | Input | needs-an-input | what it shows is the value typed into it |
| `Toggle` | Input | needs-an-input | what it shows is a value the reader sets |
| `Switch` | Input | needs-an-input | what it shows is a value the reader sets |
| `Checkbox` | Input | needs-an-input | what it shows is a value the reader sets |
| `Radio` | Input | needs-an-input | what it shows is a value the reader sets |
| `RadioGroup` | Input | needs-an-input | what it shows is the value its radios carry |
| `Slider` | Input | needs-an-input | what it shows is a value the reader sets by dragging |
| `Picker` | Input | needs-an-input | what it shows is a value the reader chooses |
| `DatePicker` | Input | needs-an-input | what it shows is a value the reader chooses |
| `TimePicker` | Input | needs-an-input | what it shows is a value the reader chooses |
| `SearchField` | Input | needs-an-input | what it shows is the value typed into it |
| `Form` | Input | expressible | a container |
| `ValidationMessage` | Input | expressible | a leaf; a sentence |
| `KeyboardHandling` | Input | needs-a-host | the keyboard belongs to the host |
| `Image` | Display | needs-a-drawing | what it shows is pixels, and a text render has no drawing |
| `Video` | Display | needs-an-engine | it needs the video engine part 18 names and this tree does not have |
| `Canvas` | Display | needs-a-drawing | it needs a drawing surface |
| `Progress` | Display | expressible | a percentage is a string: the render shows it as text |
| `Chart` | Display | needs-an-engine | it needs the chart engine |
| `MapView` | Display | needs-an-engine | it needs the map engine |
| `Avatar` | Display | expressible | initials are text: the render shows them |
| `EmptyState` | Display | expressible | a container with a message |
| `LoadingState` | Display | expressible | a container with a message |
| `Gesture` | Interaction | needs-an-event | a gesture is not a node at all; it is an event on one |
| `DragArea` | Interaction | needs-an-event | what it shows appears when a drag starts |
| `DropZone` | Interaction | needs-an-event | what it shows appears when a drag is over it |
| `Menu` | Interaction | needs-an-event | what it shows is not in the tree until a click puts it there |
| `ContextMenu` | Interaction | needs-an-event | what it shows is not in the tree until a second click puts it there |
| `Tooltip` | Interaction | needs-an-event | what it shows is not in the tree until a hover puts it there |
| `NavigationStack` | Navigation | expressible | a container; it shows children and the tree holds which one is on top |
| `TabBar` | Navigation | expressible | a container; it shows children and the tree holds the selection |
| `TabView` | Navigation | expressible | a container; it shows children and the tree holds the selection |
| `NavigationBar` | Navigation | expressible | a container |
| `AppBar` | Navigation | expressible | a container |
| `Drawer` | Navigation | expressible | a container; it shows children and the tree holds whether they are shown |
| `Route` | Navigation | needs-a-router | a mapping from a name to a destination, not a node |
| `Sheet` | Navigation | needs-an-event | what it shows is not in the tree until something presents it |
| `BottomSheet` | Navigation | needs-an-event | what it shows is not in the tree until something presents it |
| `Dialog` | Navigation | needs-an-event | what it shows is not in the tree until something presents it |
| `Toast` | Navigation | needs-an-event | what it shows is not in the tree until something raises it |
| `Snackbar` | Navigation | needs-an-event | what it shows is not in the tree until something raises it |
| `Card` | Containers | expressible | a container |
| `Panel` | Containers | expressible | a container |
| `List` | Containers | expressible | a container |
| `LazyList` | Containers | expressible | a container; laziness is how it is walked, not what it holds |
| `Table` | Containers | expressible | a container of rows of containers |
| `Collection` | Containers | expressible | a container |
| `StatusBar` | System | needs-a-host | it is the host's surface |
| `KeyboardAvoidance` | System | needs-a-host | it is the host's layout |
| `Window` | System | needs-a-host | the program runs inside it |
| `AppLifecycle` | System | needs-a-host | it is the host's events |
| `Theme` | Customisation | needs-a-theme | a token set no render in this library reads |
| `DesignTokens` | Customisation | needs-a-theme | a token set no render in this library reads |
| `Typography` | Customisation | needs-a-theme | a token set no render in this library reads |
| `ColorScheme` | Customisation | needs-a-theme | a token set no render in this library reads |
| `DynamicType` | Customisation | needs-a-theme | a policy for text size no render in this library reads |
| `DarkMode` | Customisation | needs-a-theme | a policy for colour no render in this library reads |

Counts: **5 delivered, 31 expressible, and 43 that
are not expressible for one of the seven reasons** - 12 + 14 + 5 + 2 + 3 + 1 + 6 = 43, and 5 + 31 + 43 = 79.

## What would change under the other rule, and why this one

The rule a first draft of this document used was a content test: delivered when the library can build
it as a node whose whole content is structure and text. It reads well and it does not hold, because
"content" means two things at once. Under it `Button` is delivered - its content is a label - while
`Tooltip` is refused, and a tooltip's content is a sentence that is also text. The difference between
them is not content: it is that a tooltip's sentence is not in the tree until a hover puts it there.
A rule that has to be read one way for `Button` and another way for `Tooltip` is two rules.

The three clauses above judge both by the same question - is what it shows in the tree, right now -
and the cost is paid openly in five rows that move:

- **`Tooltip`, `Menu`, `ContextMenu`, `Dialog`, `Sheet`, `BottomSheet`, `Toast`, `Snackbar`** move from
  deliverable to `needs-an-event`. A draft that read "its meaning is what a person does to it" refused
  them for the right reason and stated it as a judgement; the clause states it as a fact about where
  the content is.
- **`Icon`, `Progress`, `Avatar`** move the other way, from not expressible to deliverable. A glyph is a
  character, a percentage is a string, initials are initials - all three are text in a text render, and
  the draft's `content-not-text` reason was too wide. `Image` keeps the reason, renamed
  `needs-a-drawing`, because pixels are the thing a text render cannot show.
- **`SelectableText`** moves from `needs-interaction` to `needs-an-event`: without the selection it
  shows the same text a `Text` shows, so the selection is the whole of what is missing.

Under a meaning test - delivered when what a person does to it is not part of what it is - `Button`
would leave the delivered five, because a button without a click is a label. That is a defensible
reading, and this document does not take it: a button in a tree shows its label, and the library's
job is to show the tree, not to be the thing the label sits on. Choosing it would also empty the
delivered set down to `Column`, `Row`, `Text` and `Label`, which would say the library delivers no
control at all - true of a renderer, and not a useful line for a catalogue whose next question is
which controls to build.

## The rows a reader will argue with

Four components sit on the line, and each is here with the one line that put it where it is:

- **`Progress` is a percentage string.** What a bar shows is a number, and a number is text: the
  library builds a leaf whose value is `"60%"` and the render writes it. It is not a drawing until
  the design asks for the bar's pixels, and this library does not draw.
- **`Avatar` is initials.** What it shows is one or two characters and, in this library, nothing else.
  It becomes `needs-a-drawing` the day it is asked to show a photograph, and the row moves with the
  reason rather than ahead of it.
- **`Icon` is a glyph.** A glyph is a character in a text, so it is a leaf like `Text`. A symbol
  library would be a different claim; a character is this one.
- **`Button` is a label, not a press.** It is delivered because a button in a tree shows its label,
  and the press is not part of what the node shows. The 15 `needs-an-input` controls are on the other
  side for a reason that applies to them and not to it: what they show is a value, and the value the
  reader set is not in the tree - a toggle's position, a field's text, a scroll offset. A button
  carries no reader-set value; its label is the whole of it.

If a reader disagrees, these are the four lines to disagree with, and a disagreement here moves a row
and its count rather than the rule.

## What the next patch delivers

The 31 expressible components: a constructor each, a function named in
`docs/bootstrap/ui-catalog.txt`, a node in the sample tree so the render names it, a case that holds
that render, and its cost in the counters. The node in the sample tree is what ties a catalogue row to
something the library builds: without it, a delivered row asks only that a function of that name exists
somewhere, and swapping one delivered row's function for another existing one would pass.

The 43 stay named as not delivered, each with the reason above, and a case in
`ui_catalog.rs` refuses a row that names no reason.

## What this decision does not settle

- **Whether an engine should exist.** `needs-an-engine` and `needs-a-drawing` are reasons against this
  library, not against the language: part 18 names the engines and stage 18 is where they arrive.
- **Whether an event model should exist.** `needs-an-event` and `needs-an-input` are 26 of the 79
  between them, and they are the same question as events in the language. Nothing in this stage
  decides it.
- **Whether a theme should be a value.** `needs-a-theme` says no render reads a token set today.
