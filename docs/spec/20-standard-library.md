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
| `yev.collections` | `count`, `contains`, `first`, `last`, `appended`, `sum`, `map`, `filter`, `any`, `all`, `fold` | `len`, `push`, indexing and function values, which are built into the language |
| `yev.math` | `absInt`, `absFloat`, `minInt`, `maxInt`, `clampInt`, `signInt` | comparison and negation, which the language has |
| `yev.text` | `length`, `contains`, `startsWith`, `endsWith`, `trim` | `text_length`, `text_slice` and `text_byte`, which are built into the language |

A name the project itself holds is the project's: the library fills a module name the
project does not have, and never replaces a module it has. A project that writes
`src/yev/math.yev` therefore runs its own `yev.math`, and an import of a name the project
lacks still reaches the library.

A library module's own import is read the same way, because one name means one thing in a
program. If a library module ever imports another and the project holds that name, the
project's module answers, and the library is written against what the project declares: a
name the project's module does not declare is refused at the import that asks for it, and
nothing silently reaches a second copy of a module the project has replaced. Replacing a
library module is therefore a whole replacement rather than a patch over part of one. No
library module imports another today; the rule is stated here and two project tests hold
it, one with the library's two modules and one with the project's module answering for the
library's import.

`yev.text` counts and cuts bytes, because that is what the language's text builtins do
(part [09](09-object-model.md) §9.4): `length("é")` is 2, and `trim` removes the four
one-byte spaces it names (space, tab, line feed, carriage return) and no other space in
Unicode. `contains`, `startsWith` and `endsWith` compare bytes with `text_byte` and answer
a `Bool`; none of them fails, and none of them cuts the text, so a text that is not ASCII
is searched like any other. A byte comparison answers what a character search would,
because in UTF-8 a character begins with a byte that no continuation byte equals, so a
match cannot start in the middle of a character. What §20.2 lists beyond these five
(`replace`, `split`, `join`, `toUpper`, `toLower`, `normalize`, `parseInt`, `parseFloat`,
`format`, `graphemes`) needs the character tables and the `Result` of YEV-STD-02, and is
not built.

`map`, `filter`, `any`, `all` and `fold` take a function value and are written for any
type, because none of them needs to compare two values: a function value carries the types
it takes and answers (part 07 §7.2), so `map<T, U>(items: List<T>, f: (T) -> U) -> List<U>`
is one function for every pair of types.

Two limits are the language's, not the library's, and each is written where it bites: a
`contains` over a list of any type waits for a trait that compares two values, and the
library carries none yet. `where` can ask a type parameter for a trait (part 07 §7.4), but
no trait here declares equality, so `contains` takes a list of integers and `yev.math` has
one function per type (`absInt`, `absFloat`). The same limit decides what a collection
function may do: `filter`, `any`, `all` and `fold` ask the caller's function and never
compare, which is why they are written for any type and `contains`, `sorted`, `distinct`
and `binarySearch` are not. The other limit is that a function that returns a value the
caller may not have (`first`, `last`) returns `?T`, which `print` does not write, so a
program writes `?? 0` or checks it first.

Everything else in this part is not built: the rest of `yev.collections` (`flatMap`,
`reduce`, `groupBy`, `sorted`, `distinct`, `zip`, `chunked`, `binarySearch`, and a
`contains` over any type), the rest of `yev.math` (`floor`, `ceil`, `round`, `sqrt`,
`pow`, the trigonometric functions, `random` and the rest), the rest of `yev.text`, and
`yev.core`, `yev.time`, `yev.io` beyond the file handles of part 11, `yev.net`, `yev.json`,
`yev.data`, `yev.crypto`, `yev.security`, `yev.concurrent`, `yev.storage`, `yev.db` and the
rest. Each is a promise a command in this repository would have to prove, and none of them
has one yet.
