# Phase 5: M4 — Product features - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-12-03
**Phase:** 05-m4-product-features
**Areas discussed:** Planning rounds, C# install migration, Update signing, Lock screen mechanism, Multi-monitor cycling, Translation of new strings, Theme creation and sharing, Backup/reset/clearing, Crash dialog and telemetry, Tray and Discord with several monitors, Startup modes, Store states and cache (plus follow-ups on the Windhawk mod, store-theme updates and the code-signing certificate)

The questions were asked in Turkish; options are translated here.

---

## Planning rounds

**How should Phase 5 be split?**

| Option | Description | Selected |
|--------|-------------|----------|
| Six rounds, proposed order | A foundation (UI-06, UI-04, TRAY-02/04, DESK-08/09/11, shared HTTP+TLS) · B store · C themes + card menu + drag and drop · D services · E installer/updater/uninstaller + C# migration · F lock screen | ✓ |
| Installer/updater first | E moves to B; install scope reopens as later rounds add files |  |
| Plan in one go | The planner decides; in Phase 4 this came back as PHASE SPLIT RECOMMENDED |  |

**Maintainer check per round?**

| Option | Description | Selected |
|--------|-------------|----------|
| Short check at the end of each round | At most about 30 min, step-to-requirement table up front, measurements unattended | ✓ |
| Only at the end of the phase | One large session; defects found late |  |

**Use of the real Soferity server during development?**

| Option | Description | Selected |
|--------|-------------|----------|
| Real reads, approved writes | Store and release reads go to v8; telemetry, exception, report and publish go to a fake server injected from test code; a real write only in a checkpoint with approval | ✓ |
| Everything to the real server | Development telemetry pollutes statistics |  |
| No sending from debug builds | Only release builds send |  |

---

## C# install migration

**Where does the Rust app install, and what happens to the C# install?**

| Option | Description | Selected |
|--------|-------------|----------|
| Replace C#, same folder | %LocalAppData%\Sucrose, no UAC; C# program folders removed; shortcuts and the Uninstall entry taken over; %AppData%\Sucrose stays | ✓ |
| New folder, C# removed | %LocalAppData%\Programs\Sucrose |  |
| Side by side, C# stays | Both share %AppData%\Sucrose; success criterion 5 changes |  |

**The C# startup entry (the maintainer has the `\Sucrose\Autorun for Sucrose` task)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Convert | Remove the C# entry and write the Rust entry in the same mode | ✓ |
| Remove only | The user turns startup on again in the Portal |  |
| Leave it | It keeps pointing at a deleted exe |  |

**How do C# users get the Rust app?**

| Option | Description | Selected |
|--------|-------------|----------|
| Compatible with the C# updater | Asset names and silent flags the C# updater expects; proven in this phase; publishing is the maintainer's call | ✓ |
| Manual download only | The C# updater never sees the Rust package |  |

**Installer UI?**

| Option | Description | Selected |
|--------|-------------|----------|
| Small GPUI window | 25 languages and RTL, progress, error page, Start; no backgrounds; silent mode has no window | ✓ |
| Exactly like the legacy Bundle | 60+ languages and random backgrounds |  |
| No window | Only a progress notice and an error box |  |

**Where are install, migration and uninstall trials run?**

| Option | Description | Selected |
|--------|-------------|----------|
| Windows Sandbox | Clean Windows each time; real C# package first; the maintainer's install untouched | ✓ |
| On the maintainer's machine | Real conditions; reinstall C# to go back |  |
| A separate Windows account | Per-user install makes it clean; switching accounts disrupts the session |  |

**When the install fails halfway?**

| Option | Description | Selected |
|--------|-------------|----------|
| Stage, then swap | Verify in a staging folder first; the previous install keeps working on failure | ✓ |
| As before | Error page and the install folder wiped |  |

**Uninstaller and data?**

