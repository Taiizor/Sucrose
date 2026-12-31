//! How the macOS engine tests judge what they read from pictures and logs: the step fixtures (06-47), the position of a
//! video, the pictures of two displays. Nothing here is macOS's own, so `tests/readings.rs` checks it on every OS.

use std::{
    collections::BTreeSet,
    iter,
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

use serde_json::Value;
use sucrose_core::settings::EngineType;
use sucrose_ipc::portal::LaunchReply;

use super::{log_instant, log_span};

/// The eight colours of the step videos and pictures, each shown for [`STEP_MS`]: the corners of the cube from 60 to 190,
/// which no conversion of a video moves near another one or near black. `stepColours` of
/// `xtask/data/macos-fixtures/MakeVideo.swift` holds the same in the same order.
pub const STEPS: [[u8; 3]; 8] = [
    [60, 60, 60],
    [190, 60, 60],
    [60, 190, 60],
    [60, 60, 190],
    [190, 190, 60],
    [190, 60, 190],
    [60, 190, 190],
    [190, 190, 190],
];

/// How long each step shows, in ms: the number of the page, the GIF and the WebM. `stepFrames` of `MakeVideo.swift` is the
/// same length in frames (30 at 30 frames a second). Long enough that two displays 0.4 s apart show the same step more
/// often than not.
pub const STEP_MS: u32 = 1000;

/// How long `steps.mp4` is, in seconds: `stepsSeconds` of `MakeVideo.swift`, eight times through the steps. Longer than any
/// test measures without a pause, because libVLC stands at the end of a file for up to 3 s before it plays it again (run
/// 51815984029) and mpv does not catch up what it loses there. The GIF and the WebM hold the steps once, 8 s.
pub const STEPS_SECONDS: u32 = 64;

/// How long `steps-once.mp4` is, in seconds: the steps once, for the test that lets a video play to its end.
/// `stepsOnceSeconds` of `MakeVideo.swift`.
pub const STEPS_ONCE_SECONDS: u32 = 8;

/// How long `steps-long.mp4` is, in seconds: longer than a follower takes to log its second drift summary, about 62 s
/// after its start. `stepsLongSeconds` of `MakeVideo.swift`.
pub const STEPS_LONG_SECONDS: u32 = 96;

/// Frames a second of `steps-3fps.mp4`, mpv's own copy of `steps.mp4`: `fewFramesLast` of `MakeVideo.swift` is how long
/// one lasts, in thirtieths of a second. A hosted Mac draws mpv's picture in software. mpv waits up to 200 ms for a frame to
/// be drawn (`flip_page` of its vo_libmpv.c) and, without a sound track, does not catch up what that costs
/// (`update_avsync_before_frame` of its video.c), so `steps.mp4` went at a seventh of its time, covered or not (run
/// 51847276534). A frame that lasts longer than the wait costs no time, whatever drawing takes. Three and not two: mpv's
/// position is that of its last frame, and a follower seeks when it reads itself more than half a second off (D-043).
///
/// The other engines keep `steps.mp4`. They leave frames out or show them late while their clock goes on, and libVLC's
/// decoder holds back some frames, which at three a second would be a second or more.
pub const FEW_FRAMES_FPS: u32 = 3;

/// How far each channel of a read colour may be from a step's. The hosted Macs show an H.264 picture made with the colour
/// matrix of BT.709 as one of BT.601, up to 22 off for these colours, and the players round on top of that. The steps are
/// 130 apart in a channel and 60 away from black, so 40 tells them apart.
pub const STEP_TOLERANCE: u8 = 40;

/// How far apart two looks at a picture that should stand still are at least: with that and less than seven steps between
/// them, one of the two shows another step than the picture had when it moves.
pub const LOOKS_APART: Duration = Duration::from_millis(1500);

/// The step all of `found` show, as its index in [`STEPS`]; `None` when no one step does.
pub fn step_of(found: &[[u8; 3]]) -> Option<usize> {
    let shows = |step: &[u8; 3]| {
        found.iter().all(|got| {
            got.iter()
                .zip(step)
                .all(|(got, want)| got.abs_diff(*want) <= STEP_TOLERANCE)
        })
    };
    if found.is_empty() {
        return None;
    }
    STEPS.iter().position(shows)
}

/// The steps a page that draws the step of the wall clock can show in a picture taken between `before` and `after`, both in
/// ms since the Unix epoch: the step of those moments and one on each side.
pub fn clock_steps(before: u64, after: u64) -> Vec<usize> {
    let step_ms = u64::from(STEP_MS);
    (before / step_ms - 1..=after / step_ms + 1)
        .map(|step| usize::try_from(step % STEPS.len() as u64).expect("a small step"))
        .collect()
}

/// How far a step video of [`STEPS_SECONDS`] went from the first of `readings` (the time of day and the position, both in
/// seconds) to the last, and how long that took. Two readings are about a second apart, so a step back of more than half
/// the video is its end.
pub fn went_by(readings: &[(f64, f64)]) -> (f64, f64) {
    let length = f64::from(STEPS_SECONDS);
    let video: f64 = readings
        .windows(2)
        .map(|pair| {
            let step = pair[1].1 - pair[0].1;
            if step < -length / 2.0 { step + length } else { step }
        })
        .sum();
    let (Some(first), Some(last)) = (readings.first(), readings.last()) else {
        return (0.0, 0.0);
    };
    (video, log_span(first.0, last.0))
}

/// Whether a video that went `video` seconds in `wall` seconds kept its time: a fifth may be missing, because the hosted
/// Macs draw in software, and it may not run ahead.
pub fn kept_its_time(video: f64, wall: f64) -> bool {
    video >= 0.8 * wall && video <= wall + 1.0
}

/// When the next look at a moving step is due after one that was due at `last`, at `now`: a step and a tenth later, and
/// whole steps more while that is over. Ten looks so fall on ten different tenths of a step, however long each takes; at a
/// whole number of steps apart they would all fall on the same one.
pub fn next_look(last: Duration, now: Duration) -> Duration {
    let step = Duration::from_millis(u64::from(STEP_MS));
    let mut due = last + step + step / 10;
    while due < now {
        due += step;
    }
    due
}

/// How long after the later first picture of two displays the looks at them may begin. A software renderer that has just
/// begun to draw still shows the first step of its file and catches up: in run 52053885639 on macos-15-intel a look 0.7 s
/// after mpv's later first picture showed step 0 on that display, beside step 5 on the other.
pub const AFTER_FIRST_PICTURE: Duration = Duration::from_secs(3);

/// The line a renderer of `engine` logs when it has drawn the first picture of a file, or `None` for the web engines,
/// whose `page loaded` says nothing about a picture.
pub fn first_picture_line(engine: EngineType) -> Option<&'static str> {
    match engine {
        EngineType::MpvPlayerLive => Some("mpv rendered first frame"),
        EngineType::VlcPlayerLive => Some("vlc first frame"),
        EngineType::NebulaLive => Some("avfoundation first frame"),
        EngineType::XavierLive | EngineType::VexanaLive => Some("gif first frame presented"),
        _ => None,
    }
}

