---
phase: 06-m5-macos
plan: 75
subsystem: testing
tags: [macos, ci, proof-table, permissions, microphone, camera, input, media-session, docs, real-mac]

requires:
  - phase: 06-m5-macos
    provides: "06-52 to 06-74: system data, sound, now playing, mouse, keys, desktop focus, microphone, camera, local network, folders, their notes and their texts in 25 languages"
provides:
  - "The table \"Round D: requirement part × proof\" in 06-VALIDATION.md: 26 parts of MAC-03, each with its tests, its run and its real-Mac rows, and 36 edge cases"
  - "CI run 53282671280 of the round's last state (commit 564c16ba): all ten jobs green"
  - "The material of the round for the maintainer (below)"
affects: [phase 6 Round E, phase 6 Round F, the real-Mac session]

actuals:
  # chars/4 over the patches of this plan's commits without the probe's own; the files read and the output are not counted.
  tokens: 123400
  tasks: 2
  commits: 12

plan_head_before: bf567762be156d85e88e36e61774d0e2b08fc0c0
plan_head_after: 564c16ba3fbb4a50d10fc273bc2660bebf2f1093

tech-stack:
  added: []
  patterns:
    - "A test left out by a flag of the workflow prints a line that says so, and the record is compared with the flags: a missing line is a failure, a line against its flag too"

key-files:
  created: []
  modified:
    - .planning/phases/06-m5-macos/06-VALIDATION.md
    - .planning/phases/06-m5-macos/06-REAL-MAC.md
    - .planning/phases/06-m5-macos/06-UI-SPEC.md
    - .planning/phases/06-m5-macos/COVERAGE.md
    - .planning/phases/06-m5-macos/deferred-items.md
    - docs/FEATURES.md
    - docs/ARCHITECTURE.md
    - docs/DECISIONS.md
    - .claude/rules/platform-ffi.md
    - .claude/rules/ui.md
    - .planning/phases/06-m5-macos/06-PROBE.md
    - .github/workflows/rust.yml
    - .github/workflows/macos-probe.yml
    - apps/sucrose/src/data_hub.rs
    - crates/sucrose-engine-gif/tests/macos_present.rs
    - crates/sucrose-engine-webkit/src/host.rs
    - crates/sucrose-engine-webkit/src/lib.rs
    - crates/sucrose-engine-webkit/tests/macos_page.rs

key-decisions:
  - "MAC-03 is not marked: 25 of the 26 rows of the proof table say real Mac only"
  - "A looping sound that lost its length on macOS 15 is left to play; the script pauses it only out of seeks that do not end, or when its round has to be over, and every restart waits for the end of the seek (D-084)"
  - "The engine evidence of a Mac is uploaded before macOS is asked about its display, and no such question is waited for without a limit"

requirements-completed: []

coverage:
  - id: D1
    description: "The proof table of Round D, the edge cases, the real-Mac list and the documents agree"
    requirement: MAC-03
    verification:
      - kind: other
        ref: "Task 1 verify command of 06-75-PLAN.md, exit 0"
        status: pass
    human_judgment: false
  - id: D2
    description: "A green run of the round's last state with every named line on the three hosted Macs"
    requirement: MAC-03
    verification:
      - kind: e2e
        ref: "CI run 53282671280; Task 2 verify command of 06-75-PLAN.md on target/vlog/06-75-ci.txt, with the one term of deviation 1, exit 0"
        status: pass
    human_judgment: false
  - id: D3
    description: "The pictures and the Turkish texts of the round"
    verification: []
    human_judgment: true
    rationale: "The maintainer looks at the pictures and reads the texts at the end-of-round question (D-01)"

completed: 2027-01-02
status: complete
---

# Phase 6 Plan 75: The proof table of Round D, and its last run Summary

**Every part of MAC-03 names its tests in run 53282671280, green on all ten jobs, or its real-Mac row. MAC-03 stays open, because 25 of the 26 parts still need a real Mac for something.**

## Performance

- **Completed:** 2027-01-02
- **Tasks:** 2 of 2
- **Push 7:** three runs of the three allowed, and five probe runs

## Accomplishments