| Option | Description | Selected |
|--------|-------------|----------|
| Legacy question, quiet mode keeps data | Yes / No / Cancel; quiet uninstall works and keeps data; startup entries and GPU values always removed | ✓ |
| Quiet mode deletes everything | Quiet acts like Yes |  |

---

## Update signing

**Signing and verification?**

| Option | Description | Selected |
|--------|-------------|----------|
| Ed25519 + SHA-256 + Authenticode | Detached signature asset, no server change | ✓ |
| Authenticode + SHA-256 only | No key management; macOS/Linux only hash-protected |  |

**Key storage and compromise?**

| Option | Description | Selected |
|--------|-------------|----------|
| Environment variable + backup key | xtask generates the pair; two public keys embedded (active + offline backup) | ✓ |
| One key | A lost or leaked key forces manual reinstalls |  |

**On a verification failure?**

| Option | Description | Selected |
|--------|-------------|----------|
| Delete, open the release page | Try Again downloads again; never open the raw asset URL | ✓ |
| As before, open the asset URL | Bypasses verification |  |

**Legacy Update Module and Update Method settings?**

| Option | Description | Selected |
|--------|-------------|----------|
| Keep Method, hide Module | One downloader in Rust; Module migrated but not shown | ✓ |
| Keep both | Both Module choices would do the same |  |
| Hide both | .exe only |  |

**Follow-up after the certificate turned out self-signed and expiring 2027-01-04: replacement?**

| Option | Description | Selected |
|--------|-------------|----------|
| Research a trusted certificate | SignPath Foundation, Certum Open Source, Azure Artifact Signing; the maintainer picks before Round E | ✓ |
| New self-signed certificate | Nothing changes, no trust gained |  |

**Authenticode in the updater?**

| Option | Description | Selected |
|--------|-------------|----------|
| Trust lives in Ed25519 | Authenticode required only for a Windows-trusted chain and the expected publisher; skipped while self-signed | ✓ |
| Pin the certificate | Embedded thumbprints; a missed rotation stops updates |  |

**Timestamped signatures?**

| Option | Description | Selected |
|--------|-------------|----------|
| Yes, RFC 3161 | Signatures stay valid after the certificate expires | ✓ |
| No | Old signatures look invalid after expiry |  |

---

## Lock screen mechanism

**How does live Video/GIF reach the lock screen (D-026)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Hardened legacy, spike first | Rust cdylib credential provider + LogonUI XAML hook; admin-only folder, verified, UAC registration, unregistered when off; fallback to the official API | ✓ |
| Official API only (not live) | A still frame as the lock-screen image; no SYSTEM code |  |

**Where does SYSTEM code read the medium from?**

| Option | Description | Selected |
|--------|-------------|----------|
| Protected copy only | Copied through UAC into an admin-only folder; Sync becomes manual if every change needs UAC | ✓ |
| From the user folder (legacy) | UAC only on enable/disable; SYSTEM parses a user-writable file (accepted risk) |  |

**When is the spike?**

| Option | Description | Selected |
|--------|-------------|----------|
| Round A, early | Outcome recorded early; Round F planned on it | ✓ |
| At the start of Round F | Everything lock-screen in the last round |  |

**Follow-up: how is the Windhawk mod `lock-screen-live-wallpaper` used?**

| Option | Description | Selected |
|--------|-------------|----------|
| Reference + source, without Windhawk | Hook, LogonUI/LockApp split, fail-safe, crash guard; code ported with attribution after a license check; own credential provider | ✓ |
| Through Windhawk | Sucrose writes the mod's settings; depends on a third party |  |
| Reference only, no code | Ideas only |  |

---

## Multi-monitor cycling

**How does cycling work when each monitor has its own theme?**

| Option | Description | Selected |
|--------|-------------|----------|
| Each monitor in its own order | Each filled monitor advances; shared exclusions |  |
| All to the same theme | Overwrites per-monitor assignments |  |
| Only the target monitor | Other monitors stay |  |
**User's choice (free text, translated):** "Extra customization for this can come to cycling. The user can choose, but the default must be thought through for every user and be the most sensible one."

