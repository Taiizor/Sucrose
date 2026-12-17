---
phase: 05
review: 05-REVIEW.md
titles: json
findings:
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "A failed renderer spawn in Fleet::spawn leaves the monitor blank with no retry"
  - id: WR-02
    severity: warning
    disposition: fixed
    title: "A store install start recycles the staging folder of a running import or create"
  - id: WR-03
    severity: warning
    disposition: fixed
    title: "\"setting changed\" logs the values of CEF and WebView2 switches (and adapter names), contradicting the stated rule"
  - id: WR-04
    severity: warning
    disposition: fixed
    title: "A store install is not held back during a library move and keeps writing into the old library"
  - id: WR-05
    severity: warning
    disposition: fixed
    title: "A late tick after the session ended builds a new Driver and a new XAML bitmap"
  - id: WR-06
    severity: warning
    disposition: fixed
    title: "The first-frame cache key does not change with the medium, so an old video's frame shows on every later lock"
  - id: WR-07
    severity: warning
    disposition: fixed
    title: "Turning the lock screen Off with Sync on does nothing when the desktop theme moved, and reports Applied"
  - id: WR-08
    severity: warning
    disposition: fixed
    title: "Clear Cache and Clear Library are not held back while an update or prerequisite install is downloading into the cache"
  - id: WR-09
    severity: warning
    disposition: fixed
    title: "Clear Library moves every sub-folder of the library folder, not only themes, so the confirmation count can be far smaller than what moves"
  - id: WR-10
    severity: warning
    disposition: fixed
    title: "A failed removal of the install folder leaves leftovers that no retry can remove"
  - id: WR-11
    severity: warning
    disposition: fixed
    title: "The rollback after a failed startup conversion leaves the entries the conversion already changed"
  - id: WR-12
    severity: warning
    disposition: fixed
    title: "`stay_awake_holds_while_a_wallpaper_plays` passes the monitor count as the engine-start count"
  - id: WR-13
    severity: warning
    disposition: fixed
    title: "Store theme listing walk has no cap on folders or requests and no visited set"
  - id: WR-14
    severity: warning
    disposition: fixed
    title: "Lock screen DLL parity compares only the leaf certificate's common name"
  - id: WR-15
    severity: warning
    disposition: fixed
    title: "`scrub_home` does not remove a profile path that appears Debug-escaped in a panic message"
  - id: WR-16
    severity: warning
    disposition: fixed
    title: "`is_plain_folder_name` drops a per-display assignment for any theme folder that contains `..` anywhere"
  - id: WR-17
    severity: warning
    disposition: fixed
    title: "Create Theme (and Import) can enter a waiting state with no connection and never leave it"
  - id: WR-18
    severity: warning
    disposition: fixed
    title: "Report Theme dialog stays locked forever when the link is down or drops mid-report"
  - id: WR-19
    severity: warning
    disposition: fixed
    title: "Install dialog has no way out once the service goes away during Verifying, Installing or Rechecking"
  - id: WR-20
    severity: warning
    disposition: fixed
    title: "Display Preferences placement radios can stick on \"Applying\" with the wrong mode"
  - id: WR-21
    severity: warning
    disposition: fixed
    title: "Enter on the focused \"Restart now\" button closes the prompt without restarting"
  - id: WR-22
    severity: warning
    disposition: fixed
    title: "Create Theme shows the \"library folder not writable\" error when the link drops"
  - id: WR-23
    severity: warning
    disposition: fixed
    title: "Arguments editor stays disabled for good when the service link drops while Save is in flight"
  - id: WR-24
    severity: warning
    disposition: fixed
    title: "One oversized or unencodable request silently kills the Portal's write half until the service connection breaks"
  - id: WR-25
    severity: warning
    disposition: fixed
    title: "The Ctrl+F / Escape keystroke observer is not limited to the main Portal window"
  - id: WR-26
    severity: warning
    disposition: fixed
    title: "Escape that closes a dialog on a settings page also leaves the settings"
  - id: WR-27
    severity: warning
    disposition: fixed
    title: "The background image is decoded for the window size at the time it is set and never again"
  - id: WR-28
    severity: warning
    disposition: fixed
    title: "Stretch \"None\" does not show the image at its native size"
  - id: WR-29
    severity: warning
    disposition: fixed
    title: "StoreView::set_connected has no transition guard and re-sends StoreRefresh on every link event while the first index loads"
  - id: WR-30
    severity: warning
    disposition: fixed
    title: "Store installs and card details in flight are not reset when the connection to the service drops"
  - id: WR-31
    severity: warning
    disposition: fixed
    title: "A thumbnail that failed to decode once stays failed for the whole session, also after Try Again or a rescan"
  - id: WR-32
    severity: warning
    disposition: fixed
    title: "`--trial-update` package build never builds the lock screen DLL it then requires"
  - id: WR-33
    severity: warning
    disposition: fixed
    title: "`synth-library --force` deletes `Library`, `Setting` and `pool` of any folder it is pointed at"
  - id: WR-34
    severity: warning
    disposition: fixed
    title: "D-054 import allow-list is proven on debug builds only; the shipped helper and lock screen DLL are never checked"
  - id: IN-01
    severity: info
    disposition: open
    title: "setup_close_reply ignores its `quitting` argument"
  - id: IN-02
    severity: info
    disposition: open
    title: "A late file-copy result reopens a document the editor already closed"
  - id: IN-03
    severity: info
    disposition: open
    title: "FileTarget::directory creates directories before the containment check"
  - id: IN-04
    severity: info
    disposition: open
    title: "add_file's temporary copy lives in the listed folder under the user's own filter"
  - id: IN-05
    severity: info
    disposition: open
    title: "Truncating cast next to a checked conversion"
  - id: IN-06
    severity: info
    disposition: open
    title: "The IPC accept loop spawns one unbounded reader thread per connection with no read timeout"
  - id: IN-07
    severity: info
    disposition: open
    title: "A cycling exclusion that the service accepts can be too long for the view, so the Portal cannot show or undo it"
  - id: IN-08
    severity: info
    disposition: open
    title: "The update's \"resume\" log and the doc's \"downloads the package resumably\" can never apply"
  - id: IN-09
    severity: info
    disposition: open
    title: "A panic in a store card fetch or report, or in the update thread, leaves flags set for the rest of the run"
  - id: IN-10
    severity: info
    disposition: open
    title: "`Update.Time` is not clipped in the settings view"
  - id: IN-11
    severity: info
    disposition: open
    title: "Live capability is never probed, and an inert or unloadable DLL gives the Portal no signal (lead a)"
  - id: IN-12
    severity: info
    disposition: open
    title: "Every helper failure is \"Failed. Nothing was changed. Try again\", also exit 7 on a DLL that LogonUI holds (lead b)"
  - id: IN-13
    severity: info
    disposition: open
    title: "The service log line names the dialog's theme, not the theme the Sync rule resolved (lead c)"
  - id: IN-14
    severity: info
    disposition: open
    title: "The hook's unhook result is logged as a raw Debug error and the first unhook result is dropped (lead d)"
  - id: IN-15
    severity: info
    disposition: open
    title: "Starting the sound blocks the frame thread for up to 10 s before the first frame is posted"
  - id: IN-16
    severity: info
    disposition: open
    title: "`library_is_safe` compares paths textually, so a different letter case or a link defeats the \"library must not hold the data folder\" guard"
  - id: IN-17
    severity: info
    disposition: open
    title: "A refused Stay Awake request is never retried although the comment says it is"
  - id: IN-18
    severity: info
    disposition: open
    title: "An interrupted restore leaves the old `Properties` folder where the next restore deletes it"
  - id: IN-19
    severity: info
    disposition: open
    title: "A signature-checked installer is run from a user-writable cache path with no handle held between the check and the run"
  - id: IN-20
    severity: info
    disposition: open
    title: "`admit_at` answers Register for a Portal it did not register"
  - id: IN-21
    severity: info
    disposition: open
    title: "The crash hook reads the device names inside the panic hook"
  - id: IN-22
    severity: info
    disposition: open
    title: "The crash-test feature comment sits above `[build-dependencies]` instead of `[features]`"
  - id: IN-23
    severity: info
    disposition: open
    title: "Stray backslash escapes in a doc comment, and an MSVC-only link argument emitted for every Windows target"
  - id: IN-24
    severity: info
    disposition: open
    title: "A downgrade is shown and installed as \"Updates Sucrose from X to Y\""
  - id: IN-25
    severity: info
    disposition: open
    title: "Stop Setup between the Closing stage and the swap leaves closed Sucrose processes closed"
  - id: IN-26
    severity: info
    disposition: open
    title: "`continue_from_start` and `try_again` of the setup window have no state guard"
  - id: IN-27
    severity: info
    disposition: open
    title: "Delete Settings removes any absolute folder the data-folder resolver names; the guard test is weak"
  - id: IN-28
    severity: info
    disposition: open
    title: "\"Newest\" leftover is chosen by name order of an id that starts with the process id"
  - id: IN-29
    severity: info
    disposition: open
    title: "A spawn failure of the install or removal thread leaves the uninstall dialog unclosable"
  - id: IN-30
    severity: info
    disposition: open
    title: "Build script code is duplicated, and one parameter is never used"
  - id: IN-31
    severity: info
    disposition: open
    title: "Weak or timing-bound assertions in the service integration tests"
  - id: IN-32
    severity: info
    disposition: open
    title: "`legacy_task_exists` treats every non-zero `schtasks` exit as \"task absent\""
  - id: IN-33
    severity: info
    disposition: open
    title: "Windows device names are rejected for store files but not for package paths or store cache names"
  - id: IN-34
    severity: info
    disposition: open
    title: "URL-special characters are validated for theme downloads but not for card, preview and listing paths"
  - id: IN-35
    severity: info
    disposition: open
    title: "`terminate` acts on a PID found earlier without re-checking the image"
  - id: IN-36
    severity: info
    disposition: open
    title: "Revocation-offline retry may not trigger for the code WinVerifyTrust actually returns"
  - id: IN-37
    severity: info
    disposition: open
    title: "`derive(Debug)` prints the person's own text for `SearchTelemetry` and `PortalRequest`"
  - id: IN-38
    severity: info
    disposition: open
    title: "Non-Windows endpoint has no access control, and its bind errors are misread"
  - id: IN-39
    severity: info
    disposition: open
    title: "`post_upload` leaves `.` unescaped, so category `..` becomes a dot segment"
  - id: IN-40
    severity: info
    disposition: open
    title: "`real_install_migrates` asserts a value of the maintainer's machine"
  - id: IN-41
    severity: info
    disposition: open
    title: "IPC tests do not prove who may connect or whom the peer is"
  - id: IN-42
    severity: info
    disposition: open
    title: "`Fit` reads any non-string value as a hard error, unlike its doc"
  - id: IN-43
    severity: info
    disposition: open
    title: "Lock Screen Busy is shown with the generic Failed line (lead from 05-117)"
  - id: IN-44
    severity: info
    disposition: open
    title: "Stale module documentation in dialogs/mod.rs"
  - id: IN-45
    severity: info
    disposition: open
    title: "Identical match arms for the source label"
  - id: IN-46
    severity: info
    disposition: open
    title: "Update modal can be closed during Checking without stopping the check; no disconnect release"
  - id: IN-47
    severity: info
    disposition: open
    title: "Display Preferences keeps every finished decode task until the dialog closes"
  - id: IN-48
    severity: info
    disposition: open
    title: "Dead parameter binding in Edit Theme submit"
  - id: IN-49
    severity: info
    disposition: open
    title: "A confirmed clear/reset/restore does nothing, with no message, when the service went away while its question was open"
  - id: IN-50
    severity: info
    disposition: open
    title: "Save Arguments is disabled with no explanation when the list has more than MAX_SWITCHES (64) entries"
  - id: IN-51
    severity: info
    disposition: open
    title: "commit_number and commit_port repeat the same parsing"
  - id: IN-52
    severity: info
    disposition: open
    title: "Stale blanket `allow(dead_code)` attributes with reasons that no longer hold"
  - id: IN-53
    severity: info
    disposition: open
    title: "`first_events` cannot guarantee the Welcome is in the early list the comment in `main` relies on"
  - id: IN-54
    severity: info
    disposition: open
    title: "`std::env::args()` panics on a non-Unicode argument before the crash hook exists"
  - id: IN-55
    severity: info
    disposition: open
    title: "An unknown cache folder becomes a cwd-relative store path"
  - id: IN-56
    severity: info
    disposition: open
    title: "Two channel crates in one binary"
  - id: IN-57
    severity: info
    disposition: open
    title: "Untrusted image decoding has no panic isolation, and the path is a persisted setting"
  - id: IN-58
    severity: info
    disposition: open
    title: "The pending-delete list is not cleared when the connection drops"
  - id: IN-59
    severity: info
    disposition: open
    title: "Backslash-escaped backticks in doc comments render as literal backticks"
  - id: IN-60
    severity: info
    disposition: open
    title: "No job has `timeout-minutes`"
  - id: IN-61
    severity: info
    disposition: open
    title: "Tag-derived version is interpolated into shell before it is validated"
  - id: IN-62
    severity: info
    disposition: open
    title: "`verify-package` reports signers but never fails on a missing signature"
  - id: IN-63
    severity: info
    disposition: open
    title: "`cargo xtask ci` does not run what rust.yml runs"
  - id: IN-64
    severity: info
    disposition: open
    title: "The C# trial package is trusted by size only"
  - id: IN-65
    severity: info
    disposition: open
    title: "KnownDLLs32 is merged into the allow-list for every image"
  - id: IN-66
    severity: info
    disposition: open
    title: "PE reader does unchecked arithmetic on file-controlled numbers"
  - id: IN-67
    severity: info
    disposition: open
    title: "`files_under` follows directory links"
  - id: IN-68
    severity: info
    disposition: open
    title: "`localize --review-mark/--review-clear` can write some targets and fail on another"
  - id: IN-69
    severity: info
    disposition: open
    title: "A repeated flag in `lockscreen` silently uses the first value"
  - id: IN-70
    severity: info
    disposition: open
    title: "The rustup and toolchain steps are pasted four times in release.yml"
  - id: IN-71
    severity: info
    disposition: open
    title: "Development signing passes the certificate password on the command line"
  - id: WR-35
    severity: warning
    disposition: fixed
    title: "Incomplete fix of WR-30: a store install started while the link is down stays on the ring for good"
  - id: IN-72
    severity: info
    disposition: open
    title: "Install dialog shows the download-failure text when the link is down"
  - id: IN-90
    severity: info
    disposition: open
    title: "incomplete fix of WR-02, the probe and the clean-up are not atomic"
  - id: IN-91
    severity: info
    disposition: open
    title: "T-05-132 leaves the Report Theme post on the live address in the crash-test build"
  - id: IN-92
    severity: info
    disposition: open
    title: "WR-10 order leaves the uninstall entry pointing at a deleted setup when a late step fails"
  - id: IN-93
    severity: info
    disposition: open
    title: "the library move is refused for any store activity, not only an install"
  - id: IN-94
    severity: info
    disposition: open
    title: "--require-signed does not cover the installer itself"
