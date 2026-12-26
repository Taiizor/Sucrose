# Phase 6 Round D: seams on HEAD (79034561), code reading only

Tags: every statement is [VERIFIED: file:line, read or grepped this session] unless marked [ASSUMED]. "Rec:" = recommendation, not fact.
Path shorts: CEF/, WK/, WEB/ = crates/sucrose-engine-cef, -webkit, -web; SI = crates/sucrose-sysinfo/src, PF = crates/sucrose-platform/src, SVC = apps/sucrose/src, PT = apps/sucrose-portal/src, T = apps/sucrose/tests, IPC = crates/sucrose-ipc/src.

## 1. System data groups

**Chain.** Theme `SucroseCompatible.json` non-empty template -> `SucroseCompatible::data_groups` (crates/sucrose-core/src/compatible.rs:212, key map :148-159, `DataGroup` :60) -> renderer `tell_data_wanted` (SVC/render.rs:321, :1439) -> `ToService::DataWanted` (IPC/protocol.rs:60) -> service `DataModule::want/release` (SVC/service.rs:3285-3299, :3373; data_hub.rs:336-368) -> hub thread only while a page wants a group (data_hub.rs:110-170; TICK 100 ms; rates `every_ticks` :81) -> `SystemState::read` (:552) -> `ToRenderer::Data(Vec<(DataGroup, String)>)` (protocol.rs:109) -> engines push into the page. Release on last page: data_hub.rs:869. Wiring service.rs:3200-3206.

**Error contract** (data_hub.rs:598-643): `SysInfoError::Unsupported` = group not sent at all; any other error = the legacy `*_unavailable()` object. So a macOS provider that returns `Os` errors already degrades correctly.

| Group | Public API (all in SI) | Keys, in order | OS code | macOS today |
|---|---|---|---|---|
| Date | `date_snapshot` date.rs:91; builder `snapshot` :47 | Day, Hour, Year, Month, State, Minute, Second, Kind, DayOfYear, Millisecond, DayOfWeek | `local_time` :64 (GetLocalTime) | **Unsupported** (:82-84) |
| Memory | `memory_snapshot` memory.rs:97, `memory_unavailable` :52; `MemoryStatus` :14, builder :35 | Name, State, MemoryLoad, MemoryUsed, VirtualName, MemoryAvailable, VirtualMemoryLoad, VirtualMemoryUsed, VirtualMemoryAvailable (f32, GiB) | `read` :66 (GlobalMemoryStatusEx) | Unsupported (:88) |
| Processor | `ProcessorSampler` processor.rs:287; pure `Tracker` :19, `payload` :110 | Max, Min, Now, Core, Name, Type ("Timer100NsInverse" in cores, numeric 557909248), Cores[{Index,IsMax,IsMin,Now,Name,TypeText,Type}], State, Thread, CoresMax, CoresMin, CoresNow, ProcessorCount | PDH :136 + WMI `processor_info` wmi_info.rs:269 | stub :379-409 |
| Graphic | `GraphicSampler` graphic.rs:139, `resolve_adapter` :52, pure `Tracker` :84 | Max, Min, Now, Name, State, Manufacturer | PDH GPU Engine 3D | stub :229-269 |
| Network | `adapters` network.rs:480, `ThroughputSampler`, `Pinger::start` :259, trait `PingBackend` :187 (online/resolve/send; portable `Pinger::with_backend` :273), `network_snapshot`, `NetworkReading`; ping object keys :132-139 (ResultText, Result, Address, RoundTrip, Fragment, Buffer, Ttl); HOSTS :17 | (object built by `network_snapshot`) | PDH + ICMP (`mod system` :322) | adapters/pinger Unsupported (:264-269) |
| Storage | `StorageSampler` storage.rs:238, `storage_snapshot` :124, `DriveRow` :11, `DiskThroughput` :44; units storage_units.rs | State, Drivers[drive keys :82-102], LogicalDrivers[], PhysicalDrivers[] (Name, Read, Write, ReadData, WriteData, FormatReadData, FormatWriteData) | WMI :171 + PDH | stub :320-345 |
| Battery (web) | `read_power_sources` power.rs:316, `battery_snapshot`, `PowerSources`, `BatteryRow` | 22 keys (list power.rs:501-523) | `read_sources` :320 (Win32_Battery, power plan, energy saver) | **Unsupported** (:346-349) |
| Power status (rules) | `power_status` power.rs:110, `PowerStatus` :41 | - | GetSystemPowerStatus | **done**: power/mac.rs (IOKit + Low Power Mode) |
| Bios, Motherboard | `bios_snapshot`/`motherboard_snapshot` wmi_info.rs:321/:330, builders :42/:58 | Name, State, Caption, Version, Description, ReleaseDate, Manufacturer, SerialNumber, CurrentLanguage ; Name, State, Product, Version, Manufacturer | WMI :279, :302 | Unsupported (:297, :312) |
| Device lists | `device_lists` wmi_info.rs:95 | used by SVC/telemetry.rs:553 (analytic device fields, analytic.rs:233) | WMI | Unsupported (:139). Easy to forget: a second consumer. |

