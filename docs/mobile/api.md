# The mobile API surface, fixed before it is implemented

**Status: a specification, not an implementation.** Part 32 §32.7 names eighteen interfaces as
"preliminary design names" and YEV-MOB-15 requires that "the signatures, the error types and the
cancellation policies MUST be fixed in a separate API specification before implementation". This is
that document. Nothing here is a library function in this tree; `bootstrap/mobile/` holds the
capability seam, the permission broker, the lifecycle contract and the data policy, and none of
those is one of the eighteen.

Each entry gives four things, and the test beside this file holds the document to §32.7's table:
the interface as §32.7 writes it, the YEV signature that would implement it, the error type it
answers, and what cancelling it means.

## The error type

One type for every interface, because §32.7's "expected behaviour" column keeps naming the same
outcomes - a refusal, a cancellation, an absence, a failure - and YEV-MOB-01 requires every
operation to answer one of five results explicitly:

```
enum Outcome {
    Done(value: Int64),
    Refused(code: Int64),
    Cancelled,
    Unavailable(reason: Int64),
    Failed(code: Int64),
}
```

The payload of `Done` is one thing - the identifier the platform returns - and the rows below name
what that identifier refers to in each case: a session, a count of references, a connection, a
subscription, a handle, an operation, a status. The word in the row says what the number means; the
type says it is a number, because a platform returns one.

Three of the eighteen are not operations and do not answer `Outcome`: `App.lifecycle()` answers
the phases themselves, `Device.capabilities()` answers the seam's struct of function values, and
`Permissions.request()` answers the broker's `Answer` of §32.2, which is the permission answer and
not an operation result. YEV-MOB-01's five results apply to operations, and those three are the
values a caller asks about rather than work it asks for.

## The cancellation policy

Three policies, named once and referenced by each entry:

- **immediate** - the call returns `Cancelled` and nothing else happens; the work either never
  started or is stopped before it has an effect the caller can see.
- **bounded** - the call stops at its next checkpoint and answers `Cancelled`; the caller must
  assume a partial effect and read the result before acting on it.
- **none** - the call cannot be cancelled once it starts, and saying so is part of the contract
  rather than an omission.

## The eighteen

| Interface | YEV signature | Answers | Cancellation |
| --- | --- | --- | --- |
| `App.lifecycle()` | `fn lifecycle() -> List<Phase>` | the seven phases of §32.4 | none |
| `App.saveState(key, value)` | `fn save_state(key: String, value: String) -> Outcome` | `Done(0)` when stored, `Failed` when the store is full | immediate |
| `Permissions.request(capability, reason)` | `fn request(capability: String, reason: String) -> Answer` | the broker's `Answer` of §32.2 | immediate |
| `Device.capabilities()` | `fn capabilities() -> Capabilities` | the seam's struct of function values | none |
| `Camera.open(configuration)` | `fn camera_open(configuration: Int64) -> Outcome` | `Done(session)` or `Refused`/`Unavailable` | bounded |
| `MediaPicker.select(options)` | `fn media_select(options: Int64) -> Outcome` | `Done(count)` of references, `Refused` when the person declines | immediate |
| `Location.current(options)` | `fn location_current(options: Int64) -> Outcome` | `Done(age_in_seconds)` with the accuracy the fix had | bounded |
| `Sensors.subscribe(type, rate)` | `fn sensors_subscribe(kind: Int64, rate: Int64) -> Outcome` | `Done(subscription)`, `Unavailable` when the device has none | immediate |
| `Biometric.authenticate(reason)` | `fn biometric_authenticate(reason: String) -> Outcome` | `Done(0)`, `Refused`, `Cancelled` when the person dismisses it | immediate |
| `Notifications.requestAuthorization()` | `fn notifications_request_authorization() -> Outcome` | the permission state, as `Done`/`Refused` | immediate |
| `Background.schedule(task, policy)` | `fn background_schedule(task: Int64, policy: Int64) -> Outcome` | `Done(identifier)`; never a promise of when it runs (YEV-CLAIM-01) | immediate |
| `Database.open(schema, options)` | `fn database_open(schema: String, options: Int64) -> Outcome` | `Done(connection)`, `Failed` when the schema does not match | bounded |
| `Network.request(request)` | `fn network_request(request: Int64) -> Outcome` | `Done(status)`, `Unavailable` when there is no route | bounded |
| `Sync.enqueue(change)` | `fn sync_enqueue(change: Int64) -> Outcome` | `Done(operation)`, `Unavailable` when the queue is full | immediate |
| `Accessibility.describe(element, label)` | `fn accessibility_describe(element: Int64, label: String) -> Outcome` | `Done(0)` | none |
| `Haptics.perform(pattern)` | `fn haptics_perform(pattern: Int64) -> Outcome` | `Done(0)`, `Unavailable` when the device has no haptics | immediate |
| `AI.loadModel(model, options)` | `fn ai_load_model(model: String, options: Int64) -> Outcome` | `Done(handle)`, `Unavailable` when the model does not fit | bounded |
| `Diagnostics.capture(event)` | `fn diagnostics_capture(event: Int64) -> Outcome` | `Done(0)`; sensitive fields are hidden before the event leaves | none |

## What this document does not do

It does not implement any of the eighteen, and it does not claim that the signatures above are the
ones that will ship: YEV-MOB-15 requires them fixed before implementation, and fixing them is what
this document does. A signature that changes after this file exists is a change to this file first.

It also does not settle what §32.7 leaves open - the shape of `configuration`, `options`, `request`
and `event` above are `Int64` placeholders because §32.7 names the boundary and not the payload.
