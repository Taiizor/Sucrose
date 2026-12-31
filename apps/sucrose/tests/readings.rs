//! What the macOS engine tests judge their pictures and logs by (`common/readings.rs`), checked on every OS: the tests
//! themselves run only on a Mac.

mod common;

use std::{cell::RefCell, collections::BTreeSet, path::Path, time::Duration};

use common::{
    log_instant,
    readings::{
        AFTER_FIRST_PICTURE, DriftSeek, FEW_FRAMES_FPS, LOOKS_APART, STEP_MS, STEPS, STEPS_LONG_SECONDS,
        STEPS_ONCE_SECONDS, STEPS_SECONDS, clock_steps, clocks_in_step, devtools_end_problem, first_picture_line,
        first_pictures, kept_its_time, launch_services_entries, looks_begin, may_be_ended_for_the_desktop,
        names_a_portal_that_left, native_fullscreen_sticks, next_look, no_portal_is_connected, nothing_started,
        programs_of_the_space_shown, queued_sync_problem, run_each, same_steps, says_pause_changed, step_of,
        sync_problem, went_by,
    },
};
use sucrose_core::settings::EngineType;
use sucrose_engine::sync::{Follower, SyncAction, frame_period};
use sucrose_ipc::{portal::LaunchReply, protocol::ClockTick};

/// The program that writes `steps.mp4` and its shorter and longer twins.
fn swift() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/data/macos-fixtures/MakeVideo.swift");
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// The number the line `static let <name> = <number>` of `text` gives.
fn number(text: &str, name: &str) -> f64 {
    text.lines()
        .find_map(|line| line.trim().strip_prefix(&format!("static let {name} = ")))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or_else(|| panic!("no number {name} in MakeVideo.swift"))
}

#[test]
fn the_step_video_is_written_as_the_tests_read_it() {
    let text = swift();
    // 30 frames a second.
    assert_eq!(number(&text, "stepFrames") * 1000.0 / 30.0, f64::from(STEP_MS));
    // Whole frames to a step, so that a step never ends in the middle of one.
    assert_eq!(number(&text, "fewFramesLast") * f64::from(FEW_FRAMES_FPS), 30.0);
    assert_eq!(STEP_MS * FEW_FRAMES_FPS % 1000, 0);
    for (file, name, seconds, frames) in [
        ("steps.mp4", "stepsSeconds", STEPS_SECONDS, "1"),
        ("steps-3fps.mp4", "stepsSeconds", STEPS_SECONDS, "fewFramesLast"),
        ("steps-once.mp4", "stepsOnceSeconds", STEPS_ONCE_SECONDS, "1"),
        ("steps-long.mp4", "stepsLongSeconds", STEPS_LONG_SECONDS, "1"),
    ] {
        assert_eq!(number(&text, name), f64::from(seconds));
        let movie = text
            .split_once(&format!("file: \"{file}\""))
            .and_then(|(_, rest)| rest.split_once("sizes:"))
            .unwrap_or_else(|| panic!("MakeVideo.swift writes {file}"))
            .0;
        assert!(
            movie.contains(&format!("seconds: {name},"))
                && movie.contains(&format!("pattern: [{frames}],"))
                && movie.contains("steps: true"),
            "{movie}"
        );
    }
    // The video that plays to its end holds every step once.
    assert_eq!(STEPS_ONCE_SECONDS * 1000, STEPS.len() as u32 * STEP_MS);
    let colours: String = STEPS
        .iter()
        .map(|[red, green, blue]| format!("({red},{green},{blue}),"))
        .collect();
    let written: String = text
        .split_once("static let stepColours")
        .and_then(|(_, rest)| rest.split_once("= ["))
        .and_then(|(_, rest)| rest.split_once(']'))
        .expect("MakeVideo.swift lists its colours")
        .0
        .split_whitespace()
        .collect();
    assert_eq!(written, colours);
}

/// `rgb` made with the luma weights `made` (red, blue) and shown with the weights `shown`.
fn through_matrices([red, green, blue]: [u8; 3], made: (f64, f64), shown: (f64, f64)) -> [u8; 3] {
    let [red, green, blue] = [red, green, blue].map(f64::from);
    let luma = made.0 * red + (1.0 - made.0 - made.1) * green + made.1 * blue;
    let (from_blue, from_red) = (
        (blue - luma) / (1.0 - made.1) * (1.0 - shown.1),
        (red - luma) / (1.0 - made.0) * (1.0 - shown.0),
    );
    let (red, blue) = (luma + from_red, luma + from_blue);
    let green = (luma - shown.0 * red - shown.1 * blue) / (1.0 - shown.0 - shown.1);
    [red, green, blue].map(|channel| channel.round().clamp(0.0, 255.0) as u8)
}