sysinfo macOS deps: objc2, -core-foundation, -foundation, -io-kit(`ps`); no `libc`.

**Performance rules.** `Wants` (SVC/signals.rs:76; built service.rs:7829-7862) -> `SignalWorker::start` (signals.rs:257: ProcessWatch :263, loads :271, power :279, network :294) -> `SlowSignals` :113 -> `Signals` -> governor conditions (governor.rs:437-473). Memory is separate: `memory_load()` service.rs:2034 (from `memory_snapshot`), read at :7775. **On macOS only Battery and BatterySaver (and the event rules, FullScreen, ScreenSaver, Focus) get real values; Memory, Processor, Graphic, Network, Remote, Virtual never fire.** `Capabilities::performance_signals: true` (PF/os_macos.rs:92) covers only lock/sleep/switch/log off/screen saver (PF/lib.rs:460-463).

**Graphic adapter.** macOS adapter list already exists: `luid` = Metal registryID in PDH text form, vendor id from the name (PF/gpu_mac.rs:45-52, lib.rs:603-615). The Graphic rule therefore already picks and saves a Mac GPU, then warns that the load cannot be read (06-15-SUMMARY.md:170).

**Portal device lists.** `adapters_events` (service.rs:2201-) answers `GetAdapters` with `PortalEvent::Adapters`; network list = `network_adapters()` service.rs:2190 -> `sucrose_sysinfo::adapters()` (empty + WARN on macOS); Portal rows PT/settings/performance.rs:705-720, `adapter_disabled` :268. Settings push: `DataSettings::set_network/set_graphic_adapter` data_hub.rs:434-445.

**Change list:** cfg arms in date/memory/processor/graphic/network/storage/power/wmi_info/process_watch and their `cfg(windows)` markers; Cargo.toml features; unit tests `other_systems_report_the_provider_as_unsupported` (date.rs:205) and and `the_system_sampler_gives_the_date_and_leaves_out_what_this_os_cannot_read` (data_hub.rs:1301-1305, asserts Storage is None on non-Windows); FEATURES rows 58, 59, 61, 69, 70.

## 2. System audio

- Seam: `AudioCapture::start/format/snapshot/snapshot_with/Drop` (SI/audio.rs:138-214); the OS part is only `platform::spawn(latest: Arc<Mutex<Bands>>, stopped: Receiver<()>, ready: SyncSender<Result<String, SysInfoError>>)` (non-Windows stub :221-237, Windows `mod platform` :239-). `start` blocks on `ready`.
- Portable already: `visualizer::Visualizer::new(sample_rate)`, `push(&[f32] interleaved, channels)`, `take` (SI/visualizer.rs:74-180); `SampleFormat`/`convert` (audio.rs:22-90); `payload`.
- Lifetime: runs in the **service process**, started on the first hub read of `DataGroup::Audio`, dropped when the last page releases it (data_hub.rs:808-834, :869-893). `SystemAudio` template -> `DataGroup::Audio` (compatible.rs:152) is the whole chain; so D-10's "ask when a SystemAudio theme first starts" falls out of starting the tap inside `AudioCapture::start`.
- Today on macOS: `audio()` returns `None` as soon as capture says Unsupported (data_hub.rs:815-818), **before** the media fields, so the page gets no Audio group at all. A denied permission must not return Unsupported: D-10 wants silent data (zeros), and the media fields must still flow.
- There is no channel from the capture to the Portal for "permission not granted"; one has to be added (section 9).
- Test to change: `an_os_without_a_provider_reports_unsupported` (audio.rs:746).

## 3. Per-process audio ("only when other apps are silent")

