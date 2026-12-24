# 25 — Platform targets and final packaging

**Status:** normative. **Merged from:** Draft §25, §25.1, §25.2; Mobile §13
(Android and iOS build targets, the no-bypass rule, the release manager).

## 25.1 The target matrix

| Platform | Target outputs | Constraints and requirements |
| --- | --- | --- |
| Android | APK, AAB and native libraries according to ABI. | Android SDK and NDK, a system bridge, the manifest, signing, and testing on devices. |
| iOS | Native applications and frameworks inside Xcode. | Xcode, the Apple SDK, code signing, provisioning and App Store requirements. |
| Windows | EXE, DLL or other distribution packages. | A suitable back end, the system interfaces, and signing at distribution. |
| macOS | Native applications and frameworks. | The Apple toolchain and SDK, and the signing and notarisation policies. |
| Linux | Native executables and distribution packages. | ABI compatibility, the system libraries and several distributions. |
| Web | WebAssembly, or a JS bridge where needed. | Sandbox limits, host interfaces and browser compatibility. |
| Server | Services, CLI processes and containers. | A server runtime, resource management, observability and network security. |
| Embedded | Small binaries or libraries. | Limited allocations, a specific SDK, and device tests. |

## 25.2 Android outputs

**YEV-PLAT-01.** The Android build MUST include compiling the YEV code, binding
native libraries, producing the resource files, preparing the manifest, merging the
components Android requires, choosing the ABI, and then signing the package.
**YEV-PLAT-02.** The documentation MUST state whether the interface part is native,
drawn by a YEV engine, or a mixture of both.

## 25.3 iOS outputs

**YEV-PLAT-03.** The build MUST pass through Apple's approved tools. YEV produces
modules and frameworks that can be linked inside the Xcode flow, with the SDK,
simulator and device settings, and MUST support signing the application according to
the developer account and the distribution policies.
**YEV-PLAT-04.** There MUST be no promise of signing the application or uploading it
to the store without the developer's credentials and consent.

## 25.4 The Android build target

**YEV-PLAT-05.** The YEV build MUST produce the Android outputs appropriate to the
channel of use: an APK for direct installation and testing, and an AAB for store
channels that use the Android App Bundle.
**YEV-PLAT-06.** It MUST manage the application ID, the system versions, the icons
and resources, the application manifest, signing, and resource splitting where it is
needed.

## 25.5 The iOS build target

**YEV-PLAT-07.** The YEV build MUST produce a project or archive that can be built
and signed with Apple's approved tools, and MUST manage the bundle identifier, the
resource and entitlement files, the capabilities, the signing and the appropriate
provisioning profiles.
**YEV-PLAT-08.** Distribution through TestFlight or the App Store depends on the
Apple toolchain, the developer membership and the current distribution terms.

## 25.6 The no-bypass rule

**YEV-PLAT-09.** YEV MUST NOT promise to bypass Apple's or Google's requirements, and
MUST NOT create a signed package without the required signing keys, accounts and
credentials. YEV's role is to automate the correct path and to verify the
application's readiness.

## 25.7 The release manager

- Manage version numbers, build numbers and the development, test and production
  channels.
- Check permissions, privacy, icons and store metadata before delivery.
- Produce release notes, a changelog and SBOM files.
- Keep the build data, its signatures and the output fingerprints.
- Produce a separate readiness report for each platform.

**YEV-PLAT-10.** A release MUST NOT be described as ready until its readiness
report for that platform exists and passes.
