---
phase: 05-m4-product-features
plan: 51
subsystem: themes
tags: [drop, drag-and-drop, library, gpui-pre-windows, ole, browser-link, create-theme, supply-chain]

requires:
  - phase: 05-m4-product-features
    provides: "05-50 library::drop::{classify, DropPlan, address_kind}, dialogs::create::prefill; D-059 (the Taiizor/gpui-pre repository and its patch line)"
provides:
  - "DropPlan::{CreateAddress, Ignore}: an address dragged from a browser opens Create Theme at step 2 (YouTube or Url), never read as a file"
  - "gpui-pre-windows 0.3.16 as a second crate in Taiizor/gpui-pre (commits afdce94 and 6043e55, pushed), accepting a dropped http or https address as the one ExternalPaths entry"
  - "root [patch.crates-io]: gpui-pre and gpui-pre-windows at one rev, 6043e558bf40a26a649dec0adf37d0b49cb55186"
  - "guard test the_gpui_pre_windows_text_drop_patch_is_in_use; D-061"
affects: [05-52, 05-53, 05-54]

actuals:
  tokens: 15787
  tasks: 3
  commits: 2
plan_head_before: ab1191a209e35f646a9c8501eb2831112641ec89
plan_head_after: 417aa385e66042ec31f240dcdbf7ec29a20097ce

tech-stack:
  added: ["gpui-pre-windows from the Taiizor/gpui-pre git source (replaces the crates.io copy of the same version; no new package)"]
  patterns:
    - "a second crate kept in a subdirectory of an existing git patch repository; both patch lines carry one rev and a test reads Cargo.lock and Cargo.toml as text to keep them honest"
    - "an address travels as the one entry of ExternalPaths and the Portal classifies it before any extension rule"

key-files:
  created: []
  modified:
    - apps/sucrose-portal/src/library/drop.rs
    - apps/sucrose-portal/src/library/mod.rs
    - apps/sucrose-portal/src/app.rs
    - Cargo.toml
    - Cargo.lock
    - .claude/rules/cargo.md
    - docs/DECISIONS.md
    - docs/GPUI.md
    - docs/FEATURES.md

key-decisions:
  - "D-061: gpui-pre-windows as a second crate in the Taiizor/gpui-pre repository (one-repository route; the separate-repository fallback was not needed)"
  - "An address entry that is among other entries, or that the legacy IsUrl refuses, is ignored (DropPlan::Ignore), never imported as a file"

requirements-completed: []

