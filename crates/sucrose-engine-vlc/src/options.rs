//! The pure part of the libVLC engine: the options of the instance and of a media, the stretch mapping and the loop wrap
//! detection. Nothing here calls libVLC, so every rule is tested without the library.

use std::ffi::CString;

use sucrose_core::settings::Stretch;

/// How many times the media repeats when the wallpaper loops (the legacy `BuildMedia`): libVLC restarts the input itself,
/// which avoids the blank window a restart after `EndReached` leaves. 65535 is libVLC's maximum. A Loop Mode change during
/// a pass sets the same count (or 0) on the input that plays (`Player::set_loop`). After the last repeat the input ends,
/// and the clock thread plays the file again from its start (`Player::wait_event`).
pub const REPEAT: u32 = 65_535;

/// The options of the libVLC instance. The first five keep the user's own VLC configuration, Lua scripts, network
/// metadata lookups and the title overlay out of a wallpaper (T-04-157); the rest are the legacy VlcPlayer's (engines.md
/// section 9), with the screen saver left to the Windows rule. macOS leaves [`NOT_ON_MACOS`] out.
pub const INSTANCE_OPTIONS: [&str; 13] = [
    "--ignore-config",
    "--no-lua",
    "--no-metadata-network-access",
    "--no-sub-autodetect-file",
    "--no-video-title-show",
    "--no-osd",
    "--no-spu",
    "--no-stats",
    "--no-drop-late-frames",
    "--no-snapshot-preview",
    "--video-filter=adjust",
    "--no-disable-screensaver",
    "--quiet",
];

/// The option of [`INSTANCE_OPTIONS`] that does nothing in libVLC on macOS: there the screen saver is held off by VLC's
/// own interface (modules/gui/macosx), which libVLC never loads, so no module of libVLC reads the option.
pub const NOT_ON_MACOS: &str = "--no-disable-screensaver";

/// The options of the libVLC instance of this OS as C strings, followed by `extra` (crate tests add the dummy outputs
/// there).
#[must_use]
pub fn instance_args(extra: &[&str]) -> Vec<CString> {
    instance_args_for(cfg!(target_os = "macos"), extra)
}

/// [`instance_args`] of macOS (`macos`) or of any other OS.
#[must_use]
pub fn instance_args_for(macos: bool, extra: &[&str]) -> Vec<CString> {
    INSTANCE_OPTIONS
        .iter()
        .filter(|option| !(macos && **option == NOT_ON_MACOS))
        .chain(extra)
        .filter_map(|option| CString::new(*option).ok())
        .collect()
}

/// The options of one media (the legacy `BuildMedia`): the repeat count while the wallpaper loops, and whether it may
/// decode on the GPU. An animated GIF (`gif`, see [`is_gif`]) is read by the FFmpeg demuxer and decoded in software, as the
/// legacy player did: libVLC's own image demuxer ranks above it and shows the first frame only, as a still picture. A GIF
/// also gets [`GIF_FRAMES_COPIED`], except on Windows, which plays it with the legacy player's options alone.
#[must_use]
pub fn media_options(looping: bool, hardware_decoding: bool, gif: bool) -> Vec<String> {
    media_options_for(cfg!(windows), looping, hardware_decoding, gif)
}

/// The option that makes libVLC copy each decoded frame. Without it FFmpeg's GIF decoder draws every frame into the
/// picture libVLC already queued for the frames before, so the newest decoded frame is shown instead of the due one: of a
/// GIF of ten green and ten red frames of 100 ms the green ones were on screen for at most 0.25 s of their second, with
/// the copy for all of it (measured 2026-12-25 on Windows, libVLC 3.0.24 with its memory output).
pub const GIF_FRAMES_COPIED: &str = ":no-avcodec-dr";

/// [`media_options`] of Windows (`windows`) or of any other OS.
#[must_use]
pub fn media_options_for(windows: bool, looping: bool, hardware_decoding: bool, gif: bool) -> Vec<String> {
    let mut options = Vec::new();
    if gif {
        options.push(":demux=avformat".to_owned());
        if !windows {
            options.push(GIF_FRAMES_COPIED.to_owned());
        }
    }
    if looping {
        options.push(format!(":input-repeat={REPEAT}"));
    }
    options.push(if hardware_decoding && !gif {
        ":avcodec-hw=any".to_owned()
    } else {
        ":avcodec-hw=none".to_owned()
    });
    options
}