/// How many seconds after `applied`, a [`log_instant`], each renderer of `logs` first logged `line`; `None` while one of
/// them has not.
pub fn first_pictures(logs: &[String], line: &str, applied: f64) -> Option<Vec<f64>> {
    logs.iter()
        .map(|log| {
            let first = log.lines().find(|text| text.contains(line)).and_then(log_instant)?;
            Some(log_span(applied, first))
        })
        .collect()
}

/// When the looks at a theme on two displays begin, counted from when it was applied: `floor`, and no sooner than
/// [`AFTER_FIRST_PICTURE`] after each of `drawn`, the seconds [`first_pictures`] gives.
pub fn looks_begin(floor: Duration, drawn: &[f64]) -> Duration {
    drawn
        .iter()
        .map(|at| Duration::from_secs_f64(at.max(0.0)) + AFTER_FIRST_PICTURE)
        .fold(floor, Duration::max)
}

/// In how many of `samples` both displays show the same step.
pub fn same_steps(samples: &[[usize; 2]]) -> usize {
    samples.iter().filter(|[one, other]| one == other).count()
}

/// What is wrong with `samples`, the steps two displays showed at the same moments, or `None`: they are never more than one
/// step apart, the same in at least half of the samples, and both move on. A follower up to half a second behind is not
/// moved (D-043), and with the time between the two pictures it shows another step in up to half of the samples.
///
/// `slow_picture`: an engine that draws in software, as mpv and libVLC do on the hosted Macs. Its clock keeps the time, but
/// each display draws its own late picture: a step of 1 s took libVLC up to 4 s on two displays (run 51847276534), and mpv
/// showed the same step in 3 of 10 looks with its clocks 67 ms apart (run 51864882066). How often the pictures are equal
/// then measures the drawing, so it is not asked; that they are never more than two steps apart and that both move on is
/// (mpv once showed steps two apart with a mean drift of 3.4 frames, run 51901469026). libVLC's pictures keep to that only
/// until its follower seeks: [`queued_sync_problem`] judges them.
/// The caller judges the clocks themselves ([`clocks_in_step`]).
pub fn sync_problem(samples: &[[usize; 2]], slow_picture: bool) -> Option<String> {
    sync_problem_until(samples, slow_picture, samples.len())
}

