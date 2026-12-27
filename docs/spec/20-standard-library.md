# 20 — The standard library and its function catalogue

**Status:** provisional. Every signature in this part is a proposal from the source
document, which states that the signatures are preliminary and must be fixed more
precisely in a separate API specification before they become part of release 1.0.
**Merged from:** Draft §20, §20.1–§20.17.

**YEV-STD-01.** Every function in the system library MUST document its effect, its
errors, its approximate cost, and its permission requirements if it has any.

The packages below are the proposed public package and function names.

## 20.1 yev.core — fundamental types and operations

| Name | Proposed signature | Description |
| --- | --- | --- |
| `typeOf` | `typeOf(value: Any) -> TypeInfo` | Type information at compile time or run time according to the build mode. |
| `clone` | `clone<T>(value: T) -> T` | Explicit deep copy of copyable types. |
| `drop` | `drop<T>(value: Owned<T>) -> Unit` | Explicit release of the resource or ownership when needed. |
| `assert` | `assert(condition: Bool, message: String?) -> Unit` | Assert a programming condition. |
| `panic` | `panic(message: String) -> Never` | End the path because of an unrecoverable defect. |
| `identity` | `identity<T>(value: T) -> T` | Return the value unchanged. |
| `swap` | `swap<T>(left: Ref<T>, right: Ref<T>) -> Unit` | Swap two mutable values. |
| `default` | `default<T: Default>() -> T` | Create the default value of a type that implements `Default`. |

## 20.2 yev.text — text and encoding

`length`, `contains`, `startsWith`, `endsWith`, `replace`, `split`, `join`, `trim`,
`toUpper`, `toLower`, `normalize`, `parseInt`, `parseFloat`, `format`, `graphemes`.

Notable signatures: `length(text: String) -> Int` returns the number of units
according to a declared definition, with a separate interface for grapheme length;
`split(text: String, separator: String) -> List<String>`;
`join(parts: Iterable<String>, separator: String) -> String`;
`toUpper(text: String, locale: Locale?) -> String`;
`normalize(text: String, form: UnicodeForm) -> String`;
`parseInt(text: String) -> Result<Int64, ParseError>`;
`format(template: String, values: Map<String, Any>) -> String`;
`graphemes(text: String) -> Iterator<String>`.

**YEV-STD-02.** Text-to-number conversion MUST return a `Result`. There MUST be no
implicit conversion from text to a number.

**YEV-STD-16.** `float_parse(text: String) -> ?Float64` answers the nearest `Float64` to
the decimal the text holds, and `none` when the text names no value the type can hold.
A decimal is an optional sign, digits with an optional point, and an optional exponent
that carries a sign of its own and at least one digit; nothing else is one, so `inf`,
`infinity`, `nan` and every other spelling of a value that is not written as digits
answer `none`, and so does a decimal whose nearest float is outside the finite range.
The optional is the answer because the question is about the text: a lexer gives this
function the source it is reading, and "this text names no value I can hold" is what
it needs in order to report a diagnostic about the source. This is not the fault of
part 07 YEV-TYPE-20, which is about a computation whose result leaves the finite range:
a conversion that cannot answer is an optional with no answer, not a run that stops.
The edges are held by one table, byte for byte: the largest value and the next decimal
past it, `1e400` in both signs, the smallest subnormal from either side of the digit
string that names it, and the spellings above. The table holds the interpreter today.
The compiled path does not emit a parse yet: a native build refuses this construct by
name, `YEV5028`, and when the back end emits the runtime's own parse the same table
runs there and holds the two paths to each other.

**YEV-STD-14.** Two texts join with `+`, answering a new text whose bytes are the
left text's bytes followed by the right text's. The operands are unchanged, and the
answer is allocated: a join costs the length of both texts, not a share of one. `+` is
the only arithmetic operator that takes two texts. In this build a join allocates the
eight bytes that carry the answer's length and then the two runs, and nothing is freed,
so the number of joins one run can make is bounded by the arena: 466,000 joins of a
three-byte and a seven-byte text complete and 466,100 stop with `YEV5029`, measured on
the machine that runs the suite (Intel Xeon 6975P-C, one vCPU, the back end's 8 MiB
arena), which is 18 bytes a join against 8,388,608. A program that joins a growing line
one piece at a time therefore costs the square of the line's length in the arena, and
the lexer in YEV joins each line once.