#[test]
fn a_step_is_known_through_the_wrong_colour_matrix() {
    let (bt709, bt601) = ((0.2126, 0.0722), (0.299, 0.114));
    // What run 51815984029 read for red: the model is that of the hosted Macs.
    assert_eq!(through_matrices([255, 0, 0], bt709, bt601)[1..], [0, 2]);
    let mut furthest = 0;
    for (index, step) in STEPS.into_iter().enumerate() {
        let shown = through_matrices(step, bt709, bt601);
        furthest = furthest.max((0..3).map(|at| shown[at].abs_diff(step[at])).max().unwrap_or_default());
        // The players were up to 3 more away from the model.
        for off in [-3_i16, 0, 3] {
            let read = shown.map(|channel| u8::try_from(i16::from(channel) + off).expect("far from both ends"));
            assert_eq!(step_of(&[read; 5]), Some(index), "{read:?} is {step:?}");
        }
    }
    assert_eq!(furthest, 22);
}

#[test]
fn no_step_is_seen_in_black_in_two_colours_or_in_nothing() {
    assert_eq!(step_of(&[[0; 3]; 5]), None);
    assert_eq!(step_of(&[[16; 3]; 5]), None);
    assert_eq!(step_of(&[STEPS[1], STEPS[1], STEPS[2]]), None);
    // Half way between two steps, as in a picture that fades.
    assert_eq!(step_of(&[[125, 60, 60]; 5]), None);
    assert_eq!(step_of(&[]), None);
}

/// Readings a second apart of a video at `speed` from `start`, with `stand` seconds of rest at each end of the file.
fn readings(start: f64, seconds: u32, speed: f64, stand: f64) -> Vec<(f64, f64)> {
    let length = f64::from(STEPS_SECONDS);
    let lap = length / speed + stand;
    (0..=seconds)
        .map(|second| {
            let into = (start / speed + f64::from(second)) % lap;
            // Over midnight as well.
            ((86_390.0 + f64::from(second)) % 86_400.0, (into * speed).min(length))
        })
        .collect()
}

#[test]
fn a_video_that_keeps_its_time_is_told_from_one_that_stands() {
    let judged = |readings: &[(f64, f64)]| {
        let (video, wall) = went_by(readings);
        (kept_its_time(video, wall), video, wall)
    };
    let (kept, video, wall) = judged(&readings(5.0, 22, 1.0, 0.0));
    assert!(kept && (video - 22.0).abs() < 0.01 && wall == 22.0, "{video} in {wall}");
    // Across the end of the file, where libVLC stands for up to 3 s.
    let (kept, video, _) = judged(&readings(50.0, 22, 1.0, 3.0));
    assert!(kept && (video - 19.0).abs() < 0.01, "{video}");
    // What four ends of a 6 s file would have left of it.
    assert!(!kept_its_time(15.0, 22.0));
    // Stopped while it was covered, or running through what it missed.
    assert!(!judged(&readings(5.0, 22, 0.1, 0.0)).0);
    assert!(!kept_its_time(24.0, 22.0));
    assert!(!judged(&readings(5.0, 22, 1.2, 0.0)).0);
}

/// The position mpv reports while it is at `position` of a video of `fps` frames a second: that of its last frame.
fn by_frames(position: f64, fps: f64) -> f64 {
    (position * fps).floor() / fps
}

#[test]
fn mpv_keeps_its_time_with_few_frames() {
    let few = f64::from(FEW_FRAMES_FPS);
    // Run 51847276534 read 3.07 s of steps.mp4 in 21.55 s: each frame took mpv this long, in seconds.
    let frame = 21.55 / (3.07 * 30.0);
    let speed = |fps: f64| (1.0 / (fps * frame)).min(1.0);
    assert!(!kept_its_time(22.0 * speed(30.0), 22.0));
    assert!(
        1.0 / few > 1.4 * frame,
        "a frame of {frame} s leaves too little of 1/{few} s"
    );
    // Positions a third of a second apart say as well as exact ones whether the video kept its time.
    for start in 0..30 {
        let judged = |speed: f64| {
            let coarse: Vec<(f64, f64)> = readings(5.0 + f64::from(start) / 30.0, 22, speed, 0.0)
                .into_iter()
                .map(|(at, position)| (at, by_frames(position, few)))
                .collect();
            let (video, wall) = went_by(&coarse);
            kept_its_time(video, wall)
        };
        assert!(judged(speed(few)) && !judged(0.7) && !judged(1.1), "from {start}/30 s");
    }
}