- Chain: `follow_sound` (service.rs:2050-2095) -> `SoundModule::follow(.., capabilities().other_audio_detection, make_scanner)` -> `Scanner` thread every 1..10 s (SVC/sound.rs:107) calls `Platform::other_audio_playing(own_pid)` (service.rs:2070; trait default Unsupported PF/lib.rs:1116-1121; Windows PF/os_windows.rs:240) -> `Event::SoundOthers` -> `SoundModule::set_others` -> `sync_sound`.
- Pure part to reuse: PF/audio.rs `descendants` :13, `SessionReading` :36, `plays_for_another` :53.
- macOS: flag false (not set, os_macos.rs:86-104), one WARN "the silent rule stays off" (sound.rs:256-258). The Portal does **not** gate the checkbox on this flag (no `other_audio_detection` use in PT).
- `set_process_tree_volume` / `audio_session_volume` stay false on macOS; web volume there is page-side since Round C.
- Test instrument is Windows-only: `sucrose_platform::audio_session_levels` errors elsewhere (PF/lib.rs:806-815) and `read_tree_audio` (T/portal.rs:4016) `expect`s it; `xtask/src/audio_probe.rs` uses the same. Flipping `Need::AudioSessions` needs a macOS measuring instrument (Rec: a tap-based arm of `audio_session_levels` for pid sets; reason: the existing tests then run unchanged).

## 4. Media session

- `MediaSession::start` (SI/media.rs:427: worker + 10 s ready timeout), `fields()` :455, `thumbnail_if_changed()` :463; non-Windows stub :485-503. Only caller: data_hub.rs:836-866, i.e. only while a page wants Audio. Art travels as `ToRenderer::Blob` chunks (protocol.rs:118; data_hub.rs:190-245; cap `THUMBNAIL_TEXT_MAX`).
- Field map `map(record)` and the art fitting are `cfg(any(windows, test))` (media.rs:215-366); `media_unavailable()` :210 is the "nothing playing" map.
- macOS needs: a `platform::spawn` arm, cfg widening, a capability flag (D-12 says reported through capabilities; none exists), test `an_os_without_a_provider_reports_unsupported` (media.rs:1251).
- Watch: a wallpaper with sound appears as macOS "now playing" (deferred-items.md, "A wallpaper with sound shows as playing media"), so the reader may report Sucrose's own wallpaper. [ASSUMED that macOS would pick it; only a Mac can show it]

## 5. Input forwarding

**Windows chain.** `InputType`/`InputDesktop` -> `input_settings` (service.rs:10389) -> `Assignment.input: InputSettings` (protocol.rs:267-307; "applies at its next start") -> renderer: `devices()` + `engine.takes_input()` -> `event_loop.register_raw_input` (render.rs:535-547; only when needed, D-008) -> `LoopEvent::Input(InputEvent)` (render.rs:595-649): `cursor_inside(current_rect)`, `DesktopFocus`, `should_forward`, `PressGate` + `press_lands_on_desktop`, `should_post`, FocusClick, `wait_for_shell_press`, `KeyboardBack` + `focus_page` -> `engine.forward_input` -> CEF engine.rs:528 -> :575-590 -> `post_input` :717 -> `mouse_message`/`key_message` -> `post_to_widget(msg, wparam, lparam)` (browser.rs:1471) / `send_mouse_wheel` :1476; WebView2 engine.rs:548, :744; WebKit engine.rs:585 -> `Host::send_input`.

**Pure (PF/input.rs):** `InputEvent` :62 (physical pixels on the virtual screen; `Key{vk, scan, down, extended}` = **Windows** VK/scan codes; Debug hides keys), `InputFilter` :143, `mouse_message` :162, `key_message` :203, `key_event` :223, `devices` :264, `cursor_inside` :275, `mouse_events` :293, `should_forward` :324, `should_post` :343, `PressGate` :362, `KeyboardBack` :477. `position()` is None for Key/FocusClick (:133-137).