duration: 41 min of work (the run waited about 7 h for the maintainer's push answer)
completed: 2026-12-09
status: complete

coverage:
  - id: D1
    description: "One dropped entry that is an http or https address the legacy IsUrl accepts opens Create Theme at step 2 with it (YouTube when IsYouTubeAll accepts it, else Url); it is never read as a file whatever its ending is"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#drop_address_entry_is_never_read_as_a_file"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_address_opens_create_with_a_url_or_youtube_address"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_address_entered_then_submit_opens_create"
        status: pass
    human_judgment: true
    rationale: "Proved with GPUI's in-process drop events only; no real drag from a browser was made (desktop safety), so the Windows OLE path of the patch was compiled but not run and a real Edge or Chrome drag is the maintainer's check in 05-54"
  - id: D2
    description: "An address among files or other addresses, one the legacy IsUrl refuses, an address over a modal dialog or while disconnected does nothing and is never imported"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#drop_address_among_files_is_ignored"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_address_over_a_dialog_or_disconnected_or_among_files_does_nothing"
        status: pass
      - kind: automated_ui
        ref: "apps/sucrose-portal/src/app.rs#drop_address_while_disconnected_does_nothing"
        status: pass
    human_judgment: false
  - id: D3
    description: "The patched gpui-pre-windows resolves from the D-059 repository at one rev with gpui-pre (probe outside the tree and the workspace build), and a guard test fails when the patch is unused or the revs differ"
    requirement: LIB-07
    verification:
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#the_gpui_pre_windows_text_drop_patch_is_in_use"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/library/drop.rs#the_text_drop_patch_check_fails_on_an_unpatched_or_split_lock"
        status: pass
      - kind: unit
        ref: "apps/sucrose-portal/src/theme.rs#rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line"
        status: pass
    human_judgment: false
---

# Phase 5 Plan 51: Addresses dragged from a browser Summary

**A link dragged from a browser opens Create Theme with its address: gpui-pre-windows 0.3.16 is patched as a second crate of the D-059 repository (one change in src/window.rs, pushed after the maintainer's approval), both patch lines sit at rev 6043e558, and the Portal tells the address from a file before any extension rule**

## Performance

- **Duration:** 41 min of work; the run stopped at Task 2 for about 7 h until the maintainer's answer arrived
- **Started:** 2026-12-09T03:40:00Z
- **Completed:** 2026-12-09T11:06:00Z
- **Tasks:** 3 (Task 2 was the push checkpoint, asked by the orchestrator)
- **Files modified:** 9 in the Sucrose tree (none new); the fork repository got two commits

## Accomplishments

- `library::drop::classify`: an entry whose text starts with `http://` or `https://` (any case) is an address, never a path (a Windows path cannot have `:` after the drive). Exactly one such entry that `library::is_url` accepts is `DropPlan::CreateAddress { kind, address }` (YouTube by `IsYouTubeAll`, else Url) and opens Create Theme at step 2 through `dialogs::create::prefill`; an address among other entries, or one `IsUrl` refuses, is `DropPlan::Ignore`. The check comes before every extension rule, so `https://x.example/a.url` is an address, not a `.url` file to read.
- The fork (outside the tree, then pushed by the orchestrator): commit `afdce94` imports gpui-pre-windows 0.3.16 as published (the `.crate` sha256 equals the Cargo.lock checksum `04e1ede9…6504`; its 22 files equal the registry source; `.cargo-ok` left out); commit `6043e558bf40a26a649dec0adf37d0b49cb55186` changes only `gpui-pre-windows/src/window.rs` and adds `gpui-pre-windows/SUCROSE.md`. The files of the gpui-pre crate at the root are byte-identical to `9778a594`.
- The patch: `DragEnter` keeps the `CF_HDROP` path; with no `CF_HDROP` it reads `CF_UNICODETEXT` (at most 4096 UTF-16 units, up to the first NUL), trims it and accepts one line of at most 2048 bytes that starts with `http://` or `https://`, answers `DROPEFFECT_COPY` only when the source allows a copy and sends `Entered` with the address as the one `ExternalPaths` entry; other text or no copy is `DROPEFFECT_NONE`. The handler keeps whether the drag was accepted (a `Cell<bool>` second field), so `DragOver` and `Drop` answer `DROPEFFECT_NONE` for a refused drag. `Drop` emits `Submit` as before. The unsafe code has `// SAFETY` comments.
- Root `[patch.crates-io]`: `gpui-pre` moved from `9778a594` to `6043e558` and `gpui-pre-windows` is a new line at the same rev, with comments; `deny.toml` is unchanged (the git source is allowed since D-059).

## Task 2: the push question (asked by the orchestrator)

- **Route:** `resolution=one-repository` (`target/vlog/51-resolve.txt`; cargo read gpui-pre-windows from the subdirectory of the repository whose root is gpui-pre, both packages from `git+file:///…/gpui-pre?rev=6043e558…#6043e558…`, and the probe's `cargo check --lib` finished in 55 s with no error and no warning).
- **Asked:** the orchestrator showed the maintainer the plan's Turkish text (the fallback note removed, both commit subjects filled in) at about 06:47 +03.
- **Reply, verbatim:** "push onaylandı". **Translation:** "push approved". It equals the approval label exactly.
- **Outcome:** the orchestrator pushed the clone's `main` as a fast-forward `9778a59..6043e55` with GitHub CLI credentials (no window; `git-credential-manager.exe` was not started). My read-only `ls-remote` (`GIT_TERMINAL_PROMPT=0 git -c credential.helper=`) shows `refs/heads/main` of Taiizor/gpui-pre at `6043e558bf40a26a649dec0adf37d0b49cb55186` and no `main` in Taiizor/gpui-pre-windows. I pushed nothing and created no repository.

## Task Commits

1. **Task 1: the Portal address drop and the probe** - `95c61292` (feat); the two fork commits `afdce94` and `6043e55` live in the pushed repository (the clone was at `%TEMP%\sucrose-forks\gpui-pre`, a temporary folder)
2. **Task 2: push question** - no commit (checkpoint)
3. **Task 3: patch lines, guard test, D-061, docs** - `417aa385` (feat)

**Plan metadata:** the docs commit that holds this SUMMARY, STATE and ROADMAP.

## Cargo.lock diff of Task 3 (`git diff 95c61292..417aa385 -- Cargo.lock`)

```
 name = "gpui-pre"
-source = "git+https://github.com/Taiizor/gpui-pre?rev=9778a594d2e9bb7aab7ee7272125401a0d688d99#9778a594d2e9bb7aab7ee7272125401a0d688d99"
+source = "git+https://github.com/Taiizor/gpui-pre?rev=6043e558bf40a26a649dec0adf37d0b49cb55186#6043e558bf40a26a649dec0adf37d0b49cb55186"
 name = "gpui-pre-windows"
-source = "registry+https://github.com/rust-lang/crates.io-index"
-checksum = "04e1ede9f667cf0963cd268c308f547e66a23b66f756ef55bf638c097b516504"
+source = "git+https://github.com/Taiizor/gpui-pre?rev=6043e558bf40a26a649dec0adf37d0b49cb55186#6043e558bf40a26a649dec0adf37d0b49cb55186"
```

Only the rev in the gpui-pre source line and the source and checksum lines of gpui-pre-windows changed.

## What was run and what was only read

- **Run:** the four exact-name tests of Task 1 (`... ok` lines) and the Task 1 verify gate (`GATE_OK`: the .crate checksum, `diff -rq` against the registry source in `target/vlog/51-diff-r.txt`, the root unchanged since `9778a594`, exactly two commits, no `owner/repo#N` or pull-request reference in the messages, the probe route recomputed from the metadata); the Task 3 branch checks (remote main `6043e558`, lock sources of both crates equal to it, no `Taiizor/gpui-pre-windows` in deny.toml, the cargo rule and the D-061 heading present, one `gpui-pre-windows = { git = …` line in Cargo.toml); the guard test, its parser test and D-059's `rtl_the_windows_text_system_wraps_a_sentence_with_its_first_words_on_the_first_line` (all `ok`); the drop and guard tests of the Portal 20 more times in a loop (0 failures); `cargo xtask ci` (fmt, clippy -D warnings, workspace tests: exit 0, 87 test binaries, 3652 passed, 0 failed); `rustfmt --check` on the patched `window.rs`. The workspace itself built the patched gpui-pre-windows (the Portal compiled and its tests ran with it).
- **Only read:** the Windows OLE path. The patched `DragEnter`, `DragOver`, `Drop` were compiled, never run: no real drag was made (desktop safety), so how Edge or Chrome offer a dragged link (`CF_UNICODETEXT` beside their own formats, the allowed effects they pass in) is the flagged assumption of the plan and the maintainer's drag in 05-54 decides it. gpui-pre-windows 0.3.16 `src/window.rs`: `DragEnter` line 1187 with its `CF_HDROP` `FORMATETC` at 1197, `DragOver` 1245, `DragLeave` 1275, `Drop` 1285 (the plan's numbers were right); gpui-pre (checkout of `9778a59`) `src/window.rs` `PlatformInput::FileDrop` arm at 6610 (`Entered` starts the active drag with the `ExternalPaths`, `Submit` is a left mouse up).
- **Not done:** no app was started and no window was captured. The macOS and Linux compile was not run here; the patch touches only the Windows crate, and the Portal code has no `cfg` arm. The OLE path was not looped 20 times: it sits in the fork's crate, which has no test binary here; the Portal test binary was looped instead.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] A `DropPlan::Ignore` variant**
- **Found during:** Task 1 (the plan says an address among several entries or mixed with files is "ignored")
- **Issue:** without a variant such a drop would have gone to `DropPlan::Import`, which sends the entries to the service as file paths.
- **Fix:** `DropPlan::Ignore`, used for an address among other entries and for one entry that starts with `http://` or `https://` but that `IsUrl` refuses (it is never a file either).
- **Commit:** `95c61292`

**2. [Rule 1 - Bug] The first manifest parser of the guard test read the wrong `[patch.crates-io]`**
- **Found during:** Task 3 (the first run of `the_gpui_pre_windows_text_drop_patch_is_in_use`)
- **Issue:** a comment in the dependencies section quotes `[patch.crates-io]`, so splitting on the text found that comment, not the section.
- **Fix:** the header must be a line of its own.
- **Commit:** `417aa385`

**3. Test placement:** the plan lists the four `drop_address_*` tests under drop.rs; the classifier tests (`drop_address_entry_is_never_read_as_a_file`, `drop_address_among_files_is_ignored`) are in drop.rs and the two that need a window (`drop_address_opens_create_with_a_url_or_youtube_address`, `drop_address_entered_then_submit_opens_create`) are in `app::tests` beside the other `drop_*` view tests, which hold the helpers. Added: `drop_address_over_a_dialog_or_disconnected_or_among_files_does_nothing` and `drop_address_while_disconnected_does_nothing` (the plan's edge) and `the_text_drop_patch_check_fails_on_an_unpatched_or_split_lock` (the parser on both bad texts).

**4. Fork code shape:** the patch adds a small helper `send_entered` that both the file branch and the address branch of `DragEnter` use (the file branch's existing lines moved into it, behaviour unchanged) and two small functions `address_from_dropped_text` and `read_dropped_text`; the second commit is 143 insertions and 18 deletions in `window.rs`, not a smaller diff, because of that move.

**5. `deny.toml`:** I wrote a comment line there and reverted it, so it is untouched, as the truths say.

---

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug), 3 notes. **Impact:** none on the plan's truths.

## Choices to know

- A text drag that is not an address is refused with the no-drop cursor by the patch; before the patch a refused file-less drag showed a copy cursor over the window (`DragOver` answered a copy for every drag). That is a small visible change for every drag the Portal refuses, and a drop of one is not delivered at all.
- `Drop` still sends `Submit` for a refused drag (kept as the plan says); Windows does not call `Drop` after `DROPEFFECT_NONE`, and gpui-pre ignores a `Submit` with no active drag.
- The address is carried as a `PathBuf`; it is read back with `to_str()`, so an address that is not valid UTF-8 cannot occur (it comes from `String::from_utf16_lossy`).

## Names later plans rely on

New public or crate names: `library::drop::DropPlan::{CreateAddress { kind, address }, Ignore}`; the private `is_address_entry` in `library::drop`. Tests: `drop_address_entry_is_never_read_as_a_file`, `drop_address_among_files_is_ignored`, `the_gpui_pre_windows_text_drop_patch_is_in_use`, `the_text_drop_patch_check_fails_on_an_unpatched_or_split_lock` (in `library::drop::tests`); `drop_address_opens_create_with_a_url_or_youtube_address`, `drop_address_entered_then_submit_opens_create`, `drop_address_over_a_dialog_or_disconnected_or_among_files_does_nothing`, `drop_address_while_disconnected_does_nothing` (in `app::tests`). Manifest: the `[patch.crates-io]` lines `gpui-pre` and `gpui-pre-windows` at rev `6043e558bf40a26a649dec0adf37d0b49cb55186`; decision id D-061 (the next free one is D-062). No existing name was renamed or moved.

## Issues Encountered

None beyond the deviations above.

## Known Stubs

None.

## Threat Flags

None new. T-05-107: the imported crate is byte-identical to the published one (sha256 and file comparison), the second commit touches only `window.rs` and a note, the gpui-pre crate at the root is unchanged and the push was a fast-forward. T-05-108: the patch delivers only one-line http or https text of at most 2048 bytes; the Portal checks it again with the legacy `IsUrl` and uses it only to prefill Create Theme. T-05-SC: no new package; `gpui-pre-windows` 0.3.16 now comes from the allowed git source instead of crates.io.

## TDD Gate Compliance

Not a `type: tdd` plan (Task 3 carries `tdd="true"`; the guard test was written with the code and failed once on the first parser, see deviation 2).

## For 05-54

LIB-07 is built but marks nothing here. Open for 05-54: a real drag of a link from Edge (and the look of the overlay) on the maintainer's machine; a browser that offers a link only as a virtual `.url` file is not covered by the patch.

## Self-Check: PASSED

- Commits `95c61292` and `417aa385` are on this branch (`git rev-list --count` from the recorded base gives 2); `refs/heads/main` of Taiizor/gpui-pre is `6043e558bf40a26a649dec0adf37d0b49cb55186`; `Cargo.toml` has both patch lines; `Cargo.lock` has both crates from that source; touched text files show `i/lf w/lf`; the tests above passed; no process was started that needs stopping (`git-credential-manager.exe` not running).