/// A follower that begins `ahead` seconds before its master, both of a video of `fps` frames a second and both reporting
/// the position of their last frame: how often it seeks in a minute and how far apart the two ever are, in seconds.
fn followed_by_frames(fps: f64, phase: f64, ahead: f64) -> (u32, f64) {
    // The master's readings came about 1.07 s apart in run 51847276534; one takes some ms to the follower.
    const EVERY: f64 = 1.07;
    const LATE: f64 = 0.02;
    let mut follower = Follower::new();
    let (mut master, mut own, mut speed) = (10.0 + phase, 10.0 + phase + ahead, 1.0);
    let (mut seeks, mut apart) = (0, 0.0_f64);
    for reading in 1..=56 {
        let stamp = f64::from(reading) * EVERY;
        let tick = ClockTick {
            position_s: by_frames(master, fps),
            stamp_ns: (stamp * 1e9) as u64,
            speed: 1.0,
            paused: false,
            loop_gen: 0,
        };
        let now = ((stamp + LATE) * 1e9) as u64;
        let read = by_frames(own + LATE * speed, fps);
        match follower.step(&tick, now, read, None, frame_period(Some(fps))) {
            SyncAction::None => {}
            SyncAction::Speed(new) => speed = new,
            SyncAction::Seek(to) => {
                seeks += 1;
                own = to - LATE;
            }
        }
        apart = apart.max((own - master).abs());
        master += EVERY;
        own += EVERY * speed;
    }
    (seeks, apart)
}

#[test]
fn a_follower_of_few_frames_is_left_alone() {
    let runs = |fps: f64| {
        (0..20).flat_map(move |phase| {
            [-0.3, -0.1, 0.0, 0.1, 0.3]
                .map(|ahead| (phase, ahead, followed_by_frames(fps, f64::from(phase) / 20.0, ahead)))
        })
    };
    for (phase, ahead, (seeks, apart)) in runs(f64::from(FEW_FRAMES_FPS)) {
        // Less than half a step apart, which `sync_problem` takes for in step.
        assert!(
            seeks == 0 && apart < 0.45,
            "from {phase}/20 s, {ahead} s ahead: {seeks} seeks, {apart} s apart"
        );
    }
    // Two frames a second would read as a drift of more than half a second when the two are in step.
    assert!(runs(2.0).any(|(_, _, (seeks, _))| seeks > 0));
}

#[test]
fn ten_looks_cover_a_whole_step() {
    let step = u128::from(STEP_MS);
    // A capture of both displays with its conversion takes from a third of a second to several.
    for takes in [300, 1000, 1100, 1700, 2000, 3050] {
        let takes = Duration::from_millis(takes);
        let mut due = Duration::ZERO;
        let mut tenths: Vec<u128> = Vec::new();
        for _ in 0..10 {
            tenths.push(due.as_millis() % step * 10 / step);
            due = next_look(due, due + takes);
        }
        tenths.sort_unstable();
        assert_eq!(tenths, (0..10).collect::<Vec<_>>(), "looks that take {takes:?}");
    }
}

/// The step a picture shows `ms` after the steps began.
fn step_at(ms: u64) -> usize {
    usize::try_from(ms / u64::from(STEP_MS)).expect("a small number") % STEPS.len()
}

#[test]
fn each_first_picture_line_is_one_its_engine_logs() {
    for (engine, source) in [
        (EngineType::MpvPlayerLive, "sucrose-engine-mpv/src/macos.rs"),
        (EngineType::VlcPlayerLive, "sucrose-engine-vlc/src/player.rs"),
        (EngineType::NebulaLive, "sucrose-engine-avf/src/player/macos.rs"),
        (EngineType::XavierLive, "sucrose-engine-gif/src/engine.rs"),
        (EngineType::VexanaLive, "sucrose-engine-gif/src/engine.rs"),
    ] {
        let line = first_picture_line(engine).unwrap_or_else(|| panic!("no line for {engine:?}"));
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates").join(source);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {source}: {error}"));
        assert!(
            text.contains(&format!("\"{line}\"")),
            "{source} no longer logs '{line}'"
        );
    }
    // The web engines say when a page is loaded, which says nothing about a picture.
    assert_eq!(first_picture_line(EngineType::CefSharpLive), None);
    assert_eq!(first_picture_line(EngineType::WebViewLive), None);
}

