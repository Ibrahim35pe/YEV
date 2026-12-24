# 24 — Security, privacy and accessibility

**Status:** normative. **Merged from:** Draft §24, §24.1–§24.4; Mobile §10
(security, privacy, the privacy manifest, trust and package verification, the
verification standard).

## 24.1 The permission model

**YEV-SEC-01.** YEV MUST use the principle of least privilege. An application
declares the capabilities it needs, such as the camera, the location, the files or
notifications, and requests access at the appropriate time and for a reason the user
understands, respecting the operating system.
**YEV-SEC-02.** A library MUST NOT be granted permission implicitly merely because
a module was imported.

## 24.2 Trust boundaries

- Input from networks, files and external systems MUST be verified.
- Plugins MUST be isolated from memory, secrets and files unless they are granted a
  declared permission.
- Secret keys MUST NOT be embedded in source files or public packages.
- Sensitive storage MUST be encrypted using the system's secure stores.
- There MUST be a security-update policy, a list of supported releases and a
  published vulnerability process.
- Error logs MUST be protected from leaking passwords, tokens and user data.

## 24.3 Accessibility

**YEV-SEC-03.** YEV UI MUST enforce semantic descriptions, roles and focus
properties on standard components, and MUST support screen readers, magnification,
contrast, reduced-motion settings and automated accessibility tests as far as the
platform allows.

## 24.4 Localisation

**YEV-SEC-04.** Multi-language text, RTL, alternative fonts, number forms,
currencies, dates, plurals and flexible interface layout MUST be supported.
**YEV-SEC-05.** The system MUST NOT assume that text has a fixed length or that the
interface direction is always left to right.

## 24.5 The mobile security model

The mobile security system is built on real phone threats and uses least privilege,
protection of stored and transmitted data, input verification, separation of
responsibilities and dependency updates.

**YEV-SEC-06.** YEV MUST NOT offer its own invented encryption in place of audited
algorithms. It uses trusted algorithms and libraries and offers interfaces that are
safe to use.

| Area | The required control |
| --- | --- |
| Storage | Encrypt sensitive data, use the system key store, never store passwords in clear text. |
| Cryptography | High-level interfaces to standard algorithms, avoiding unnecessary low-level interfaces. |
| Authentication | Use the system's mechanisms and passkeys where available, with correct session management. |
| Connection | TLS, certificate verification, and no disabling of verification in production. |
| Interaction with the system | Inspect intents, deep links, incoming files and input from other applications. |
| Privacy | Clear data collection and use, data minimisation, and review of SDKs and sensitive interfaces. |
| Application resilience | Reduce information exposure in logs, and handle errors without revealing secrets. |
| Supply-chain integrity | Package signing, dependency version pinning, component inventory and vulnerability scanning. |

## 24.6 The privacy manifest and data inventory

**YEV-SEC-07.** The YEV build MUST produce a report of the data the application
collects, why it is used, the sensitive system interfaces it calls, and the
third-party components that may collect data. The report MUST conform to the
platform's requirements at distribution time, including the disclosure formats or
privacy files Apple or others require.

## 24.7 Trust and package verification

- Digital signing of official packages and verification of their source.
- Locking dependency versions and reviewing transitive dependencies.
- An SBOM for every production build.
- Scanning for vulnerabilities, licences and unexpected changes.
- A verifiable record of build information and tool provenance.
- Obfuscation MUST NOT be treated as a substitute for secure design or for
  protecting secrets.

## 24.8 The verification standard

**YEV-SEC-08.** OWASP MASVS MUST be used as the reference for coverage of storage,
cryptography, authentication, network, platform interaction, code quality,
resilience and privacy. Each application's threat model sets the required level of
testing, and compliance MUST NOT be declared without an actual test report.

## 24.9 The implemented subset

The bootstrap compiler has no permission model, no storage, no network and no
security surface: a program reads one source file and writes to standard output. It
also has no accessibility surface, because it produces no interface. The rules in
this part bind the phases that introduce each surface, starting with Phase 8 and
Phase 16 in [../ROADMAP.md](../../ROADMAP.md).
