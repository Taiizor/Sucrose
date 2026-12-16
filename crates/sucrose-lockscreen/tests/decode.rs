//! The video of a lock screen medium decoded in a normal test process (no LogonUI): the tone fixture
//! `cargo xtask synth-library --media-fixtures` writes (5 s, 480 x 270, a counter on every frame, a 440 Hz tone) on the
//! software path, and an H.264 clip made by ffmpeg (scratch, never committed) on whichever path the machine offers. The tests
//! FAIL when a fixture is missing, so a skipped proof cannot pass as a green run. Windows only.
#![cfg(windows)]

use std::path::{Path, PathBuf};

use sucrose_core::lock_screen::Fit;
use sucrose_lockscreen::audio::PcmReader;
use sucrose_lockscreen::canvas::Canvas;
use sucrose_lockscreen::driver::{FramePoll, FrameSource};
use sucrose_lockscreen::video::{VideoPath, VideoSource};

const CANVAS: Canvas = Canvas {
    width: 320,
    height: 180,
};

/// The tone video: `SUCROSE_TEST_VIDEO`, else the fixture folder under `target/` the verify makes (cargo runs the tests in
/// the crate's folder, so the path starts at the workspace root).
fn tone() -> PathBuf {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_VIDEO") {
        return PathBuf::from(path);
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview-fixtures/Library/tone-video/tone.avi");
    assert!(
        path.is_file(),
        "the tone fixture is missing: run `cargo xtask synth-library --out target/preview-fixtures --count 2 --media-fixtures --force` or set SUCROSE_TEST_VIDEO"
    );
    path
}

/// The H.264 clip: `SUCROSE_TEST_H264`, else the scratch clip ffmpeg made under `target/lockscreen-media/`.
fn h264() -> PathBuf {
    if let Some(path) = std::env::var_os("SUCROSE_TEST_H264") {
        return PathBuf::from(path);
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lockscreen-media/h264.mp4");
    assert!(
        path.is_file(),
        "the H.264 clip is missing: make it with ffmpeg as the verify of 05-111 task 1 does, or set SUCROSE_TEST_H264"
    );
    path
}

/// A cheap fingerprint of a frame.
fn fingerprint(frame: &[u8]) -> u64 {
    frame.iter().enumerate().fold(0_u64, |sum, (at, byte)| {
        sum.wrapping_add((at as u64 % 251 + 1) * u64::from(*byte))
    })
}

#[test]
fn the_tone_video_decodes_in_software_and_loops() {
    let mut source =
        VideoSource::open(&tone(), CANVAS, Fit::Cover, 1920, VideoPath::Software).expect("the tone video opens");
    assert_eq!(source.path(), VideoPath::Software);
    assert!(source.hardware_failure().is_none(), "no hardware was asked for");

    // A clock of our own, 4 ms per step: the frames come out at their presentation times without waiting for them.
    let mut buffer = Vec::new();
    let mut prints = Vec::new();
    let mut loops = 0;
    let mut now = 0_u64;
    while (prints.len() < 160 || loops == 0) && now < 40_000 {
        match source.poll(now, &mut buffer) {
            FramePoll::Ready => {
                assert_eq!(buffer.len(), CANVAS.bytes(), "a frame of the canvas size");
                assert!(buffer.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255), "opaque");
                prints.push(fingerprint(&buffer));
            }
            FramePoll::Pending => {}
            FramePoll::Failed => panic!("the decoder failed after {} frames", prints.len()),
        }
        if source.take_looped() {
            loops += 1;
        }
        now += 4;
    }
    assert!(prints.len() >= 60, "at least 60 frames, got {}", prints.len());
    assert!(loops >= 1, "the 5 s video ended and started again");
    let changes = prints.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(
        changes * 2 >= prints.len(),
        "the counter blocks differ between frames: {changes} changes in {} frames",
        prints.len()
    );
}

#[test]
#[ignore = "needs the scratch clip target/lockscreen-media/h264.mp4 (made by ffmpeg); run by exact name"]
#[allow(clippy::print_stdout, reason = "the test names the decoder path it ran on")]
fn the_h264_clip_decodes_and_names_its_path() {
    let mut source =
        VideoSource::open(&h264(), CANVAS, Fit::Cover, 1920, VideoPath::Hardware).expect("the H.264 clip opens");
    if let Some(error) = source.hardware_failure() {
        println!("hardware path refused: {error}");
    }
    println!("decoder path: {}", source.path().name());
    let mut buffer = Vec::new();
    let mut frames = 0;
    let mut now = 0_u64;
    while frames < 30 && now < 20_000 {
        match source.poll(now, &mut buffer) {
            FramePoll::Ready => {
                assert_eq!(buffer.len(), CANVAS.bytes());
                frames += 1;
            }
            FramePoll::Pending => {}
            FramePoll::Failed => panic!("the decoder failed after {frames} frames"),
        }
        now += 4;
    }
    assert!(frames >= 30, "at least 30 frames, got {frames}");
}

#[test]
fn the_tone_video_audio_stream_reads_as_float_pcm() {
    // The decoded samples only: no sound device is opened.
    let mut reader = PcmReader::open(&tone()).expect("the tone video has an audio stream");
    let (channels, rate) = (reader.channels() as usize, reader.sample_rate() as usize);
    assert!((1..=2).contains(&channels), "mono or stereo, got {channels}");
    assert!(rate >= 8000, "a sample rate, got {rate}");
    let mut samples = Vec::new();
    let mut chunk = Vec::new();
    loop {
        let ended = reader.read(&mut chunk).expect("a chunk of samples");
        samples.extend_from_slice(&chunk);
        if ended || samples.len() > rate * channels * 10 {
            break;
        }
    }
    let seconds = (samples.len() / channels) as f64 / rate as f64;
    assert!((4.5..5.5).contains(&seconds), "5 s of sound, got {seconds}");
    let peak = samples.iter().fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    assert!(
        (0.02..0.2).contains(&peak),
        "the fixture's tone is a sine of gain 0.05, got {peak}"
    );
    // The first channel crosses zero upwards once per cycle: 440 Hz within 10 Hz.
    let first: Vec<f32> = samples.iter().step_by(channels).copied().collect();
    let cycles = first.windows(2).filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0).count();
    let hertz = cycles as f64 / seconds;
    assert!((430.0..450.0).contains(&hertz), "a 440 Hz tone, counted {hertz} Hz");
}