#[test]
fn the_first_pictures_are_read_from_each_renderers_log() {
    // The two mpv renderers of run 52053885639, cut down; the theme was applied at 05:37:40.
    let renderer = |first: &str| {
        format!(
            "2026-12-27T05:37:40.718908Z  INFO sucrose::render: engine started engine=\"Mpv\"\n\
             2026-12-27T{first}Z  INFO sucrose_engine_mpv::macos: mpv rendered first frame width=1920\n\
             2026-12-27T05:37:58.000000Z  INFO sucrose_engine_mpv::macos: mpv rendered first frame width=1920\n"
        )
    };
    let logs = [renderer("05:37:46.745611"), renderer("05:37:47.327976")];
    let applied = log_instant("2026-12-27T05:37:40.000000Z").expect("an instant");
    let line = "mpv rendered first frame";
    let found = first_pictures(&logs, line, applied).expect("both drew");
    assert_eq!(found.len(), 2, "{found:?}");
    for (found, expected) in found.iter().zip([6.745_611, 7.327_976]) {
        assert!((found - expected).abs() < 1e-6, "{found} for {expected}");
    }
    // One renderer that has drawn nothing yet, or has no log yet.
    let silent = "2026-12-27T05:37:40.718908Z  INFO sucrose::render: engine started engine=\"Mpv\"\n".to_owned();
    assert_eq!(first_pictures(&[logs[0].clone(), silent], line, applied), None);
    assert_eq!(first_pictures(&[String::new(), logs[1].clone()], line, applied), None);
    // Applied before midnight, drawn after it.
    let late = log_instant("2026-12-27T23:59:58.000000Z").expect("an instant");
    let next_day = ["2026-12-28T00:00:03.000000Z  INFO imp: mpv rendered first frame\n".to_owned()];
    let found = first_pictures(&next_day, line, late).expect("drawn");
    assert!((found[0] - 5.0).abs() < 1e-6, "{found:?}");
}

#[test]
fn the_looks_wait_for_the_later_first_picture() {
    let floor = Duration::from_secs(8);
    // The floor where the first pictures came early, one even before the applying was answered, or no engine logs one.
    assert_eq!(looks_begin(floor, &[]), floor);
    assert_eq!(looks_begin(floor, &[-0.1, 1.8]), floor);
    assert_eq!(looks_begin(floor, &[4.9, 5.0]), floor);
    // Run 52053885639: the later picture came at 7.3 s, and a look at 8 s still showed it.
    let later = Duration::from_secs_f64(7.3) + AFTER_FIRST_PICTURE;
    assert_eq!(looks_begin(floor, &[6.7, 7.3]), later);
    assert_eq!(looks_begin(floor, &[7.3, 6.7]), later);
    assert!(AFTER_FIRST_PICTURE >= Duration::from_secs(3));
}

#[test]
fn two_displays_in_step_are_told_from_drifting_and_frozen_ones() {
    let looks: Vec<u64> = (0..10).map(|look| 8_000 + look * 1_100).collect();
    let behind = |ms: u64| -> Vec<[usize; 2]> { looks.iter().map(|at| [step_at(*at), step_at(at - ms)]).collect() };
    // In step, and as far apart as libVLC's follower was in run 51815984029.
    assert_eq!(sync_problem(&behind(0), false), None);
    assert_eq!(same_steps(&behind(0)), 10);
    assert_eq!(sync_problem(&behind(440), false), None);
    // The first and the last step are neighbours, whichever display is ahead.
    let swapped: Vec<[usize; 2]> = behind(440).into_iter().map(|[one, other]| [other, one]).collect();
    assert_eq!(sync_problem(&swapped, false), None);
    assert!(
        sync_problem(&behind(800), false)
            .expect("0.8 s apart")
            .contains("same step in only")
    );
    assert!(
        sync_problem(&behind(2_500), false)
            .expect("2.5 s apart")
            .contains("more than one step apart")
    );
    // Both stand still on the same step, or one stands while the other shows only its neighbours.
    assert!(
        sync_problem(&[[3, 3]; 10], false)
            .expect("both frozen")
            .contains("shows only the steps")
    );
    assert!(
        sync_problem(&[[3, 3], [3, 4], [3, 3], [3, 2]], false)
            .expect("one frozen")
            .contains("display 0")
    );
}

