# 15 — Packages, dependencies and the supply chain

**Status:** normative. **Merged from:** Draft §15, §15.1–§15.4; Mobile §12
(mobile packages, the plugin framework, compatibility and migration).

## 15.1 The package manager

**YEV-PKG-01.** The package manager MUST be an official part of the distribution,
not an optional external tool.
**YEV-PKG-02.** It MUST install dependencies, resolve their versions, manage
multiple workspaces, lock files, corporate mirrors, binary packages and plugins.

## 15.2 Manifest fields

| Field | Purpose | Notes |
| --- | --- | --- |
| `name` and `version` | The package's identity and version. | A unique name within the publisher's namespace. |
| `edition` and `compiler` | The language rules version and the required compiler version. | Preserves a fixed interpretation of the code. |
| `targets` | The targeted platforms and architectures. | Settings may be customised per target. |
| `dependencies` | Source packages or binary packages. | With a version constraint, a source and a fingerprint. |
| `features` | Optional capabilities that can be enabled. | Feature conflicts MUST be reported. |
| `products` | A library, an application, a tool or a plugin. | Defines the package's outputs. |
| `resources` | Resources the product guarantees. | Defines how they enter the package. |
| `permissions` | The permissions the system is asked for. | Shown in a security analysis before the application is built. |
| `scripts` and `plugins` | Build tasks or extensions. | Run in an isolated environment with explicit consent. |
| `license`, `authors`, `repository` | Transparency and licence data. | MUST be clear and verifiable. |

## 15.3 Package security

- A lock file that fixes the exact versions, the content fingerprint and the
  source of every dependency.
- Package signing and proof of the publisher's identity, with a policy for
  verifying the certificate chain.
- A warning about abandoned packages or packages known to have vulnerabilities,
  according to trusted databases.
- An SBOM for every distributable release.
- The ability to build offline from a local store of approved packages.
- Plugins MUST NOT execute unauthorised commands or read the environment's
  secrets.
- A clear policy for deletion, rollback and transfer of package ownership, with
  protection against name impersonation.

## 15.4 Package repositories

The YEV Registry is public, and corporate repositories and internal mirrors are
supported. Publishing is signed, channels are `stable`, `beta` and `nightly`,
blocking policies exist, and vulnerability and withdrawn-release management is
part of the registry.

## 15.5 Mobile packages

**YEV-PKG-03.** Mobile packages MUST be classified by function: interfaces, data,
networking, media, devices, security, testing and platform integration.

Every mobile package declares, mandatorily:

| Manifest element | Required content |
| --- | --- |
| Package identity | A unique name, publisher, identifier and description. |
| Versioning | A semantic version, a compatibility range and an API deprecation policy. |
| Platform matrix | Android and iOS, the minimum supported version, optional capabilities. |
| Permission declaration | The permissions, why they are used, and when they are requested. |
| Privacy inventory | The data types collected, shared and retained. |
| Dependencies | Direct and transitive dependencies and their sources. |
| Integrity | A fingerprint, a signature and the release source. |
| Build metadata | Build-tool requirements and binding files. |
| Licence and support | The licence, the support policy and how to report vulnerabilities. |

## 15.6 The plugin framework

**YEV-PKG-04.** Plugins MUST have limited permissions and MUST work through
declared interfaces. A plugin MUST NOT automatically receive all of the
application's permissions.
**YEV-PKG-05.** The host MUST decide whether a plugin runs inside the process or
isolated, and MUST prevent loading arbitrary executable code from the network in a
way that violates platform policies or creates an unsafe update path.

## 15.7 Compatibility and migration

- Clear rules for binary compatibility and public interfaces.
- A package lock file that fixes versions and fingerprints.
- A source-migration checking tool when the language or a package changes.
- An API deprecation policy with notice before removal.
- The ability to build the application with a specific version of the YEV
  toolchain.

## 15.8 The implemented subset

There is no package manager, no manifest, no lock file and no registry. A YEV
program is a single file. This part is Phase 7 in [../ROADMAP.md](../../ROADMAP.md).
