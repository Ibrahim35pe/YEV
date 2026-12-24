# 32 — The mobile platform: lifecycle, capabilities, data and release

**Status:** normative. **Merged from:** Mobile §6 (device capabilities and the
permission broker), §7 (data, networking and offline work), §8 (application lifecycle
and background work), §9 (on-device intelligence and media), §14 (the proposed API
surface), §17.1 (the reference application, also in part
[27](27-milestones-and-acceptance.md)), Appendix A (the extension list) and
Appendix B (what must not be claimed, also in part [01](01-vision-and-scope.md)).

The mobile interface engines are in part [19](19-user-interface.md), the mobile engine
grades in part [18](18-engines.md), the mobile packages in part
[15](15-packages-and-supply-chain.md), the mobile build and signing in part
[25](25-platform-targets-and-packaging.md), and the mobile security model in part
[24](24-security-privacy-and-accessibility.md). This part carries what remains: the
lifecycle, the capability layer, the data layer, the intelligence layer and the API
surface.

## 32.1 The device capability layer

Device capabilities are collected in one unified device capability layer and
implemented through platform-specific adapters.

**YEV-MOB-01.** Every operation MUST return an explicit result that includes success,
refusal, cancellation, unavailability or a system failure.

| Engine | The YEV functions required | Notes and constraints |
| --- | --- | --- |
| Camera | Detect cameras, preview, capture a photo, record video, flash, switch lens, choose quality. | The camera session, the surface, the preview, the lifecycle and the permissions MUST be managed. |
| Media and photo | Choose images and video, create and read thumbnails, read media information, share media. | The system picker is preferred where it suits, to reduce permissions. |
| Audio | Record and play, control the volume level, audio sessions, audio routing. | Interruption, audio focus and background policy behaviour MUST be shown. |
| Video | Play and stream video, subtitles, choose quality, basic processing. | Encoding and decoding SHOULD use the hardware where available. |
| Location | The current location, updates, the required accuracy, geofencing where the platform allows it. | Foreground and background location permissions are separate and requested when needed. |
| Maps | Display maps, markers, routes, choose a location. | May depend on an external map provider with its own keys and terms of use. |
| Sensors | Acceleration, rotation, heading, proximity, light, the available sensors. | Sensor availability and rates differ by device. |
| Bluetooth and NFC | Discover, connect, exchange data nearby, read and write NFC according to system support. | MUST NOT bypass background limits or pairing permissions. |
| Biometric authentication | Authenticate through the system interface with a secure fallback path. | The application MUST NOT handle raw fingerprint or face images. |
| Contacts and calendar | Read, create and choose contact and calendar items when allowed. | Offer a limited picker instead of requesting a blanket permission where possible. |
| Files and share | Open, save and share files, links and attachments through the system pickers. | Respect the access scope the user grants. |
| Haptics | Vibrations and haptic feedback and system patterns. | Respect user settings and hardware capability. |

## 32.2 The permission broker

**YEV-MOB-02.** The application MUST NOT call a permission directly from an engine.
Every request MUST pass through the permission broker, which reviews the reason for
use, the declaration in the application manifest, the current permission state and
whether the moment of the request is appropriate, and then returns the result.

**YEV-MOB-03.** The broker MUST distinguish these states: granted; refused; refused
with no further asking; limited or partial; unavailable; requires a system setting;
and request cancelled.

**YEV-MOB-04.** A permission MUST be requested at the moment of the functional need,
not at first launch without a reason.
**YEV-MOB-05.** The application SHOULD show the user an understandable reason before
requesting the permission where the platform allows it.
**YEV-MOB-06.** Refusing a permission MUST NOT be treated as a fatal application
error. The application offers an alternative or disables that feature alone.
**YEV-MOB-07.** Every sensitive use MUST be recorded in the application's permission
manifest and privacy review.

## 32.3 Data, networking and offline work

**The local database engine.** Provides local databases with clear transaction
interfaces, schema migrations, indexes, relations, safely parameterised queries and
database-size monitoring.

**YEV-MOB-08.** The developer MUST fix the encryption, backup and retention policy for
sensitive data.

**The secure storage engine.** Separates ordinary settings storage, file storage, and
sensitive secrets and tokens.

