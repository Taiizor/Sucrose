# Releasing Sucrose

How a Windows release is built, signed and checked (SVC-04, D-06, D-14, D-063, D-064). The workflow is
`.github/workflows/release.yml`; the commands are `cargo xtask package` and `cargo xtask verify-package`. Nothing here
publishes: the workflow ends with signed files as workflow artifacts, and putting them on the update server is the
maintainer's release decision.

## What a release is

Three architectures (D-027), each with an installer and an archive under the legacy names (D-06):

| Architecture | Installer | Archive | Update signature (D-063) |
|---|---|---|---|
| x64 | `Sucrose_Bundle_.NET_Framework_4.8_x64_<YY.M.D.R>.exe` | same name, `.7z` | `Sucrose_Bundle_x64_<YY.M.D.R>.sig` |
| x86 | `Sucrose_Bundle_.NET_Framework_4.8_x86_<YY.M.D.R>.exe` | same name, `.7z` | `Sucrose_Bundle_x86_<YY.M.D.R>.sig` |
| ARM64 | `Sucrose_Bundle_.NET_Framework_4.8_ARM64_<YY.M.D.R>.exe` | same name, `.7z` | `Sucrose_Bundle_ARM64_<YY.M.D.R>.sig` |

The installer is the setup stub (`sucrose-setup.exe`, built with the static C runtime so that it starts on a PC without
the Visual C++ runtime) with the payload and a trailer behind it. The payload holds exactly four programs at its root
(`sucrose.exe`, `sucrose-portal.exe`, `sucrose-elevate.exe`, `sucrose-setup.exe`, which becomes the installed
uninstaller), the lock screen's credential-provider library `sucrose_lockscreen.dll` (which the elevated helper copies to
`%ProgramFiles%\Sucrose\LockScreen`, and which an update refreshes with one Windows prompt when the lock screen is on and
the DLL changed, 05-118), the engines of the architecture (`libmpv-2.dll`; the CEF runtime files and `locales/`; the `vlc/` folder;
D-028, D-052) and `licenses/` (Sucrose's GPL-3.0, libmpv's GPL-2.0 text and source offer, CEF's license and credits,
VLC's text). The `.7z` holds the installer at its root.

## Making a release

1. Set the version (D-029): the workspace `version` in `Cargo.toml` is `YY.M.D+R`, which the release names `YY.M.D.R`.
   `cargo xtask package --print-version` prints the four-part form. Commit it.
2. Tag the commit `v<YY.M.D.R>` and push the tag. The tag starts the workflow with the `release-signing` policy; the version
   of the packages is the tag's. (A push to `develop-rust` that changes the workflow file starts a `test-signing` run, see below.)
3. The workflow builds the four programs and the lock screen DLL of each architecture (x64 and x86 on `windows-latest`, ARM64 on
   `windows-11-arm`) and submits them to SignPath as the first signing request (artifact configuration `binaries`). Approve
   the request in SignPath.
4. The workflow builds each installer from the signed programs and submits the three installers as the second request
   (artifact configuration `installers`). Approve it too. The installer is signed after its payload is appended, so the signature
   covers the payload, and the `.7z` is made from the signed installer. The job ends with `cargo xtask verify-package` on each
   installer; on a tag run it passes `--require-signed` (T-05-331), a test-signing push run does not, because its certificate is
   not one Windows trusts.
5. Download the artifacts `release-x86_64`, `release-i686` and `release-aarch64` (for example with
   `gh run download <run id>`). Each holds the signed `.exe` and its `.7z`.
6. Read each installer back: `cargo xtask verify-package <installer>` ends with `package ok <file name>` when the trailer, every
   payload file, the machine type of every PE file, the version resource of the four programs and the DLL, and the signers are right. It fails when
   an upstream library (libmpv, CEF or libVLC file) is signed by SignPath Foundation, which the Foundation does not allow. For a
   release, add `--require-signed`: it also fails unless the four programs and `sucrose_lockscreen.dll` carry a trusted SignPath
   Foundation signature (Windows only).
7. Sign the update (D-063): with `SUCROSE_UPDATE_KEY` naming the private key file (outside the repository, never printed),
   run `cargo xtask update-sign --release <YY.M.D.R> --arch <x64|x86|ARM64> <installer> <archive>` for each architecture. It writes
   the `.sig` file next to the installer, over the final signed bytes. Check it with
   `cargo xtask update-verify <sig> <installer> <archive>`.
8. Publishing the nine files (installer, archive and `.sig` of each architecture) on the update server and the release page is the
   maintainer's release decision; the workflow never publishes (no release is created, nothing is uploaded outside GitHub's
   workflow artifacts).