/// [`sync_problem`], with only the first `comparable` samples asked for how far apart the two displays are.
fn sync_problem_until(samples: &[[usize; 2]], slow_picture: bool, comparable: usize) -> Option<String> {
    let count = STEPS.len();
    let (least_same, least_steps, apart) = if slow_picture {
        (0, 2, 2)
    } else {
        (samples.len().div_ceil(2), 3, 1)
    };
    let far = |[one, other]: &[usize; 2]| ((one + count - other) % count).min((other + count - one) % count) > apart;
    if let Some(sample) = samples.iter().take(comparable).position(far) {
        let limit = if apart == 1 { "one step" } else { "two steps" };
        return Some(format!("sample {sample} is more than {limit} apart: {samples:?}"));
    }
    let same = same_steps(samples);
    if same < least_same {
        return Some(format!(
            "the same step in only {same} of {} samples: {samples:?}",
            samples.len()
        ));
    }
    for display in 0..2 {
        let steps: BTreeSet<usize> = samples.iter().map(|sample| sample[display]).collect();
        if steps.len() < least_steps {
            return Some(format!("display {display} shows only the steps {steps:?}: {samples:?}"));
        }
    }
    None
}

/// A seek of a follower for drift, as its log tells it.
#[derive(Debug, Clone, Copy)]
pub struct DriftSeek {
    /// The follower's display, as its place in a sample.
    pub display: usize,
    /// When, as a time of day in seconds.
    pub at: f64,
    /// Where it went, in seconds of the video.
    pub to: f64,
}

/// Whether the time of day `one` is before `other`, both in seconds and in the same run, which may straddle midnight.
fn is_before(one: f64, other: f64) -> bool {
    let span = log_span(one, other);
    span > 0.0 && span < 43_200.0
}

/// [`sync_problem`] for libVLC in Apple's software renderer. It shows every picture, however late
/// (`--no-drop-late-frames`), so on macos-latest its pictures were 12 s behind its clock after 15 s. Both displays are
/// late alike until the follower seeks: that empties its queue and its picture is at the clock's place again, while the
/// master keeps its own (runs 51989343274 and 52031486178). So the displays are compared before the first of `seeks` only,
/// and after one the follower has to show the place it was sent to; a seek that leaves the clocks apart is the caller's
/// ([`clocks_in_step`]). `taken`: the time of day before and after each capture, in seconds.
pub fn queued_sync_problem(samples: &[[usize; 2]], taken: &[[f64; 2]], seeks: &[DriftSeek]) -> Option<String> {
    let comparable = taken
        .iter()
        .take_while(|[_, after]| seeks.iter().all(|seek| is_before(*after, seek.at)))
        .count();
    sync_problem_until(samples, true, comparable)
        .or_else(|| seeks.iter().find_map(|seek| wrong_place(samples, taken, seeks, seek)))
}

/// What is wrong with the first new picture after `seek`: it shows neither the step the seek went to nor one the video has
/// reached since. The step of before the seek and the one after it may still be up.
fn wrong_place(samples: &[[usize; 2]], taken: &[[f64; 2]], seeks: &[DriftSeek], seek: &DriftSeek) -> Option<String> {
    let count = STEPS.len();
    let step_s = f64::from(STEP_MS) / 1000.0;
    let first = taken.iter().position(|[before, _]| is_before(seek.at, *before))?;
    let old = samples[first.checked_sub(1)?][seek.display];
    for (sample, [before, after]) in taken.iter().enumerate().skip(first) {
        // From the next seek on the picture is that one's.
        let sent_again = |other: &DriftSeek| {
            other.display == seek.display && is_before(seek.at, other.at) && is_before(other.at, *before)
        };
        if seeks.iter().any(sent_again) {
            return None;
        }
        let step = samples[sample][seek.display];
        if step == old || step == (old + 1) % count {
            continue;
        }
        // A follower runs at most 1.05 times as fast.
        let reached = seek.to + 1.05 * log_span(seek.at, *after);
        let right = ((seek.to / step_s) as usize..=(reached / step_s) as usize).any(|at| at % count == step);
        return (!right).then(|| {
            format!(
                "sample {sample} shows step {step} on display {} after a seek to {:.3} s: {samples:?}",
                seek.display, seek.to
            )
        });
    }
    None
}