- The table with 26 parts and 36 edge cases, the documents of the round read through once more, the rule files with every function Apple does not document, and the real-Mac list up to RM-168 in an order one person can follow.
- Run 53282671280 (`564c16ba`), the last one of the round. Tests passed over all steps: 5,093 on macos-latest, 5,093 on macos-15-intel, 5,083 on macos-26-intel; none failed, and "No crash report of Sucrose (macOS)" is green on the three.
- macos-26-intel, which stopped drawing windows in four runs of pushes 5 and 6, drew them all in the three complete runs since.
- A second fault of WebKit with looping sounds found, on macOS 15 alone: it loses the length of the clip and may then seek without an end. Measured against WebKit's own log and mended as far as a page script can: a sound no longer starts over after two seconds in every round, and the seeks without an end are ended (D-084, 06-PROBE.md).

| Job | Result | Time | Limit |
|---|---|---|---|
| fmt | success | 1 min | - |
| check (macos-15-intel, x86_64) | success | 120 min | 200 min |
| check (ubuntu-24.04-arm, aarch64) | success | 4 min | - |
| check (windows-latest, i686) | success | 10 min | - |
| deny | success | 2 min | - |
| check (macos-latest, aarch64) | success | 113 min | 170 min |
| check (ubuntu-latest, x86_64) | success | 4 min | - |
| check (windows-11-arm, aarch64) | success | 8 min | - |
| check (windows-latest, x86_64) | success | 35 min | - |
| check (macos-26-intel, x86_64) | success | 104 min | 180 min |

## MAC-03: not marked

25 of the 26 rows of the table say "real Mac only" for some part of their proof. The one without is "all groups in a page". By the Complete rule (case 2) and the addition of 06-75 MAC-03 is left out of `requirements-completed` and stays Pending until the one real-Mac session after Round F (D-01, D-38). This is the expected result. Flagged for /gsd-verify-work with the rows of 06-REAL-MAC.md.

- No part is left out on all three legs: no row says "no image showed it", and no flag of rust.yml closes a part.
- On macos-26-intel the short set leaves out the mouse on a 2x display and in a Span, the keys on WKWebView, and WKWebView's half of the allowed microphone.
- No hosted image has a camera that WKWebView can open (its made-up one stands in), a GPU load, a battery, a question of macOS that somebody could answer, or macOS 14.2.
- "flagged: not covered" below the table: two wallpapers that listen at once, a time zone changed while Sucrose runs, a device of the home network that a page calls with its own script, and Rosetta for this round's readers and permissions.

## The seven pushes of Round D

| Push | Plan | Runs (red or repeated ones first) | Run that counts |
|---|---|---|---|
| 1 | 06-54 | probe 51989344290 | probe 51997365085 |
| 2 | 06-58 | 52029150031 (cancelled by a later push) | 52031486178 (the steps of the plan; the three Mac legs red in steps of other plans) |
| 3 | 06-62 | 52053885639, 53057872477 | 53074863886 |
| 4 | 06-66 | 53096052018, 53109695936, 53119116036 (two legs red for failures outside the plan) | 53134326449 (after their fix) |
| 5 | 06-69 | 53146296465, 53174266354 | 53161041161 (each test of the plan; no run with three green legs) |
| 6 | 06-72 | 53189167584, 53209680868 | 53229126560 |
| 7 | 06-75 | 53241736049 (macos-26-intel stood still), 53260748227 (two legs red) | 53282671280 |

## Task Commits

1. **Task 1** (documents): `fd24c430`, `82cda6c2`, `bbde3852`, `9c6f5759`, `bb0c0110`
2. **Task 2:** `e61a94b0` (two comments, the first pushed commit), `0ac6293c` (the evidence of a Mac that stands still, the second), `a8e2117d` (the GIF pace), `94435ba4`, `d8762a20` and `564c16ba` (looping sounds, the third), the probe `72083eb5` to `58e431d9`; the close of the round in the commits after them

## Deviations from Plan

**1. The empty frame says `refusing`, not `gone`.** Task 2's check asks for `capture screen page=refusing frame=gone`; WebKit runs Sucrose's script in an empty frame too (06-72-SUMMARY, deviation 1). The check ran with that one term changed.

