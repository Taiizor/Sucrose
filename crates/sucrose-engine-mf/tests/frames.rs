//! The frame grab on a real video: the tone fixture `cargo xtask synth-library --media-fixtures` writes (5 s, 480 x 270, a counter
//! on every frame). The tests FAIL when the fixture is missing, so a skipped proof cannot pass as a green run. Windows only.
#![cfg(windows)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use sucrose_engine_mf::frames::{FrameError, FrameGrab, grab_frames};

/// The tone video: `SUCROSE_TEST_VIDEO`, else the fixture folder under `target/` the verify of 05-45 makes.
fn fixture() -> PathBuf {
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

#[test]
fn grab_frames_reads_three_seconds_at_ten_frames_per_second() {
    let frames =
        grab_frames(&fixture(), &FrameGrab::PREVIEW, &AtomicBool::new(false)).expect("frames of the tone video");

    assert!(
        (25..=30).contains(&frames.len()),
        "25 to 30 frames, got {}",
        frames.len()
    );
    for frame in &frames {
        assert_eq!(frame.width, 320, "320 px wide");
        assert_eq!(frame.height, 180, "the shape of 480 x 270");
        assert_eq!(frame.rgba.len(), 320 * 180 * 4);
        assert!(
            frame.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255),
            "opaque"
        );
    }
    assert!(
        frames[0].at_ms >= 1_000,
        "starts at 20 % of 5 s, not before: {} ms",
        frames[0].at_ms
    );
    assert!(
        frames.windows(2).all(|pair| pair[0].at_ms < pair[1].at_ms),
        "frames come in time order"
    );
    let last = frames.last().expect("a last frame");
    assert!(
        last.at_ms - frames[0].at_ms < 3_000,
        "covers under 3 s: {} to {}",
        frames[0].at_ms,
        last.at_ms
    );
    assert_ne!(frames[0].rgba, last.rgba, "the counter on the frames moves");
}

#[test]
fn grab_frames_stops_when_cancelled() {
    let result = grab_frames(&fixture(), &FrameGrab::PREVIEW, &AtomicBool::new(true));
    assert_eq!(result, Err(FrameError::Cancelled));
}

#[test]
fn grab_frames_of_a_text_file_is_an_error() {
    let folder = std::env::temp_dir().join(format!("sucrose-frames-text-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("a scratch folder");
    let text = folder.join("notes.mp4");
    fs::write(&text, b"this is not a video").expect("a text file");

    let result = grab_frames(&text, &FrameGrab::PREVIEW, &AtomicBool::new(false));
    let missing = grab_frames(
        &folder.join("missing.mp4"),
        &FrameGrab::PREVIEW,
        &AtomicBool::new(false),
    );
    let _ = fs::remove_dir_all(&folder);

    assert!(
        matches!(result, Err(FrameError::Open { .. } | FrameError::NoVideo)),
        "{result:?}"
    );
    assert!(matches!(missing, Err(FrameError::Open { .. })), "{missing:?}");
    let shown = result.expect_err("an error").to_string();
    assert!(!shown.contains("notes"), "the error names no path: {shown}");
}
