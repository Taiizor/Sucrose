---
status: diagnosed
trigger: "hover-preview-and-thumbnails-stall: On the release Portal a slowly hovered card animates and hides its title strip, and a fast sweep starts nothing; every card on the page shows its thumbnail. (UAT test 8 / G-03-8, also test 6 / G-03-6)"
created: 2026-11-24T22:45:19.939Z
updated: 2026-11-24T22:58:08.490Z
goal: find_root_cause_only
---

## Current Focus

bug_class: bohrbug (deterministic: depends only on the page holding more than 64 themes, and on the LibraryPreview setting)
hypothesis: CONFIRMED. (1) Thumbnails: request_page() queues only the first CACHE_IMAGES (64) cards of the page, so with LibraryPagination 100 and 90 themes, cards 65-90 are never decoded and stay Skeleton; the screenshot is scrolled to cards 61-69. (2) Hover previews: LibraryPreview is false in the maintainer's settings (migrated from the legacy Portal.json), so hover never starts a preview by design.
test: done (scratch release runs at 100 and 30 per page; real sort order mapped to the screenshot)
expecting: n/a
next_action: return ROOT CAUSE FOUND (goal: find_root_cause_only)

reasoning_checkpoint:
  hypothesis: "Cards 65+ have no thumbnail because LibraryView::request_page queues self.visible[range].take(CACHE_IMAGES=64) and nothing ever queues the rest; previews do not play because Portal.LibraryPreview is false in the real Sucrose.json."
  confirming_evidence:
    - "Scratch release run at 100/page: queue idle with 'thumbnail cache images=64' after 0.35 s while the page holds 90 cards; at 30/page 'images=30' (all)."
    - "The screenshot's cards are positions 61-69 in the real Creation-Descending order; 61-64 shown, 65+ empty."
    - "Real Sucrose.json and legacy Portal.json: LibraryPreview false; no LibraryPreview change in any Service log; scratch hovers log reason=preview switched off."
  falsification_test: "A card at position <= 64 without a thumbnail after the queue went idle, or a card at position >= 65 with one, at 100/page; or a 'preview playing' line with LibraryPreview false."
  fix_rationale: "Queue (and keep) thumbnails for every card the page can show, or for the cards in view as the grid scrolls, with a cache that holds what is on screen; the preview part needs the setting on, not code."
  blind_spots: "Cards 65+ were not seen on screen in the scratch run (no scrolling without input); the hover preview with LibraryPreview on at 100/page was not exercised by hand (the code path has no page-size dependency and worked at 30/page in 03-28/03-37/03-38)."
  candidate_causes:
    - "code: take(CACHE_IMAGES) cap in request_page + 64-image ThumbCache smaller than the 100-theme page (confirmed)"
    - "code: WR-12/WR-13 decode budget blocks decodes (eliminated)"
    - "config: LibraryPreview false in the maintainer's settings (confirmed, hover part)"
    - "environment: GPU atlas / Acrylic rendering failure (eliminated)"
    - "data: a malformed thumbnail at position 5 (eliminated: ordinary baseline JPEGs, all decode in the scratch run)"
  and_gate: "no for each symptom: the thumbnail gap needs only page size > 64; the missing preview needs only LibraryPreview=false. They are two independent single causes that co-occurred in one UAT step."

## Symptoms

expected: A slowly hovered library card plays its animated preview and hides its title strip; a fast sweep across cards starts nothing; every card on the shown page has its thumbnail.
actual: Maintainer (UAT test 8, Turkish): "iki durum da çalışmıyor. bu kütüphane sayfasını 250 yapınca başladı sorun galiba. alttaki duvar kağıtlarının thumbnaili bile görünmüyor". Screenshot (release Portal, LibraryPagination 100): only the first four cards have a thumbnail; from the fifth card on the thumbnail area is empty, even on the first screen; no scrollbar visible; status bar 854 MB for all Sucrose processes. Test 6 (G-03-6): after 250 -> 100 no scrollbar, wheel-scrolled cards have no thumbnail, hover plays no preview.
errors: None in the UI. The "Geçersiz pencere işleci (0x80070578 / 0x80040102)" lines on Portal close are a separate known observation.
reproduction: UAT test 8 (and 6). Release build of 718081ed (target/release, built 2026-11-25 01:11 local). Real library H:\Sucrose: 90 themes, 16 corrupt, 2 ignored. Setting/Sucrose.json: LibraryPagination 100, LibraryPreview on.
started: Discovered during UAT 2026-11-25. Hover previews confirmed 2026-11-24 (plan 03-28) and in 03-37/03-38 runs at 30 per page. Since then WR-12 (a4e650bc), WR-13 (718081ed) changed the decode path; WR-11 (7a334708) changed loading by request generation.