#[test]
fn a_slow_picture_may_show_fewer_steps_but_no_frozen_display() {
    // Ten looks of 1.1 s at a picture that needs 5 s for a step, the other display half a step behind it.
    let slow: Vec<[usize; 2]> = (0..10_u64)
        .map(|look| [step_at(look * 1_100 / 5), step_at((look * 1_100 + 7_500) / 5)])
        .map(|[one, other]| [one + 1, other])
        .collect();
    assert_eq!(sync_problem(&slow, true), None, "{slow:?}");
    assert!(sync_problem(&slow, false).is_some(), "{slow:?}");
    // What mpv's software pictures showed on macos-15-intel in run 51864882066, with a mean drift of 2 frames.
    let drawn_late = [
        [6, 6],
        [0, 0],
        [1, 2],
        [2, 3],
        [4, 4],
        [6, 7],
        [7, 0],
        [1, 2],
        [3, 4],
        [6, 5],
    ];
    assert_eq!(sync_problem(&drawn_late, true), None);
    assert!(sync_problem(&drawn_late, false).is_some());
    assert!(clocks_in_step(2.01) && clocks_in_step(6.86));
    assert!(!clocks_in_step(15.5) && !clocks_in_step(-20.0) && !clocks_in_step(f64::NAN));
    // Frozen or two steps apart stays wrong, however slow the picture is.
    assert!(
        sync_problem(&[[3, 3]; 10], true)
            .expect("both frozen")
            .contains("shows only the steps")
    );
    assert!(
        sync_problem(&[[1, 4]; 10], true)
            .expect("three steps")
            .contains("more than two steps apart")
    );
    assert!(
        sync_problem(&[[1, 3]; 10], false)
            .expect("two steps")
            .contains("more than one step apart")
    );
    // What mpv's software pictures showed on macos-latest in run 51901469026, with a mean drift of 3.4 frames.
    let far_behind = [
        [6, 5],
        [7, 7],
        [0, 2],
        [3, 3],
        [3, 5],
        [7, 6],
        [0, 0],
        [3, 3],
        [5, 5],
        [6, 7],
    ];
    assert_eq!(sync_problem(&far_behind, true), None);
    assert!(sync_problem(&far_behind, false).is_some());
}

#[test]
fn a_seek_of_a_queued_picture_is_judged_by_its_place() {
    let taken = |starts: [f64; 10], day: f64| starts.map(|at| [(at + day) % 86_400.0, (at + 0.4 + day) % 86_400.0]);
    // The last ones on both sides of midnight as well: the times of the runs are seconds in a minute.
    for day in [0.0, 86_355.0, 86_340.0] {
        let seek = |at: f64, to| DriftSeek {
            display: 0,
            at: (at + day) % 86_400.0,
            to,
        };
        // What libVLC showed on macos-latest in run 52031486178: display 0 seeks, display 1 is the master.
        let samples = [
            [0, 0],
            [0, 0],
            [6, 1],
            [6, 1],
            [6, 1],
            [0, 1],
            [0, 1],
            [1, 1],
            [1, 1],
            [1, 2],
        ];
        let times = taken([38.8, 39.7, 40.9, 41.9, 42.9, 43.9, 45.2, 46.4, 47.3, 48.6], day);
        let seeks = [seek(40.41, 6.539), seek(42.51, 8.536), seek(51.22, 17.263)];
        assert_eq!(queued_sync_problem(&samples, &times, &seeks), None);
        // The same pictures without a seek, or after one of the two seeks went to another place, are wrong.
        assert!(
            queued_sync_problem(&samples, &times, &[])
                .expect("no seek")
                .contains("more than two steps apart")
        );
        for wrong in [
            [seek(40.41, 2.0), seek(42.51, 8.536)],
            [seek(40.41, 6.539), seek(42.51, 12.0)],
        ] {
            assert!(
                queued_sync_problem(&samples, &times, &wrong)
                    .expect("another place")
                    .contains("after a seek to"),
                "{wrong:?}"
            );
        }
        // What it showed in run 51989343274.
        let samples = [
            [1, 1],
            [1, 1],
            [1, 1],
            [1, 2],
            [2, 2],
            [2, 2],
            [2, 2],
            [2, 3],
            [3, 3],
            [6, 3],
        ];
        let times = taken([50.0, 51.0, 52.1, 53.4, 54.2, 55.2, 56.3, 57.5, 58.5, 59.7], day);
        assert_eq!(
            queued_sync_problem(&samples, &times, &[seek(59.298, 14.72), seek(61.58, 17.52)]),
            None
        );
        // Apart before the seek stays wrong, and so does a display that stands still.
        assert!(queued_sync_problem(&[[1, 5]; 10], &times, &[seek(59.298, 14.72)]).is_some());
        assert!(
            queued_sync_problem(&[[3, 3]; 10], &times, &[seek(59.298, 14.72)])
                .expect("both frozen")
                .contains("shows only the steps")
        );
    }
}