**2. Task 1 ran while push 6 was still red**, so that the waiting hours were used: its table first stood on run 53189167584 for the six parts of push 6 and follows 53229126560 and this run now.

**3. `apps/sucrose/src/data_hub.rs`:** two comments spoke of a loopback capture, which macOS does not have.

**4. Push 7 took its three runs.**

- **53241736049:** macos-26-intel failed "macOS engine tests (Round C)" and then stood still in the step that asks macOS about its display, until the job's 180 minutes were over. GitHub holds no log of such a job, so the failed test is not known. It did not come back in the two runs after it. The evidence is uploaded before those questions now.
- **53260748227:** macos-latest failed the pace of a GIF by 4 ms, because the timers of that image are up to 0.1 s late; the limit follows the lateness measured in the same pass now (`macos_present.rs`, a file of 06-46, outside this round's plans). macos-15-intel failed the check of a looping sound: a tone stood for 6.6 s. That was a real fault, and partly Sucrose's own (below).

**5. Five probe runs for the looping sounds** (53269370071, 53271927999, 53273904492, 53278055992, 53280600434), pushed without a run of the Rust workflow. WebKit's log shows that macOS 15 takes the place after a loop's seek for the length of the clip. The script of 06-69 took the standing place for a standing player, started the sound over in every round and brought seeks that do not end, in every run of one sound on Apple silicon with macOS 15. The new form had none in 30 runs on five machines.

## Names later plans rely on

- **Round E** (the packages):
  - The ten usage texts come from `xtask/locales/infoplist.yml` through `cargo xtask app-bundle`; a package made another way has to carry them, or macOS ends Sucrose when it asks.
  - A signature with the hardened runtime needs the entitlement `com.apple.security.device.audio-input` on `Sucrose.app`: without it macOS refuses the microphone at once and without a question (06-PROBE.md, run 53205498749). By Apple's documentation the camera needs `com.apple.security.device.camera` in the same way; not tried.
  - With that entitlement and the text, macOS asks for the microphone at the first sound on a headset (D-67).
  - macOS ties an answer to the app's signature (Apple's documentation). So an update signed with the same certificate should keep the answers, and one signed ad hoc should lose them. Neither was tried; Round E has to look at it.
  - The uninstall: what macOS remembers about Sucrose (`tccutil reset All dev.sucrose.Sucrose`), the WebKit folder (D-57 (3)) and the files listed in deferred-items.md.
  - `mediaremote-adapter` (D-091) is signed with the app and run by perl; the package must keep its folder.
- **Round F:** the Interaction Module row, the rows of the Performance page without a signal on macOS, the preview of a Video theme made in the Portal (D-63), then the real-Mac session with 06-REAL-MAC.md, "Order of one sitting".
- **Before a release:** the built-in player gives up after 8 s while macOS's question about the microphone stands (deferred-items.md); it meets a person with a headset at the first start.
- CI: the steps whose names end in "(Round D)", the rows they write, `macos app: …`, `macos engines: …` and `macos_page: …` as the lines of the record, and the setting "Click wallpaper to reveal desktop" off from the start of a job.

## Not proven

- The cause of the stopped drawing on macos-26-intel (`.planning/debug/resolved/portal-window-stops-drawing.md`): the three complete runs with the setting off (53229126560, 53260748227, 53282671280) fit the explanation and do not prove it.
- Which engine test failed on macos-26-intel in run 53241736049, and why that machine stood still.
- A page on macOS 15 that starts its own looping sound over can lock macOS's player up, and the page with it; Sucrose makes it rarer and cannot prevent it (deferred-items.md, RM-168).
- Why one libmpv renderer hung at its end in run 53174266354 (`.planning/debug/mpv-renderer-hangs-at-its-end.md`); it ends itself after 8 s now.

## For the maintainer

### Pictures

`<leg>` is `macos-latest` (macOS 26, Apple silicon), `macos-15-intel` or `macos-26-intel`.

- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-refused-wallpaper.png`: Wallpaper page without Input Monitoring and Accessibility: the two notes at their rows, and the note about the revealed desktop where the runner has the setting on.
- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-refused-general.png`: General page without Accessibility: the note and its button under "Play sound only when focused on the desktop".
- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-refused-performance.png`: Performance page without Accessibility: the note at the desktop focus row.
- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-allowed-wallpaper.png`: Wallpaper page with both permissions: "Precise detection is on."
- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-allowed-general.png`: General page with Accessibility.
- `target/macos-ci/53282671280/macos-app-<leg>/input/input-focus-allowed-performance.png`: Performance page with Accessibility.
- `target/macos-ci/53282671280/macos-app-<leg>/system-audio/system-audio-refused-banner.png`: The banner when macOS does not give the Mac's sound.
- `target/macos-ci/53282671280/macos-app-<leg>/system-audio/system-audio-refused-note.png`: The same sentence in the Sound group of the General page, under the banner.
- `target/macos-ci/53282671280/macos-app-<leg>/system-audio/system-audio-allowed.png`: The Portal without a note when the sound is allowed.
- `target/macos-ci/53282671280/macos-app-<leg>/input/capture-refused-cef.png`: A wallpaper whose page asks for microphone and camera, refused, on CEF: it runs on.
- `target/macos-ci/53282671280/macos-app-<leg>/input/capture-allowed-cef.png`: The same, allowed.
- `target/macos-ci/53282671280/macos-app-<leg>/input/capture-refused-wkwebview.png`: The same on WKWebView, refused. Missing on macos-26-intel (short set).
- `target/macos-ci/53282671280/macos-app-<leg>/input/capture-allowed-wkwebview.png`: The same on WKWebView, allowed. Missing on macos-26-intel (short set).

Not pictured on any leg: macOS's own questions, and the three notes of the local network and the protected folders, which no hosted Mac brings up.

### The Turkish texts: Portal (15)

| Key | English | Turkish |
|---|---|---|
| `Portal.Permission.SystemAudio.Denied` | Sucrose can't hear your Mac's sound, so audio-reactive wallpapers stay silent. Turn on Sucrose under System Audio Recording Only in System Settings. | Sucrose, Mac'inizin sesini duyamıyor; bu yüzden sese tepki veren duvar kağıtları sesle birlikte hareket etmiyor. Sistem Ayarları'nda “System Audio Recording Only” bölümünden Sucrose'yi açın. |
| `Portal.Permission.Reopen` | If it stays silent, quit and open Sucrose again. | Duvar kağıdı hâlâ tepki vermiyorsa Sucrose'den çıkıp yeniden açın. |
| `Portal.Permission.InputMonitoring.Info` | macOS asks for Input Monitoring the first time, so Sucrose can pass key presses to the wallpaper. Sucrose itself doesn't store or send what you type. | Sucrose tuş basışlarınızı duvar kağıdına iletebilsin diye macOS ilk seferde “Giriş İzleme” izni ister. Sucrose'nin kendisi yazdıklarınızı saklamaz ve göndermez. |
| `Portal.Permission.InputMonitoring.Denied` | Keyboard forwarding needs Input Monitoring, and macOS hasn't allowed it. Turn on Sucrose under Input Monitoring in System Settings. If keys still don't reach the wallpaper, quit and open Sucrose again. | Tuş basışlarının duvar kağıdına iletilmesi için “Giriş İzleme” izni gerekir, ancak macOS bu izni vermedi. Sistem Ayarları'nda “Giriş İzleme” bölümünden Sucrose'yi açın. Tuş basışları yine de duvar kağıdına ulaşmıyorsa Sucrose'den çıkıp yeniden açın. |
| `Portal.Permission.Accessibility.Info` | Without Accessibility, Sucrose counts the desktop as focused when Finder is in front and none of its windows has focus. That is a close guess, not an exact one. | “Erişilebilirlik” izni olmadan Sucrose, Finder öndeyken ve Finder pencerelerinden hiçbiri odakta değilken masaüstünü odaklanmış sayar. Bu kesin bir sonuç değil, gerçeğe yakın bir tahmindir. |
| `Portal.Permission.Accessibility.Grant` | Grant Accessibility for precise detection | Hassas algılama için “Erişilebilirlik” izni verin |
| `Portal.Permission.Accessibility.On` | Precise detection is on. | Hassas algılama açık. |
| `Portal.Permission.RevealDesktop.Info` | Your Mac is set to reveal the desktop when you click the wallpaper. A click on an interactive wallpaper also moves your windows aside. To stop that, set Click wallpaper to reveal desktop to Only in Stage Manager. | Mac'iniz, duvar kağıdını tıkladığınızda masaüstünü gösterecek şekilde ayarlanmış. Bu yüzden etkileşimli bir duvar kağıdını tıkladığınızda pencereleriniz de kenara çekilir. Bunu önlemek için “Masaüstünü göstermek için duvar kâğıdını tıklayın” ayarında “Yalnızca Sahne Yöneticisi'nde” seçeneğini seçin. |
| `Portal.Permission.LocalNetwork.Denied` | macOS blocked Sucrose from reaching your local network, so this wallpaper may not load. Turn on Sucrose under Local Network in System Settings. | macOS, Sucrose'nin yerel ağınıza erişmesini engelledi; bu yüzden bu duvar kağıdı yüklenmeyebilir. Sistem Ayarları'nda “Yerel Ağ” bölümünden Sucrose'yi açın. |
| `Portal.Permission.Folders.Denied` | macOS didn't let Sucrose open this folder. Turn on Sucrose under Files and Folders in System Settings, or choose a folder inside Sucrose's own data folder. | macOS, Sucrose'nin bu klasörü açmasına izin vermedi. Sistem Ayarları'nda “Dosyalar ve Klasörler” bölümünden Sucrose'yi açın veya Sucrose'nin kendi veri klasöründeki bir klasörü seçin. |
| `Portal.Permission.Folders.MoveDenied` | macOS didn't let Sucrose use that folder. Allow it in System Settings, or choose another folder. | macOS, Sucrose'nin o klasörü kullanmasına izin vermedi. Sistem Ayarları'ndan izin verin veya başka bir klasör seçin. |
| `Portal.Permission.Folders.Reload` | Reload Library | Kütüphaneyi Yeniden Yükle |
| `Portal.PerformanceSettingPage.RemoteHint` | On macOS this also covers remote tools such as AnyDesk, TeamViewer, RustDesk and VNC viewers, and macOS Screen Sharing. | macOS'te bu, AnyDesk, TeamViewer, RustDesk ve VNC görüntüleyicileri gibi uzaktan erişim araçlarını ve macOS'in “Ekran Paylaşma” özelliğini de kapsar. |
| `Portal.PerformanceSettingPage.VirtualHint` | On macOS this also covers virtual machine apps such as Parallels, VMware Fusion, UTM and VirtualBox. | macOS'te bu, Parallels, VMware Fusion, UTM ve VirtualBox gibi sanal makine uygulamalarını da kapsar. |
| `Portal.WallpaperSettingPage.Engine.Hint.CodecBuiltIn` | The built-in player uses macOS (AVFoundation). It can't play WebM or VP9 videos, and AV1 may not work on every Mac. Choose mpv for those. | Yerleşik oynatıcı macOS'i (AVFoundation) kullanır. WebM ve VP9 videolarını oynatamaz; AV1 de her Mac'te çalışmayabilir. Bunlar için mpv'yi seçin. |

### The Turkish texts: macOS's questions (10)

| Key | English | Turkish |
|---|---|---|
| `NSAudioCaptureUsageDescription` | Sucrose listens to your Mac's sound so audio-reactive wallpapers can move with the music. It doesn't record or keep the sound. | Sucrose, sese tepki veren duvar kağıtları müzikle birlikte hareket edebilsin diye Mac'inizin sesini dinler. Sucrose sesi kaydetmez ve saklamaz. |
| `NSInputMonitoringUsageDescription` | Sucrose passes your key presses to an interactive wallpaper that asks for them. Sucrose itself doesn't store or send what you type. | Sucrose, tuş basışlarınızı bunları isteyen etkileşimli bir duvar kağıdına iletir. Sucrose'nin kendisi yazdıklarınızı saklamaz ve göndermez. |
| `NSMicrophoneUsageDescription` | Sucrose gives the microphone to a web wallpaper that asks for it. macOS also asks this when a wallpaper plays sound on a device with a microphone, such as a headset; the sound plays whatever you answer. Sucrose itself doesn't record or keep the sound. | Sucrose, mikrofonu onu isteyen bir web duvar kağıdına verir. Duvar kağıdı, kulaklık gibi mikrofonu olan bir aygıtta ses çalarken de macOS bunu sorar; yanıtınız ne olursa olsun ses çalar. Sucrose'nin kendisi sesi kaydetmez ve saklamaz. |
| `NSCameraUsageDescription` | Sucrose gives the camera to a web wallpaper that asks for it. Sucrose itself doesn't record or keep the picture. | Sucrose, kamerayı onu isteyen bir web duvar kağıdına verir. Sucrose'nin kendisi görüntüyü kaydetmez ve saklamaz. |
| `NSLocalNetworkUsageDescription` | Sucrose opens web addresses on your local network, such as a home automation panel, when a wallpaper uses one. | Sucrose, bir duvar kağıdı kullandığında ev otomasyonu paneli gibi yerel ağınızdaki web adreslerini açar. |
| `NSDesktopFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Desktop folder. | Sucrose, kütüphanenizi Masaüstü klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSDocumentsFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Documents folder. | Sucrose, kütüphanenizi Belgeler klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSDownloadsFolderUsageDescription` | Sucrose reads the wallpapers in your library when you keep it in your Downloads folder. | Sucrose, kütüphanenizi İndirilenler klasörünüzde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSRemovableVolumesUsageDescription` | Sucrose reads the wallpapers in your library when you keep it on a removable drive. | Sucrose, kütüphanenizi çıkarılabilir bir sürücüde tuttuğunuzda içindeki duvar kağıtlarını okur. |
| `NSNetworkVolumesUsageDescription` | Sucrose reads the wallpapers in your library when you keep it on a network drive. | Sucrose, kütüphanenizi bir ağ sürücüsünde tuttuğunuzda içindeki duvar kağıtlarını okur. |