**YEV-MOB-09.** Encryption keys MUST be held through the system's secure key stores,
and secrets MUST NOT be written to logs or ordinary configuration files.

**The network engine.**

- HTTP and HTTPS, streaming upload and download, WebSocket where needed, and request
  cancellation.
- TLS by default, with certificate verification and no insecure default that
  disables it.
- Timeouts and considered retries with backoff and jitter.
- Treating connection state as an estimate, not a guarantee that a request will
  succeed.
- Chunked uploads and resumable downloads where the service supports them.
- The ability to monitor data consumption and to prefer limited or wireless networks.

**YEV-MOB-10.** Connection state MUST NOT be presented to the developer as a promise
that a request will succeed.

**The offline-first and sync engine.** Supports saving changes locally, a resumable
operation queue, safe synchronisation when the connection returns, and conflict
resolution specific to each data model.

**YEV-MOB-11.** A general rule such as "newest wins" MUST NOT be adopted for every
case. The conflict policy MUST be explicit and suited to the data.

## 32.4 The application lifecycle and background work

The lifecycle is a contract from the system, not absolute control over the
application. The system may stop the process, suspend it or end it to reclaim
resources, so the application MUST be able to save the necessary state and rebuild it
safely.

| State or event | The YEV behaviour required |
| --- | --- |
| Launch and resume | Minimal initialisation, safe state restoration, and no assumption that every service is ready. |
| Active and foreground | Allow interaction, interface updates and foreground work. |
| Inactive and transition | Stop sensitive interactions and save the temporary state that is needed. |
| Background and suspended | Stop unnecessary work, release resources, and complete only what is permitted. |
| Memory pressure | Reduce caches and media, and reload what can be rebuilt. |
| Process termination | Do not rely on guaranteed termination code; save state before the transition where possible. |
| Permission changed | Re-evaluate the application's capabilities and handle a permission being withdrawn while it runs. |

**YEV-MOB-12.** The background work scheduler MUST provide scheduling for short,
deferred or resumable tasks, with declared types such as content refresh, file upload,
local maintenance and completing a task the user started.
**YEV-MOB-13.** The task MUST be translated into the platform's model, and it MUST be
clear that the system decides when it runs and under what limits. YEV MUST NOT
guarantee continuous free execution in the background.

**A platform constraint that binds the design.** Android and iOS define the process
lifetime and the opportunities to run in the background. The unified YEV interface
MUST show those constraints instead of offering a false promise of continuous
background work.
## 32.5 Push notifications and deep links

- Register for notifications after appropriate consent, and manage and refresh tokens.
- Notification channels or categories, priorities and action interfaces where the
  system supports them.
- Handling the application being opened from a notification or a deep link, with
  verification of the parameters.
- Preventing highly sensitive data from appearing in notification text on the lock
  screen.

## 32.6 On-device intelligence and media

**The on-device AI engine.** Runs artificial-intelligence functions inside the
application on the phone when suitable resources are available: classification,
recognition of text, images and audio, and local summarisation.

- Detect the CPU, GPU and neural accelerator capabilities safely.
- Load models, verify their integrity, and manage their versions and sizes.
- Measure memory, heat and energy, and stop the task or reduce precision when
  necessary.
- Provide privacy interfaces that prevent local data being sent off the device
  without explicit permission.

**YEV-MOB-14.** The application MUST choose explicitly between local execution and a
remote service, and MUST announce any transfer of data to the network when it happens.

**Image and document processing.** Cropping, resizing, compression, metadata
extraction and optical character recognition where a suitable engine is available,
with protection of location metadata, faces and sensitive content according to the
user's settings.

**The media session engine.** Manages audio and video playback sessions,
interruptions, headphones, switching audio outputs, lock-screen controls where the
platform allows them, and stop and resume during calls or other applications.

## 32.7 The proposed mobile API surface

**YEV-MOB-15.** The names below are preliminary design names that show the service
boundaries and their responsibilities. They are not a declaration of implemented
libraries or a final language form. The signatures, the error types and the
cancellation policies MUST be fixed in a separate API specification before
implementation.