/// Whether a follower that was `mean_drift_frames` frames of 1/30 s from its master on average shared its clock: it is
/// moved once it is more than half a second off (D-043).
pub fn clocks_in_step(mean_drift_frames: f64) -> bool {
    mean_drift_frames.abs() <= 15.0
}

/// Runs `one` for each of `items`, also after one that panicked, and hands `failed` the item with the first line of what
/// its panic said: one CI run has to tell how every engine does, not only how the first one fails. What `one` made is
/// dropped while its panic unwinds, as at the end of a failed test.
pub fn run_each<T>(items: &[T], one: impl Fn(&T), mut failed: impl FnMut(&T, String)) {
    for item in items {
        let Err(panic) = catch_unwind(AssertUnwindSafe(|| one(item))) else {
            continue;
        };
        let said = panic
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.downcast_ref::<&str>().copied())
            .unwrap_or("a panic without words");
        failed(
            item,
            said.lines().next().unwrap_or_default().chars().take(300).collect(),
        );
    }
}

/// Whether `reply`, the service's answer to a request for the Portal, names one that has left: `running` are the processes
/// of the Portal now. The service counts a Portal until it has seen its connection end, and a test that connected as one
/// asks sooner than that: in run 51847276534 the test itself was named, in the millisecond its connection closed.
pub fn names_a_portal_that_left(reply: &LaunchReply, running: &[u32]) -> bool {
    matches!(reply, LaunchReply::PortalRunning { pid } if !running.contains(pid))
}

/// Whether every Portal that connected to the service has left again, by its log `log`. A service that was killed logs no
/// end, so only the lines of the last start count.
pub fn no_portal_is_connected(log: &str) -> bool {
    let run = log.rfind("the service is starting").map_or(log, |at| &log[at..]);
    let lines = |what: &str| run.lines().filter(|line| line.contains(what)).count();
    lines("portal registered") <= lines("the portal disconnected")
}

/// The entries of `listed`, what `lsappinfo list` printed: one for each application LaunchServices knows, from the line with
/// its number and name on.
pub fn launch_services_entries(listed: &str) -> Vec<String> {
    let mut entries: Vec<String> = Vec::new();
    for line in listed.lines() {
        let starts = line
            .trim_start()
            .split_once(") \"")
            .is_some_and(|(number, _)| number.parse::<u32>().is_ok());
        if starts || entries.is_empty() {
            entries.push(String::new());
        }
        if let Some(entry) = entries.last_mut() {
            entry.push_str(line);
            entry.push('\n');
        }
    }
    entries
}

/// Whether an opening of the app that macOS called a success started nothing at all, so that a second one hides no failed
/// start: no process of the app runs, its service wrote no line since (`logged` bytes before, `log` now) and macOS wrote no
/// new crash report (`reports` before and now).
pub fn nothing_started(running: usize, logged: usize, log: &str, reports: [&BTreeSet<String>; 2]) -> bool {
    running == 0 && log.len() <= logged && reports[1].is_subset(reports[0])
}

/// Whether `line` of a renderer's log says that the wallpaper was paused (`paused`) or resumed. Its clock lines have a
/// field `paused` too.
pub fn says_pause_changed(line: &str, paused: bool) -> bool {
    line.contains(&format!("pause changed paused={paused}"))
}