### Choices made during the round without asking

- What macOS has to be asked for is asked by the service at the moment a wallpaper or a rule first needs it, never at the start, and the feature goes on without it (D-090).
- After a permission for the Mac's sound or the keys was given in System Settings, Sucrose may have to be opened again; the notes say so.
- The Mac's sound is heard whole, Sucrose's own wallpapers included, as on Windows (D-089).
- The note about the missing sound stands twice on the General page while the banner is open: once as the banner, once at its row.
- "System Audio Recording Only" stays in English in every language, because no page of Apple names it in another one.
- Parsec counts as a remote session only by the end of its path.
- A page's key, when held down, comes as repeated presses without the mark of a repeat, as on Windows.
- A password field of a wallpaper page may turn on macOS's secure input (RM-149).
- The words about typing say what Sucrose itself does, not what a wallpaper's page does with the keys.
- A renderer that does not end within 8 s ends itself.
- WebKit's standing loops are started again by a script of Sucrose. On macOS 15 a looping sound that only shows a wrong place and length is left to play, so a page that draws by `currentTime` stands still for that round.

### Open points, in plain words

- RustDesk with its service, and probably AnyDesk and TeamViewer, hold the Remote rule all the time once they are installed (06-58). Should they count only while somebody is connected?
- macOS 26 calls "Click wallpaper to reveal desktop" "Show Desktop" in Apple's current guide; the note uses the name of macOS 15 (RM-154).
- The privacy policy does not say what the app reads on a Mac: the sound it taps, the list of processes, the keys, and the microphone and camera a wallpaper gets.
- `CLAUDE.md` still says that only the skeleton exists ("M0 … no product feature exists yet").

## Known Stubs

None.

## User Setup Required

None - no external service configuration required.

---
*Phase: 06-m5-macos, plan 75*
*Completed: 2027-01-02*

## Self-Check: PASSED

- The commits named above are on `develop-rust`, and nothing under crates, apps, xtask, Cargo files or `.github` differs from the tested commit `564c16ba`.
- `target/vlog/06-75-ci.txt` equals `target/vlog/06-75-ci-53282671280.txt`; both verify commands of the plan end with 0.
- Every test named in the proof table passed on each of the three Macs in this run, but for the three the short set leaves out on macos-26-intel.
- The 37 pictures exist (13 kinds on three legs, less the two of the short set) and were looked at.