| The proposed YEV interface | Purpose | Expected behaviour |
| --- | --- | --- |
| `App.lifecycle()` | Obtain the lifecycle flow. | Emits the application and screen transitions with restoration information. |
| `App.saveState(key, value)` | Save restorable state. | Stores small, non-secret data under a restoration policy. |
| `Permissions.request(capability, reason)` | Request a permission or capability. | Returns the permission state and the reason for refusal if available. |
| `Device.capabilities()` | Inspect device capabilities. | Returns the list of device and platform capabilities and limits. |
| `Camera.open(configuration)` | Open a camera session. | Returns a session that can be closed and cancelled, with platform errors. |
| `MediaPicker.select(options)` | Choose images, video or files. | Returns limited access references instead of unnecessary copies. |
| `Location.current(options)` | Read the current location. | Returns the coordinates, accuracy, age and permission state. |
| `Sensors.subscribe(type, rate)` | Subscribe to a sensor. | Returns a cancellable data flow. |
| `Biometric.authenticate(reason)` | Authenticate through the system. | Returns success, cancellation, unavailability or failure. |
| `Notifications.requestAuthorization()` | Request notification permission. | Returns the permission state; the actual registration is separate. |
| `Background.schedule(task, policy)` | Schedule background work. | Returns an identifier and an approximate schedule, not a guaranteed time. |
| `Database.open(schema, options)` | Open a local database. | Returns a connection with transactions and migrations. |
| `Network.request(request)` | Send a network request. | Supports timeout, cancellation and a content stream. |
| `Sync.enqueue(change)` | Add a change to synchronisation. | Returns the operation identifier and its state. |
| `Accessibility.describe(element, label)` | Set an accessibility description. | Binds the name, value, role and state to the semantics tree. |
| `Haptics.perform(pattern)` | Run a haptic response. | Confirms availability or returns that the device does not support it. |
| `AI.loadModel(model, options)` | Load a local model. | Checks compatibility, memory and the model's source. |
| `Diagnostics.capture(event)` | Record a diagnostic event. | Hides sensitive fields and is subject to the consent policy. |

## 32.8 The extension list

The mobile extension document's appendix gives the complete list with grades. It is
reproduced here so the catalogue is complete in one place.

| Extension | Priority | Area |
| --- | --- | --- |
| Advanced Type Engine | P0 | Types and language |
| Meta Programming | P1 | Compile time and language |
| Static Analyzer | P0 | Security and quality |
| Contracts and Verification | P1 | Verification |
| Reflection and Serialization | P1 | Data |
| UI and Layout Engine | P0 | Interfaces |
| State and Navigation Engine | P0 | Application experience |
| Animation and Graphics | P1 | Media and interface |
| Accessibility Engine | P0 | Accessibility |
| Permission Broker | P0 | Permissions |
| Camera, Media, Files | P0 | Device |
| Location, Sensors, Bluetooth, NFC | P1 | Device |
| Biometric Authentication | P1 | Identity and security |
| Database and Secure Storage | P0 | Data |
| Network and Offline Sync | P0 | Connectivity |
| Lifecycle and Background Scheduler | P0 | Execution |
| Notifications and Deep Links | P0 | System interaction |
| On-Device AI | P2 | Artificial intelligence |
| Mobile Security and Privacy | P0 | Security |
| Test, Debug, Profile | P0 | Tools |
| Package Trust and SBOM | P0 | Supply chain |
| Build, Signing, Release | P0 | Distribution |

## 32.9 What must not be claimed about mobile

The five prohibitions are stated normatively in part
[01](01-vision-and-scope.md) as YEV-CLAIM-01 to YEV-CLAIM-05. They are repeated here
because they bind every mobile release note and store listing: no claim of continuous
background execution; no claim that every feature is available on every device; no
claim that one source produces one identical artefact for every platform; no claim
that official signing tools, developer accounts or store policies are unnecessary;
and no security or performance claim without documented tests on representative
devices.

## 32.10 Where the implementation stands

Nothing in this part exists. The bootstrap compiler has no lifecycle, no capability
layer, no permission broker, no local database, no network engine, no notification
handling and no device access of any kind: a YEV program reads one source file and
writes text. This part is Phase 17 in [../ROADMAP.md](../../ROADMAP.md), and it depends
on the interface framework of Phase 16 and on the native toolchain of Phases 11 to 13.
