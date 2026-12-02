---
phase: 04
review: 04-REVIEW.md
titles: json
findings:
  - id: IN-51
    severity: info
    disposition: open
    title: "Wall-clock bounds in two press.rs tests can fail under load"
  - id: IN-52
    severity: info
    disposition: open
    title: "A forwarded press under InputDesktop is hit-tested twice"
  - id: IN-49
    severity: info
    disposition: open
    title: "`played` follows `SetVolume` but not `SetLoop` or `SetStretch`"
  - id: IN-50
    severity: info
    disposition: open
    title: "Doc comment of `load_in_place` not reflowed; a failed live volume is recorded as in force"
  - id: WR-31
    severity: warning
    disposition: fixed
    title: "A volume-only or pause-only difference in the Hello catch-up now makes a web renderer exit as a failed start (incomplete fix of WR-29)"
  - id: IN-48
    severity: info
    disposition: open
    title: "The WR-30 test asserts source text, not behaviour"
  - id: WR-29
    severity: warning
    disposition: fixed
    title: "A web renderer silently drops a settings difference that the Hello catch-up sends (WR-27 incomplete)"
  - id: WR-30
    severity: warning
    disposition: fixed
    title: "The page-volume shim tracks every created media element and shadow root in lists that are never pruned between level changes (WR-28 fix)"
  - id: IN-47
    severity: info
    disposition: open
    title: "The patched `Audio` constructor breaks `class X extends Audio`"
  - id: WR-27
    severity: warning
    disposition: fixed
    title: "The Hello catch-up sends `LoadSource` to renderers that cannot load a source in place"
  - id: WR-28
    severity: warning
    disposition: fixed
    title: "The WebView2 page-volume shim leaves sounds at full level that its tracking does not reach"
  - id: IN-43
    severity: info
    disposition: open
    title: "Already-defended-elsewhere: `unsafe impl Send` wrapper for a type that is already `Send`"
  - id: IN-44
    severity: info
    disposition: open
    title: "libVLC reads the new theme's property file twice for one `LoadSource`"
  - id: IN-45
    severity: info
    disposition: open
    title: "mpv `replace_set` cannot put back a name written with a list suffix"
  - id: IN-46
    severity: info
    disposition: open
    title: "Docs of `refresh_working_copies` and its call sites claim more than the code does"
  - id: CR-01
    severity: critical
    disposition: fixed
    title: "Dropped requests are logged with their full Debug payload, which includes passwordbox values"
  - id: CR-02
    severity: critical
    disposition: skipped
    title: "Keystrokes typed in any application reach Web and URL wallpaper pages by default"
  - id: WR-01
    severity: warning
    disposition: fixed
    title: "Respawned renderers start from a stale working-copy path and lose the user's property edits"
  - id: WR-02
    severity: warning
    disposition: open
    title: "ApplyProperty messages are never checked against MAX_FRAME; one large control ends the renderer's writer thread"
  - id: WR-03
    severity: warning
    disposition: open
    title: "restart_wallpapers aborts half way and reports failure after some renderers were already closed"
  - id: WR-04
    severity: warning
    disposition: open
    title: "A failed write is silently dropped when the editor's property set changes (unsaved edits lost without a log line)"
  - id: WR-05
    severity: warning
    disposition: open
    title: "A filedropdown with folder \".\" lets the editor overwrite or delete the theme's own manifest files"
  - id: WR-06
    severity: warning
    disposition: open
    title: "Heavy pause loses its release when a resume and a new pause arrive before the surface thread wakes"
  - id: WR-07
    severity: warning
    disposition: open
    title: "The service main thread can block on a slow sampler read when the data hub stops or a group is released"
  - id: WR-08
    severity: warning
    disposition: open
    title: "Default `cargo test` plays real web wallpapers on the desktop"
  - id: WR-09
    severity: warning
    disposition: open
    title: "`SettingChange::DeveloperPort` is the only numeric setting not validated"
  - id: WR-10
    severity: warning
    disposition: open
    title: "The install dialog has no way out when the connection to the service is lost"
  - id: WR-11
    severity: warning
    disposition: open
    title: "\"Pending\" UI state is never cleared when the request behind it is dropped (Arguments Save, Placement Mode)"
  - id: WR-12
    severity: warning
    disposition: open
    title: "A number box rewrites its text while the user is still typing"
  - id: WR-13
    severity: warning
    disposition: open
    title: "The editor's learned window \"frame shift\" is unbounded and permanent for the run"
  - id: WR-14
    severity: warning
    disposition: open
    title: "A full command queue drops Pause, Resume and PageMute for good; the pump never reconciles"
  - id: WR-15
    severity: warning
    disposition: open
    title: "The full address of the page (path and query) is logged at info level for every page load"
  - id: WR-16
    severity: warning
    disposition: fixed
    title: "mpv property deny-list is incomplete for names mpv resolves through aliases"
  - id: WR-17
    severity: warning
    disposition: open
    title: "Media Foundation `Player::load` always plays, so a Use during a pause starts the new video"
  - id: WR-18
    severity: warning
    disposition: open
    title: "libVLC `set_size` on the surface thread waits on the state mutex that Heavy resume and seek hold for seconds"
  - id: WR-19
    severity: warning
    disposition: open
    title: "GIF decoder bound is the whole source canvas, not a few screen-sized frames"
  - id: WR-20
    severity: warning
    disposition: open
    title: "Display assignment theme-name rule rejects valid library folders and the entry is then lost on the next save"
  - id: WR-21
    severity: warning
    disposition: open
    title: "`PortalEvent::Adapters` is documented and tested as \"fits one frame\" but per-name length is not bounded"
  - id: WR-22
    severity: warning
    disposition: open
    title: "One failing display path drops the stable id of every later monitor"
  - id: WR-23
    severity: warning
    disposition: open
    title: "`AppProcess::drop` can block forever when the job cannot be terminated"
  - id: WR-24
    severity: warning
    disposition: open
    title: "The 10 s start timeout of `MediaSession` is defeated by an unbounded join"
  - id: WR-25
    severity: warning
    disposition: open
    title: "The signature check and the installer launch work on a path, not on one file"
  - id: WR-26
    severity: warning
    disposition: open
    title: "No CI job has a timeout"
  - id: IN-01
    severity: info
    disposition: open
    title: "The asynchronous C# cache import (ImportPhase, props_waiting, worker thread) is redundant with the synchronous import at startup"
  - id: IN-02
    severity: info
    disposition: open
    title: "Stale `#[allow(dead_code)]` with a wrong reason on UseTransition"
  - id: IN-03
    severity: info
    disposition: open
    title: "Filter parsing is duplicated between FileTarget::accepts and list_files"
  - id: IN-04
    severity: info
    disposition: open
    title: "A file copy that finishes after the editor closed re-opens the document and drops the new selection"
  - id: IN-05
    severity: info
    disposition: open
    title: "`admit` reports `Register` when the Welcome could not be queued"
  - id: IN-06
    severity: info
    disposition: open
    title: "A failed sampler keeps the old settings for 60 s"
  - id: IN-07
    severity: info
    disposition: open
    title: "The Processor rule reads a stale load when the PDH collect fails"
  - id: IN-08
    severity: info
    disposition: open
    title: "A scanner that is replaced can still deliver a late answer"
  - id: IN-09
    severity: info
    disposition: open
    title: "Stale `#[allow(dead_code)]` attributes whose reasons have lapsed"
  - id: IN-10
    severity: info
    disposition: open
    title: "Restart prompt copy is ungrammatical for \"The new arguments\""
  - id: IN-11
    severity: info
    disposition: open
    title: "Opening the install dialog twice leaves the first one orphaned; Escape and close leave a stale `Open` global"
  - id: IN-12
    severity: info
    disposition: open
    title: "A pending slider or text change is lost when the editor document is dropped or the window closes inside the send window"
  - id: IN-13
    severity: info
    disposition: open
    title: "Doc comments in editor.rs contain literal backslash-backtick sequences"
  - id: IN-14
    severity: info
    disposition: open
    title: "`CefHost::navigate` is dead code and its doc points at a flow that does not exist"
  - id: IN-15
    severity: info
    disposition: open
    title: "A file whose name contains a literal `%XX` sequence cannot be served"
  - id: IN-16
    severity: info
    disposition: open
    title: "`pump_until` waits the full timeout when the completion handler is dropped without being called"
  - id: IN-17
    severity: info
    disposition: open
    title: "The Video page starts at full engine volume until the first volume call arrives"
  - id: IN-18
    severity: info
    disposition: open
    title: "A missing main frame after the document-start script registration leaves the renderer on a blank page without an error"
  - id: IN-19
    severity: info
    disposition: open
    title: "`ensure_file_with` leaves a partial temporary file when the write fails"
  - id: IN-20
    severity: info
    disposition: open
    title: "The CEF and WebView2 pumps duplicate about 400 lines of command handling"
  - id: IN-21
    severity: info
    disposition: open
    title: "mpv ignores a `volume` Numberbox that libVLC honours"
  - id: IN-22
    severity: info
    disposition: open
    title: "mpv `mute` property goes to mpv's own mute, which on WASAPI is a session mute"
  - id: IN-23
    severity: info
    disposition: open
    title: "libVLC start-failure reason reads thread-local `libvlc_errmsg` on the clock thread"
  - id: IN-24
    severity: info
    disposition: open
    title: "`Player::wait_event` handles a disconnected channel that cannot occur"
  - id: IN-25
    severity: info
    disposition: open
    title: "mpv crate manifest lost its final newline"
  - id: IN-26
    severity: info
    disposition: open
    title: "bindgen-vlc requires every listed function, including ones the engine never calls"
  - id: IN-27
    severity: info
    disposition: open
    title: "GIF `load_source` ignores `settings.stretch`"
  - id: IN-28
    severity: info
    disposition: open
    title: "Media Foundation output has no software device fallback"
  - id: IN-29
    severity: info
    disposition: open
    title: "libVLC dependency loading still searches the current folder and `PATH` after the system folders"
  - id: IN-30
    severity: info
    disposition: open
    title: "`place_vlc` removes the working `vlc` folder before the replacement is moved in"
  - id: IN-31
    severity: info
    disposition: open
    title: "Property parser lets a non-finite number through and then writes it as `null`"
  - id: IN-32
    severity: info
    disposition: open
    title: "Stray duplicate-case key survives next to the computed `valuetext`"
  - id: IN-33
    severity: info
    disposition: open
    title: "Unknown control types do not keep their field order as read"
  - id: IN-34
    severity: info
    disposition: open
    title: "Round-trip tests compare the re-read value with the first read, not with the file"
  - id: IN-35
    severity: info
    disposition: open
    title: "`chunks` hides an impossible overflow behind `unwrap_or(u16::MAX)`"
  - id: IN-36
    severity: info
    disposition: open
    title: "`PortalSettings::apply` ends in a catch-all that forwards any future change to the performance view"
  - id: IN-37
    severity: info
    disposition: open
    title: "Doc comments of two functions are merged in os_windows.rs"
  - id: IN-38
    severity: info
    disposition: open
    title: "CLAUDE.md status and engine list are stale"
  - id: IN-39
    severity: info
    disposition: open
    title: "The Pinger doc understates how long its thread can run after drop"
  - id: IN-40
    severity: info
    disposition: open
    title: "`CERT_E_REVOCATION_FAILURE` is not treated as \"revocation unknown\""
  - id: IN-41
    severity: info
    disposition: open
    title: "A timed-out installer keeps running while the caller sees a failure"
  - id: IN-42
    severity: info
    disposition: open
    title: "`embed` can leave the program's window hidden when `SetParent` fails"