**macOS today.**
- `register_raw_input` -> Unsupported (PF/os_macos/event_loop.rs:336), WARN per web renderer.
- `cursor_position`, `press_lands_on_desktop` (always true), `primary_button` (Left) come from unsupported.rs (os_macos.rs:40-46). Because keys use `cursor_position()` for the inside test, **keys would be dropped until it is implemented**.
- `has_keyboard_focus` false, `wait_for_shell_press` NotShared (os_macos/surface.rs:380-387).
- `DesktopFocus::is_desktop` (render.rs:722-750) = `foreground_window().is_some_and(is_desktop_class)`: macOS answers None for the desktop and a bundle id otherwise, so with InputDesktop on nothing is ever forwarded (deferred-items.md, "The renderer's \"is the desktop in front\""). Fix: reuse `governor::desktop_has_focus` semantics (None = desktop).
- CEF: `window::Input::post` returns false (CEF/src/browser/window_mac.rs:241-249). The seam passes a Windows message triple, so macOS needs another shape. Rec: give `window::Input` the `InputEvent` and build the message inside the Windows arm; one-line reason: no fake WM_ codes on macOS.
- WebKit: `send_input` empty (WK/src/host/macos.rs:945; host.rs:271 other-OS stub).
- For a split Span, forwarded positions are relative to `picture`, not `rect` (06-14-SUMMARY.md:188); CEF's `origin` is already `view[0], view[1]` (engine.rs:362), but the inside test uses `current_rect` (render.rs:598).
- Test filter to remove: `NO_RAW_INPUT` allowance (T/portal.rs:2153-2171).
- D-11 keyboard permission (Input Monitoring): nothing exists for reading or requesting it.

## 6. Desktop focus

- `desktop_has_focus(Option<class>)` (SVC/governor.rs:158): None or Progman/WorkerW/SHELLDLL_DefView. Focus rule: service.rs:7777-7785 -> governor.rs:438. Sound rule: `SoundModule::poll_desktop` (sound.rs:265-269) on `SOUND_TIMER` (service.rs:5511) and at follow (:2091).
- macOS **already works with the approximation**: `foreground_of` returns None for Finder without a covering/level-0 window, else the bundle id (PF/foreground_mac.rs:54-85); tests governor.rs:1775-1778. Limit: any open level-0 Finder window counts as "not the desktop", focused or not.
- Round D adds only the Accessibility path (D-13): no Accessibility code, capability, request or wire message exists. The same answer must feed three readers: governor, sound module (service) and `DesktopFocus` (renderer). Rec: put the precise path behind `Platform::foreground_window` so all three get it.

## 7. Remote and Virtual

- `Signals.remote_session || remote_tool` (governor.rs:441); `virtual_app` (:469).
- Remote session: initial `session_snapshot().remote` (service.rs:7900-7912), then `SessionEvent::RemoteConnected/Disconnected` (service.rs:7880). macOS: `remote: false` hard-coded (PF/session_mac.rs:57-62) and no such events. D-46: session = `screensharingd` running **and** an established TCP connection on local port 5900 (06-CONTEXT D-46). It needs a polled signal; the event path alone cannot carry it. Rec: compute it in the SignalWorker beside the tool match and OR it into `remote_tool`; reason: the worker exists only while the rule is armed.
- Processes: `ProcessWatch::start/names` (SI/process_watch.rs:19-44) Unsupported off Windows; poll `LOAD_POLL` 1 s, names every 2nd (signals.rs:37, :41). Lists: `REMOTE_TOOLS` / `VIRTUAL_APPS` / `matched` (crates/sucrose-core/src/process_lists.rs:6, :64, :111): `.exe` names, whole-name ASCII-case-insensitive. macOS needs its own lists (D-46: executable name **or bundle id**, so the name source must yield both or the lists must be executable names only).
- Capability gating: none. PT/settings/performance.rs shows all rules; only hint = LowPowerHint (:154). 06-UI-SPEC:445 also wants Remote Desktop and Virtualization hints (no such keys in `rule_hint_key`) and "disabled with the line" for rules macOS cannot feed; `Capabilities` (PF/lib.rs:418-505) has no per-signal flags.

## 8. Microphone and camera

