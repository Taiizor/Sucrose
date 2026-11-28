---
phase: 04-m3-engines-and-the-wallpaper-api
plan: 49
subsystem: properties-working-copies
tags: [properties, working-copy, webview2, cef, ipc, generated-pages, prop-02, prop-05]
requires:
  - phase: 04-m3-engines-and-the-wallpaper-api
    provides: "04-48: PropertiesHost, ApplyProperty, Engine::apply_property, CefEngine::apply_property, properties_dir; Round B: PageKind, builtin_set, js::property_calls_of"
provides:
  - "service/properties.rs: PropertiesKind (Base, WebView, CefSharp), kind_for, source_for, copy_path; open takes the kind"
  - "IPC: Assignment.properties (absolute path of the working copy), PROTOCOL_VERSION 14"
  - "engine-web: PageState carries the working copy path and the waiting property changes; page_calls reads the copy; property_listener, property_change_calls, js::property_calls_from"
  - "WebView2Engine::apply_property; generated pages take property changes on both engines"
  - "Log line: properties from working copy"
affects: [04-50, 04-51, 04-52, 04-53, 04-56, PROP-02, PROP-05]
requirements-completed: []
actuals:
  tokens: 36000
  tasks: 2
  commits: 2
plan_head_before: 589da1c9ae49f914a99a3fc81ebab4278ee0df91
plan_head_after: 9bd16b89fd51f99bedd12951920f3c9b5e4efbf4
tech-stack:
  added: []
  patterns: ["the service decides the working copy's path; the renderer only reads it and falls back to the source with one warning", "an assignment looks at the copy file when it is made, so a renderer started after the first change starts from it"]
key-files:
  created: []
  modified:
    - apps/sucrose/src/service/properties.rs
    - apps/sucrose/src/service.rs
    - apps/sucrose/src/render.rs
    - apps/sucrose/tests/portal.rs
    - crates/sucrose-ipc/src/protocol.rs
    - crates/sucrose-engine-web/src/page.rs
    - crates/sucrose-engine-web/src/js.rs
    - crates/sucrose-engine-web/tests/page.rs
    - crates/sucrose-engine-cef/src/engine.rs
    - crates/sucrose-engine-webview2/src/engine.rs
    - docs/FEATURES.md
key-decisions:
  - "Assignment.properties is Some only when the copy file exists at the time the assignment is made (made or refreshed in adopt_job), so a never-customized theme plays from its source exactly as before"
  - "The C# Cache\\Properties import now also runs once before the first wallpaper starts (service run), so a renderer sees imported customizations; the worker import of 04-48 stays and is a no-op afterwards (serialized by a lock)"
  - "The property queue moved from the CEF State into PageState so both engines and the page logic share one implementation"
  - "A URL page is the only page without a property listener; generated pages now take changes (the listener is the working copy's, else the built-in set's)"
status: complete
coverage:
  - id: D1
    description: "A Web theme's customization applies live on WebView2 and survives a restart: the restarted renderer's assignment names Properties/callsBase and logs 'properties from working copy'; the fixture's own file is unchanged"
    requirement: PROP-02
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs a_web_theme_on_webview2_applies_a_change_and_restarts_with_it (ignored test, run for this plan: ok)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Generated pages (Gif, Video, YouTube) take live changes on both engines and keep them in the WebView or CefSharp copy created from the built-in set, volume after muted"
    requirement: PROP-05
    verification:
      - kind: integration
        ref: "apps/sucrose/tests/portal.rs a_generated_page_change_applies_live_and_is_kept_in_its_cefsharp_copy (ignored test, run for this plan: ok)"
        status: pass
      - kind: unit
        ref: "service::properties::tests a_copy_created_from_a_built_in_set_keeps_the_legacy_order_with_the_volume_right_after_muted, the_kind_of_a_working_copy_follows_the_wallpaper_type_and_the_engine, a_working_copy_that_exists_is_used_as_it_is_also_for_a_built_in_set; sucrose-engine-web tests/page.rs (copy, fallback, listener)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Two monitors both start from the same working copy and receive each change"
    requirement: PROP-05
    verification:
      - kind: integration
        ref: "the WebView2 test ran on DISPLAY1 and DISPLAY9 (slot 0 and slot 1 both started; the restarted renderer of every slot logged properties from working copy)"
        status: pass
    human_judgment: false
duration: ~50min (including a 22 min session gap)
completed: 2026-11-28
---

# Phase 4 Plan 49: Working copies for every web wallpaper Summary