open: 76
total: 85
recorded: 2026-12-02T14:43:13.082Z
---

# Phase 04: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| IN-51 | info | open | - |
| IN-52 | info | open | - |
| IN-49 | info | open | - (not in the current review) |
| IN-50 | info | open | - (not in the current review) |
| WR-31 | warning | fixed | 04-REVIEW-FIX.md (not in the current review) |
| IN-48 | info | open | - (not in the current review) |
| WR-29 | warning | fixed | 04-REVIEW-FIX.md (not in the current review) |
| WR-30 | warning | fixed | 04-REVIEW-FIX.md (not in the current review) |
| IN-47 | info | open | - (not in the current review) |
| WR-27 | warning | fixed | 04-REVIEW-FIX.md (not in the current review) |
| WR-28 | warning | fixed | 04-REVIEW-FIX.md (not in the current review) |
| IN-43 | info | open | - (not in the current review) |
| IN-44 | info | open | - (not in the current review) |
| IN-45 | info | open | - (not in the current review) |
| IN-46 | info | open | - (not in the current review) |
| CR-01 | critical | fixed | 04-87 (not in the current review) |
| CR-02 | critical | skipped | accepted for legacy parity (maintainer 2026-12-01, 04-CONTEXT D-31; FEATURES Mouse/keyboard forwarding) (not in the current review) |
| WR-01 | warning | fixed | 04-86 (not in the current review) |
| WR-02 | warning | open | - (not in the current review) |
| WR-03 | warning | open | - (not in the current review) |
| WR-04 | warning | open | - (not in the current review) |
| WR-05 | warning | open | - (not in the current review) |
| WR-06 | warning | open | - (not in the current review) |
| WR-07 | warning | open | - (not in the current review) |
| WR-08 | warning | open | - (not in the current review) |
| WR-09 | warning | open | - (not in the current review) |
| WR-10 | warning | open | - (not in the current review) |
| WR-11 | warning | open | - (not in the current review) |
| WR-12 | warning | open | - (not in the current review) |
| WR-13 | warning | open | - (not in the current review) |
| WR-14 | warning | open | - (not in the current review) |
| WR-15 | warning | open | - (not in the current review) |
| WR-16 | warning | fixed | 04-84 (not in the current review) |
| WR-17 | warning | open | - (not in the current review) |
| WR-18 | warning | open | - (not in the current review) |
| WR-19 | warning | open | - (not in the current review) |
| WR-20 | warning | open | - (not in the current review) |
| WR-21 | warning | open | - (not in the current review) |
| WR-22 | warning | open | - (not in the current review) |
| WR-23 | warning | open | - (not in the current review) |
| WR-24 | warning | open | - (not in the current review) |
| WR-25 | warning | open | - (not in the current review) |
| WR-26 | warning | open | - (not in the current review) |
| IN-01 | info | open | - (not in the current review) |
| IN-02 | info | open | - (not in the current review) |
| IN-03 | info | open | - (not in the current review) |
| IN-04 | info | open | - (not in the current review) |
| IN-05 | info | open | - (not in the current review) |
| IN-06 | info | open | - (not in the current review) |
| IN-07 | info | open | - (not in the current review) |
| IN-08 | info | open | - (not in the current review) |
| IN-09 | info | open | - (not in the current review) |
| IN-10 | info | open | - (not in the current review) |
| IN-11 | info | open | - (not in the current review) |
| IN-12 | info | open | - (not in the current review) |
| IN-13 | info | open | - (not in the current review) |
| IN-14 | info | open | - (not in the current review) |
| IN-15 | info | open | - (not in the current review) |
| IN-16 | info | open | - (not in the current review) |
| IN-17 | info | open | - (not in the current review) |
| IN-18 | info | open | - (not in the current review) |
| IN-19 | info | open | - (not in the current review) |
| IN-20 | info | open | - (not in the current review) |
| IN-21 | info | open | - (not in the current review) |
| IN-22 | info | open | - (not in the current review) |
| IN-23 | info | open | - (not in the current review) |
| IN-24 | info | open | - (not in the current review) |
| IN-25 | info | open | - (not in the current review) |
| IN-26 | info | open | - (not in the current review) |
| IN-27 | info | open | - (not in the current review) |
| IN-28 | info | open | - (not in the current review) |
| IN-29 | info | open | - (not in the current review) |
| IN-30 | info | open | - (not in the current review) |
| IN-31 | info | open | - (not in the current review) |
| IN-32 | info | open | - (not in the current review) |
| IN-33 | info | open | - (not in the current review) |
| IN-34 | info | open | - (not in the current review) |
| IN-35 | info | open | - (not in the current review) |
| IN-36 | info | open | - (not in the current review) |
| IN-37 | info | open | - (not in the current review) |
| IN-38 | info | open | - (not in the current review) |
| IN-39 | info | open | - (not in the current review) |
| IN-40 | info | open | - (not in the current review) |
| IN-41 | info | open | - (not in the current review) |
| IN-42 | info | open | - (not in the current review) |

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