**Follow-up: confirm a new "multi-monitor cycling" setting with the three choices, default "each monitor in its own order"?**

| Option | Description | Selected |
|--------|-------------|----------|
| Confirm | One monitor: all equal; migrated PerDisplay+ScreenDevice: same as C#; different themes: variety kept | ✓ |
| Add a per-monitor interval | Each monitor its own interval |  |
| Add per-monitor on/off | Cycling switchable per monitor |  |
**Notes:** the first follow-up was written as plain text and the maintainer did not see it as a question; it was asked again as a selectable question.

**Timer while a performance rule pauses or closes the wallpaper?**

| Option | Description | Selected |
|--------|-------------|----------|
| Stops while paused | Continues where it was; resets on restart | ✓ |
| Counts like a clock | Switches at once on resume if due |  |

---

## Translation of new strings

**Rust-only strings in 24 languages?**

| Option | Description | Selected |
|--------|-------------|----------|
| Translate now, mark for review | Marked as machine translation, kept through POEditor; the maintainer reviews Turkish | ✓ |
| English fallback, translators fill in | Mixed languages meanwhile |  |

**RTL scope?**

| Option | Description | Selected |
|--------|-------------|----------|
| Full mirroring | Layout mirrored, text RTL, editor and installer windows included | ✓ |
| Text direction only | Layout not mirrored |  |

**C# XAML changes until M7?**

| Option | Description | Selected |
|--------|-------------|----------|
| Conversion stays re-runnable | Legacy keys refreshed; Rust-only keys untouched | ✓ |
| Convert once, then YAML | Later C# changes carried by hand |  |

---

## Theme creation and sharing

**Avoid copying a whole parent folder (Web/Application)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Show it, block protected places | Path, count and size shown; drive roots, profile, Desktop, Documents, Downloads, Program Files or about 2 GB refused | ✓ |
| User picks the theme folder | Entry file picked inside it |  |
| As before + warning | Size added to the legacy notice |  |

**No preview picked?**

| Option | Description | Selected |
|--------|-------------|----------|
| Generate for Video/GIF | Short small GIF from the bundled engines; default Preview.gif for other types | ✓ |
| Default Preview.gif as before | Shell thumbnail only |  |

**Deleting a theme?**

| Option | Description | Selected |
|--------|-------------|----------|
| To the recycle bin | Confirmation kept; Properties copies deleted (Phase 3 D-09 pattern) | ✓ |
| Permanent delete as before | - |  |

---

## Backup, reset and clearing

**Backup content and restore?**

| Option | Description | Selected |
|--------|-------------|----------|
| Settings + customizations, one .zip | Sucrose.json + Properties; restore also accepts a C# backup folder, migrated | ✓ |
| Folder copy as before | No C# backups |  |
| Everything | Also web data |  |

**Reset Settings?**

| Option | Description | Selected |
|--------|-------------|----------|
| Defaults, C# does not come back | Legacy defaults, migration marked done, previous file as .bak | ✓ |
| Migrate from C# again | Delete Sucrose.json, migrate on next start |  |

**Clear Library?**

| Option | Description | Selected |
|--------|-------------|----------|
| To the recycle bin | Consistent with theme delete | ✓ |
| Permanent delete as before | - |  |

---

## Crash dialog and telemetry

**Which crashes show a dialog?**

| Option | Description | Selected |
|--------|-------------|----------|
| User-facing processes | Portal and editor: dialog; service: notice at next start; renderer: silent restart, notice when the budget is used up | ✓ |
| Every crash as before | Several dialogs at once with several monitors |  |

**Raw personal fields in Analytic telemetry?**