/// Whether `head`, the first bytes of a file, are those of a GIF. An animated PNG keeps libVLC's own demuxer: FFmpeg's
/// opens it too, but libVLC 3.0.24 has no decoder for what comes out (its codec is `undf`), so the picture that stays would
/// become no picture at all.
#[must_use]
pub fn is_gif(head: &[u8]) -> bool {
    head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a")
}

/// The media option that makes a new input start at `position_ms` (libVLC's `:start-time`, in seconds): the input opens
/// there, so its first picture is the one at that position and no seek follows. Only for a media without
/// [`media_options`]'s repeat: libVLC sends every repeat back to the start time, not to the start of the file.
#[must_use]
pub fn start_option(position_ms: i64) -> String {
    format!(":start-time={}.{:03}", position_ms / 1000, position_ms % 1000)
}

/// What the stretch mode sets on the player (DESK-05, engines.md section 3): the aspect ratio, the crop geometry and the
/// scale. A `None` ratio or crop resets that setting to libVLC's default, a scale of 0 is libVLC's fit-to-window.
#[derive(Debug, Clone, PartialEq)]
pub struct StretchArgs {
    /// `libvlc_video_set_aspect_ratio`: the surface's `width:height` for Fill.
    pub aspect: Option<String>,
    /// `libvlc_video_set_crop_geometry`: the surface's `width:height` for UniformToFill.
    pub crop: Option<String>,
    /// `libvlc_video_set_scale`: 1 for None (the picture's own size), 0 otherwise.
    pub scale: f32,
}

/// The player settings of `stretch` on a surface of `size` (width, height) pixels. A surface without an area gets no
/// ratio, as the legacy `Aspect.GetRatio` returns null for it.
#[must_use]
pub fn stretch_args(stretch: Stretch, size: (u32, u32)) -> StretchArgs {
    let ratio = (size.0 > 0 && size.1 > 0).then(|| format!("{}:{}", size.0, size.1));
    match stretch {
        Stretch::Fill => StretchArgs {
            aspect: ratio,
            crop: None,
            scale: 0.0,
        },
        Stretch::UniformToFill => StretchArgs {
            aspect: None,
            crop: ratio,
            scale: 0.0,
        },
        Stretch::Uniform => StretchArgs {
            aspect: None,
            crop: None,
            scale: 0.0,
        },
        Stretch::None => StretchArgs {
            aspect: None,
            crop: None,
            scale: 1.0,
        },
    }
}

