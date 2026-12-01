//! Proves the generated mpv options and the player controls against the real libmpv that `cargo xtask fetch-engines`
//! placed under `target/engines` (ignored by default). No test opens a window: nothing is embedded and every playback
//! test uses `vo=null` and `ao=null`.
#![cfg(windows)]
// The option check talks to a raw libmpv handle before any player exists.
#![allow(unsafe_code)]

use std::{
    ffi::CString,
    path::{Path, PathBuf},
    sync::{Arc, mpsc::Receiver},
    thread::sleep,
    time::{Duration, Instant},
};

use sucrose_core::{properties::parse_properties, settings::Stretch};
use sucrose_engine_mpv::{
    config::{embedding_options, generated_options},
    loader::{self, Mpv},
    player::{OpenOptions, Player, PlayerEvent},
    properties::{PropertyApplier, builtin_set},
};
use sucrose_ipc::protocol::PlaybackSettings;

/// `<target>/engines/<arch>/libmpv-2.dll`, where `fetch-engines` leaves the verified DLL.
fn fetched_dll() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
        || {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            root.ancestors()
                .nth(2)
                .expect("crate sits two folders below the workspace root")
                .join("target")
        },
        PathBuf::from,
    );
    let arch = match std::env::consts::ARCH {
        "x86" => "i686",
        other => other,
    };
    target.join("engines").join(arch).join("libmpv-2.dll")
}

fn load_mpv() -> Arc<Mpv> {
    let path = fetched_dll();
    Arc::new(loader::load(&path).unwrap_or_else(|error| panic!("{error} ({})", error.hint())))
}

fn shader_cache() -> PathBuf {
    std::env::temp_dir().join("sucrose-options-test-shaders")
}

/// Sets `options` on a fresh, never initialized handle and returns the first refusal as `name=value: message`.
fn first_refusal(mpv: &Mpv, options: &[(&str, String)]) -> Option<String> {
    // SAFETY: mpv_create has no preconditions; NULL is checked right below.
    let handle = unsafe { mpv.api.mpv_create() };
    assert!(!handle.is_null(), "mpv_create failed");
    let mut refusal = None;
    for (name, value) in options {
        let c_name = CString::new(*name).expect("option names have no NUL");
        let c_value = CString::new(value.as_str()).expect("option values have no NUL");
        // SAFETY: the handle is valid and not initialized; both strings are NUL-terminated and outlive the call.
        let status = unsafe { mpv.api.mpv_set_option_string(handle, c_name.as_ptr(), c_value.as_ptr()) };
        if status < 0 {
            // SAFETY: mpv_error_string accepts any code and returns a static NUL-terminated string.
            let message = unsafe { std::ffi::CStr::from_ptr(mpv.api.mpv_error_string(status)) };
            refusal = Some(format!("{name}={value}: {}", message.to_string_lossy()));
            break;
        }
    }
    // SAFETY: the handle is valid and never used again.
    unsafe { mpv.api.mpv_terminate_destroy(handle) };
    refusal
}

/// A player on a generated test stream without a window: `vo=null`, `ao=null`, the options of `settings`.
fn start(settings: PlaybackSettings, seconds: u32) -> Player {
    start_with_user_config(settings, seconds, None)
}

/// Like [start], with `user_config` as the user's mpv config (or none).
fn start_with_user_config(settings: PlaybackSettings, seconds: u32, user_config: Option<&Path>) -> Player {
    let mut embedding: Vec<_> = embedding_options()
        .into_iter()
        .filter(|(name, _)| !matches!(*name, "vo" | "gpu-context"))
        .collect();
    embedding.push(("vo", "null".to_owned()));
    embedding.push(("ao", "null".to_owned()));
    let generated = generated_options(&settings, &shader_cache());
    let options = OpenOptions {
        embedding: &embedding,
        generated: &generated,
        user_config,
    };
    let source = format!("av://lavfi:testsrc=duration={seconds}:size=320x240:rate=30");
    Player::open_source_for_tests(load_mpv(), None, &source, &options)
        .unwrap_or_else(|error| panic!("the test stream cannot be played: {error}"))
}