- CEF: `PagePermissions::on_request_media_access_permission` (CEF/src/browser.rs:1103-1131, installed :1213): on macOS `callback.cancel()` + log "...which is refused"; Windows returns 0. Comment :1108: missing usage text would end the process.
- CEF switches: `MACOS_DROPPED_SWITCHES` drops enable-media-stream, use-fake-ui-for-media-stream, enable-usermedia-screen-capture(ing) (WEB/src/args.rs:53-59, applied :478); test `macos_drops_the_switches_that_grant_camera_and_microphone` (WEB/tests/args.rs:94).
- WebKit, line 1: `NO_SCREEN_CAPTURE` replaces both `getUserMedia` and `getDisplayMedia` (WK/src/host.rs:40-57, injected first :138); test `the_first_script_takes_the_camera_the_microphone_and_the_screen_away` (host.rs:302-316; :320-333 also pin the script list).
- WebKit, line 2: delegate `media_capture` always `Deny`, ignores `kind` (host/macos.rs:439-451).
- WebKit page test: `refusal_checks` (WK/tests/macos_page.rs:531; page JS :499-523; skip line :586; :1497-1501 checks the replaced `getDisplayMedia`).
- App test: `cef_asks_the_person_nothing` (T/macos_engines.rs:1974) asserts microphone, camera, screen all not granted and the handler's log line.
- Plist: `assert!(!plist.contains("UsageDescription"))` (xtask/src/app_bundle.rs:942) and the same for CEF helper/side bundle plists (xtask/src/engines_mac.rs:643).
- Open item: deferred-items.md "A usage text for the microphone or the camera..." (:142-144): any usage text exposes `navigator.mediaDevices`; the script must let `getUserMedia` through only where allowed and still hold `getDisplayMedia`.

## 9. Portal and permission notes

- One composition exists: `permission_note(id, text, button, on_click, window, cx)` (PT/settings/row.rs:311-), **Warning look only**; no Info look, no button-less form, no granted line (06-21-SUMMARY.md:145). `footer_line` row.rs:251, `not_supported_text` :77.
- One user: Startup "Allow in the Background" (settings/general.rs:401 `background_note_shown`, :1271-1280); re-read on window activation `on_window_active` (general.rs:932-936; app.rs:349 calls only the General page); button opens a pane off the UI thread (:941-950), injectable `open_pane` (:521, :636).
- Pane enum: `SettingsPane::LoginItems` only, with fallback to System Settings (PF/lib.rs:223-246). Keys: only `Portal.Permission.OpenSettings` (locales/sucrose.en.yml:161).
- Attach points (06-UI-SPEC:185-193): General Sound footer + banner (system audio; banner.rs has `NoticeBanner`/`notice_banners`/`notice_banner` :92-206, two-banner cap in UI-SPEC:382); Wallpaper "Interaction Method" footer (Input Monitoring ×2, reveal desktop); Accessibility on General Sound focus checkbox, Wallpaper "only when desktop is focused", Performance Focus row; toast (Local Network); library load error and Move Library dialog (folders).
- Capability gating in the Portal = the Portal's **own** `sucrose_platform::current().capabilities()` (app.rs:355, settings/wallpaper.rs:764), plus `os == "macos"` checks. 06-UI-SPEC's per-row macOS table (:432-455) is not fully built: e.g. Interaction Module is not disabled on macOS (wallpaper.rs:1122, D-29).
- Service -> Portal state: `PortalEvent` (IPC/portal.rs:669-930; last `BackgroundImagePreviousUnknown` :929), `StartupInfo` :2546. Enums are append-only; `PORTAL_PROTOCOL_VERSION` = 20 (portal.rs:27, test :2651) is bumped only for what appending cannot express (:5-6); `PROTOCOL_VERSION` = 18 (protocol.rs:19). Permission state of the tap / Input Monitoring is known in the service or renderer, so it needs an appended `PortalEvent` (and renderer->service `ToService` variant if the renderer reads Input Monitoring).

## 10. Sucrose.app, localization, pinned engines

