---
status: resolved
trigger: "04-81 F1 (E4, DESK-05): Built-in (Media Foundation) Sığdırma Metodu — bakımcı: \"none sol üstte oynatıyor, fill sağda ve solda siyahlıklar var, uniform solda oyunuyor sağda siyahlık var, uniform fill videoyu kırpıp ekranı kaplıyor\" (maintainer chose: önce düzelt)"
created: 2026-11-30T22:53:17.089Z
updated: 2026-11-30T23:51:09.601Z
---

## Current Focus
<!-- OVERWRITE on each update - reflects NOW -->

bug_class: Bohrbug
hypothesis: resolved - H1 confirmed; None, Uniform and UniformToFill fixed (81c5f300); Fill open, moved to plan 04-82 (frame-server mode)
test: done - final stretch.rs run, recorded mutant, cargo xtask ci green; maintainer eye check of None/Uniform/UniformToFill
expecting: n/a
next_action: none in this session; the orchestrator plans and executes 04-82 for Fill

reasoning_checkpoint:
  hypothesis: "Media Foundation's media engine in HWND mode (MF_MEDIA_ENGINE_PLAYBACK_HWND) draws the UpdateVideoStream destination's size at the top-left of its window (the left/top offset is dropped) and letterboxes the source part inside it (aspect always kept), so None and Uniform, whose fit destinations are offset, show at the top-left, and Fill, whose destination has another aspect than the source, shows letterboxed"
  confirming_evidence:
    - "tests/stretch.rs on a Sucrose-owned window at HEAD (run2.log, runHEAD-stretch.log, loop-1..20.log: 20 of 20 failed): None seen [0,0,240,240] for wanted [360,150,600,390], Uniform seen [0,0,540,540] for [210,0,750,540], Fill seen [210,0,750,540] for [0,0,960,540] - exactly the boxes H1 predicted before the run"
    - "the maintainer's 1920x1080 run (04-81 E4) matches the same rule with the logged rectangles (None 720x720 box at 0,0; Uniform 1080x1080 box at 0,0; Fill square letterboxed)"
    - "IMFVideoDisplayControl via MR_VIDEO_RENDER_SERVICE is MF_E_UNSUPPORTED_SERVICE (0xC00D36BA) in this mode, so no aspect switch exists"
  falsification_test: "with the player's window moved to the fit destination and UpdateVideoStream given {0,0,w,h}, None and Uniform must show at the fit destination in tests/stretch.rs and on the maintainer's screen; any offset left would refute it"
  fix_rationale: "the placement the engine drops is done by the window itself (SetWindowPos of the player's child window to the fit destination, asynchronous so the surface thread is never waited on); the destination given to the engine is the whole window, whose aspect equals the source part's for None, Uniform and UniformToFill, so the engine has nothing to drop or letterbox. Fill cannot be fixed in HWND mode (aspect always kept) and goes to the frame-server mode of 04-82"
  blind_spots: "HiDPI scaling other than 100 % not tried on the real desktop; Span over two monitors not looked at by eye for the built-in player; Fill remains wrong (known, 04-82)"
  candidate_causes:
    - "code: player.rs relied on the destination offset of UpdateVideoStream (confirmed)"
    - "code/geometry: fit.rs or video_rects computing wrong rectangles (eliminated: logged rectangles correct)"
    - "environment: the media engine's presentation mode (HWND) has no stretch switch (confirmed, IMFVideoDisplayControl unsupported; DComp visual stretches but breaks the PrintWindow held frame of D-044)"
  and_gate: "yes for Fill: two conditions (offset dropped AND aspect kept) together explain all three wrong modes; None and Uniform need only the dropped offset, Fill only the kept aspect"

## Symptoms
<!-- Written during gathering, then immutable -->