## Eliminated

- hypothesis: The thumbnail decodes stall (blocked decode slots, WR-12/WR-13 IMAGE_DECODES budget wait, jpeg-decoder worker hang, panicking decode) so only four thumbnails finish
  evidence: On the 718081ed release build with the same 90 thumbnails, 64 decodes finish in 0.25-0.35 s at 100 per page (Acrylic and None) and 30 in 0.08 s at 30 per page; the costs (12.4 MB each) never reach the 256 MB budget; no warn/error line. The four shown cards are positions 61-64, not the first four decodes.
  timestamp: 2026-11-24T22:58:08.490Z

- hypothesis: Hover previews fail because the decode slots are all held (reserve() never succeeds)
  evidence: LibraryPreview is false in the maintainer's settings, so hover_card returns before any slot is asked for; the scratch run logged reason="preview switched off" on every hover; after the 64 decodes the queue is idle so reserve() would succeed.
  timestamp: 2026-11-24T22:58:08.490Z

- hypothesis: Cache eviction (CACHE_BYTES) hides thumbnails already decoded at 100 per page
  evidence: W360 bucket (03-37: 64 images = 18.97 MB; scratch: 18.9 MB) is far below 48 MiB and the image count never exceeds 64 because only 64 keys are queued; no eviction happens.
  timestamp: 2026-11-24T22:58:08.490Z

- hypothesis: GPU atlas allocation fails for the 5th image (renderer/environment)
  evidence: paint_image errors are logged through log_err and none appear; the Backdrop None capture shows 9 thumbnails at once; positions 61-64 vs 65+ explain the split exactly.
  timestamp: 2026-11-24T22:58:08.490Z

- hypothesis: WR-11 (7a334708, load_source request generation) stalls Portal decoding
  evidence: the commit touches only crates/sucrose-engine-mpv/src/player.rs; the Portal decode path does not use it
  timestamp: 2026-11-24T22:51:29.871Z

## Evidence

- timestamp: 2026-11-24T22:51:29.871Z
  checked: Portal.2026-11-24.log (INFO level) for the UAT runs 22:12Z-22:42Z
  found: No "a thumbnail could not be decoded", no "a preview could not be decoded", no panic or error line except the known close-time 0x80070578/0x80040102 lines. Every run logs "library loaded themes=90 corrupt=16 ignored=2".
  implication: The missing thumbnails never finished with an Err (that would have logged a warn and shown the ImageOff icon). Cards 5+ are in Thumb::Loading (Skeleton), i.e. their decode never completed or was never requested.

- timestamp: 2026-11-24T22:51:29.871Z
  checked: git show --stat 7a334708 (WR-11)
  found: WR-11 changes only crates/sucrose-engine-mpv/src/player.rs.
  implication: WR-11 is not in the Portal thumbnail/preview path.

- timestamp: 2026-11-24T22:51:29.871Z
  checked: thumbnail and preview files of the nine cards in the screenshot (H:\Sucrose, read-only; file/stat)
  found: All nine thumbnails are ordinary baseline JPEGs (8 x 1920x1080, 1 x 1024x576, 113-457 KB); previews are 250x250 GIFs (0.02-4.4 MB). Cards 1-4 (shown) and 5-9 (empty) are the same kind of file.
  implication: Budget cost per thumbnail is 1920*1080*6 = 12.4 MB against DECODE_BUDGET 256 MB, so IMAGE_DECODES.acquire never waits for these files; nothing in the data separates card 4 from card 5.