/// The programs whose full-screen Space a display shows now, with the process of each, by `spaces`: the value
/// `SpacesDisplayConfiguration` of the preferences `com.apple.spaces` as JSON, in which the Dock keeps every display's
/// Spaces. Apple does not document it. A desktop has the type 0 and names no program; neither does a text of another form.
pub fn programs_of_the_space_shown(spaces: &str) -> Vec<(String, u32)> {
    let read: Value = serde_json::from_str(spaces).unwrap_or_default();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut programs = Vec::new();
    for monitor in list(&read["Management Data"]["Monitors"]) {
        let shown = &monitor["Current Space"];
        let id = &shown["ManagedSpaceID"];
        // The entry of the list says more than the short one of the Space shown.
        let space = list(&monitor["Spaces"])
            .into_iter()
            .find(|space| !id.is_null() && space["ManagedSpaceID"] == *id)
            .unwrap_or_else(|| shown.clone());
        if space["type"].as_u64().is_none_or(|kind| kind == 0) {
            continue;
        }
        // One tile for each program that shares the Space; a Space without tiles names its program itself.
        let mut tiles = list(&space["TileLayoutManager"]["TileSpaces"]);
        tiles.push(space);
        for tile in tiles {
            let name = tile["appName"].as_str().unwrap_or("?").to_owned();
            let mut pids = list(&tile["pid"]);
            pids.push(tile["pid"].clone());
            for pid in pids.iter().filter_map(Value::as_u64) {
                let Ok(pid) = u32::try_from(pid) else { continue };
                if !programs.iter().any(|(_, known)| *known == pid) {
                    programs.push((name.clone(), pid));
                }
            }
        }
    }
    programs
}

/// Whether the image never brings a window into native full screen, by its processor `arch` and the macOS `version` that
/// `sw_vers` prints: macOS 26 on Intel. In all ten runs whose logs were read (the last is 51877372415) AppKit said
/// there neither that the fixture's window entered nor that it left, and both on the other images each time. The window
/// stays halfway, as large as the display but below the menu bar, and closes with its full-screen style on, which can leave
/// an empty black Space behind.
pub fn native_fullscreen_sticks(arch: &str, version: &str) -> bool {
    arch == "x86_64" && version.trim().split('.').next() == Some("26")
}

/// Whether the program `pid`, which the Dock calls `name`, may be ended to leave its full-screen Space, by `running`, every
/// process as (id, parent, the path of its program).
///
/// The Dock's number is one it saved, and its program may be gone. The ids come round within a job (in run 51877372415 a
/// fixture had 71202, and a renderer that started 55 minutes later 71024), so any other program can have it now: the file
/// name of the program has to be `name`. Never ended are the test `own`, what started it (cargo, the runner's agent), what
/// it started, and what macOS itself needs to show the desktop. The Dock is restarted on its own.
pub fn may_be_ended_for_the_desktop(name: &str, pid: u32, own: u32, running: &[(u32, u32, String)]) -> bool {
    const DESKTOP: [&str; 7] = [
        "ControlCenter",
        "Dock",
        "Finder",
        "SystemUIServer",
        "WindowManager",
        "WindowServer",
        "loginwindow",
    ];
    let known = |pid: u32| running.iter().find(|(id, ..)| *id == pid);
    let Some((_, _, path)) = known(pid) else {
        return false;
    };
    let program = path.rsplit('/').next().unwrap_or(path);
    // Whether `from` is `to` or was started by it, however many programs lie between them.
    let comes_from = |from: u32, to: u32| {
        iter::successors(Some(from), |pid| known(*pid).map(|(_, parent, _)| *parent))
            .take(64)
            .any(|pid| pid == to)
    };
    program == name && !DESKTOP.contains(&program) && !comes_from(own, pid) && !comes_from(pid, own)
}

/// What the renderer logs when a DevTools window is still open after the time it has to close.
const DEVTOOLS_LATE: &str = "DevTools did not close in time";

/// What is wrong with how the CEF renderer of `log` ended, which had a DevTools window open when the service of
/// `service_log` closed, or `None`. DevTools, the browser and the renderer end in this order; CEF that shuts down over an
/// open DevTools window crashes most of the time, and a renderer that crashed lacks a step.
///
/// Two of the steps can come too late without a crash, on every OS:
/// - DevTools has a second. Chromium may take as long to close a window, and the browser then closes all the same.
/// - The service ends a renderer 2 s after it asked. CEF's own shutdown alone took 1.0 s and 3.7 s on macos-26-intel (runs
///   51877372415 and 51703266066; 0.17 s is usual) and more than 1.9 s once on Windows (2026-12-26).
pub fn devtools_end_problem(log: &str, service_log: &str) -> Option<String> {
    let first = if log.contains(DEVTOOLS_LATE) {
        DEVTOOLS_LATE
    } else {
        "DevTools closed"
    };
    let mut steps = vec![first, "the CEF browser closed", "the renderer stopped"];
    if service_log.contains("a renderer did not leave in time") {
        steps.pop();
    }
    let ended: Vec<Option<usize>> = steps.iter().map(|step| log.find(step)).collect();
    (ended.contains(&None) || !ended.is_sorted())
        .then(|| format!("the steps {steps:?} did not come in this order ({ended:?})"))
}
