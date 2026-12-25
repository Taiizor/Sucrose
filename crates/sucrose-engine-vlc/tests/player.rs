//! Plays the `tone-video` fixture on the libVLC that `cargo xtask fetch-engines --engine libvlc` extracted under
//! `target/engines/vlc`, on dummy outputs (no window, no sound). Ignored by default, so CI needs no libVLC:
//! `cargo test -p sucrose-engine-vlc --test player -- --ignored --test-threads=1`.
#![cfg(windows)]
#![allow(clippy::print_stderr)]

use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use sucrose_core::settings::Stretch;
use sucrose_engine_vlc::{
    loader,
    player::Player,
    properties::{Adjust, VlcApplier, builtin_set},
};
use sucrose_ipc::protocol::PlaybackSettings;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("crate sits two folders below the workspace root")
        .to_path_buf()
}

/// `<target>/engines/vlc/<arch>/dist/libvlc.dll`, where `fetch-engines` leaves the verified files.
fn fetched_dll() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| workspace().join("target"), PathBuf::from);
    let arch = match std::env::consts::ARCH {
        "x86" => "i686",
        other => other,
    };
    target
        .join("engines")
        .join("vlc")
        .join(arch)
        .join("dist")
        .join("libvlc.dll")
}

/// The 5 s AVI of the `tone-video` fixture (`cargo xtask synth-library --out target/tone-video --count 2
/// --media-fixtures --select tone-video --force`).
fn tone_video() -> PathBuf {
    workspace()
        .join("target")
        .join("tone-video")
        .join("Library")
        .join("tone-video")
        .join("tone.avi")
}

/// A GIF of six frames of 100 ms. libVLC reports about 310 ms in every pass of it and no later time.
fn short_gif() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("short.gif")
}

fn open(looping: bool) -> Player {
    open_with(looping, true)
}

/// `open`, optionally without libvlccore's variable functions: a Loop Mode change during a pass then builds a new media
/// (the fallback of `Player::set_loop`).
fn open_with(looping: bool, core: bool) -> Player {
    open_file(&tone_video(), looping, core)
}

fn open_file(file: &Path, looping: bool, core: bool) -> Player {
    let mut vlc = loader::load(&fetched_dll()).unwrap_or_else(|error| panic!("{error} ({})", error.hint()));
    assert!(vlc.core.is_some(), "the fetched libvlccore has the variable functions");
    if !core {
        vlc.core = None;
    }
    let settings = PlaybackSettings {
        looping,
        volume: 100,
        ..PlaybackSettings::default()
    };
    Player::open_for_tests(vlc, file, &settings, (1920, 1080)).expect("the file plays")
}