**A web wallpaper now starts from its working copy and takes live changes on both web engines: Base for Web themes, WebView and CefSharp for generated pages, chosen by the legacy rules, passed to the renderer as `Assignment.properties` (PROTOCOL_VERSION 14), and closed the 04-21 restart gap.**

## Performance

- **Duration:** about 50 min including a session interruption of about 22 min
- **Tasks:** 2
- **Files modified:** 11

## Accomplishments

- `PropertiesKind` and `kind_for` implement engines.md section 7: Web with its own file is Base on either web engine; Gif, Video and YouTube are WebView on WebView2 and CefSharp on CEF, from that engine's built-in set; the built-in GIF renderer, mpv, URL and Web without a file have none here.
- A copy that exists (also a D-20 import) is used as it is; opening writes nothing; the copy is created by the first change. The C# caches are imported before the first wallpaper starts.
- `Assignment.properties` carries the copy's path; `adopt_job` refreshes it so a restart or another monitor starts from it. Page calls come from the copy; an unreadable copy is reported once and the source plays (T-04-108).
- `WebView2Engine::apply_property` added; generated pages on both engines get the listener of the copy or the built-in set.

## Task Commits

1. **Task 1 (tracer): Web theme on WebView2 restarts with its changed working copy** - `56f4012a` (feat)
2. **Task 2: generated pages use their WebView and CefSharp copies** - `9bd16b89` (test; the engine and page code for Task 2 landed in Task 1's commit because the page and engine changes are shared)

**Plan metadata:** the commit of this SUMMARY with STATE.md and ROADMAP.md.

## Files Created/Modified

See the front matter. `docs/FEATURES.md` (CRLF, no final newline kept) has the properties row.

## Decisions Made

See `key-decisions`; none reopens an Accepted entry of docs/DECISIONS.md.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] clippy large_enum_variant on HelloReply**
- **Found during:** Task 1 (the new Assignment field grew the struct to 224+ bytes)
- **Fix:** `HelloReply::Assigned(Box<Assignment>)` in apps/sucrose/src/render.rs.
- **Committed in:** 56f4012a

**2. [Rule 1 - Bug] A restarted renderer did not see the copy**
- **Found during:** Task 1 (the first run of the integration test: no `properties from working copy` after the restart)
- **Issue:** the stored assignment was made before the copy existed and `adopt_job` did not refresh it.
- **Fix:** `Job::working_copy()` evaluated at assignment time and in `adopt_job`.
- **Committed in:** 56f4012a

**3. [Rule 3 - Blocking] Small additions outside the listed files**
- `js::property_calls_from`, `page::{property_listener, property_change_calls}`, `PageState::{push_property, take_properties, with_working_copy}` and the one-time import in the service `run`; the CEF-only property queue moved to PageState.

**4. Session interruption**
- The first session ended while `cargo xtask ci` ran. A resumed session verified HEAD, the working tree and the processes, reran `cargo xtask ci` (exit 0, no failure) and both ignored desktop tests, and finished Task 2. Nothing was lost.

---

**Total deviations:** 3 auto-fixed (1 bug, 2 blocking) and 1 interruption note.
**Impact on plan:** none on the architecture.

## Issues Encountered

- Running the two ignored desktop tests in one `cargo test` invocation made the CefSharp test fail once: both start a real service on the same desktop at the same time. Each passes when run alone (as the plan's verify command does). They should be run one at a time.
- The two-monitor part ran on DISPLAY1 and DISPLAY9 (both slots started and both restarted renderers logged `properties from working copy`). The one-monitor-only case was not needed.
- Line endings: `cargo fmt` rewrote CRLF files to LF; CRLF was restored (`sed 's/\r\?$/\r/'`) before the commit on `apps/sucrose/src/render.rs`, `apps/sucrose/src/service.rs`, `crates/sucrose-engine-cef/src/engine.rs` and `crates/sucrose-ipc/src/protocol.rs`. `docs/FEATURES.md` is CRLF with no final newline, kept. The other touched files are LF and were left alone. No known-flaky test failed.

## Known Stubs

None.

## Threat Flags

None: the path of `Assignment.properties` is computed by the service from a plain-name check (T-04-108).

## Next Phase Readiness

04-50 adds the mpv set, 04-51 the Sucrose set for URL wallpapers and Web themes without their own file; both plug into `PropertiesKind`, `kind_for` and `Assignment.properties`.

## Self-Check: PASSED

- `cargo xtask ci` exit 0; both ignored integration tests pass when run alone; `grep` criteria: `enum PropertiesKind`, `pub properties`, `fn apply_property` present; `docs/FEATURES.md` is w/crlf without a final newline; no Rust Sucrose process left.
