# 21 — Interoperability and native boundaries

**Status:** normative. **Merged from:** Draft §21, §21.1–§21.5; §31.9 (independence
from source languages and FFI).

**YEV-INT-01.** A developer of an ordinary application MUST NOT need to import or
write Kotlin, Swift, C++ or Java to implement the application's logic. YEV MUST
provide its own libraries, its own interface framework, and platform bindings and
tools, so that product code is written in YEV.

**YEV-INT-02.** Integration with external libraries or platform code remains a
clear, limited choice through the FFI. It MUST NOT become a general condition of
writing a YEV application.

**YEV-INT-03.** FFI interfaces MUST be explicit and declared, and MUST specify the
ABI, ownership, release, errors, concurrency and the library's source.
**YEV-INT-04.** Unstable internal YEV types MUST NOT cross an external library
boundary. C-compatible types or documented wrappers are used instead.
**YEV-INT-05.** Bindings MAY be generated from an SDK description or interface
definitions, with conformance tests on every platform version.
**YEV-INT-06.** YEV MUST provide high-level alternatives for the most common phone
capabilities: lifecycle, camera, notifications, secure storage, networking,
sensors and permissions.

## 21.1 The C ABI

YEV supports calling C libraries and exporting declared functions with a stable ABI.

**YEV-INT-07.** The compatibility types MUST be defined explicitly, the memory
representation and ownership MUST be verified, and unstable internal objects MUST
NOT be passed across an ABI boundary.

## 21.2 Android

The build requires binding native files with the Android application, its
components, the ABI settings, signing and resources. YEV provides a bridge to the
Android SDK and the JVM where it is needed, and interfaces to the NDK and JNI for
native components.

**YEV-INT-08.** The specification MUST NOT assume that every Android framework
function is available through C++ native code alone. A suitable platform layer MUST
be provided for the application lifecycle, notifications, permissions and
interfaces.

## 21.3 Apple platforms

Building for iOS requires compliance with the Apple toolchain, Xcode, signing
certificates, provisioning profiles and App Store policies.

**YEV-INT-09.** YEV MAY produce native code and binding interfaces, but its tools
MUST NOT exceed the platform's restrictions or claim that an application can be
published without Apple's requirements.
**YEV-INT-10.** The working of the back end with the device architecture, the
simulator and the actual SDK requirements MUST be verified.

## 21.4 C++, Objective-C, Swift, Kotlin and Java

The ecosystem offers interop layers of limited scope, generating bindings where
that is possible.

**YEV-INT-11.** The specification MUST NOT promise complete compatibility with
every library or dynamic call. The kind of compatibility, the library's source, the
ABI version and the memory-management requirements MUST be recorded.

## 21.5 WebAssembly

WebAssembly is a suitable future target for shared code and isolated plugins.

**YEV-INT-12.** Supporting WASM does not mean free access to the user's files or
devices. Access MUST pass through host APIs and explicit permissions.

## 21.6 The rule that keeps this honest

Every interop surface is a boundary with a written contract: the ABI, the ownership
rule, the error rule, the concurrency rule and the version. A boundary without a
contract is not an interface; it is a hazard. Part
[31](31-independence-and-native-toolchain.md) records what YEV owns and what
remains an explicit external integration.
