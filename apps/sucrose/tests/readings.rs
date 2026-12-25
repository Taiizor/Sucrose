//! What the macOS engine tests judge their pictures and logs by (`common/readings.rs`), checked on every OS: the tests
//! themselves run only on a Mac.

mod common;

use std::{path::Path, time::Duration};

use common::readings::{
    LOOKS_APART, STEP_MS, STEPS, STEPS_LONG_SECONDS, STEPS_ONCE_SECONDS, STEPS_SECONDS, clock_steps, kept_its_time,
    next_look, same_steps, says_pause_changed, step_of, sync_problem, went_by,
};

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
    for (file, name, seconds) in [
        ("steps.mp4", "stepsSeconds", STEPS_SECONDS),
        ("steps-once.mp4", "stepsOnceSeconds", STEPS_ONCE_SECONDS),
        ("steps-long.mp4", "stepsLongSeconds", STEPS_LONG_SECONDS),
    ] {
        assert_eq!(number(&text, name), f64::from(seconds));
        let movie = text
            .split_once(&format!("file: \"{file}\""))
            .and_then(|(_, rest)| rest.split_once("sizes:"))
            .unwrap_or_else(|| panic!("MakeVideo.swift writes {file}"))
            .0;
        assert!(
            movie.contains(&format!("seconds: {name},")) && movie.contains("steps: true"),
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
fn two_displays_in_step_are_told_from_drifting_and_frozen_ones() {
    let looks: Vec<u64> = (0..10).map(|look| 8_000 + look * 1_100).collect();
    let behind = |ms: u64| -> Vec<[usize; 2]> { looks.iter().map(|at| [step_at(*at), step_at(at - ms)]).collect() };
    // In step, and as far apart as libVLC's follower was in run 51815984029.
    assert_eq!(sync_problem(&behind(0)), None);
    assert_eq!(same_steps(&behind(0)), 10);
    assert_eq!(sync_problem(&behind(440)), None);
    // The first and the last step are neighbours, whichever display is ahead.
    let swapped: Vec<[usize; 2]> = behind(440).into_iter().map(|[one, other]| [other, one]).collect();
    assert_eq!(sync_problem(&swapped), None);
    assert!(
        sync_problem(&behind(800))
            .expect("0.8 s apart")
            .contains("same step in only")
    );
    assert!(
        sync_problem(&behind(2_500))
            .expect("2.5 s apart")
            .contains("more than one step apart")
    );
    // Both stand still on the same step, or one stands while the other shows only its neighbours.
    assert!(
        sync_problem(&[[3, 3]; 10])
            .expect("both frozen")
            .contains("shows only the steps")
    );
    assert!(
        sync_problem(&[[3, 3], [3, 4], [3, 3], [3, 2]])
            .expect("one frozen")
            .contains("display 0")
    );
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
fn a_clock_line_is_no_pause() {
    let clock = "2026-12-25T17:58:10.123456Z DEBUG sucrose::render: clock published position_s=3.2 paused=true";
    let paused = "2026-12-25T17:58:10.123456Z  INFO sucrose::render: pause changed paused=true level=Light";
    assert!(says_pause_changed(paused, true) && !says_pause_changed(paused, false));
    assert!(!says_pause_changed(clock, true));
}