fn time_pos(player: &Player) -> Option<f64> {
    player.get_property_string("time-pos")?.parse().ok()
}

/// Polls `check` every 20 ms until it returns true or `limit` passes.
fn wait_until(limit: Duration, mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        if check() {
            return true;
        }
        sleep(Duration::from_millis(20));
    }
    false
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn every_generated_option_is_accepted_by_the_pinned_libmpv() {
    let mpv = load_mpv();

    // The check must be able to fail: an option that does not exist is refused.
    assert!(
        first_refusal(&mpv, &[("sucrose-no-such-option", "yes".to_owned())]).is_some(),
        "libmpv accepted an option that does not exist, so this test proves nothing"
    );

    for stretch in Stretch::ALL {
        for hardware_decoding in [true, false] {
            for looping in [true, false] {
                for volume in [0, 100] {
                    let settings = PlaybackSettings {
                        volume,
                        looping,
                        stretch: *stretch,
                        hardware_decoding,
                        ..PlaybackSettings::default()
                    };
                    let mut options = generated_options(&settings, &shader_cache());
                    options.extend(embedding_options());
                    let options: Vec<(&str, String)> = options;
                    if let Some(refusal) = first_refusal(&mpv, &options) {
                        panic!("libmpv refused {refusal} for {settings:?}");
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn loop_file_inf_restarts_the_stream_at_its_end() {
    let player = start(PlaybackSettings::default(), 2);

    let reached_the_end = wait_until(Duration::from_secs(20), || {
        time_pos(&player).is_some_and(|pos| pos > 1.5)
    });
    assert!(reached_the_end, "the stream never got past 1.5 s");
    let looped = wait_until(Duration::from_secs(20), || {
        time_pos(&player).is_some_and(|pos| pos < 0.5)
    });
    assert!(looped, "the stream did not restart after its end");
    // The wrap must be counted: the master publishes this number as ClockTick::loop_gen (WR-10).
    assert!(
        wait_until(Duration::from_secs(5), || player.loop_gen() >= 1),
        "the loop wrap was not counted: loop_gen is {}",
        player.loop_gen()
    );
}

/// Whether the player has no file loaded: with `keep-open=no` a file that played to its end is unloaded (or a Heavy pause
/// stopped it) and the surface shows black.
fn idle(player: &Player) -> bool {
    player.get_property_string("idle-active").as_deref() == Some("yes")
}

/// Waits up to `limit` for a [`PlayerEvent::Started`] on `events`.
fn started_within(events: &Receiver<PlayerEvent>, limit: Duration) -> bool {
    wait_until(limit, || {
        while let Ok(event) = events.try_recv() {
            if event == PlayerEvent::Started {
                return true;
            }
        }
        false
    })
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn loop_turned_on_after_the_end_plays_the_stream_again() {
    // 04-71 V5: Loop Mode off, the video ends (unloaded, black), Loop Mode on again must play it and keep looping, as the
    // legacy SetLoop did by loading the source again when nothing was left to play.
    let off = PlaybackSettings {
        looping: false,
        ..PlaybackSettings::default()
    };
    let player = start(off, 1);
    let events = player.take_events().expect("the events are taken once");
    assert!(
        wait_until(Duration::from_secs(20), || player.has_started()),
        "the test stream never started"
    );
    assert!(
        wait_until(Duration::from_secs(20), || idle(&player)),
        "the stream did not end with the loop off"
    );
    assert_eq!(time_pos(&player), None, "an ended stream still has a position");
    while events.try_recv().is_ok() {}

    player.set_looping(true).expect("turn the loop on");

    assert!(
        started_within(&events, Duration::from_secs(10)),
        "the ended stream did not start again when the loop was turned on"
    );
    assert!(player.has_started());
    // The 1 s stream now wraps instead of ending again.
    assert!(
        wait_until(Duration::from_secs(20), || player.loop_gen() >= 1),
        "the stream played again but did not loop: loop_gen is {}",
        player.loop_gen()
    );
    assert!(!idle(&player), "the stream ended again although the loop is on");
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn loop_turned_on_while_the_stream_plays_does_not_restart_it() {
    let off = PlaybackSettings {
        looping: false,
        ..PlaybackSettings::default()
    };
    let player = start(off, 120);
    let events = player.take_events().expect("the events are taken once");
    assert!(
        wait_until(Duration::from_secs(20), || time_pos(&player)
            .is_some_and(|pos| pos > 1.0)),
        "the stream never got past 1 s"
    );
    while events.try_recv().is_ok() {}
    let before = time_pos(&player).expect("time-pos while playing");

    player.set_looping(true).expect("turn the loop on");

    assert!(
        !started_within(&events, Duration::from_secs(1)),
        "turning the loop on reloaded a stream that was still playing"
    );
    let after = time_pos(&player).expect("time-pos while playing");
    assert!(
        after > before,
        "the position went from {before} to {after}: the stream restarted"
    );
    assert_eq!(player.get_property_string("loop-file").as_deref(), Some("inf"));
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn loop_turned_on_after_a_heavy_release_leaves_the_file_to_the_resume() {
    // A Heavy pause stops the file on purpose (D-044): only the resume may load it again, never a loop change.
    let player = start(PlaybackSettings::default(), 120);
    let events = player.take_events().expect("the events are taken once");
    assert!(
        wait_until(Duration::from_secs(20), || player.has_started()),
        "the test stream never started"
    );
    player.set_paused(true).expect("pause");
    let position = player.release().expect("release the file");
    assert!(
        wait_until(Duration::from_secs(10), || idle(&player)),
        "the released file is still loaded"
    );
    while events.try_recv().is_ok() {}

    player.set_looping(true).expect("turn the loop on");

    assert!(
        !started_within(&events, Duration::from_secs(1)),
        "a loop change loaded the file during a Heavy pause"
    );
    assert!(idle(&player), "a loop change loaded the file during a Heavy pause");
    player.restore(position).expect("the Heavy resume");
    assert!(
        started_within(&events, Duration::from_secs(10)),
        "the Heavy resume did not start the file again"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_file_that_cannot_be_opened_is_reported_as_a_failed_start() {
    let mut embedding: Vec<_> = embedding_options()
        .into_iter()
        .filter(|(name, _)| !matches!(*name, "vo" | "gpu-context"))
        .collect();
    embedding.push(("vo", "null".to_owned()));
    embedding.push(("ao", "null".to_owned()));
    let generated = generated_options(&PlaybackSettings::default(), &shader_cache());
    let options = OpenOptions {
        embedding: &embedding,
        generated: &generated,
        user_config: None,
    };
    let missing = std::env::temp_dir().join(format!("sucrose-no-such-video-{}.mp4", std::process::id()));
    assert!(!missing.exists(), "the scratch path must not exist");

    let player = Player::open_source_for_tests(load_mpv(), None, &missing.display().to_string(), &options)
        .expect("loadfile is asynchronous, so opening the player succeeds");

    assert!(
        wait_until(Duration::from_secs(20), || player.start_failure().is_some()),
        "mpv never reported that the file cannot be played"
    );
    assert!(!player.has_started());
}

/// A 1x1 GIF: the smallest file mpv plays as an image, so the test needs no video fixture.
const TINY_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff,
    0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02,
    0x01, 0x44, 0x00, 0x3b,
];

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn load_source_reports_started_for_the_new_file() {
    let player = start(PlaybackSettings::default(), 120);
    let events = player.take_events().expect("the events are taken once");
    assert!(
        wait_until(Duration::from_secs(20), || player.has_started()),
        "the test stream never started"
    );
    // The first start belongs to the stream that is replaced below.
    while events.try_recv().is_ok() {}
    let gif = std::env::temp_dir().join(format!("sucrose-load-source-{}.gif", std::process::id()));
    std::fs::write(&gif, TINY_GIF).expect("the scratch image is written");

    player
        .load_source(&gif, &PlaybackSettings::default())
        .expect("the scratch image is accepted");

    let started = wait_until(Duration::from_secs(10), || {
        while let Ok(event) = events.try_recv() {
            if event == PlayerEvent::Started {
                return true;
            }
        }
        false
    });
    let playing = player.get_property_string("path");
    let _ = std::fs::remove_file(&gif);
    assert!(started, "the new file never reported its first frame");
    assert!(player.has_started());
    assert!(
        playing.is_some_and(|path| path.contains("sucrose-load-source-")),
        "Started came from the old stream, not from the new file"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn pause_stops_the_clock_and_resume_restarts_it() {
    let player = start(PlaybackSettings::default(), 120);
    assert!(
        wait_until(Duration::from_secs(20), || time_pos(&player)
            .is_some_and(|pos| pos > 0.3)),
        "the stream never started"
    );

    player.set_paused(true).expect("pause");
    assert_eq!(player.get_property_string("pause").as_deref(), Some("yes"));
    sleep(Duration::from_millis(200));
    let paused_at = time_pos(&player).expect("time-pos while paused");
    sleep(Duration::from_millis(500));
    let still = time_pos(&player).expect("time-pos while paused");
    assert!(
        (still - paused_at).abs() < 1e-6,
        "time-pos moved from {paused_at} to {still} while paused"
    );

    player.set_paused(false).expect("resume");
    assert_eq!(player.get_property_string("pause").as_deref(), Some("no"));
    assert!(
        wait_until(Duration::from_secs(10), || time_pos(&player)
            .is_some_and(|pos| pos > still + 0.2)),
        "time-pos did not advance after resuming"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn set_volume_changes_the_volume_property() {
    let player = start(PlaybackSettings::default(), 120);

    player.set_volume(40).expect("set the volume");

    let volume: f64 = player
        .get_property_string("volume")
        .expect("the volume property")
        .parse()
        .expect("a number");
    assert!((volume - 40.0).abs() < 1e-6, "volume is {volume}");
}

/// Writes a user config named after `name`, so that tests running in parallel never share a file.
fn write_user_config(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sucrose-{name}-{}.config", std::process::id()));
    std::fs::write(&path, text).expect("write the user config");
    path
}

fn number_property(player: &Player, name: &str) -> f64 {
    player
        .get_property_string(name)
        .unwrap_or_else(|| panic!("{name} is unavailable"))
        .parse()
        .expect("a number")
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_user_config_cannot_turn_the_hardening_off() {
    let config = write_user_config(
        "hardening",
        "load-scripts=yes\nytdl=yes\ninput-default-bindings=yes\nvolume=50\n",
    );
    let player = start_with_user_config(PlaybackSettings::default(), 120, Some(&config));

    // volume=50 proves the user config was read; without that the "no" checks below would prove nothing.
    let volume = number_property(&player, "volume");
    assert!(
        (volume - 50.0).abs() < 1e-6,
        "the user config was not read: volume is {volume}"
    );
    for name in ["load-scripts", "ytdl", "input-default-bindings"] {
        assert_eq!(
            player.get_property_string(name).as_deref(),
            Some("no"),
            "the user config turned {name} on"
        );
    }
    drop(player);
    let _ = std::fs::remove_file(&config);
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_user_config_cannot_enable_scripts_sockets_or_files() {
    let scratch = std::env::temp_dir();
    let log_file = scratch.join(format!("sucrose-hardening-{}.log", std::process::id()));
    let config = write_user_config(
        "hardening-files",
        &format!(
            "volume=50\nscripts={}\ninput-ipc-server=sucrose-hardening-{}\ninput-conf={}\nlog-file={}\nuse-filedir-conf=yes\nsave-position-on-quit=yes\n",
            scratch.join("no-such-script.lua").display(),
            std::process::id(),
            scratch.join("no-such-input.conf").display(),
            log_file.display(),
        ),
    );
    let player = start_with_user_config(PlaybackSettings::default(), 120, Some(&config));

    let volume = number_property(&player, "volume");
    assert!(
        (volume - 50.0).abs() < 1e-6,
        "the user config was not read: volume is {volume}"
    );
    // An unset string option reads back as nothing or as an empty text; a list as an empty list.
    for name in ["scripts", "input-ipc-server", "input-conf", "log-file"] {
        let value = player.get_property_string(name).unwrap_or_default();
        assert!(
            value.is_empty() || value == "[]",
            "the user config set {name} to {value:?}"
        );
    }
    for name in ["use-filedir-conf", "save-position-on-quit"] {
        assert_eq!(
            player.get_property_string(name).as_deref(),
            Some("no"),
            "the user config turned {name} on"
        );
    }
    drop(player);
    let _ = std::fs::remove_file(&config);
    let _ = std::fs::remove_file(&log_file);
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_user_config_volume_replaces_the_generated_one() {
    let config = write_user_config("volume", "volume=50\n");
    let settings = PlaybackSettings {
        volume: 80,
        ..PlaybackSettings::default()
    };
    let player = start_with_user_config(settings, 120, Some(&config));

    let volume = number_property(&player, "volume");
    assert!(
        (volume - 50.0).abs() < 1e-6,
        "volume is {volume}, the user config asked for 50"
    );
    drop(player);
    let _ = std::fs::remove_file(&config);
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_user_config_that_cannot_load_falls_back_to_the_generated_options() {
    let missing = std::env::temp_dir().join(format!("sucrose-no-such-config-{}.config", std::process::id()));
    assert!(!missing.exists(), "the scratch path must not exist");
    let settings = PlaybackSettings {
        volume: 37,
        ..PlaybackSettings::default()
    };
    let player = start_with_user_config(settings, 120, Some(&missing));

    // 37 is neither mpv's default nor the default settings, so it can only come from the generated options.
    let volume = number_property(&player, "volume");
    assert!(
        (volume - 37.0).abs() < 1e-6,
        "the generated volume was not applied: volume is {volume}"
    );
    assert_eq!(
        player.get_property_string("load-scripts").as_deref(),
        Some("no"),
        "the fallback path lost the hardening"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn the_playing_video_frame_rate_gives_a_30_fps_frame_period() {
    let player = start(PlaybackSettings::default(), 10);
    assert!(
        wait_until(Duration::from_secs(20), || time_pos(&player)
            .is_some_and(|pos| pos > 0.3)),
        "the stream never started"
    );

    // The same lookup as render.rs video_frame_period: container-fps first, then the estimate.
    let fps = ["container-fps", "estimated-vf-fps"]
        .into_iter()
        .find_map(|name| {
            player
                .get_property_string(name)
                .and_then(|value| value.trim().parse::<f64>().ok())
                .filter(|fps| fps.is_finite() && *fps > 0.0)
        })
        .expect("libmpv reports neither container-fps nor estimated-vf-fps");
    assert!((fps - 30.0).abs() < 0.5, "the test stream plays at {fps} fps, not 30");

    let period = sucrose_engine_mpv::sync::frame_period(Some(fps));
    assert!(
        (period - 1.0 / 30.0).abs() < 1e-3,
        "frame period is {period} s, expected 1/30 s"
    );
}

#[test]
#[ignore = "needs cargo xtask fetch-engines"]
fn a_second_set_replaces_the_values_of_the_first() {
    let player = start(PlaybackSettings::default(), 120);
    let first = parse_properties(
        r#"{"PropertyList": {
            "saturation": {"type": "slider", "text": "", "min": -100, "max": 100, "step": 1, "value": -100},
            "brightness": {"type": "slider", "text": "", "min": -100, "max": 100, "step": 1, "value": 30}
        }}"#,
    )
    .expect("the first set parses");
    let applier = PropertyApplier::new(100);

    let applied = applier.apply_set(&player, &first);
    assert_eq!(applied.written, 2, "{applied:?}");
    assert!((number_property(&player, "saturation") + 100.0).abs() < 1e-6);
    assert!((number_property(&player, "brightness") - 30.0).abs() < 1e-6);
    let replaced = applier.replace_set(&player, builtin_set());

    assert!(replaced.failed.is_empty(), "{replaced:?}");
    assert!(
        number_property(&player, "saturation").abs() < 1e-6,
        "saturation is back to 0"
    );
    assert!(
        number_property(&player, "brightness").abs() < 1e-6,
        "brightness is back to 0"
    );
}