fn wait_until(seconds: u64, what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !condition() {
        assert!(Instant::now() < deadline, "no {what} within {seconds} s");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_looping_video_wraps_and_raises_the_loop_count() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());

    wait_until(12, "loop wrap", || player.loop_gen() >= 1);

    assert!(!player.has_ended(), "a looping video never ends");
    let duration = player.duration_s().expect("the length is known by now");
    eprintln!(
        "loop wrap seen, duration {duration:.2} s, loop_gen {}",
        player.loop_gen()
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn without_the_loop_the_video_ends_and_the_loop_turned_on_plays_it_again_from_the_start() {
    let player = open(false);
    wait_until(12, "first frame", || player.has_started());
    wait_until(12, "end", || player.has_ended());
    assert_eq!(player.loop_gen(), 0, "an ending is no loop");

    player.set_loop(true).expect("the loop can be turned on after the end");

    assert!(!player.has_ended(), "the media starts again");
    wait_until(12, "first frame after the loop was turned on", || player.has_started());
    let position = player.position_s().expect("a position");
    eprintln!("replayed from {position:.2} s");
    assert!(position < 2.0, "playback restarted from the beginning: {position}");
    wait_until(12, "loop wrap", || player.loop_gen() >= 1);
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_loop_turned_off_during_the_pass_lets_the_same_input_play_out() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());
    wait_until(12, "position past 2 s", || {
        player.position_s().is_some_and(|p| p >= 2.0)
    });

    player.set_loop(false).expect("the loop can be turned off live");
    // The repeat count of the input that plays was set: no new media, so its picture stays announced.
    assert!(player.has_started(), "the input that plays was not replaced");
    let position = player.position_s().expect("a position");
    eprintln!("after the loop change at {position:.2} s");
    assert!(
        position >= 1.5,
        "the video went on from where it was, not from 0: {position}"
    );
    wait_until(12, "end without the loop", || player.has_ended());
    assert_eq!(player.loop_gen(), 0, "the pass ended instead of wrapping");
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn without_the_core_functions_a_loop_turned_off_during_the_pass_opens_a_new_media_at_the_position() {
    let player = open_with(true, false);
    wait_until(12, "first frame", || player.has_started());
    wait_until(12, "position past 2 s", || {
        player.position_s().is_some_and(|p| p >= 2.0)
    });

    player.set_loop(false).expect("the loop can be turned off live");
    wait_until(12, "first frame after the change", || player.has_started());
    let position = player.position_s().expect("a position");
    eprintln!("after the loop change at {position:.2} s");

    assert!(
        position >= 1.5,
        "the video went on from where it was, not from 0: {position}"
    );
    wait_until(12, "end without the loop", || player.has_ended());
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_loop_turned_on_during_the_pass_wraps_the_same_input_at_its_end() {
    let player = open(false);
    wait_until(12, "position past 1 s", || {
        player.position_s().is_some_and(|p| p >= 1.0)
    });

    player.set_loop(true).expect("the loop can be turned on while playing");

    // No clock thread waits on this player, so nothing could play a new media: the input wraps by its own repeat.
    let mut announced = true;
    wait_until(12, "the wrap at the end of the pass", || {
        announced &= player.has_started();
        player.loop_gen() >= 1
    });
    eprintln!("wrapped, loop_gen {}", player.loop_gen());
    assert!(announced, "the input that plays was never replaced");
    assert!(!player.has_ended(), "a looping video does not end");
    assert!(
        player.position_s().is_some_and(|p| p < 2.0),
        "it plays again from its start"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn without_the_core_functions_a_loop_turned_on_during_the_pass_lets_it_play_out_and_then_loops_from_the_start() {
    let player = open_with(false, false);
    wait_until(12, "position past 1 s", || {
        player.position_s().is_some_and(|p| p >= 1.0)
    });
    let before = player.position_s().expect("a position");

    player.set_loop(true).expect("the loop can be turned on while playing");

    // The pass plays on: no new media, so the first frame stays shown and the position keeps going.
    assert!(player.has_started(), "the pass that plays was not replaced");
    std::thread::sleep(Duration::from_millis(400));
    let later = player.position_s().expect("a position");
    assert!(
        later > before + 0.2,
        "the pass went on from {before:.2} s: {later:.2} s"
    );
    // The renderer's clock thread waits on the player; when the pass ends, that wait plays the video from the start
    // with the repeat, which then wraps.
    let mut restarted_from = None;
    wait_until(20, "the loop after the pass", || {
        player.wait_event(Duration::from_millis(50));
        if restarted_from.is_none() && !player.has_ended() && player.position_s().is_some_and(|p| p < 1.0) {
            restarted_from = player.position_s();
        }
        player.loop_gen() >= 1
    });
    eprintln!("played again from {restarted_from:?} s, loop_gen {}", player.loop_gen());
    assert!(
        restarted_from.is_some(),
        "the video played again from its start after the pass"
    );
    assert!(!player.has_ended(), "a looping video does not end");
}

/// libVLC repeats an input at most 65535 times, and then the input ends although Loop Mode is on (review of plan 06-46): a
/// GIF of one second stood still after 18 hours. The legacy app plays the media again at every `EndReached`.
#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_looping_video_that_used_up_its_repeats_plays_again_from_its_start() {
    let player = open(true);
    wait_until(12, "position past 1 s", || {
        player.position_s().is_some_and(|p| p >= 1.0)
    });
    assert!(player.use_up_the_repeats(), "the input took the count");

    // The renderer's clock thread waits on the player.
    let mut ended = false;
    wait_until(20, "the video from its start after its last repeat", || {
        player.wait_event(Duration::from_millis(50));
        ended |= player.has_ended() || !player.has_started();
        ended && player.position_s().is_some_and(|p| p < 2.0)
    });
    assert!(!player.has_ended(), "a looping video does not end");
    let wraps = player.loop_gen();
    wait_until(12, "a wrap of the new input", || {
        player.wait_event(Duration::from_millis(50));
        player.loop_gen() > wraps
    });
    eprintln!("played again from its start, loop_gen {}", player.loop_gen());
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_heavy_pause_stops_the_player_and_the_resume_goes_on_from_its_position() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());
    wait_until(12, "position past 1.5 s", || {
        player.position_s().is_some_and(|p| p >= 1.5)
    });

    player.set_paused(true, false).expect("Light pause");
    player.set_paused(true, true).expect("Heavy pause");
    assert!(player.is_paused());
    assert!(!player.has_started(), "the decoder and the video output are released");
    std::thread::sleep(Duration::from_millis(500));

    player.set_paused(false, true).expect("resume");
    assert!(!player.is_paused());
    wait_until(12, "first frame after the resume", || player.has_started());
    let position = player.position_s().expect("a position");
    eprintln!("resumed at {position:.2} s");
    assert!(
        (1.2..3.5).contains(&position),
        "playback went on near 1.5 s: {position}"
    );
}

/// No time libVLC reports of a short GIF is past the position it was paused at, and no jump back is long enough for a wrap,
/// so the frame the surface holds stayed after a Heavy resume (review of plan 06-46).
#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc"]
fn a_heavy_resume_of_a_short_gif_announces_its_picture() {
    let player = open_file(&short_gif(), true, true);
    wait_until(12, "position", || player.position_s().is_some_and(|p| p > 0.2));
    for round in 1..=5 {
        let held = player.position_s().expect("a position");
        player.set_paused(true, true).expect("Heavy pause");
        let resumed = Instant::now();
        player.set_paused(false, true).expect("resume");
        wait_until(2, "first picture after the resume", || player.has_started());
        eprintln!(
            "round {round}: held at {held:.3} s, its picture {} ms after the resume, loop_gen {}",
            resumed.elapsed().as_millis(),
            player.loop_gen()
        );
        wait_until(5, "position", || player.position_s().is_some_and(|p| p > 0.2));
    }
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_heavy_resume_after_a_loop_change_during_the_pass_keeps_the_new_loop() {
    let player = open(true);
    wait_until(12, "position past 1 s", || {
        player.position_s().is_some_and(|p| p >= 1.0)
    });
    player
        .set_loop(false)
        .expect("the loop turned off on the playing input");
    assert!(player.has_started(), "the input that plays was not replaced");

    // The Heavy pause stops the input; the resume opens a new one, whose media must not repeat any more.
    player.set_paused(true, false).expect("Light pause");
    player.set_paused(true, true).expect("Heavy pause");
    player.set_paused(false, true).expect("resume");
    let wraps = player.loop_gen();

    wait_until(12, "the end without the loop after the resume", || player.has_ended());
    assert_eq!(player.loop_gen(), wraps, "the resumed video ended instead of wrapping");
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_light_pause_holds_the_position_and_the_stretch_modes_do_not_disturb_playback() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());

    player.set_paused(true, false).expect("Light pause");
    std::thread::sleep(Duration::from_millis(400));
    let held = player.position_s().expect("a position");
    std::thread::sleep(Duration::from_millis(600));
    let still = player.position_s().expect("a position");
    assert!((still - held).abs() < 0.1, "paused at {held}, now {still}");
    player.set_paused(false, false).expect("resume");

    for stretch in [Stretch::Fill, Stretch::UniformToFill, Stretch::Uniform, Stretch::None] {
        player.set_stretch(stretch).expect("a stretch mode is accepted");
    }
    player.set_size((1280, 720));
    wait_until(5, "playback going on", || {
        player.position_s().is_some_and(|p| p > still + 0.2)
    });
    let (period, is_final) = player.frame_period();
    eprintln!("frame period {period:.4} s, final {is_final}");
    assert!(is_final, "the container's frame rate is read once playing");
}

/// The thread that owns the surface gives a new size, and the clock thread waits for events and reads the position, while
/// a command is at work. libVLC can need the first of the two threads before that command ends, and it joins the other at
/// the renderer's end, so neither call may wait for the command (review of plan 06-44, a deadlock on macOS).
#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_new_size_and_the_clock_never_wait_for_a_command_and_the_size_follows_it() {
    let player = Arc::new(open(false));
    wait_until(12, "position", || player.position_s().is_some());
    // The events of the start are handled: what wakes below is the end of the command.
    while player.wait_event(Duration::from_millis(300)) {}
    // Due for the clock thread's next wait, as after every change of the role.
    player.set_audio(true).expect("the master plays sound");

    let other = Arc::clone(&player);
    let (done, finished) = mpsc::channel();
    let read = player.while_a_command_works(|| {
        thread::spawn(move || {
            other.set_size((1280, 720));
            other.wait_event(Duration::from_millis(10));
            let _ = done.send((other.position_s(), other.has_taken_the_size()));
        });
        finished.recv_timeout(Duration::from_secs(5))
    });

    let (position, taken) = read.expect("a call of the surface's or the clock's thread waited for the command");
    assert_eq!(position, None, "no position is read under a command");
    assert!(!taken, "libVLC is given nothing under a command");

    let asked = Instant::now();
    assert!(
        player.wait_event(Duration::from_secs(5)),
        "the end of the command wakes the clock thread"
    );
    eprintln!("woken {} ms after the command", asked.elapsed().as_millis());
    assert!(player.has_taken_the_size(), "the clock thread gave libVLC the size");
    assert!(player.position_s().is_some(), "the position is read again");

    // Without a command at work the size is taken at once, as before.
    player.set_size((1920, 1080));
    assert!(player.has_taken_the_size());

    // After the end of a pass every wait looks whether the video has to play again.
    wait_until(12, "end", || player.has_ended());
    let other = Arc::clone(&player);
    let (done, finished) = mpsc::channel();
    let waited = player.while_a_command_works(|| {
        thread::spawn(move || {
            other.wait_event(Duration::from_millis(10));
            let _ = done.send(());
        });
        finished.recv_timeout(Duration::from_secs(5))
    });
    waited.expect("the wait after the end of a pass waited for the command");
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_new_source_plays_in_the_running_player() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());
    wait_until(12, "position past 1.5 s", || {
        player.position_s().is_some_and(|p| p >= 1.5)
    });

    player
        .load_source(&tone_video(), &PlaybackSettings::default())
        .expect("the same file loads again");

    wait_until(12, "first frame of the new source", || player.has_started());
    let position = player.position_s().expect("a position");
    assert!(position < 1.5, "the new source starts from the beginning: {position}");
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn the_audio_track_follows_the_role_and_the_page_mute() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());
    // Without a master role the player is silent: the clock thread's wait switches the track off once libVLC announced it.
    wait_until(5, "the audio track off", || {
        player.wait_event(Duration::from_millis(50));
        player.audio_track() == -1
    });

    player.set_audio(true).expect("the master plays sound");
    assert!(player.audio_track() >= 0, "the master has an audio track");

    player.set_page_mute(true).expect("the page mute");
    assert_eq!(player.audio_track(), -1, "a muted page opens no audio stream");
    player.set_page_mute(false).expect("the page unmute");
    assert!(player.audio_track() >= 0, "unmuted again");

    player.set_audio(false).expect("a follower again");
    assert_eq!(player.audio_track(), -1);
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn the_property_sets_picture_and_speed_survive_a_rebuilt_media_and_a_new_source() {
    // Without the core functions a loop change builds the media again.
    let player = open_with(true, false);
    wait_until(12, "first frame", || player.has_started());
    player.set_adjust(Adjust::Brightness, 1.5).expect("the brightness");
    player.set_adjust(Adjust::Hue, -90.0).expect("the hue");
    player.set_set_speed(2.0).expect("the speed");
    assert!((player.adjust(Adjust::Brightness) - 1.5).abs() < 1e-3);
    assert!((player.speed() - 2.0).abs() < 1e-3, "speed {}", player.speed());

    // A loop change builds the media again.
    player.set_loop(false).expect("the loop change");
    wait_until(12, "first frame after the loop change", || player.has_started());
    eprintln!(
        "after the rebuild: brightness {} hue {} speed {}",
        player.adjust(Adjust::Brightness),
        player.adjust(Adjust::Hue),
        player.speed()
    );
    assert!(
        (player.adjust(Adjust::Brightness) - 1.5).abs() < 1e-3,
        "brightness kept"
    );
    assert!((player.adjust(Adjust::Hue) + 90.0).abs() < 1e-3, "hue kept");
    assert!((player.speed() - 2.0).abs() < 1e-3, "speed kept: {}", player.speed());

    // A Heavy pause and its resume keep them too.
    player.set_paused(true, true).expect("heavy pause");
    player.set_set_speed(1.5).expect("a speed while released");
    player.set_paused(false, true).expect("heavy resume");
    wait_until(12, "first frame after the resume", || player.has_started());
    assert!(
        (player.adjust(Adjust::Brightness) - 1.5).abs() < 1e-3,
        "brightness kept"
    );
    assert!(
        (player.speed() - 1.5).abs() < 1e-3,
        "the speed set while released: {}",
        player.speed()
    );

    // A new source plays on with the same values.
    player
        .load_source(&tone_video(), &PlaybackSettings::default())
        .expect("a new source");
    wait_until(12, "first frame of the new source", || player.has_started());
    assert!(
        (player.adjust(Adjust::Brightness) - 1.5).abs() < 1e-3,
        "brightness kept"
    );
    assert!((player.speed() - 1.5).abs() < 1e-3, "speed kept: {}", player.speed());
}

#[test]
#[ignore = "needs cargo xtask fetch-engines --engine libvlc and the tone-video fixture"]
fn a_second_set_replaces_the_adjust_values_and_the_speed_of_the_first() {
    let player = open(true);
    wait_until(12, "first frame", || player.has_started());
    let first = sucrose_core::properties::parse_properties(
        r#"{"PropertyList":{"saturation":{"type":"slider","text":"S","min":-100,"max":100,"step":1,"value":-100},"speed":{"type":"slider","text":"P","min":0.25,"max":5,"step":0.25,"value":2}}}"#,
    )
    .expect("a property file");
    let applier = VlcApplier;
    // Saturation -100 maps to 0.0; the speed control's value is the rate itself.
    let applied = applier.apply_set(&player, &first);
    assert!(applied.failed.is_empty(), "{applied:?}");
    eprintln!(
        "first set: saturation {} speed {}",
        player.adjust(Adjust::Saturation),
        player.speed()
    );
    assert!(
        player.adjust(Adjust::Saturation).abs() < 1e-3,
        "the first set's saturation"
    );
    assert!(
        (player.speed() - 2.0).abs() < 1e-3,
        "the first set's speed {}",
        player.speed()
    );

    let replaced = applier.replace_set(&player, builtin_set());

    eprintln!(
        "after the second set: saturation {} speed {} ({replaced:?})",
        player.adjust(Adjust::Saturation),
        player.speed()
    );
    assert!(replaced.failed.is_empty(), "{replaced:?}");
    assert!(
        (player.adjust(Adjust::Saturation) - 1.0).abs() < 1e-3,
        "saturation is neutral again: {}",
        player.adjust(Adjust::Saturation)
    );
    assert!(
        (player.speed() - 1.0).abs() < 1e-3,
        "the speed is 1.0 again: {}",
        player.speed()
    );
}