#[test]
fn a_picture_that_stayed_is_not_what_the_clock_gives() {
    let now = 1_798_225_200_000_u64;
    for start in (0..8_000).step_by(100) {
        // The pictures of the page test are four steps apart, and one takes up to a second.
        let first = now + start;
        let second = first + 4 * u64::from(STEP_MS);
        assert!(clock_steps(first, first + 900).contains(&step_at(first + 450)));
        let (early, late) = (clock_steps(first, first + 900), clock_steps(second, second + 900));
        assert!(early.iter().all(|step| !late.contains(step)), "{early:?} and {late:?}");
    }
}

#[test]
fn one_of_two_looks_shows_that_a_picture_moves() {
    // A picture seen at `held` that moves on: the first look comes some seconds later, the second [`LOOKS_APART`] and the
    // time of a capture after that.
    let apart = u64::try_from(LOOKS_APART.as_millis()).expect("a small time");
    for held in (0..1_000).step_by(50) {
        for later in (5_000..12_000).step_by(50) {
            for capture in [0, 1_000, 3_000] {
                let step = step_at(held);
                assert!(
                    step_at(held + later) != step || step_at(held + later + apart + capture) != step,
                    "held at {held} ms, looks after {later} ms"
                );
            }
        }
    }
}

#[test]
fn a_failed_engine_does_not_keep_the_next_ones_from_running() {
    /// Notes when it is dropped, as a stage ends its service.
    struct Stage<'a>(&'a RefCell<Vec<&'static str>>);
    impl Drop for Stage<'_> {
        fn drop(&mut self) {
            self.0.borrow_mut().push("ended");
        }
    }
    let ran = RefCell::new(Vec::new());
    let mut failures = Vec::new();
    run_each(
        &["mpv", "libvlc", "gif", "cef"],
        |engine| {
            let _stage = Stage(&ran);
            ran.borrow_mut().push(engine);
            match *engine {
                "mpv" => panic!("{engine}: the video stood\nand this is its whole log"),
                "gif" => panic!("no picture"),
                _ => {}
            }
        },
        |engine, said| failures.push(format!("{engine} said {said}")),
    );
    assert_eq!(
        *ran.borrow(),
        ["mpv", "ended", "libvlc", "ended", "gif", "ended", "cef", "ended"]
    );
    assert_eq!(failures, ["mpv said mpv: the video stood", "gif said no picture"]);
}

#[test]
fn a_portal_that_left_is_told_from_one_that_runs() {
    let running = LaunchReply::PortalRunning { pid: 44_399 };
    // The test's own connection of a moment before, or a Portal it just ended.
    assert!(names_a_portal_that_left(&running, &[]));
    assert!(names_a_portal_that_left(&running, &[48_066]));
    assert!(!names_a_portal_that_left(&running, &[44_399]));
    assert!(!names_a_portal_that_left(&LaunchReply::Opened, &[]));
    let refused = LaunchReply::Refused {
        reason: "Sucrose is stopping".to_owned(),
    };
    assert!(!names_a_portal_that_left(&refused, &[]));
}

#[test]
fn a_portal_is_connected_until_the_service_logs_its_end() {
    const START: &str =
        "2026-12-25T21:23:13.307084Z  INFO sucrose: the service is starting open_portal=true pid=48064\n";
    const CAME: &str = "2026-12-25T21:23:18.111778Z  INFO sucrose::service: portal registered pid=44399\n";
    const LEFT: &str = "2026-12-25T21:23:18.113766Z  INFO sucrose::service: the portal disconnected\n";
    for (log, free) in [
        (String::new(), true),
        ([START, CAME].concat(), false),
        ([START, CAME, LEFT].concat(), true),
        ([START, CAME, LEFT, CAME].concat(), false),
        ([START, CAME, LEFT, CAME, LEFT].concat(), true),
        // The service before was killed with its Portal connected.
        ([START, CAME, START].concat(), true),
        ([START, CAME, START, CAME].concat(), false),
    ] {
        assert_eq!(no_portal_is_connected(&log), free, "{log}");
    }
}

#[test]
fn the_entries_of_launch_services_are_told_apart() {
    // From run 51847276534, the first and the last entry shortened.
    const LISTED: &str = r#" 1) "loginwindow" ASN:0x0-0x1001:
    bundleID="com.apple.loginwindow"
37) "Sucrose" ASN:0x0-0xee0ee:
    bundleID="dev.sucrose.Sucrose"
    bundle path="/Applications/Sucrose.app"
    executable path="/Applications/Sucrose.app/Contents/MacOS/sucrose"
    pid = 42533 type="UIElement" flavor=3 Version="26.11.22.1" fileType="APPL" creator="????" Arch=ARM64
    coalition: 2427  { 42533 42535 42538 }