**YEV-STD-15.** Two texts compare with `==` and `!=`, byte for byte: the answer is
true when the two hold the same bytes in the same order, and no other comparison
operator takes two texts. `==` and `!=` are defined for values of any one type, and
their meaning for texts is the bytes they hold.

## 20.3 yev.collections — collections

`map`, `filter`, `flatMap`, `reduce`, `fold`, `first`, `last`, `any`, `all`,
`groupBy`, `sorted`, `distinct`, `zip`, `chunked`, `binarySearch`.

Examples of the proposed signatures: `map<T, U>(items: Iterable<T>, f: (T) -> U) ->
List<U>`; `reduce<T>(items: Iterable<T>, f: (T, T) -> T) -> Option<T>`;
`fold<T, A>(items: Iterable<T>, initial: A, f: (A, T) -> A) -> A`;
`groupBy<T, K>(items: Iterable<T>, key: (T) -> K) -> Map<K, List<T>>`;
`binarySearch<T: Comparable>(items: SortedList<T>, value: T) -> SearchResult`.

## 20.4 yev.math — mathematics

`abs`, `min`, `max`, `clamp`, `sign`, `floor`, `ceil`, `round`, `trunc`, `sqrt`,
`pow`, `exp`, `ln`, `log10`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan2`,
`radians`, `degrees`, `lerp`, `random`, `randomInt`, `isFinite`, `isNaN`.

## 20.5 yev.time — time and dates

Types: `Instant`, `LocalDate`, `LocalTime`, `DateTime`, `Duration`, `Period`,
`TimeZone`, `Clock`, `Timer`, `Stopwatch`.
Functions: `now`, `monotonicNow`, `parseDate`, `formatDate`, `add`, `between`,
`sleep`, `timeout`.

**YEV-STD-03.** Wall-clock time MUST be separated from the monotonic clock, and the
time-zone description MUST be explicit.

## 20.6 yev.io — files and directories

`readText`, `readBytes`, `writeText`, `writeBytes`, `exists`, `copy`, `move`,
`delete`, `list`, `createDirectory`, `watch`.

Signatures such as `readText(path: Path) throws -> String`,
`writeBytes(path: Path, data: Bytes) throws -> Unit`,
`list(directory: Path) throws -> List<FileInfo>`,
`createDirectory(path: Path, recursive: Bool) throws -> Unit`,
`watch(path: Path) -> Stream<FileEvent>`.

## 20.7 yev.net — networking and the web

Types: `Url`, `HttpClient`, `HttpRequest`, `HttpResponse`, `Headers`, `CookieJar`,
`WebSocket`, `Socket`, `TlsConfig`, `NetworkError`.
Functions: `get`, `post`, `send`, `openWebSocket`, `download`, `upload`,
`resolveHost`, `listen`, `connect`.

**YEV-STD-04.** TLS MUST be enabled by default, and production settings MUST NOT
provide a way to disable certificate verification.

## 20.8 yev.json and yev.data — data and serialisation

`parseJson`, `stringifyJson`, `encode`, `decode`, `validate`, `parseCsv`,
`writeCsv`, `parseXml`, `serialize`.

**YEV-STD-05.** Data that does not match the schema MUST be rejected rather than
having its fields silently dropped, with a clear policy for extra fields.

## 20.9 yev.crypto and yev.security — cryptography and secrets

`hash`, `hmac`, `randomBytes`, `encrypt`, `decrypt`, `sign`, `verify`,
`secureCompare`, `secureStore.put`, `secureStore.get`.

**YEV-STD-06.** The algorithms MUST be based on audited system cryptographic
providers or trusted libraries. YEV MUST NOT design its own encryption algorithm.

## 20.10 yev.concurrent — concurrency

`spawn`, `join`, `cancel`, `withTaskGroup`, `channel`, `select`, `withTimeout`,
`mutex`, `lock`, `unlock`, `atomicLoad`, `atomicStore`, `stream`.

**YEV-STD-07.** The memory model and atomic ordering MUST be fixed in a separate
reference document.

## 20.11 yev.storage and yev.db — databases and storage

Types: `Database`, `Connection`, `Query`, `Row`, `Transaction`, `Migration`,
`KeyValueStore`, `SecureStore`, `Cache`.
Functions: `connect`, `query`, `execute`, `transaction`, `commit`, `rollback`,
`migrate`, `preferences.get`, `preferences.set`, `cache.get`, `cache.set`.

**YEV-STD-08.** The database layer MUST support different DB drivers and MUST NOT
bind the language to one database engine.

## 20.12 yev.ui — user interfaces

Components: `App`, `Screen`, `Component`, `Column`, `Row`, `Stack`, `Grid`, `Text`,
`Button`, `Icon`, `Image`, `TextField`, `SecureField`, `Checkbox`, `Toggle`,
`RadioGroup`, `Slider`, `Progress`, `ListView`, `Table`, `Dialog`, `Sheet`, `Menu`,
`NavigationStack`, `TabView`, `ScrollView`, `Canvas`.
Events: `onTap`, `onLongPress`, `onChange`, `onSubmit`, `onFocus`, `onBlur`,
`onAppear`, `onDisappear`.
Design properties: `padding`, `margin`, `width`, `height`, `minSize`, `maxSize`,
`alignment`, `spacing`, `background`, `border`, `radius`, `shadow`, `opacity`,
`font`, `color`, `accessibilityLabel`.

## 20.13 yev.graphics — graphics

Types: `Canvas`, `Path`, `Paint`, `Brush`, `Shader`, `Texture`, `Bitmap`, `Mesh`,
`Material`, `Camera`, `Scene`, `Transform`, `Color`, `Gradient`.
Functions: `drawLine`, `drawRect`, `drawCircle`, `drawPath`, `drawImage`,
`drawText`, `createShader`, `loadTexture`, `setTransform`, `beginFrame`,
`endFrame`.

**YEV-STD-09.** The first release starts with two-dimensional drawing. 3D is
treated as a separate later stage.

## 20.14 yev.media and yev.device — media and the device

`ImageDecoder.decode`, `ImageEncoder.encode`, `AudioPlayer.play`, `.pause`, `.stop`,
`AudioRecorder.start`, `.stop`, `VideoPlayer.open`, `.play`, `.pause`,
`VideoEncoder.encode`, `Camera.capture`, `MediaPicker.pick`, `location.current`,
`camera.request`, `sensors.subscribe`, `haptics.vibrate`, `clipboard.read`,
`clipboard.write`, `share.open`, `notifications.schedule`,
`biometrics.authenticate`, `device.info`.

**YEV-STD-10.** Every one of these interfaces is subject to system permissions and
the user's consent.

## 20.15 yev.test and yev.log — testing and observability

`test`, `suite`, `assertTrue`, `assertFalse`, `assertEqual`, `assertThrows`,
`assertSnapshot`, `propertyTest`, `fuzz`, `benchmark`, `mock`, `fake`, `fixture`,
`Logger.trace`, `.debug`, `.info`, `.warn`, `.error`, `Metrics.counter`, `.gauge`,
`.histogram`, `Trace.start`, `.span`, `.end`.

**YEV-STD-11.** Logs MUST support hiding secrets and sensitive data.

## 20.16 yev.localization — localisation and accessibility

`tr`, `plural`, `locale.current`, `formatNumber`, `formatCurrency`, `formatDate`,
`direction`, `accessibleLabel`, `announceForAccessibility`.

**YEV-STD-12.** RTL, text shaping, and the differences in plural rules, dates and
numbers MUST be supported.

## 20.17 Future specialised packages

`yev.ai`, `yev.ml`, `yev.game`, `yev.audio`, `yev.video`, `yev.geo`, `yev.vision`,
`yev.server`, `yev.cloud` may be added.

**YEV-STD-13.** These packages do not enter the minimum standard library until a
need is proven and the API, the dependency policy, the licence and the security are
stable.

## 20.18 The implemented subset

The build carries a standard library as YEV modules, and reads one the way it reads a
module of the project: `import yev.collections.{sum};` resolves against the library
when the project does not hold a module by that name. A library module is one more module
in the merged program, so a name in it resolves, hides and is refused exactly as a name
in a project's own module is, and `pub` means there what it means everywhere else.

What the build carries today:

| Module | Functions | What they are written on |
| --- | --- | --- |
| `yev.core` | `identity`, and the traits `Eq` and `Ord`, each with an extension for every integer type and every float type the language has, `Eq` for `String` and `Bool` too | `where`, traits, `==` and `<`, which the language has |
| `yev.collections` | `count`, `contains`, `first`, `last`, `appended`, `sum`, `map`, `filter`, `any`, `all`, `fold`, `reduce`, `distinct`, `sorted`, `flatMap`, `zip`, `chunked` | `len`, `push`, indexing, function values and `yev.core`'s `Eq` and `Ord`, which the language has |
| `yev.math` | `absInt`, `absFloat`, `minInt`, `maxInt`, `clampInt`, `signInt` | comparison and negation, which the language has |
| `yev.text` | `length`, `contains`, `startsWith`, `endsWith`, `trim`, `split`, `join`, `replace` | `text_length`, `text_slice` and `text_byte`, which are built into the language |

A name the project itself holds is the project's: the library fills a module name the
project does not have, and never replaces a module it has. A project that writes
`src/yev/math.yev` therefore runs its own `yev.math`, and an import of a name the project
lacks still reaches the library.

A library module's own import is read the same way, because one name means one thing in a
program. `yev.collections` imports `yev.core` for `Eq`, so when a project holds
`src/yev/core.yev` its module answers for the library too, and the library is written
against what the project declares: a name the project's module does not declare is refused
at the import that asks for it, and nothing silently reaches a second copy of a module the
project has replaced. Replacing a library module is therefore a whole replacement rather
than a patch over part of one. Three project tests hold the rule: one with a library of two
modules where the second imports the first, one with the project's module answering for
that import, and one where a project's own `yev.core` answers for `yev.collections`.

`read_bytes(path: String) -> ?List<Int64>` answers the bytes of the file the path names, and `none`
when the file cannot be read. It answers bytes and not text because a compiler reads bytes and decides
what they mean: a primitive that decoded the file first would put that decision in the wrong place, and
would have to say what it does with a file that is not UTF-8 at all. It answers an optional because a
missing file is ordinary rather than a mistake: a program that reads a path it was given has to handle
the file not being there, and `?T` is how this language says that, so the call site says what it does
instead of the run stopping. It arrived in phase 13 as a prerequisite of the bootstrap, whose second
item is a compiler written in YEV that has to read a source file before it can do anything with it. The
file builtins before it read a file the program had opened (`open`, `read_text`), which is a resource
rule the bootstrap does not need and cannot use from a program with no scope to open one in.

`yev.text` counts and cuts bytes, because that is what the language's text builtins do
(part [09](09-object-model.md) §9.4): `length("é")` is 2, and `trim` removes the four
one-byte spaces it names (space, tab, line feed, carriage return) and no other space in
Unicode. `contains`, `startsWith` and `endsWith` compare bytes with `text_byte` and answer
a `Bool`; none of them fails, and none of them cuts the text, so a text that is not ASCII
is searched like any other. A byte comparison answers what a character search would,
because in UTF-8 a character begins with a byte that no continuation byte equals, so a
match cannot start in the middle of a character. `split` cuts at each place the separator appears and
`join` puts it between two parts and nowhere else; a separator of nothing cuts nowhere, so
`split` answers the text itself rather than one part per byte, which is the reading a caller
means. What §20.2 lists beyond these seven (`replace`, `toUpper`, `toLower`, `normalize`,
`parseInt`, `parseFloat`, `format`, `graphemes`) needs the character tables, a `Result`
(YEV-STD-02) or a format language, and is not built.

`map`, `filter`, `any`, `all` and `fold` take a function value and are written for any
type, because none of them needs to compare two values: a function value carries the types
it takes and answers (part 07 §7.2), so `map<T, U>(items: List<T>, f: (T) -> U) -> List<U>`
is one function for every pair of types.

`yev.core` carries equality as a trait, `Eq`, because a generic function may ask a type for
a comparison but the language does not decide one for a type parameter on its own (part 07
§7.4). That is what makes `contains` and `distinct` generic: they ask `where T: Eq` and the
type answers. An extension has to be written for one type at a time, and this module writes
it for every type the language gives a width or a value to: the ten integer types, the three
float types, `String` and `Bool`.

`==` holds for more types than that, because equality is structural (YEV-TYPE-13), and those
types do not satisfy `Eq` yet. An extension names one type and no type arguments, so
`extension List<Int64>: Eq` is refused where it is read (`YEV2005`), which leaves a list, an
option and a result without one; and a program's own `struct` or `enum` can answer it by
writing the extension itself, which the library cannot do for a type it has not seen. A type
that has not answered is refused where a function asks it for equality (`YEV3080`), which is
the honest outcome: the type does not say it can be compared. `yev.math` keeps one function
per numeric type for the same reason.

`yev.core` carries ordering too: `Ord { fn less(value: Self, other: Self) -> Bool; }`,
answered for the ten integer types and the three float types and for nothing else, because
text has equality and no ordering (part 07 §7.9, YEV-TYPE-14) and a trait that covered text would
state a rule the language has not. `sorted<T>(items: List<T>) -> List<T> where T: Ord` is written on it, keeps
the order of two values that are neither less than the other, and refuses a list of text at
the call site (`YEV3080`) rather than ordering it by a rule nobody wrote. It is a selection
sort: `n` values cost up to `n` times `n` comparisons and a new list, which is what its cost
note says.

Three functions of §20.3 are not built, and the reason each is not is the language's.
`binarySearch` needs a list whose order the type records, and the build has no such type: a
`List<T>` does not carry the fact that it is sorted, so a search over one would be a promise
the type does not keep. `groupBy` needs a `Map` whose key type is a type parameter, and a key
must obey YEV-TYPE-15 (no float, no collection), which is a rule about the key rather than
about the collection, so a generic `groupBy` cannot state it. `reduce` is `fold` whose answer
is `?A`, and a program that wants that writes `fold` and checks the answer.

Three things §20.2 asks for wait on the language rather than on the library, and each is
named with the refusal that says so. `parseInt` and `parseFloat` would return
`Result<Int64, ParseError>` (YEV-STD-02), and a program cannot read that result: `match` has
no case to write for it, because `ok` and `Ok` are not cases of `Result` (`YEV3037`), so the
error could never be told apart from the number. `floor`, `ceil`, `round` and `trunc` would
turn a float into a whole number, and the language does not convert one into the other
(`YEV3016`). Text ordering, which `sorted` would need to sort text, is refused by YEV-TYPE-14.

A function that returns a value the caller may not have (`first`, `last`, `reduce`) returns
`?T`, and this build reads one with `?? <default>`: `match` has no case for `some` or `none`
either (`YEV3037`), so a program that needs to tell the two apart waits for the pattern that
says so.

Everything else in this part is not built: the rest of `yev.collections` (`groupBy`,
`binarySearch`), the rest of `yev.core` (`typeOf`, `clone`, `drop`, `swap`, `default`), the
rest of `yev.math` (`floor`, `ceil`, `round`, `sqrt`, `pow`, the trigonometric functions,
`random` and the rest), the rest of `yev.text` (`toUpper`, `toLower`, `normalize`, `parseInt`,
`parseFloat`, `format`, `graphemes`), and `yev.time`, `yev.io` beyond the file handles of part
11, `yev.net`, `yev.json`, `yev.data`, `yev.crypto`, `yev.security`, `yev.concurrent`,
`yev.storage`, `yev.db` and the rest. Each is a promise a command in this repository would
have to prove, and none of them has one yet.