- timestamp: 2026-11-24T22:51:29.871Z
  checked: Service.2026-11-2[2-4].log for "setting changed setting=LibraryPreview", the real Setting/Sucrose.json (+ .bak) and the legacy Setting/Portal.json (read-only)
  found: No LibraryPreview change was ever logged by the Rust service. Sucrose.json has "LibraryPreview": false, "LibraryPreviewHide": true, "LibraryPagination": 100 (changed at 22:33:03Z). The legacy Portal.json has "LibraryPreview": false, migrated as is (crates/sucrose-config/src/migrate.rs:187 get_bool("LibraryPreview", false)).
  implication: During UAT tests 6 and 8 Library Preview was OFF in the maintainer's real settings. LibraryView::hover_card returns early with "hover preview not started reason=preview switched off" (debug level, invisible at INFO). The "LibraryPreview on" in the symptoms is wrong; the 03-28 confirmation and the 03-37/03-38 runs used scratch copies with Library Preview turned on (03-28-SUMMARY line 84, 03-37 Task 1).

- timestamp: 2026-11-24T22:51:29.871Z
  checked: apps/sucrose-portal/src/library/mod.rs request_page()
  found: keys = self.visible[range].iter().take(CACHE_IMAGES) ... ; CACHE_IMAGES = 64. With LibraryPagination 100 and 90 themes the page has 90 cards but only the first 64 thumbnails are ever queued; nothing re-queues the rest (scrolling does not call request_page).
  implication: Deterministic page-size bug: at pagination > 64, cards 65+ stay Skeleton forever. Explains part of G-03-6 (cards far down never get a thumbnail) but not the stall after card 4.

- timestamp: 2026-11-24T22:51:29.871Z
  checked: 03-37-SUMMARY (real library, 30/page, before WR-12/13)
  found: thumbs 0/30/60/64, thumb_bytes ~18.97 MB for 64 images (=> W360 bucket, scale <= 1.0), 63 "preview playing" with Library Preview on in the scratch copy.
  implication: The decode pipeline worked on the same files at 30/page before WR-12/13; the W360 bucket keeps 64 x 292 KB = 18.7 MB, far below CACHE_BYTES, so cache eviction cannot hide thumbnails at W360.

- timestamp: 2026-11-24T22:58:08.490Z
  checked: Scratch reproduction. target/debug-hover-stall (gitignored): Setting/Sucrose.json = the real settings with Location -> scratch Library, Selected "", AppVisible false; Library = the 90 good themes of H:\Sucrose copied without videos (SucroseInfo.json, thumbnail, preview, placeholder source). Release build 718081ed, SUCROSE_LOG=info,sucrose_portal::library=debug, no input synthesized.
  found: |
    pagination 100, Acrylic, LibraryPreview false: "page shown page=1 pages=1 thumbs=0" at 22:52:56.912Z, then "thumbnail cache images=64 bytes=18900000" at 22:52:57.265Z (0.35 s): the queue went idle with 64 images while the page holds 90 cards. No warn line. The maintainer's pointer crossed the window during this run and every hover logged 'hover preview not started reason="preview switched off"'.
    pagination 100, Backdrop None: same "thumbnail cache images=64" after 0.25 s; the PrintWindow capture of the first screen shows all nine cards (positions 1-9) with thumbnails and titles.
    pagination 30 (control): "page shown page=1 pages=3", "thumbnail cache images=30 bytes=8920800" after 0.08 s: every card of the page decoded.
  implication: On the final code the decode path (WR-12/WR-13 budget included) finishes 64 thumbnails in a third of a second; decoding never stalls. At 100 per page the queue simply stops at 64 because only 64 keys were ever queued; at 30 per page every card is queued.