expected: on the built-in video player (Media Foundation, Engine.Video = NebulaLive) the four Stretch Mode values place the picture like the legacy app and like libVLC/mpv: None = the clip at its own size, centred, black around; Fill = stretched to the whole monitor (aspect ignored); Uniform = the whole clip, aspect kept, centred, bars on both sides; Uniform to Fill = aspect kept, cropped, fills the monitor.
actual: maintainer's 04-81 run (release build, DISPLAY1 1920x1080 at 100 %, theme stretch-square = a 720x720 H.264 clip square.mp4 in target/round-e-lib/Library/stretch-square, Portal with SUCROSE_DATA_DIR=target\round-e, 2026-11-30 20:56–20:59Z): None plays at the TOP-LEFT of the screen; Fill leaves black bars right and left (not stretched); Uniform plays on the LEFT with black only on the right; Uniform to Fill crops and fills the screen (correct). On libVLC (same theme, 21:00Z) all four modes are correct. Verbatim (Turkish): "none sol üstte oynatıyor, fill sağda ve solda siyahlıklar var, uniform solda oyunuyor sağda siyahlık var, uniform fill videoyu kırpıp ekranı kaplıyor: builtin. vlc: none ortada oynuyor etrafda siyahlıklar var, fill ekrana gerilmiş, uniform yanlarda siyahlıklar, uniform fill videoyu kırpıp tam ekranı kaplıyor".
errors: none known. Service log (moved to target/round-e/Log-04-81/Service.2026-11-30.log): `setting changed setting=StretchType(None|Fill|Uniform|UniformToFill)` at 20:56:34, 20:57:18, 20:57:45, 20:58:03 (MF), and 20:59:19–21:00:26 on libVLC; the Renderer logs (Log-04-81/Renderer-*.log) hold whatever the MF player logs per stretch change. Also seen once: `wallpaper placed ... theme="stretch-square" rect=[0, 0, 1920, 1032]` at 20:58:36 then `rect=[0, 0, 1920, 1080]` 1.5 s later (the maintainer touched ScreenType WorkingArea/DisplayBound) — probably unrelated.
timeline: Media Foundation player added in 04-76 (HWND presentation mode, D-048); stretch added in 04-77 with the shared rectangles in crates/sucrose-engine/src/fit.rs. 04-77 only logged the rectangles on a 480x480 clip and never looked at the picture. First seen by eye in 04-81.
reproduction: release build; scratch data dir with Engine.Video = NebulaLive and the stretch-square theme selected on DISPLAY1; change Engine.StretchType (settings over IPC or a test helper); look at the picture (the renderer's own window can be read with PrintWindow via .claude/skills/port-feature/capture.ps1 — never capture the screen). Compare with Engine.Video = VlcPlayerLive.

## Eliminated
<!-- APPEND only -->

- hypothesis: B1 - the media engine exposes the EVR-style IMFVideoDisplayControl (MR_VIDEO_RENDER_SERVICE), so SetAspectRatioMode(MFVideoARMode_None) could make HWND mode stretch for Fill
  evidence: temporary probe in Player::apply_stretch (run3.log): IMFGetService::GetService(MR_VIDEO_RENDER_SERVICE, IMFVideoDisplayControl) failed with 0xC00D36BA (MF_E_UNSUPPORTED_SERVICE) on every call. HWND mode has no stretch switch. Probe removed.
  timestamp: 2026-11-30T23:07:05.445Z

## Evidence
<!-- APPEND only -->

- timestamp: 2026-11-30T22:56:56.679Z
  checked: target/round-e/Log-04-81/Renderer-0.2026-11-30.log, the `video fitted` lines of the MF player during the maintainer's run
  found: the rectangles given to UpdateVideoStream were the intended ones for native=720x720 on 1920x1080 - None destination=[600,180,1320,900], Fill [0,0,1920,1080] source whole, Uniform [420,0,1500,1080], UniformToFill source=[0,0.21875,1,0.78125] destination [0,0,1920,1080]. Each `stretch changed` came right after its `video fitted`.
  implication: fit.rs and video_rects compute the right rectangles; the stretch change reaches the player. The fault is in how Media Foundation uses them (or in the window it draws into), not in the geometry.

- timestamp: 2026-11-30T22:56:56.679Z
  checked: the observed pictures against the logged destinations
  found: None (dest 720x720 at 600,180) -> picture at the top-left = a 720x720 box at 0,0. Uniform (dest 1080x1080 at 420,0) -> picture on the left, black on the right = a 1080x1080 box at 0,0. Fill (dest 1920x1080, source 720x720 square) -> bars left and right = the square letterboxed into 1920x1080. UniformToFill (16:9 source part into 16:9 dest at 0,0) -> right.
  implication: every observation fits "offset of the destination dropped, size kept" plus "aspect ratio of the source part kept inside the destination". No observation needs a third cause.

- timestamp: 2026-11-30T22:56:56.679Z
  checked: crates/sucrose-engine-mf/src/player.rs (PlaybackWindow::create/resize, Player::apply_stretch) and engine.rs (WindowPump::set_rect)
  found: the child window always covers the whole surface at 0,0 (CreateWindowExW 0,0,w,h; resize SetWindowPos 0,0,w,h); the only placement is UpdateVideoStream(source, destination with left/top offsets, black border).
  implication: the code relies on the media engine honouring the destination's offset and stretching the source into it; nothing else places the picture.

- timestamp: 2026-11-30T23:00:48.825Z
  checked: new ignored test crates/sucrose-engine-mf/tests/stretch.rs (each_stretch_mode_shows_the_video_where_the_fit_rectangles_put_it) - a black 960x540 Sucrose-owned parent window at the bottom of the z-order (never activated), the real PlaybackWindow + Player playing a solid 240x240 H.264 clip (target/mf-stretch/square240.mp4, made with ffmpeg), each mode set with Player::set_stretch, the parent read back with PrintWindow(PW_RENDERFULLCONTENT) and the bounding box of the lit pixels measured (debug build, run2.log)
  found: None wanted [360,150,600,390] seen [0,0,240,240]; Fill wanted [0,0,960,540] seen [210,0,750,540]; Uniform wanted [210,0,750,540] seen [0,0,540,540]; UniformToFill wanted and seen [0,0,960,540]. Exactly the boxes H1 predicted before the run.
  implication: H1 confirmed on Sucrose's own window and reproduced deterministically without the desktop: Media Foundation (HWND mode) draws the UpdateVideoStream destination's size at the window's top-left (offset dropped) and letterboxes the source part inside it (aspect kept, never stretched). Same failure pattern as the maintainer's 1920x1080 run.

- timestamp: 2026-11-30T23:07:05.445Z
  checked: candidate fix B2 - the media engine created with MF_MEDIA_ENGINE_PLAYBACK_VISUAL (a DirectComposition visual inside a root visual of a target on the player's child window, device from DCompositionCreateDevice2) instead of MF_MEDIA_ENGINE_PLAYBACK_HWND; UpdateVideoStream gets the source part and a destination {0,0,w,h} whose aspect equals the part's (so MF adds no bars); the root visual's offset moves it to the fit destination and its scale transform stretches it (only Fill has a scale other than 1). tests/stretch.rs rerun on the same Sucrose-owned window (run4b.log)
  found: None wanted/seen [360,150,600,390]; Fill [0,0,960,540]/[0,0,960,540]; Uniform [210,0,750,540]/[210,0,750,540]; UniformToFill [0,0,960,540]/[0,0,960,540]. PrintWindow(PW_RENDERFULLCONTENT) reads the composition content (relevant for the Heavy-pause held frame). No extra commit on the first frame was needed for the picture to show.
  implication: the composition path places and stretches the picture exactly like sucrose_engine::fit in all four modes; the same test failed in 3 of 4 modes before the change, so it is the regression test.

- timestamp: 2026-11-30T23:18:45.876Z
  checked: the DirectComposition variant (B2) against the existing real-desktop MF tests (debug build, scratch data from TestService, tone.mp4): a_video_plays_on_media_foundation, a_video_on_media_foundation_plays_in_step_on_two_monitors, loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again, a_heavy_pause_keeps_the_picture_and_releases_media_foundation
  found: three passed (follower drift max 3.58 and 2.07 frames, no seek). The Heavy pause test FAILED: both renderers logged `heavy pause keeps the picture: no frame captured engine="MediaFoundation" frame=0.0` (HEAD's HWND mode read frame=1.0 in 04-77), so the engine stays at Light and is never released.
  implication: PrintWindow(surface) does not read the composition content of the player's child window in the real hierarchy. B2 as a whole breaks D-044's Heavy release for the built-in player.

- timestamp: 2026-11-30T23:18:45.876Z
  checked: probe test (temporary tests/probe_layered.rs): a top-level test window > an intermediate child (stands in for the surface) > the player's window; PrintWindow of the top-level, of the intermediate child and of the player window, with B2 and with HEAD's HWND mode (Uniform, 240x240 clip); plus B2 with the target on the intermediate child (O3)
  found: HWND mode: all three captures lit ([0,0,540,540] - the H1 top-left placement). B2: all three captures None (nothing lit); O3 also None. B2 only reads back when the target window is a direct child of the captured top-level window (tests/stretch.rs layout).
  implication: composition content of a nested child window is not readable with PrintWindow (whether DWM shows it on the real desktop cannot be proved with the allowed tool). A DXGI swap chain in the child (HWND mode) is readable. So placement must stay in HWND mode to keep the held frame; DirectComposition can only be considered for Fill, with that cost.

- timestamp: 2026-11-30T23:44:47.498Z
  checked: fix A (HWND mode kept; video_placement gives the source part and the fit destination as the player's window rectangle; apply_stretch calls UpdateVideoStream with destination {0,0,w,h} and moves the child window with SetWindowPos(SWP_ASYNCWINDOWPOS)) on tests/stretch.rs, whose Fill expectation is the Uniform box (HWND mode cannot stretch); runA2-stretch.log, loopA-1..20.log, runHEAD-stretch.log, loop-1..20.log, mutant1.log, after-mutant.log under target/mf-stretch
  found: fix A passes 20 of 20 loops (None [360,150,600,390], Fill and Uniform [210,0,750,540], UniformToFill [0,0,960,540], the second None again centred); HEAD fails 20 of 20 loops with the same test (None [0,0,240,240], Uniform [0,0,540,540]); an earlier mutant run (mutant1.log; its exact mutation was not recorded) failed the same way and the restored fix passed (after-mutant.log); the mutation is re-run with a recorded change in the next entry. The four existing real-desktop MF tests pass with fix A (deskA-*.log), including a_heavy_pause_keeps_the_picture_and_releases_media_foundation (the held frame is read in HWND mode)
  implication: fix A is the cause-level fix for None and Uniform; the regression test is red on HEAD and on the mutant and green on the fix. Fill stays the known open case.

- timestamp: 2026-11-30T23:44:47.498Z
  checked: maintainer eye check on the release build (target/release/sucrose.exe 02:33 local + sucrose-portal.exe, SUCROSE_DATA_DIR=target\mf-stretch-run, 2026-11-30 23:36:14Z-23:41:50Z, stopped with taskkill); renderer lines `video fitted stretch=None ... window=[600, 180, 720, 720]`, `stretch=Uniform ... window=[420, 0, 1080, 1080]`, `stretch=UniformToFill ... source=[0.0, 0.21875, 1.0, 0.78125] window=[0, 0, 1920, 1080]`, `stretch=Fill ... window=[0, 0, 1920, 1080]`
  found: maintainer: None, Uniform and Uniform to Fill look right ("evet doğru gördüm"); Fill shows no difference from Uniform ("uniform ile fill farkı yok değil mi şuan? normalde fill ekranı kaplaması gerekirdi?"), the known open part. Decision: option 3, the frame-server mode (Sucrose draws the frames itself, changes D-048), as plan 04-82, not in this session. The DComp draft is kept for reference at target/mf-stretch-run/drafts/player.rs.dcomp-variant
  implication: None, Uniform and UniformToFill are confirmed fixed on the real desktop; Fill is open until 04-82; DESK-05 stays open.

- timestamp: 2026-11-30T23:51:09.601Z
  checked: final gate on the working tree before the commit (after doc-comment-only edits naming Fill as the open case for 04-82): tests/stretch.rs once (target/mf-stretch/final-stretch.log); a recorded mutant, apply_stretch calling place_window(self.window, (0, 0, w, h)) (the window keeps its size but drops its offset, the engine's own failure moved to the window) (final-mutant.log); the file restored byte for byte and the test again (final-after-mutant.log); cargo fmt --all --check; cargo xtask ci (target/mf-stretch/xtask-ci-final.log)
  found: final: None [360,150,600,390], Fill and Uniform [210,0,750,540], UniformToFill [0,0,960,540], None again centred - ok. Mutant: None [0,0,240,240], Uniform [0,0,540,540] - FAILED. Restored: ok. fmt exit 0. xtask ci exit 0; no FAILED, panicked or error lines; every test result ok (sucrose 677 passed, 2 ignored)
  implication: the regression test kills the offset mutant and passes on the fix; the workspace is green. Committed as 81c5f300 (fix) and 20d7c18d (docs).

## Resolution
<!-- OVERWRITE as understanding evolves -->

root_cause: "Media Foundation's media engine in HWND mode (MF_MEDIA_ENGINE_PLAYBACK_HWND, D-048) ignores the left and top of the destination rectangle given to UpdateVideoStream (it draws that size at its window's top-left) and always keeps the aspect ratio of the source part inside it. Player::apply_stretch gave it the fit destination of sucrose_engine::fit inside a child window that covered the whole surface, so None (offset destination) showed at the top-left, Uniform (offset destination) on the left, and Fill (destination with another aspect ratio than the source) letterboxed. UniformToFill was right because its destination is the whole window at 0,0 with the source part's aspect. AND-gate: two engine properties together (offset dropped; aspect always kept); None and Uniform hit the first, Fill the second. IMFVideoDisplayControl is not offered in this mode (MF_E_UNSUPPORTED_SERVICE), so no setting turns either off."
fix: "Interim (commit 81c5f300): video_placement returns the source part and the fit destination as the rectangle of the player's own child window; apply_stretch gives UpdateVideoStream the part and the whole window {0,0,w,h} and moves the child window to the destination with SetWindowPos(SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS), so the IPC thread never waits on the surface thread; the black surface shows around it. HWND mode is kept because it keeps the PrintWindow held frame of the Heavy pause (D-044); the DirectComposition variant (MF_MEDIA_ENGINE_PLAYBACK_VISUAL) stretched Fill too but broke the held frame (frame=0.0) and was not taken (draft kept at target/mf-stretch-run/drafts/player.rs.dcomp-variant). Fill stays letterboxed like Uniform; the maintainer decided (2026-12-01, option 3) to move the built-in player to the frame-server mode in plan 04-82, recorded as a D-048 amendment (docs commit 20d7c18d). DESK-05 stays open until 04-82."
verification:
  oracle_type: specified (the fit rectangles of sucrose_engine::fit, which follow docs/legacy/engines.md section 3 and match libVLC's picture on the same theme)
  regression_test: "crates/sucrose-engine-mf/tests/stretch.rs each_stretch_mode_shows_the_video_where_the_fit_rectangles_put_it (ignored, needs a desktop; a Sucrose-owned black window at the bottom of the z-order, never activated, a 240x240 H.264 clip, PrintWindow of its own window): red on HEAD 20/20 loops, green on the fix 20/20 loops and in the final run; Fill is asserted as it is today (the Uniform box) and documented as the open case for 04-82"
  boundary_neighbors: "unit test player::tests::the_window_is_the_fit_destination_and_has_the_aspect_ratio_of_the_part_shown_in_it sweeps 1x1, 100x30, 30x100, 640x360, 720x720, 3840x2160 and 1080x1920 clips on 1920x1080, 1080x1920, 3840x1080 and 1920x1032 surfaces for every mode (window = fit destination; aspect of the window equals the part's within a pixel for all but Fill); plus the 720x720 on 1920x1080 and larger-than-surface None cases"
  mutation: "apply_stretch with place_window(self.window, (0, 0, w, h)) (offset dropped): test red (None [0,0,240,240], Uniform [0,0,540,540]); restored byte for byte: green"
  regressions: "cargo xtask ci (fmt, clippy -D warnings, test --workspace) green, target/mf-stretch/xtask-ci-final.log; the four real-desktop Media Foundation tests (a_video_plays_on_media_foundation, a_video_on_media_foundation_plays_in_step_on_two_monitors, loop_mode_turned_on_after_the_end_plays_a_media_foundation_video_again, a_heavy_pause_keeps_the_picture_and_releases_media_foundation) passed with the fix (deskA-*.log), the Heavy pause held frame included"
  real_desktop: "maintainer eye check on the release build (target/release/sucrose.exe + sucrose-portal.exe, SUCROSE_DATA_DIR=target\\mf-stretch-run, 2026-11-30 23:36:14Z-23:41:50Z, stretch-square 720x720 on DISPLAY1 1920x1080): None, Uniform and Uniform to Fill CONFIRMED right ('evet doğru gördüm'); Fill looks like Uniform (known, 04-82). Only in tests, not on the real desktop: the 240x240 test window readbacks, the mutation, the dimension sweep; HiDPI other than 100 % and Span were not looked at by eye"
  guardrail_verdict: accepted (interim; Fill recorded as open, not claimed)
files_changed: [crates/sucrose-engine-mf/src/player.rs, crates/sucrose-engine-mf/Cargo.toml, crates/sucrose-engine-mf/tests/stretch.rs, docs/FEATURES.md, docs/DECISIONS.md, .planning/phases/04-m3-engines-and-the-wallpaper-api/deferred-items.md]
commits: [81c5f300 fix, 20d7c18d docs]