## Building a package locally

`cargo xtask fetch-engines --arch x86_64` then `cargo xtask package --arch x86_64` builds the release binaries, collects the engines and writes
`target/package/x86_64/<installer>.exe` and its `.7z` (unsigned). `--version <YY.M.D.R>` builds another version (it sets
`SUCROSE_BUILD_VERSION` for the build only, 05-91). The package is a real installer: do not run it on a machine whose
install you care about; run it in Windows Sandbox.

The stages of the workflow are the same command split in three: `--stage binaries`, `--stage installer --binaries <folder>` and
`--stage archive --installer <exe>`.

Development signing (D-025): `--sign-dev` signs the four programs and the lock screen DLL and then the installer with `signtool` of the Windows SDK, a
development certificate (a new self-signed one, never the release certificate) and an RFC 3161 timestamp. The certificate file and its password
come from the environment variables `SUCROSE_SIGN_CERT` and `SUCROSE_SIGN_PASSWORD`; xtask never prints them. CI never uses
`--sign-dev`.

## One-time SignPath setup

The Foundation gives the project `Sucrose` (slug `Sucrose`) with the signing policies `test-signing` and `release-signing`.

1. Paste the two artifact configurations below into SignPath under the slugs `binaries` and `installers`.
2. Link GitHub.com as the trusted build system, install the SignPath GitHub App (https://github.com/apps/signpath) on this
   repository (without it a signing request fails with `400 Failed to retrieve GitHub App token`, as the first run of 05-98 did),
   and set the allowed origin of both policies: this repository, branch `develop-rust` for `test-signing` and tags `v*` for
   `release-signing`; release signing needs manual approval.
3. Make the user "CI builds" a submitter of the project and make its API token the repository secret `SIGNPATH_API_TOKEN`;
   set the repository variable `SIGNPATH_ORGANIZATION_ID` to the organization id. Without the secret the workflow builds the
   programs, skips the signing request and stops (nothing is signed).
4. Every push to `develop-rust` that changes `.github/workflows/release.yml` starts a test-signing run. Each such run is a real
   SignPath submission (the `test-signing` policy completed both requests of the 05-98 run without a manual approval): change the
   file deliberately.

Test-signing certificates are not trusted by Windows, so a test-signed package shows an unknown publisher until the Foundation
issues the release certificate. The updater needs the publisher name `SignPath Foundation` only when Windows trusts the
signature (D-11, D-064).

### Artifact configuration `binaries`

Signs only Sucrose's own files, three folders in one archive (one request and one approval for all architectures). The archive
the workflow submits holds `x86_64/`, `i686/` and `aarch64/`, each with the four programs and the lock screen's credential-provider
library `sucrose_lockscreen.dll` (05-118; Sucrose's own file, so the Foundation may sign it, D-064). The configuration in SignPath
must be pasted again from this page before the next release-signing: with the old one the DLL would not be signed (or the request
would fail on the unlisted file), and `--stage installer` stops with "sucrose_lockscreen.dll is missing" when the signed folder lacks it.

```xml
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <parameters>
    <parameter name="version" required="true"/>
  </parameters>
  <zip-file>
    <directory path="x86_64">
      <pe-file path="sucrose.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-portal.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-elevate.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-setup.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose_lockscreen.dll" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
    <directory path="i686">
      <pe-file path="sucrose.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-portal.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-elevate.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-setup.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose_lockscreen.dll" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
    <directory path="aarch64">
      <pe-file path="sucrose.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-portal.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-elevate.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose-setup.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
      <pe-file path="sucrose_lockscreen.dll" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
  </zip-file>
</artifact-configuration>
```

### Artifact configuration `installers`

Signs only the installer of each architecture; the archive holds one folder per architecture with its installer.

```xml
<artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
  <parameters>
    <parameter name="version" required="true"/>
  </parameters>
  <zip-file>
    <directory path="x86_64">
      <pe-file path="Sucrose_Bundle_.NET_Framework_4.8_x64_${version}.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
    <directory path="i686">
      <pe-file path="Sucrose_Bundle_.NET_Framework_4.8_x86_${version}.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
    <directory path="aarch64">
      <pe-file path="Sucrose_Bundle_.NET_Framework_4.8_ARM64_${version}.exe" product-name="Sucrose" product-version="${version}">
        <authenticode-sign/>
      </pe-file>
    </directory>
  </zip-file>
</artifact-configuration>
```

Upstream libraries (libmpv, the CEF runtime, libVLC) are never listed in either configuration and are never signed with the
Foundation certificate.
