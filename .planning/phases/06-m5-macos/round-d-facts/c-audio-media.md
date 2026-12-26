# Topic C: system audio, per-process audio, now playing (Round D facts, 2026-12-26)

Tags: [VERIFIED] read this session in a primary source or in this project's files/CI logs; [CITED] someone else's report; [ASSUMED] not checked. No build or app was run.

Short source names: CRATE = objc2-core-audio 0.3.2 (https://docs.rs/crate/objc2-core-audio/0.3.2/source/); SDK = https://github.com/alexey-lysiuk/macos-sdk/tree/main/MacOSX26.5.sdk/System/Library/Frameworks/CoreAudio.framework/Versions/A/Headers ; CHROMIUM = https://chromium.googlesource.com/chromium/src/+/main/media/audio/mac/catap_audio_input_stream.mm ; AUDIOCAP = https://github.com/insidegui/AudioCap (6f609e8, AudioCap/ProcessTap/) ; MRA = https://github.com/ungive/mediaremote-adapter (ca788dc4) ; HOWDUNNIT = https://github.com/TehreemFarooqi/howdunnit (a9f74ba) ; CORESIM = https://github.com/appium/coresim (559c779) ; RI = https://github.com/actions/runner-images (21e9002, images/macos/).

## 1. Process tap

### Crate, features, unsafe
- `CATapDescription`, `CATapMuteBehavior`, all tap/aggregate/IO functions are in objc2-core-audio, module AudioHardware. All extern functions and all `CATapDescription` methods are `unsafe`. [VERIFIED: CRATE src/generated/AudioHardware.rs:1114-1130, 1465-1600, 1794-2100]
- New in Cargo.lock: `objc2-core-audio 0.3.2` and `objc2-core-audio-types 0.3.2`, both Zlib OR Apache-2.0 OR MIT, about 21.8 M downloads each. [VERIFIED: crates.io API; this repo's Cargo.lock has neither]
- Features (default-features = false): `std, AudioHardware, objc2, objc2-foundation, objc2-core-audio-types, block2, dispatch2`; types crate: `CoreAudioBaseTypes`. `AudioHardwareCreateProcessTap` is gated on `objc2`; `AudioDeviceCreateIOProcIDWithBlock` on block2 + dispatch2 + types; the list initializers on `objc2-foundation`. [VERIFIED: CRATE Cargo.toml, AudioHardware.rs]

### Call order
1. `CATapDescription::initStereoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &NSArray<NSNumber>)`, then `setName`, `setPrivate(true)`, `setMuteBehavior(CATapMuteBehavior::Unmuted)` (values Unmuted 0, Muted 1, MutedWhenTapped 2). [VERIFIED: CRATE]
2. `AudioHardwareCreateProcessTap(Some(&desc), &mut tap_id)`.
3. Read `kAudioTapPropertyFormat` (AudioStreamBasicDescription) and `desc.UUID().UUIDString()`.
4. `AudioHardwareCreateAggregateDevice(&CFDictionary, NonNull)` with `kAudioAggregateDeviceNameKey` ("name"), `kAudioAggregateDeviceUIDKey` ("uid", a fresh UUID), `kAudioAggregateDeviceIsPrivateKey` ("private") = 1, `kAudioAggregateDeviceTapAutoStartKey` ("tapautostart") = **0**, `kAudioAggregateDeviceTapListKey` ("taps") = [{`kAudioSubTapUIDKey`: tap UUID, `kAudioSubTapDriftCompensationKey`: 1}]. Tap-only, no sub-device: what Chromium ships. [VERIFIED: CHROMIUM Open(); SDK AudioHardware.h:1605-1645]
5. `AudioDeviceCreateIOProcIDWithBlock(NonNull(&mut proc_id), agg, Some(&dispatch_queue), block)`; block type `dyn Fn(NonNull<AudioTimeStamp>, NonNull<AudioBufferList>, NonNull<AudioTimeStamp>, NonNull<AudioBufferList>, NonNull<AudioTimeStamp>)`. [VERIFIED: CRATE AudioHardware.rs:1233-1240]
6. `AudioDeviceStart(agg, proc_id)`.
Teardown: `AudioDeviceStop`, `AudioDeviceDestroyIOProcID`, `AudioHardwareDestroyAggregateDevice` (asynchronous), `AudioHardwareDestroyProcessTap`. Chromium leaks the callback context if stop or destroy fails. [VERIFIED: CHROMIUM Stop/Close; AUDIOCAP ProcessTap.swift invalidate()]

- TapAutoStart must be 0: the header says that with a non-zero value `AudioDeviceStart` "will wait until a tapped process begins receiving its first audio". [VERIFIED: SDK AudioHardware.h:1636-1644] With 0 the IO proc runs on a silent Mac and delivers zeros. [CITED: https://dev.to/puritanic/capturing-macos-system-audio-with-a-core-audio-process-tap-11ka] cpal and AudioCap set it true; do not copy that. [VERIFIED: https://github.com/RustAudio/cpal/blob/master/src/host/coreaudio/macos/loopback.rs]
- Format: 32-bit float, stereo interleaved in one buffer. [VERIFIED: CHROMIUM OnCatapSample casts to float; format not measured] Take the rate from the aggregate (`kAudioDevicePropertyNominalSampleRate`), not only the tap: a report has the tap say 48 kHz while IO ran 44.1 kHz on Bluetooth. [CITED: puritanic] macOS 14 CATap "does not handle sample rate mismatches"; fixed in 15+, so never set a rate on 14. [VERIFIED: CHROMIUM ShouldDefaultDeviceUseInternalResampling]

### What to exclude
- **Recommendation: exclude nothing (empty array).** Windows parity: the WASAPI loopback hears the whole mix including Sucrose's own wallpapers (`crates/sucrose-sysinfo/src/audio.rs:420`, plain `AUDCLNT_STREAMFLAGS_LOOPBACK`; docs/legacy/services.md:145-152). 06-RESEARCH Pattern 7's "excluding Sucrose's own pids" would change behaviour: a theme that plays and visualizes its own music would go flat. This also removes the helper-process problem. [VERIFIED: code]
- If exclusion is ever wanted: the list holds AudioObjectIDs, got with `kAudioHardwarePropertyTranslatePIDToProcessObject` (qualifier pid_t) [VERIFIED: SDK AudioHardware.h:589-592]; process objects exist only for processes connected to the audio system [VERIFIED: SDK :586-588]; a later one needs `AudioObjectSetPropertyData(tap, kAudioTapPropertyDescription)` with a new list on process-list change (CHROMIUM does this for include lists). `bundleIDs` and `processRestoreEnabled` are macOS 26 only. [VERIFIED: SDK CATapDescription.h]

### Device changes, sleep, no device
- A global tap has no `deviceUID`. Chromium's all-devices tap listens only for the aggregate's `kAudioDevicePropertyDeviceIsAlive` and sample rate; it listens for default-output changes only when it targets one device. [VERIFIED: CHROMIUM PropertyListenerHelper]
- Reports of a running IO proc turning to exact zeros mid-session, cured only by destroying and recreating tap and aggregate. [CITED: https://developer.apple.com/forums/thread/825780, unanswered]
- **Recommendation:** rebuild both (debounced about 1 s) on default output change, aggregate not alive, aggregate rate change, wake, `kAudioHardwarePropertyServiceRestarted`, and once when samples are exactly zero while another process has output running. Tear down on sleep. Reason: cheap, and matches the Windows reopen behaviour. Bluetooth headset (HFP): read `mNumberChannels` per buffer; it can be mono. [VERIFIED: CHROMIUM comment]
- No output device at all: nobody's behaviour found. Treat any failure as "retry later" (audio.rs already retries). [ASSUMED]

### After a crash
- A private aggregate "is not persistent across launches of the process that created it"; a private tap is visible only to its creator. [VERIFIED: SDK AudioHardware.h:1605-1614, CATapDescription.h] Whether coreaudiod reclaims both at once after kill -9 is disputed (one report: the next tap delivered nothing). [CITED: https://dev.to/baurzhan_zhetenov_442c4cd/5-weird-bugs-i-hit-capturing-system-audio-cross-platform-rust-tauri-5el8 via search summary] CI: kill -9 a capturing process, start again, print the peak.

## 2. Permission

- Info.plist key `NSAudioCaptureUsageDescription`, macOS 14.2. [VERIFIED: https://developer.apple.com/documentation/bundleresources/information-property-list/nsaudiocaptureusagedescription]
- Without the key: no crash, no prompt, every call succeeds, zeros for ever. [CITED: https://www.thunderkitty.app/learn/2000-buffers-of-nothing/ ; https://github.com/fmasi/parley/pull/222] The same code from a terminal can work because it inherits the terminal's grant. [CITED: same]
- When it asks: Apple: "The first time you start recording from an aggregate device that contains a tap". [VERIFIED: https://developer.apple.com/documentation/coreaudio/capturing-system-audio-with-core-audio-taps] Chromium: `AudioDeviceCreateIOProcID` raises it and blocks; "If the user doesn't respond to the dialog, this call will time out in 60 seconds. When this happens all interactions with CoreAudio will fail until the audio process is restarted." [VERIFIED: CHROMIUM Open() comment] Others see `AudioDeviceStart` block. [CITED: thunderkitty] So both may block.
- Denied: noErr everywhere, IO proc fires, zeros. [CITED: parley (coreaudiod logs "Client is not granted access to the tap"); https://developer.apple.com/forums/thread/863750] A public probe: Chromium reads `kAudioTapPropertyDescription` from the tap and writes it back; failure means no permission. [VERIFIED: CHROMIUM ProbeAudioTapPermissions; not tested here]
- SPI: `dlopen("/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC")`; `TCCAccessPreflight(CFStringRef service, CFDictionaryRef NULL) -> int` (0 granted, 1 denied, else unknown/2 not determined); `TCCAccessRequest(service, NULL, ^(Boolean granted))`; service `kTCCServiceAudioCapture`. [VERIFIED: AUDIOCAP AudioRecordingPermission.swift; value 2 CITED: https://github.com/r3dbars/transcripted/pull/1768]
- Grant while running: the answer to the app's own request counts at once; a change made in System Settings reached the app only after relaunch (macOS offers Quit & Reopen), measured on macOS 27. [CITED: https://github.com/andreypudov/core-eq/blob/master/docs/INTERNALS.org :316-325] Another: a grant takes effect once the tap is rebuilt, and preflight is cached per process. [CITED: parley PR 222]
- **Recommendation:** preflight; if not determined call `TCCAccessRequest` (callback, nothing blocks); build the tap only after "granted"; never build while denied; if the symbols are missing, build on the capture thread. Reason: it avoids the one known hang without a helper process. After a Settings change the note should say a restart of Sucrose is needed (keep "rebuild and re-check" too).
- Code consequence: `AudioCapture::start()` blocks on `started.recv()` with no timeout (audio.rs:153-161) and the data hub calls it inline (`apps/sucrose/src/data_hub.rs:810`); `Drop` joins the worker. The macOS provider must report ready at once and set the tap up asynchronously, and drop must not wait on a stuck CoreAudio call. [VERIFIED: code]
- Responsible process: macOS charges helpers and children to the app ("responsible code"); for a launchd agent Apple DTS says use SMAppService or `AssociatedBundleIdentifiers`. [VERIFIED: Quinn, https://developer.apple.com/forums/thread/727396 and /678819] Started from Finder, the service is its own responsible code; renderers inherit it. [ASSUMED for our bundle] The fallback plist (`autostart.rs:185 launch_agent_plist`) has no `AssociatedBundleIdentifiers` (grep of the repo): **add `dev.sucrose.Sucrose`**, one key, cheap insurance. From a shell or CI step the responsible code is the terminal or runner agent, not Sucrose. [CITED: HOWDUNNIT scripts/ci-mac-audio.sh]
- Cannot be seen without a Mac: the prompt, its wording, behaviour after Settings toggles.

## 3. Per-process audio state ("only when other apps are silent")

- Read `kAudioHardwarePropertyProcessObjectList` ('prs#') on `kAudioObjectSystemObject`, then per object `kAudioProcessPropertyPID`, `...BundleID`, `...IsRunningOutput` (UInt32; "running IO and there is at least one active output stream"). [VERIFIED: SDK AudioHardware.h:586-592, 1962-1983]
- Permission: none documented; AudioCap lists processes before any grant exists. [ASSUMED from AUDIOCAP AudioProcessController; CI can prove it: run it with no AudioCapture row]
- Paused players: the flag means "output IO open", not "audible". Paused Spotify keeps it for seconds or longer; silent or muted streams and muted browser video keep it on. [CITED: https://github.com/LadybirdBrowser/ladybird/issues/15937 ; https://dev.to/yasin_zmen_2d39354b410f6/the-macos-playpause-key-goes-to-the-wrong-app-so-i-built-a-router-for-it-1i0k via search summary] Windows ignores muted and volume-0 sessions (audio.rs:53 `plays_for_another`); macOS has no such data: record in docs/FEATURES.md.
- System processes: alert and UI sounds play in `systemsoundserverd` [CITED: https://dev.to/zernonia/which-app-made-that-beep-tracing-system-sounds-on-macos-3987]; exclude it, as Windows excludes system sounds. No list of daemons that always run output was found; its exact bundle id and any always-on daemon must come from a CI dump and the real Mac.
- Listeners: the process LIST notifies; `IsRunningOutput`/`Input` listeners register but never fire (seen on macOS 26.x and 27). [CITED: https://dev.to/zernonia/per-app-volume-on-macos-without-an-audio-driver-fnb ; CoreEQ INTERNALS.org :69-73, sweep about 6 ms] **Poll** with the existing `Scanner` period.
- **Own processes are not all descendants.** WKWebView plays media in `com.apple.WebKit.GPU` (`UseGPUProcessForMediaEnabled` true on Cocoa [VERIFIED: WebKit UnifiedWebPreferences.yaml:7217-7225]), an XPC service whose parent is launchd. `descendants(own_root)` (audio.rs:13) misses it, so Sucrose's own web wallpaper would count as "another app" and mute itself. Projects resolve it with libSystem's private `pid_t responsibility_get_pid_responsible_for_pid(pid_t)` via dlsym. [CITED: https://github.com/TrigrD3/bartune/pull/475 ; https://github.com/egoist/mygo/issues/1397 (matched WebKit's own `_gpuProcessIdentifier` every time)]
- **Recommendation:** own = descendant of the service, OR responsible pid is in that tree, OR (bundle id starts `com.apple.WebKit.` and its responsible pid equals the service's responsible pid); also skip systemsoundserverd. Reason: covers launchd, Finder and terminal starts. CEF helpers, libmpv and libVLC are descendants [ASSUMED]; where AVPlayer's audio is attributed is unknown. CI: play one wallpaper per engine and print pid, ppid, responsible pid, bundle id, IsRunningOutput.

## 4. mediaremote-adapter

- Newest release v0.9.1 (2026-11-27), lightweight tag = commit `ca788dc4375c50433e64c7891a8002eda2018a3d`; HEAD 9e9dcbe only adds a .gitattributes line. No release assets. BSD-3-Clause (ship the text), 333 stars, not archived. [VERIFIED: clone, GitHub API]
- Ship: `bin/mediaremote-adapter.pl` (9.6 KB; Resources), `MediaRemoteAdapter.framework` (Frameworks, not linked), `MediaRemoteAdapterTestClient` (needed for `test`). Universal sizes as boring.notch ships them: framework binary 331,584 B, test client 127,200 B. [VERIFIED: https://github.com/TheBoredTeam/boring.notch/tree/main/mediaremote-adapter at b7611bb; its build may be older than 0.9.1]
- Upstream builds with CMake (arm64 + x86_64, `-fobjc-arc -fvisibility=default`, ad-hoc `codesign`). [VERIFIED: MRA CMakeLists.txt] CMake is not required (3 flags, 16 sources, no generated files). **Recommendation: clang from xtask** (no CMake dependency; CMake is on the runners anyway [VERIFIED: RI readmes]):
  `clang -dynamiclib -fobjc-arc -fvisibility=default -arch arm64 -arch x86_64 -mmacosx-version-min=14.2 -Iinclude -Isrc src/adapter/{commands,env,get,globals,keys,now_playing,repeat,seek,send,shuffle,speed,stream,test}.m src/private/MediaRemote.m src/utility/{Debounce,helpers}.m -framework Foundation -framework AppKit -framework UniformTypeIdentifiers -o .../Versions/A/MediaRemoteAdapter`
  and `clang -fobjc-arc -arch arm64 -arch x86_64 -mmacosx-version-min=14.2 -Isrc/test src/test/main.m src/test/NowPlayingTest.m -framework Foundation -framework MediaPlayer -o MediaRemoteAdapterTestClient`. [ASSUMED: not compiled here] Keep the versioned framework layout plus an Info.plist so codesign accepts it.
- Signature: upstream signs ad hoc only; perl needs no particular identity. Sign it with our certificate like every Mach-O (D-04). boring.notch re-signs on copy. [VERIFIED: CMakeLists, its pbxproj]
- Commands (absolute paths): `/usr/bin/perl <pl> <framework> get|stream [--micros --no-artwork --debounce=N]`; `/usr/bin/perl <pl> <framework> <testclient> test`. [VERIFIED: MRA README, pl script] Spawn with PERL5LIB/PERL5OPT cleared [ASSUMED good practice].
- Output: `get` prints `null` or one object. `stream` prints lines `{"type":"data","diff":bool,"payload":{...}}`; with diff, merge into the last full payload, a `null` value removes a key; `payload:{}` = nothing playing (also the first line when idle). [VERIFIED: README, src/adapter/stream.m]
- Keys: title, artist, album, duration, elapsedTime (s), timestamp (ISO string), playbackRate, playing, bundleIdentifier, parentApplicationBundleIdentifier, processIdentifier, mediaType, repeatMode, shuffleMode, trackNumber, totalTrackCount, startTime, artworkData (base64), artworkMimeType, and more. `--micros`: durationMicros, elapsedTimeMicros, timestampEpochMicros. durationMicros can be infinite (open issue #28): parse defensively. Artwork arrives inline, often in a later diff. No album artist, no subtitle. [VERIFIED: README, keys.m, now_playing.m]
- Exit codes: `get` 0 (also when it prints null, and when MediaRemote times out, so only `test` detects a closed path); script/load errors 1; `test` 0 works, 1 test-client path missing or signalled, 2 helper launch failed, 3 helper not ready in 3 s, 4 no data. [VERIFIED: get.m, test.m, helpers.m] Treat any non-zero as unsupported (boring.notch treats only 1 so; do not copy) and put a 10 s timeout on it. `test` may briefly show a fake now-playing entry. [VERIFIED: README]
- Perl missing: spawn fails, report unsupported (D-43). Apple said in 10.15 that "Future versions of macOS won't include scripting language runtimes by default". [VERIFIED: https://developer.apple.com/documentation/macos-release-notes/macos-catalina-10_15-release-notes] When Apple closes the path: `test` exits 4 and stream stays `{}`. [VERIFIED from code logic]
- **The stream does not watch its parent**: it ends on SIGTERM/SIGINT, or on SIGPIPE at its next write. Kill it on module stop and service exit; a service crash leaves perl until the next media change. [VERIFIED: stream.m; SIGPIPE default ASSUMED]
- macOS 26/27: upstream badge "last tested" macOS 27.0 (26A5425a), 2026-09-04, older than 0.8/0.9; the issue list searched shows no breakage on 26 or 27; reports of it working on 27.x are anecdotal. [VERIFIED: README; CITED: search] Newest 27 betas: unproven.
- Bundling elsewhere: boring.notch: script and test client in Resources, framework in Contents/Frameworks, runs `test` with a 10 s timeout, reads `stream` with diffs. [VERIFIED: boringNotch/helpers/MediaChecker.swift, MediaControllers/NowPlayingController.swift]

### Mapping to `media.rs` (build a `SessionRecord`, reuse `map()`; media.rs:70, 145)
| legacy key / field | from the adapter (--micros) |
|---|---|
| State | payload has a title |
| Title, Artist, AlbumTitle | title, artist, album |
| Subtitle, AlbumArtist | "" (not available) |
| SourceAppId | parentApplicationBundleIdentifier, else bundleIdentifier |
| TrackNumber, AlbumTrackCount | trackNumber, totalTrackCount |
| MediaType, PlaybackMode | "Music" for MRMediaRemoteMediaTypeMusic / kMRMediaRemoteNowPlayingInfoTypeAudio; video "Video" (string ASSUMED); else "Unknown" |
| PlaybackState | playing ? "Playing" : "Paused" |
| PlaybackRate | playbackRate |
| RepeatMode | 1 "None", 2 "Track", 3 "List", absent "Unknown" |
| ShuffleEnabled | shuffleMode 2 or 3 |
| Position / EndTime, MaxSeekTime | elapsedTimeMicros x10 ticks / durationMicros x10 ticks |
| StartTime, MinSeekTime | 0 |
| PositionSetFileTime | (timestampEpochMicros + 11_644_473_600_000_000) x 10 |
| ThumbnailString | decode artworkData, then `thumbnail_text(bytes, true)` (never crop: the crop is a Windows 10 quirk) |

The ids for repeat/shuffle are the README's command table; the read keys use the same numbers [ASSUMED; boring.notch reads shuffle != 1 as on]. `thumbnail_text` and helpers are `cfg(any(windows, test))` (media.rs:215 on): widen to macOS. A base64 decoder is needed (`base64 0.22.1` is in Cargo.lock; media.rs has only an encoder). The workspace `image` already has tiff and jpeg. [VERIFIED: files]

## 5. Hosted runners and audio

- **Every image we use has a default output device.** From this repository's own job logs (`system_profiler SPAudioDataType`, probe run 51661443686): macos-latest (26 arm64) and macos-15: "Apple Virtual Sound Device" default output 48 kHz and default input, plus "Null Audio Device"; macos-15-intel and macos-26-intel: only "Null Audio Device" (44.1 kHz, virtual, default in and out). [VERIFIED: jobs 159691403785, 159691404292, 159691404313, 159691404565]
- The Null Audio Device sometimes fails to appear on macOS 15 Intel larger runners (empty device list). [CITED: https://github.com/actions/runner-images/issues/13668] CI should print the list and `sudo killall coreaudiod` once if empty.
- Images install `switchaudio-osx` and `sox`. [VERIFIED: RI scripts/build/install-audiodevice.sh] BlackHole installs without reboot: `brew install --cask blackhole-2ch` then `sudo killall coreaudiod` [VERIFIED: HOWDUNNIT script and its green job]; older report says a reboot was asked (runner-images #11746). BlackHole is GPL-3.0; probably not needed.
- **Public CI that captures system audio through a tap:** HOWDUNNIT job `macos-audio` on macos-15, green 2026-12-26 (https://github.com/TehreemFarooqi/howdunnit/actions/runs/51920430629): Electron's loopback (Chromium CATap), BlackHole as default output, TCC rows written, asserts a tone is heard. [VERIFIED: workflow, script, job result] Not shown for Intel or macOS 26.
- Warning: CORESIM skips its tap tests in CI because on macos-26 and xcode-27 legs `AudioDeviceStart` blocked about 180 s and failed `MACH_RCV_TIMED_OUT`, not on macos-15. [VERIFIED: CORESIM CLAUDE.md:192-205] It granted only the node binary; an unanswered prompt for the responsible runner agent would explain it. [ASSUMED]
- Tap with no device, and tap on the Null Audio Device: unproven. CI step must print: `csrutil status`; device list; TCC rows; preflight before and after; OSStatus and duration of each call (with a hard timeout); ASBD; callback count, peak and RMS while `afplay` plays a tone; on all four images.

## 6. TCC grants on the runner (CI only, D-62)

- `access` table, 17 columns on 14-26: service, client, client_type, auth_value, auth_reason, auth_version, csreq, policy_id, indirect_object_identifier_type, indirect_object_identifier, indirect_object_code_identity, flags, last_modified, pid, pid_version, boot_uuid, last_reminded. [VERIFIED: RI scripts/build/configure-tccdb-macos.sh + configure-tccdb-macos-27.sh column list; HOWDUNNIT runs it on 15]
- Databases: system `/Library/Application Support/com.apple.TCC/TCC.db` (sudo), user `~/Library/Application Support/com.apple.TCC/TCC.db`. SIP is off and our images already hold Accessibility and ScreenCapture rows in both, for `/bin/bash`, `/opt/hca/hosted-compute-agent`, the provisioner and others. [VERIFIED: target/macos-ci/51208480858/probe-macos-{latest,15}/probe.log]
- Which database decides: Accessibility, PostEvent, ListenEvent, ScreenCapture are system-wide services; AudioCapture, Microphone, Camera are per-user. [ASSUMED: Apple documents neither; the runner script puts Microphone in both] **Write every row to both** (HOWDUNNIT and CORESIM do).
- client_type: 0 bundle id, 1 absolute path. auth_value 2 allowed, 0 denied. auth_reason 4 (or 3). csreq may be NULL (runner rows and HOWDUNNIT's bundle-id rows are NULL). [VERIFIED: RI script, HOWDUNNIT script]
```
INSERT OR REPLACE INTO access (service,client,client_type,auth_value,auth_reason,auth_version,csreq,policy_id,
 indirect_object_identifier_type,indirect_object_identifier,indirect_object_code_identity,flags,last_modified,
 pid,pid_version,boot_uuid,last_reminded)
VALUES ('kTCCServiceAudioCapture','dev.sucrose.Sucrose',0,2,4,1,NULL,NULL,0,'UNUSED',NULL,0,<now>,NULL,NULL,'UNUSED',0);
```
  Use `sqlite3 -cmd '.timeout 10000'`, then `sudo killall tccd` (both instances restart on the next request). [VERIFIED: HOWDUNNIT script, its comment on why]
- Services: `kTCCServiceAudioCapture, kTCCServiceListenEvent, kTCCServiceAccessibility, kTCCServicePostEvent, kTCCServiceMicrophone, kTCCServiceCamera`. No public example read here writes ListenEvent or Camera. [VERIFIED: the three scripts read]
- Clients: grant `dev.sucrose.Sucrose` (type 0), the bundle's executable paths (1), and for shell-started runs also the runner agent (`ps -axo comm= | grep hosted-compute-agent`) and `/bin/bash`. To prove the product identity, start with `open Sucrose.app` so the app is responsible, and print the responsible pid. [VERIFIED clients: HOWDUNNIT; effect for our bundle ASSUMED]
- macOS 27 images keep extra TCC databases under `ProtectedSystem` paths; the 15/26 recipe does not carry over. [VERIFIED: configure-tccdb-macos-27.sh]
- CI must print: both DBs' rows before and after, preflight result per service, and for one run with `auth_value 0` what preflight, the Chromium description probe and the samples show (this settles denied behaviour without a person).