open: 77
total: 112
recorded: 2026-12-17T15:13:35.219Z
---

# Phase 05: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| WR-01 | warning | fixed | 05-REVIEW-FIX.md |
| WR-02 | warning | fixed | 05-REVIEW-FIX.md |
| WR-03 | warning | fixed | 05-REVIEW-FIX.md |
| WR-04 | warning | fixed | 05-REVIEW-FIX.md |
| WR-05 | warning | fixed | 05-REVIEW-FIX.md |
| WR-06 | warning | fixed | 05-REVIEW-FIX.md |
| WR-07 | warning | fixed | 05-REVIEW-FIX.md |
| WR-08 | warning | fixed | 05-REVIEW-FIX.md |
| WR-09 | warning | fixed | 05-REVIEW-FIX.md |
| WR-10 | warning | fixed | 05-REVIEW-FIX.md |
| WR-11 | warning | fixed | 05-REVIEW-FIX.md |
| WR-12 | warning | fixed | 05-REVIEW-FIX.md |
| WR-13 | warning | fixed | 05-REVIEW-FIX.md |
| WR-14 | warning | fixed | 05-REVIEW-FIX.md |
| WR-15 | warning | fixed | 05-REVIEW-FIX.md |
| WR-16 | warning | fixed | 05-REVIEW-FIX.md |
| WR-17 | warning | fixed | 05-REVIEW-FIX.md |
| WR-18 | warning | fixed | 05-REVIEW-FIX.md |
| WR-19 | warning | fixed | 05-REVIEW-FIX.md |
| WR-20 | warning | fixed | 05-REVIEW-FIX.md |
| WR-21 | warning | fixed | 05-REVIEW-FIX.md |
| WR-22 | warning | fixed | 05-REVIEW-FIX.md |
| WR-23 | warning | fixed | 05-REVIEW-FIX.md |
| WR-24 | warning | fixed | 05-REVIEW-FIX.md |
| WR-25 | warning | fixed | 05-REVIEW-FIX.md |
| WR-26 | warning | fixed | 05-REVIEW-FIX.md |
| WR-27 | warning | fixed | 05-REVIEW-FIX.md |
| WR-28 | warning | fixed | 05-REVIEW-FIX.md |
| WR-29 | warning | fixed | 05-REVIEW-FIX.md |
| WR-30 | warning | fixed | 05-REVIEW-FIX.md |
| WR-31 | warning | fixed | 05-REVIEW-FIX.md |
| WR-32 | warning | fixed | 05-REVIEW-FIX.md |
| WR-33 | warning | fixed | 05-REVIEW-FIX.md |
| WR-34 | warning | fixed | 05-REVIEW-FIX.md |
| IN-01 | info | open | - |
| IN-02 | info | open | - |
| IN-03 | info | open | - |
| IN-04 | info | open | - |
| IN-05 | info | open | - |
| IN-06 | info | open | - |
| IN-07 | info | open | - |
| IN-08 | info | open | - |
| IN-09 | info | open | - |
| IN-10 | info | open | - |
| IN-11 | info | open | - |
| IN-12 | info | open | - |
| IN-13 | info | open | - |
| IN-14 | info | open | - |
| IN-15 | info | open | - |
| IN-16 | info | open | - |
| IN-17 | info | open | - |
| IN-18 | info | open | - |
| IN-19 | info | open | - |
| IN-20 | info | open | - |
| IN-21 | info | open | - |
| IN-22 | info | open | - |
| IN-23 | info | open | - |
| IN-24 | info | open | - |
| IN-25 | info | open | - |
| IN-26 | info | open | - |
| IN-27 | info | open | - |
| IN-28 | info | open | - |
| IN-29 | info | open | - |
| IN-30 | info | open | - |
| IN-31 | info | open | - |
| IN-32 | info | open | - |
| IN-33 | info | open | - |
| IN-34 | info | open | - |
| IN-35 | info | open | - |
| IN-36 | info | open | - |
| IN-37 | info | open | - |
| IN-38 | info | open | - |
| IN-39 | info | open | - |
| IN-40 | info | open | - |
| IN-41 | info | open | - |
| IN-42 | info | open | - |
| IN-43 | info | open | - |
| IN-44 | info | open | - |
| IN-45 | info | open | - |
| IN-46 | info | open | - |
| IN-47 | info | open | - |
| IN-48 | info | open | - |
| IN-49 | info | open | - |
| IN-50 | info | open | - |
| IN-51 | info | open | - |
| IN-52 | info | open | - |
| IN-53 | info | open | - |
| IN-54 | info | open | - |
| IN-55 | info | open | - |
| IN-56 | info | open | - |
| IN-57 | info | open | - |
| IN-58 | info | open | - |
| IN-59 | info | open | - |
| IN-60 | info | open | - |
| IN-61 | info | open | - |
| IN-62 | info | open | - |
| IN-63 | info | open | - |
| IN-64 | info | open | - |
| IN-65 | info | open | - |
| IN-66 | info | open | - |
| IN-67 | info | open | - |
| IN-68 | info | open | - |
| IN-69 | info | open | - |
| IN-70 | info | open | - |
| IN-71 | info | open | - |
| WR-35 | warning | fixed | 05-REVIEW-FIX.md |
| IN-72 | info | open | - |
| IN-90 | info | open | - |
| IN-91 | info | open | - |
| IN-92 | info | open | - |
| IN-93 | info | open | - |
| IN-94 | info | open | - |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