- `info_plist` (xtask/src/app_bundle.rs:203-245): CFBundleInfoDictionaryVersion, Identifier, Name, DisplayName, Executable (`sucrose`), PackageType, ShortVersionString, Version, IconFile, LSMinimumSystemVersion, LSApplicationCategoryType, LSUIElement, NSHighResolutionCapable, NSAppTransportSecurity{NSAllowsArbitraryLoadsInWebContent}. Tests :922-966. No usage text, **no `.lproj`/InfoPlist.strings generation anywhere** (grep of xtask: only CEF's own lproj). UI-SPEC:300-312 lists seven keys and English sources; it has **no microphone/camera strings** (D-57/D-61 came later).
- Localization: `cargo xtask localize` (xtask/src/localize.rs; targets PORTAL, SERVICE, SETUP :246; `REPLACED_KEYS` :105). Portal strings: locales/sucrose.<lang>.yml + translation-review.yml. Round C pattern: 06-40 added English keys plus a test-only `AWAITING_TRANSLATION` filter; 06-49 (12 languages) and 06-50 (12) translated, and 06-50 **removed** the filter (06-50-SUMMARY.md:113, :231), so a new key without 24 translations now fails `the_committed_locale_files_have_no_problem`: Round D must re-add the filter or translate in the same plan. D-63's codec-note correction (25 languages) is also Round D's.
- Pinned download pattern (for mediaremote-adapter): row in xtask/engines.toml (name, os, arch, url, sha256, size, layout, files, source, license; macOS libmpv mirrored by `cargo xtask mirror-libmpv-macos` to a release of this repository, engines.toml:26-32, :80-92); `fetch_engines.rs` (`ENGINES` :52 = 3 names, `parse_manifest` :272, `check_macos_pin` :371, `fetch_libmpv_dylibs` :761); macOS placement engines_mac.rs; bundling `plan()` app_bundle.rs:87 + `sign_order` :248 + license files :178; inventory xtask/licenses/. CI: restore/fetch/save triple in rust.yml:250-273. No **source build** precedent exists in fetch-engines.

## 11. Tests that return early on macOS; CI

`Need::AudioSessions`/`Need::SystemData`: T/common/mod.rs:118-121, reasons :162-163 (they print "Round D"). There is **no input `Need`**; input has only the WARN allowance (portal.rs:2171) and Windows-only `input_posted_to_an_application_reaches_its_window` (engines.rs:1611, `Need::Windows`, not Round D).

AudioSessions (T/portal.rs):
- :4113 `a_webview2_page_plays_at_the_set_volume` (:4209 `the_sucrose_volume_reaches_the_audio_sessions`, gate :4210): a Web theme without its own volume file gets the Sucrose volume. Callers: :4338, :4349, :4362.
- :4377 `the_global_volume_reaches_a_theme_with_properties` (callers :4507, :4519).
- :5928 `a_volume_change_reaches_the_running_wallpaper` (CEF sessions 0.30 for volume 30, mute for 0).
- :6025 `the_silent_rule_mutes_while_another_application_plays`.
- :6638 `a_level_left_by_a_killed_web_renderer_does_not_lower_the_next_start` (Windows per-exe session memory; on macOS the premise does not exist).
Also T/engines.rs:559-561: the session-level part of `a_brightness_change_reaches_the_running_libvlc_video` is cfg'ed out on macOS.

SystemData:
- portal.rs:4660 memory rule pauses; :4772 processor rule; :4826 graphics rule samples the selected adapter; :4964 `a_network_threshold_pauses` (callers :5029 ping, :5043 upload, :5057 download); :5075 rule change from the Portal takes effect; :5232 Heavy pause keeps picture, releases mpv; :5363 Heavy resume on mpv; :5533 `system_data_reaches_a_web_theme` (Graphic, Network, Storage, Battery; :5640 CEF, :5653 WebView2); :5670 Heavy pause suspends a web theme (:5872 CEF, :5885 WebView2).
- engines.rs:266 `a_heavy_pause_keeps_the_picture_and_releases_libvlc`.
Heavy-pause and rule-change tests need only the **Memory** rule, so a macOS memory reader unblocks them first. Rec: split `SystemData` per reader so each plan flips its own.

These tests are `#[ignore]`; CI runs only the names listed by hand in rust.yml's service-test steps (:739 Round B, :882 Round C, exact names with a passed count and "none skipped"), so un-skipping is not enough: names must be added there.

CI macOS legs (rust.yml:75-100): macos-latest arm64 limit 120 min, engine_tests full; macos-15-intel 150, full; macos-26-intel 150, short. Comments: target 90; Intel cold cache 102 and 118 min (run 51847276534); macos-26-intel took 104 min in run 51911142716 (deferred-items.md). Step limits (line=minutes): Test 447=30; engine 471=10; page 478=12; player 507=25; tracer 581=15; desktop 594=20; .app 609=20; app 623=40; sign 661=10; login items 707=15, 723=20; playing service 739=25; engine tests 774=45; new-engine service 882=40; screen saver 995=10 (**must stay last desktop step: it locks the session**); "No crash report" :1031. No step writes TCC today (D-62 adds it); virtual_display flags per leg.

## 12. Places that name Round D for this phase

Code/docs (multiline scan):
- CEF/src/browser/window_mac.rs:241 no input to a page yet.
- WK/src/host/macos.rs:944 same for WKWebView.
- WEB/src/js.rs:334 "the sound rules of Round D adjust the volume later" (VolumeLevel; phase-4 wording, comment only).
- apps/sucrose/tests/engines.rs:559, :561 audio session level left out on macOS.
- apps/sucrose/tests/portal.rs:2153 no mouse/keyboard forwarding WARN.
- apps/sucrose/tests/common/mod.rs:162, :163 skip reasons (letter "D" as an argument; a text grep for "Round D" misses it).
- docs/ARCHITECTURE.md:213 "permission texts of Info.plist ... (Rounds D and E)".
- docs/DECISIONS.md:626 microphone/camera refused until Round D; :628, :637 Round D words the Local Network question.
- docs/FEATURES.md:15 (mic/camera in CEF, Local Network wording, mic/camera in WKWebView); :16 Local Network wording; :75 keys and clicks until Round D.
- xtask, .github: none of this phase. The other hits of the grep are Phase 4/5 "Round D" history (ipc portal.rs, Portal sources, localize.rs, system_ops.rs, FEATURES Phase 4/5 paragraphs, MEASUREMENTS); ignore.

Planning, .planning/phases/06-m5-macos:
- 06-03-SUMMARY:181 raw input Unsupported.
- 06-12-SUMMARY:17, :156 input and desktop focus; DesktopFocus item.
- 06-13-SUMMARY:23, 06-29-SUMMARY:14, 06-51-SUMMARY:15 `affects` only.
- 06-14-SUMMARY:19 affects; :188 positions relative to `picture`.
- 06-15-SUMMARY:17 affects; :122 web Battery group and GPU load; :170 Graphic rule warns until the load is read (and the data hub likewise).
- 06-21-SUMMARY:18 affects; :145 Info look of the note.
- 06-22-SUMMARY:19 permission texts.
- 06-26-SUMMARY:16 flip `AudioSessions`, `SystemData`.
- 06-36-SUMMARY:141 mic/camera, :143 Local Network words, :145 and :239 input. 06-37-SUMMARY:291 input.
- 06-38-SUMMARY:185, 06-39-SUMMARY:187 `Host::send_input`.
- 06-42-SUMMARY:153 once objc2-core-audio and -types are in the lock (Round D), typed calls can replace the `msg_send!` module in the AVFoundation player.
- 06-48-SUMMARY:168, :170 audio sessions, system data.
- 06-51-SUMMARY:198 Round D's starting list (+ push permission); :213 codec-note correction; :216 D-60..D-62.
- deferred-items.md:21 renderer desktop check; :142, :144 usage text vs WebKit capture; :194 codec note in 25 languages.
- 06-REAL-MAC.md: none.
- 06-CONTEXT:87 Accessibility offer; :92 mic/camera; :95 D-60; :96 D-61; :97 D-62; :98 D-63 translations. 06-RESEARCH:78, :763. 06-PROBE:267 Local Network wording. 06-VALIDATION:157, :228, :311.
- PLAN files with a specific hand-over: 06-03:140, 06-10:31, 06-12:32 and :82, 06-15:38, 06-16:68 and :193 (serial number), 06-21:64, :85, :87, :120, 06-22:32, 06-26:28, 06-36:35, :125, :171, :174, 06-37:147, 06-39:34, :183, 06-40:41, 06-41:46 (Local Network), 06-46:191 (the audio tap measures libVLC's cube-root level), 06-48:33, :181, 06-51:233.
- PLAN files with only the boilerplate "MAC-03 ... Rounds D, E and F" row: 06-30:81, 06-31:80, 06-32:79, 06-33:103, 06-34:64, 06-35:85, 06-36:86, 06-37:101, 06-38:91, 06-39:88, 06-40:86, 06-41:91, 06-42:95, 06-43:90, 06-44:88, 06-45:81, 06-46:87, 06-47:89, 06-48:86, 06-49:73, 06-50:74, 06-51:88.

FEATURES.md rows whose macOS cell or text this round changes: 15, 43, 44, 55, 58, 59, 61, 69, 70, 71, 72, 73 (line numbers).

## What a runner or Mac must show (topic A leaves these open)
Unsettled by code: whether a tap/Input Monitoring/Accessibility grant written into TCC by a CI step takes effect for the ad-hoc/self-signed build (print each permission query result and a non-zero band peak, a received key event, an AX call result on each of the three legs); whether macOS reports Sucrose's own wallpaper as "now playing" (print the reader's bundle id while a sound wallpaper plays).