38) "Finder" ASN:0x0-0xf00f:
    pid = 340 type="Foreground"
"#;
    let entries = launch_services_entries(LISTED);
    assert_eq!(entries.len(), 3, "{entries:#?}");
    assert_eq!(entries.concat(), LISTED);
    let sucrose: Vec<&String> = entries
        .iter()
        .filter(|entry| entry.contains("bundle path=\"/Applications/Sucrose.app\""))
        .collect();
    assert_eq!(sucrose, [&entries[1]]);
    assert!(entries[1].contains("pid = 42533 ") && !entries[1].contains("Finder"));
    assert!(launch_services_entries("").is_empty());
}

#[test]
fn an_app_that_started_and_ended_is_not_opened_again() {
    let reports = |names: &[&str]| -> BTreeSet<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let (none, before) = (reports(&[]), reports(&["sucrose-1.ips"]));
    let log = "the service is starting";
    // What run 51847276534 left: no process, no log and no report 60 s after an opening that macOS called a success.
    assert!(nothing_started(0, 0, "", [&none, &none]));
    // A log and a report from before say nothing about this opening.
    assert!(nothing_started(0, log.len(), log, [&before, &before]));
    assert!(!nothing_started(1, 0, "", [&none, &none]), "a process runs");
    assert!(!nothing_started(0, 0, log, [&none, &none]), "it logged and ended");
    assert!(
        !nothing_started(0, 0, "", [&none, &before]),
        "it crashed before it logged"
    );
}

#[test]
fn a_clock_line_is_no_pause() {
    let clock = "2026-12-25T17:58:10.123456Z DEBUG sucrose::render: clock published position_s=3.2 paused=true";
    let paused = "2026-12-25T17:58:10.123456Z  INFO sucrose::render: pause changed paused=true level=Light";
    assert!(says_pause_changed(paused, true) && !says_pause_changed(paused, false));
    assert!(!says_pause_changed(clock, true));
}

/// A display's Spaces as the Dock keeps them: a desktop, a full-screen Space of one program and one two programs share.
fn spaces(shown: u32) -> String {
    serde_json::json!({ "Management Data": { "Management Mode": 1, "Monitors": [
        // A display that is not connected has no Spaces.
        { "Display Identifier": "37D8832A-2D66-02CA-B9F7-8F30A301B230" },
        {
            "Display Identifier": "Main",
            "Current Space": { "ManagedSpaceID": shown, "id64": shown, "type": if shown == 1 { 0 } else { 4 }, "uuid": "" },
            "Spaces": [
                { "ManagedSpaceID": 1, "id64": 1, "type": 0, "uuid": "" },
                { "ManagedSpaceID": 7, "type": 4, "pid": 727, "TileLayoutManager": { "TileSpaces": [
                    { "ManagedSpaceID": 8, "appName": "Setup Assistant", "pid": 727, "type": 0 },
                ] } },
                { "ManagedSpaceID": 9, "type": 4, "pid": [801, 802], "TileLayoutManager": { "TileSpaces": [
                    { "appName": "Safari", "pid": 801 },
                    { "appName": "Notes", "pid": 802 },
                ] } },
                { "ManagedSpaceID": 11, "type": 4, "pid": 903 },
            ],
        },
    ] } })
    .to_string()
}

#[test]
fn a_full_screen_space_names_its_programs_and_a_desktop_names_none() {
    let named = |shown: u32| programs_of_the_space_shown(&spaces(shown));

    assert_eq!(named(1), [], "a desktop");
    assert_eq!(named(7), [("Setup Assistant".to_owned(), 727)]);
    assert_eq!(named(9), [("Safari".to_owned(), 801), ("Notes".to_owned(), 802)]);
    assert_eq!(named(11), [("?".to_owned(), 903)], "a Space without tiles");
    assert_eq!(named(12), [], "a Space that is in no list has no process to name");
    for unreadable in ["", "Could not extract value", "[]", "{\"Management Data\":{}}"] {
        assert_eq!(programs_of_the_space_shown(unreadable), [], "{unreadable}");
    }
}