/// Whether the position went from `previous_ms` to `now_ms` by wrapping to the start of a file `length_ms` long: it jumped
/// back by more than half the length. A forward move, a short seek back and a file of unknown length never wrap.
#[must_use]
pub fn wrapped(previous_ms: i64, now_ms: i64, length_ms: i64) -> bool {
    length_ms > 0 && previous_ms >= 0 && now_ms >= 0 && previous_ms - now_ms > length_ms / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(options: &[CString]) -> Vec<String> {
        options
            .iter()
            .map(|option| option.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_instance_never_reads_the_users_vlc_configuration_or_runs_scripts() {
        for macos in [false, true] {
            let options = text(&instance_args_for(macos, &[]));

            for required in [
                "--ignore-config",
                "--no-lua",
                "--no-metadata-network-access",
                "--no-sub-autodetect-file",
            ] {
                assert!(options.iter().any(|option| option == required), "{required}");
            }
            assert!(options.iter().all(|option| option.starts_with("--")), "{options:?}");
        }
    }

    #[test]
    fn macos_leaves_out_only_the_screen_saver_option() {
        let elsewhere = text(&instance_args_for(false, &["--vout=dummy"]));
        let macos = text(&instance_args_for(true, &["--vout=dummy"]));

        assert_eq!(elsewhere.len(), INSTANCE_OPTIONS.len() + 1);
        let expected: Vec<String> = elsewhere.into_iter().filter(|option| option != NOT_ON_MACOS).collect();
        assert_eq!(macos, expected);
        assert_eq!(macos.len(), INSTANCE_OPTIONS.len());
    }

    #[test]
    fn the_instance_carries_the_legacy_vlc_options() {
        let options = text(&instance_args_for(false, &[]));

        for legacy in [
            "--no-osd",
            "--no-spu",
            "--no-stats",
            "--no-drop-late-frames",
            "--no-snapshot-preview",
            "--video-filter=adjust",
            "--no-disable-screensaver",
        ] {
            assert!(options.iter().any(|option| option == legacy), "{legacy}");
        }
    }

    #[test]
    fn extra_instance_options_follow_the_fixed_ones() {
        let options = text(&instance_args_for(false, &["--vout=dummy", "--aout=dummy"]));

        assert_eq!(options.len(), INSTANCE_OPTIONS.len() + 2);
        assert_eq!(options[INSTANCE_OPTIONS.len()..], ["--vout=dummy", "--aout=dummy"]);
    }

    #[test]
    fn a_looping_wallpaper_repeats_the_input_and_the_gpu_setting_picks_the_decoder() {
        assert_eq!(
            media_options(true, true, false),
            [":input-repeat=65535", ":avcodec-hw=any"]
        );
        assert_eq!(media_options(false, false, false), [":avcodec-hw=none"]);
        assert_eq!(media_options(false, true, false), [":avcodec-hw=any"]);
        assert_eq!(
            media_options(true, false, false),
            [":input-repeat=65535", ":avcodec-hw=none"]
        );
        // A GIF is never decoded on the GPU.
        assert_eq!(
            media_options_for(true, true, true, true),
            [":demux=avformat", ":input-repeat=65535", ":avcodec-hw=none"]
        );
        assert_eq!(
            media_options_for(true, false, false, true),
            [":demux=avformat", ":avcodec-hw=none"]
        );
        assert!(is_gif(b"GIF89a\x80") && is_gif(b"GIF87a"));
        assert!(!is_gif(b"GIF8") && !is_gif(b"\x89PNG\r\n") && !is_gif(b""));
    }

    #[test]
    fn the_frames_of_a_gif_are_copied_except_on_windows() {
        assert_eq!(
            media_options_for(false, true, true, true),
            [
                ":demux=avformat",
                ":no-avcodec-dr",
                ":input-repeat=65535",
                ":avcodec-hw=none"
            ]
        );
        let video = [":input-repeat=65535", ":avcodec-hw=any"];
        for windows in [false, true] {
            assert_eq!(media_options_for(windows, true, true, false), video, "a video is not");
            let this = media_options_for(cfg!(windows), windows, false, true);
            assert_eq!(media_options(windows, false, true), this);
        }
    }

    #[test]
    fn the_start_option_gives_the_position_in_seconds_with_milliseconds() {
        assert_eq!(start_option(2601), ":start-time=2.601");
        assert_eq!(start_option(40), ":start-time=0.040");
        assert_eq!(start_option(5000), ":start-time=5.000");
        assert_eq!(start_option(61_005), ":start-time=61.005");
    }

    #[test]
    fn fill_sets_the_aspect_ratio_of_the_surface() {
        let args = stretch_args(Stretch::Fill, (1920, 1080));

        assert_eq!(args.aspect.as_deref(), Some("1920:1080"));
        assert_eq!(args.crop, None);
        assert!(args.scale.abs() < f32::EPSILON);
    }

    #[test]
    fn uniform_to_fill_sets_the_crop_geometry_of_the_surface() {
        let args = stretch_args(Stretch::UniformToFill, (2560, 1440));

        assert_eq!(args.aspect, None);
        assert_eq!(args.crop.as_deref(), Some("2560:1440"));
        assert!(args.scale.abs() < f32::EPSILON);
    }

    #[test]
    fn uniform_keeps_the_defaults_and_none_sets_scale_one() {
        let uniform = stretch_args(Stretch::Uniform, (1920, 1080));
        let none = stretch_args(Stretch::None, (1920, 1080));

        assert_eq!((uniform.aspect, uniform.crop), (None, None));
        assert!(uniform.scale.abs() < f32::EPSILON);
        assert_eq!((none.aspect, none.crop), (None, None));
        assert!((none.scale - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_surface_without_an_area_gets_no_ratio() {
        assert_eq!(stretch_args(Stretch::Fill, (0, 1080)).aspect, None);
        assert_eq!(stretch_args(Stretch::UniformToFill, (1920, 0)).crop, None);
    }

    #[test]
    fn a_jump_back_by_more_than_half_the_length_is_a_wrap() {
        assert!(wrapped(4900, 100, 5000));
        assert!(wrapped(4000, 0, 5000));
    }

    #[test]
    fn forward_moves_short_seeks_and_unknown_lengths_never_wrap() {
        assert!(!wrapped(1000, 1100, 5000));
        assert!(!wrapped(3000, 2000, 5000), "a seek back by less than half the length");
        assert!(!wrapped(4900, 100, 0), "a zero length never wraps");
        assert!(!wrapped(4900, 100, -1));
        assert!(!wrapped(-1, 100, 5000), "no previous reading");
        assert!(!wrapped(4900, -1, 5000), "no current reading");
    }
}