| Option | Description | Selected |
|--------|-------------|----------|
| Same structure, raw fields empty | Hashed identity kept; user name, SID, serial, library path empty; narrows D-018 | ✓ |
| Full as before | D-018 unchanged |  |

---

## Tray and Discord with several monitors

**Tray Close/Reload/Customize Wallpaper?**

| Option | Description | Selected |
|--------|-------------|----------|
| All monitors; Customize asks for the monitor | Change Wallpaper follows the cycling setting | ✓ |
| Monitor submenu on every item | Plus All |  |
| Primary monitor only | - |  |

**What Discord shows?**

| Option | Description | Selected |
|--------|-------------|----------|
| As before, no theme name | Plus Discord Canary; ROADMAP criterion 4 wording corrected | ✓ |
| Theme name, can be turned off | New setting, default on |  |
| Theme name, default off | New setting, default off |  |

---

## Startup modes

**Rust scheduled task name?**

| Option | Description | Selected |
|--------|-------------|----------|
| `\Sucrose\Sucrose.Service` | Same name as the Run value (D-034); separate from the C# task | ✓ |
| Take over the C# name | Overwrites the C# task while C# is installed |  |

**Priority mode (first asked before the mechanism was known)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Legacy mechanism with UAC | Research finds what Skylark writes | ✓ |
| Equivalent without UAC | A per-user high-priority logon task |  |

**Re-asked after Skylark showed it appends to HKLM Winlogon Userinit (machine-wide, cross-user path, logon-breaking risk, removal bug):**

| Option | Description | Selected |
|--------|-------------|----------|
| Do not carry Userinit over | Per-user logon task; migration and uninstaller clean the C# Userinit part |  |
| Userinit as before, with UAC | Risks recorded as accepted in the threat model | ✓ |

---

## Store states and cache

**Offline (Broken) detection?**

| Option | Description | Selected |
|--------|-------------|----------|
| Connect to Soferity directly | Broken on network or DNS failure, Unknown on HTTP or parse errors; no 8 third-party DNS lookups | ✓ |
| 8-host DNS check as before | - |  |

**Monitor for a StoreStart auto-start?**

| Option | Description | Selected |
|--------|-------------|----------|
| Same as Use, the target monitor | Phase 4 D-02 | ✓ |
| All monitors | Replaces every assignment |  |

**Follow-up (maintainer idea in free text): store-theme updates in the library, using an identity in `SucroseStore.json`?**

| Option | Description | Selected |
|--------|-------------|----------|
| Phase 5, Round B, new requirement | STOR-06, marked New |  |
| Note it for later | Deferred; Phase 5 only writes the marker content | ✓ |

**Applying an update (for the deferred idea)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Notify, user updates | Badge and Update action; Properties customizations kept | ✓ |
| Optional automatic | New setting, default off |  |

**Legacy themes with an empty marker (for the deferred idea)?**

| Option | Description | Selected |
|--------|-------------|----------|
| Try to match | Exact SucroseInfo title + author + source against the store cache | ✓ |
| Only newly installed | - |  |

---

## Claude's Discretion

- The shared HTTP client (workspace `ureq`) and crate layout (`sucrose-store`, `sucrose-update`, `apps/sucrose-setup`).
- The lock screen `cdylib` crate name and COM plumbing; the official API of the D-16 fallback.
- DESK-08, DESK-09, DESK-11 as in the legacy app; settings page layout in the legacy order with a new System page.
- Discord process detection, store preview memory bound and cache TTL, telemetry cadence, duplicate theme import, the Sandbox script form, the tooling for translation review marks.

## Deferred Ideas

- Store-theme updates in the library (details in CONTEXT.md).
- macOS signing (Phase 6) and Linux package signing (Phase 7).
- Considered and not chosen: per-monitor cycling interval and on/off, the legacy Bundle's 60+ languages and backgrounds, the theme name on Discord, Windhawk as the lock screen loader, re-importing C# settings on reset.
