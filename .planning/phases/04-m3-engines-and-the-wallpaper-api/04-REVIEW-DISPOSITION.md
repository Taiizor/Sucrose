---
phase: 04
review: 04-REVIEW.md
titles: json
findings:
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
open: 66
total: 70
recorded: 2026-12-01T18:21:52.244Z
---

# Phase 04: Code Review Disposition

| Finding | Severity | Disposition | Source |
|---------|----------|-------------|--------|
| CR-01 | critical | fixed | 04-87 |
| CR-02 | critical | skipped | accepted for legacy parity (maintainer 2026-12-01, 04-CONTEXT D-31; FEATURES Mouse/keyboard forwarding) |
| WR-01 | warning | fixed | 04-86 |
| WR-02 | warning | open | - |
| WR-03 | warning | open | - |
| WR-04 | warning | open | - |
| WR-05 | warning | open | - |
| WR-06 | warning | open | - |
| WR-07 | warning | open | - |
| WR-08 | warning | open | - |
| WR-09 | warning | open | - |
| WR-10 | warning | open | - |
| WR-11 | warning | open | - |
| WR-12 | warning | open | - |
| WR-13 | warning | open | - |
| WR-14 | warning | open | - |
| WR-15 | warning | open | - |
| WR-16 | warning | fixed | 04-84 |
| WR-17 | warning | open | - |
| WR-18 | warning | open | - |
| WR-19 | warning | open | - |
| WR-20 | warning | open | - |
| WR-21 | warning | open | - |
| WR-22 | warning | open | - |
| WR-23 | warning | open | - |
| WR-24 | warning | open | - |
| WR-25 | warning | open | - |
| WR-26 | warning | open | - |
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

Dispositions: `open` (recorded, not yet triaged), `fixed`, `skipped`, `deferred`.
Set `deferred` by hand and put the reason in the Source cell; both are preserved. A `|` in the reason is kept as prose and escaped on the next run.
Re-running the gate keeps every row it can. A row the current review no longer reports is kept and its Source cell flagged, so a finding does not leave this record silently. ONE exception: when a finding id is REUSED by a different finding, the earlier decision cannot keep a row — the id is taken — and it is dropped. A RECORDED decision (anything but `open`) is named on the console when that happens; a row still at `open` is replaced silently, because `open` records no decision to lose.
