---
phase: 04-m3-engines-and-the-wallpaper-api
reviewed: 2026-12-01T23:30:00Z
depth: standard
files_reviewed: 4
files_reviewed_list:
  - apps/sucrose/src/render.rs
  - apps/sucrose/src/service.rs
  - crates/sucrose-engine-web/src/pages/PageVolume.js
  - crates/sucrose-engine-web/tests/pages.rs
findings:
  critical: 0
  warning: 2
  info: 1
  total: 3
  necessity: 0
status: issues_found
---

# Phase 4: Code Review Report

**Reviewed:** 2026-12-01T23:30:00Z
**Depth:** standard
**Files Reviewed:** 4
**Status:** issues_found

## Summary

Incremental re-review of the two fix commits after 95ee405d: 916112f3 (WR-27) and 598dac9b (WR-28). The service-side decision (`hello_catch_up`) is correct: a properties-only or theme_dir-only difference never reaches CEF or WebView2, mpv, libVLC and the built-in video player still get it, and a source or settings difference reaches every engine. On the renderer side a `LoadSource` for the same source and settings skips the reload and still applies the set, as intended. Two defects remain: the renderer's Unsupported no-op swallows a real settings difference for a web engine (the WR-27 fix is incomplete there), and the WR-28 tracking has no bound on the lists it fills. One minor regression in the patched `Audio` constructor. Open ledger findings are not repeated. Necessity was not assessed beyond the diff.

## Warnings

### WR-29: A web renderer silently drops a settings difference that the Hello catch-up sends (WR-27 incomplete)

**File:** `apps/sucrose/src/render.rs:890` (predicate at `apps/sucrose/src/render.rs:1007`), sent from `apps/sucrose/src/service.rs:3541`
**Issue:** `is_playing` already handles "same source and same settings", so the `is_unsupported_for_playing_source` arm is reached only when the source is the same and the settings differ (`played.0 == source` and `played.1 != settings`). The service still sends `LoadSource` in that case to every engine (`used = settings != sent.settings`). A CEF or WebView2 renderer answers Unsupported, and the arm now treats that as "nothing to do". Before WR-27 this exited as a failed start and the respawn played the stored assignment with the new settings. Now the renderer keeps running with the old loop, stretch and hardware-decoding values. Only the pause level and the volume are updated (`pause_level`, `audio.set_global`). `played` is not updated either, so the renderer and the stored assignment stay different. The stored assignment already holds the new settings, but nothing makes the renderer follow it. The properties-only case the arm was written for never reaches it: the service no longer sends it to web engines, and `is_playing` catches it on the renderer. The unit test checks only the predicate, so it does not show this.
**Fix:** Do not treat Unsupported as a no-op when the settings differ. Either keep the failed-start path for it, or apply the differences through the calls that exist for a page (`set_loop`, `set_stretch`), then record `played`. For example, delete `is_unsupported_for_playing_source` and its test, so that Unsupported stays a failure. If the restart is judged too noisy, make the service skip `LoadSource` for a web engine and send `SetLoop` and `SetStretch` instead:
```rust
Err(error) if is_unsupported_for_playing_source(&error, &played, &source) => {
    // same source, other settings: apply what a page can take, then remember it
    if played.1.looping != settings.looping { let _ = engine.set_loop(settings.looping); sync.looping.store(settings.looping, Ordering::SeqCst); }
    if played.1.stretch != settings.stretch { let _ = engine.set_stretch(settings.stretch); }
    played.1 = settings;
}
```
**Origin:** WR-27 (fix 916112f3, reported as a new id because the fix is incomplete).

### WR-30: The page-volume shim tracks every created media element and shadow root in lists that are never pruned between level changes (WR-28 fix)

**File:** `crates/sucrose-engine-web/src/pages/PageVolume.js:68-75` and `:203-212`
**Issue:** After WR-28 `track()` runs for every `new Audio()`, `createElement('audio'|'video')`, `load()`, `src` or `srcObject` assignment and every `loadstart`, `play`, `playing` and `volumechange` event. `track` pushes a WeakRef into `tracked` and tests membership with `tracked.some(deref)`. `tracked` and `roots` are pruned only inside `applyToMedia`, which runs only when the factor is set. A wallpaper page that creates a fresh `Audio` per sound effect, or a component framework that makes one shadow root per component instance, grows the arrays without bound for the whole run, because the factor rarely changes. Dead WeakRefs are kept, and every `track` call, which now happens on every `volumechange` and `loadstart`, scans the whole list on the page's main thread. Before WR-28 only elements that played or had a volume set were tracked, so the lists stayed small. This is an unbounded-growth defect in a script that runs in every frame of a long-lived wallpaper. It is not a micro-optimisation.
**Fix:** Use a WeakSet for membership and prune the arrays when they have doubled since the last prune:
```js
var trackedSet = new WeakSet();
var pruneAt = 256;
function track(element) {
  if (nativeSet && !trackedSet.has(element)) {
    trackedSet.add(element);
    tracked.push(wrap(element));
    if (tracked.length > pruneAt) {
      tracked = tracked.filter(function (ref) { return ref.deref() !== undefined; });
      pruneAt = Math.max(256, tracked.length * 2);
    }
  }
  applyToElement(element);
}
```
Apply the same prune to `roots` in the `attachShadow` wrapper. Note that `trackedSet.has(undefined)` is false and `WeakSet.add` throws a TypeError for a non-object, as the native setter would for a bad receiver.

## Info

### IN-47: The patched `Audio` constructor breaks `class X extends Audio`

**File:** `crates/sucrose-engine-web/src/pages/PageVolume.js:182-189`
**Issue:** `PatchedAudio` always constructs with `new NativeAudio(...)` and returns that object, ignoring `new.target`. A page that subclasses `Audio` gets a plain `HTMLAudioElement` back from `super()`, without the subclass prototype, so its methods and fields are missing. The native constructor honours `new.target`. The string test pins only the "needs new" error text.
**Fix:**
```js
var PatchedAudio = function Audio() {
  if (!new.target) {
    throw new TypeError("Failed to construct 'Audio': Please use the 'new' operator.");
  }
  var element = Reflect.construct(NativeAudio, arguments, new.target);
  track(element);
  return element;
};
```

---

_Reviewed: 2026-12-01T23:30:00Z_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