- timestamp: 2026-11-24T22:58:08.490Z
  checked: Real sort order of the 90 themes (Creation Descending; folder CreationTimeUtc read with PowerShell from H:\Sucrose, read-only) against the nine cards in the maintainer's screenshot
  found: Evanescia 61, Gothic Anime Girl Crows 62, Denia X Rover Female 63, Denia Walking 64, Hatami Erika 65, Purple Dream Tree Sky 66, Hiyuki Silverblade 67, Angel Bound by Thorns 68, Neon Glow 69. Positions 1-9 are Eris Greyrat, White Angel Wings, cartethyia, ... (the scratch first screen). The screenshot's first row starts at y=87 with no top padding: the view was scrolled down to row 21.
  implication: The screenshot is not the first screen. "Only the first four cards have a thumbnail" = cards 61-64, the last four of the 64 queued keys; "from the fifth card on" = card 65, the first key request_page never queues. Exact match with the take(CACHE_IMAGES) cap.

- timestamp: 2026-11-24T22:58:08.490Z
  checked: git log -S'take(CACHE_IMAGES)' apps/sucrose-portal/src/library/mod.rs
  found: Introduced in e5d7d870 (03-10, "library page with scan, sort, grid and card-size thumbnails", 2026-11-24 09:32 local); untouched by WR-11/12/13.
  implication: Not a regression of the review fixes. It has always been there and only shows when a page holds more than 64 themes, which first happened when the maintainer set LibraryPagination 100 in UAT test 6 (Service log 22:33:03Z "setting changed setting=LibraryPagination(100)"). That matches "I think it started when I set the library page to 250".

- timestamp: 2026-11-24T22:58:08.490Z
  checked: ThumbCache and LibraryView::cards()
  found: ThumbCache::new(CACHE_IMAGES = 64, CACHE_BYTES = 48 MiB); cards() calls cache.get() for every card of the page in page order on each render (moves it to the most recent end); insert evicts from the least recent end; evicted keys are never queued again (request_page only runs on page/settings/search/bucket changes).
  implication: Removing only the .take(64) would make the 65th insert evict card 1's image, which would then stay a Skeleton forever. At W720 (scale > 1.0) the byte cap already keeps only about 41 images (720x405x4 = 1.17 MB). The cap problem is cache size vs page size, not just the queue line.

- timestamp: 2026-11-24T22:58:08.490Z
  checked: grid.rs scroll_area vs dialogs/mod.rs; gpui-component-0.10.0 skeleton.rs
  found: The library grid uses div().overflow_y_scroll().track_scroll(scroll) with no scrollbar element; the dialogs use gpui-component's overflow_y_scrollbar(). Skeleton is a with_animation(... Animation::new(2 s).repeat()) element.
  implication: G-03-6 "no scrollbar" is a separate cause (no scrollbar is ever drawn on the library page; it only becomes noticeable when 100 cards overflow the window). Side effect of the cap: cards 65-90 keep an endlessly repeating Skeleton animation, so the library view keeps asking for animation frames while it is shown (not measured).

- timestamp: 2026-11-24T22:58:08.490Z
  checked: PrintWindow capture of the Acrylic run (target/debug-hover-stall/p100-preview-off.png) vs the Backdrop None run
  found: With Acrylic, PrintWindow returns cards and header without any text or images; with Backdrop None the same build captures text and thumbnails.
  implication: Capture artifact of PrintWindow on the Acrylic (blurred, composited) window, not a rendering bug; the maintainer's own screenshot with Acrylic shows text. Use Backdrop None for automated captures.

## Resolution

root_cause: "(1) Thumbnails (G-03-8, G-03-6 wheel-scrolled cards): apps/sucrose-portal/src/library/mod.rs request_page() takes only the first CACHE_IMAGES (64) cards of the page (.take(CACHE_IMAGES), from 03-10 e5d7d870) and ThumbCache keeps at most 64 images (fewer at W720 by the 48 MiB byte cap); with LibraryPagination 100 a page holds up to 100 themes, so cards 65+ are never queued and stay Skeleton forever. Page-size dependent (only when a page has more than 64 themes); not caused by WR-11/12/13. (2) Hover previews: Portal.LibraryPreview is false in the maintainer's real settings (migrated from the legacy Portal.json), so LibraryView::hover_card stops at 'preview switched off'; configuration, not a code defect. (Separate, G-03-6 scrollbar: the library grid scrolls with overflow_y_scroll() and draws no scrollbar.)"
fix:
verification:
files_changed: []