#[test]
fn only_the_program_the_dock_names_is_ended() {
    const TEST: u32 = 900;
    let running: Vec<(u32, u32, String)> = [
        (0, 0, "kernel_task"),
        (1, 0, "/sbin/launchd"),
        (340, 1, "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder"),
        (341, 1, "/System/Library/CoreServices/Dock.app/Contents/MacOS/Dock"),
        (
            342,
            1,
            "/System/Library/CoreServices/loginwindow.app/Contents/MacOS/loginwindow",
        ),
        (
            727,
            1,
            "/System/Library/CoreServices/Setup Assistant.app/Contents/MacOS/Setup Assistant",
        ),
        // The runner's agent, cargo, the test and what it started.
        (500, 1, "/Users/runner/actions-runner/bin/Runner.Worker"),
        (800, 500, "cargo"),
        (TEST, 800, "/work/target/debug/deps/macos_engines-0123456789abcdef"),
        (901, TEST, "/work/target/debug/examples/macos_fixture"),
        (902, TEST, "/work/target/debug/sucrose"),
        (903, 902, "/work/target/debug/sucrose"),
        // The fixture of a test that was killed.
        (650, 1, "/work/target/debug/examples/macos_fixture"),
    ]
    .map(|(pid, parent, path)| (pid, parent, path.to_owned()))
    .to_vec();
    let ended = |name: &str, pid: u32| may_be_ended_for_the_desktop(name, pid, TEST, &running);

    assert!(ended("Setup Assistant", 727));
    assert!(ended("macos_fixture", 650));
    for (name, pid) in [("Finder", 340), ("Dock", 341), ("loginwindow", 342)] {
        assert!(!ended(name, pid), "the desktop needs {name}");
    }
    // The program is gone, and nothing or another one has its id now.
    assert!(!ended("macos_fixture", 71_202));
    assert!(!ended("macos_fixture", 727) && !ended("?", 727));
    // The test, what it runs in and what it runs, also under their own names.
    for (name, pid) in [
        ("launchd", 1),
        ("Runner.Worker", 500),
        ("cargo", 800),
        ("macos_engines-0123456789abcdef", TEST),
        ("macos_fixture", 901),
        ("sucrose", 903),
    ] {
        assert!(!ended(name, pid), "{name} belongs to the test");
    }
}

#[test]
fn native_fullscreen_is_left_out_on_one_image_only() {
    assert!(native_fullscreen_sticks("x86_64", "26.7.3"));
    assert!(native_fullscreen_sticks("x86_64", "26.0\n"));
    for (arch, version) in [
        ("aarch64", "26.7.3"),
        ("x86_64", "15.8.3"),
        ("x86_64", "27.0"),
        // What cannot be read leaves the check on.
        ("x86_64", ""),
    ] {
        assert!(!native_fullscreen_sticks(arch, version), "{arch} {version}");
    }
}

#[test]
fn a_late_end_with_devtools_open_is_told_from_a_crash() {
    const ASKED: &str = "INFO imp: DevTools is open and closes before the CEF browser windows=1\n";
    const DEVTOOLS: &str = "INFO imp: DevTools closed elapsed_ms=87\n";
    const LATE: &str = "WARN imp: DevTools did not close in time, the CEF browser closes before it\n";
    const BROWSER: &str = "INFO imp: the CEF browser closed elapsed_ms=105\n";
    const RENDERER: &str = "INFO sucrose::render: the renderer stopped\n";
    const ENDED: &str = "WARN sucrose::service: a renderer did not leave in time, stopping it slot=0\n";
    for (log, service, fine) in [
        ([ASKED, DEVTOOLS, BROWSER, RENDERER].concat(), "", true),
        // DevTools took its whole second, CEF's shutdown the rest of the two, or both.
        ([ASKED, LATE, BROWSER, RENDERER].concat(), "", true),
        ([ASKED, DEVTOOLS, BROWSER].concat(), ENDED, true),
        ([ASKED, LATE, BROWSER].concat(), ENDED, true),
        // It crashed in CEF's shutdown, while the browser closed, or while DevTools did.
        ([ASKED, DEVTOOLS, BROWSER].concat(), "", false),
        ([ASKED, LATE].concat(), "", false),
        (ASKED.to_owned(), "", false),
        // The browser never closed, and the service only ended what hung.
        ([ASKED, LATE].concat(), ENDED, false),
        (ASKED.to_owned(), ENDED, false),
        // The browser went first, as before DevTools closed at all.
        ([ASKED, BROWSER, DEVTOOLS, RENDERER].concat(), "", false),
        ([BROWSER, RENDERER].concat(), "", false),
    ] {
        let problem = devtools_end_problem(&log, service);
        assert_eq!(problem.is_none(), fine, "{problem:?}: {log}{service}");
    }
}
