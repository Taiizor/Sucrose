//! The mpv property set: the legacy keys with the D-06 volume, the legacy apply rules, and the refused names (PROP-05,
//! PROP-02). The player is stubbed: nothing here loads libmpv.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

use sucrose_core::properties::{Control, ControlKind, SucroseProperties, parse_properties};
use sucrose_engine_mpv::properties::{
    Applied, PropertyApplier, PropertySink, REFUSED_PROPERTIES, builtin_set, control_from_json, effective_level,
    is_refused, mpv_commands, start_set,
};

fn control(key: &str, json: &str) -> Control {
    control_from_json(key, json).unwrap_or_else(|error| panic!("{key}: {json}: {error}"))
}

fn slider(key: &str, min: f64, max: f64, value: f64) -> Control {
    control(
        key,
        &format!(r#"{{"type":"slider","text":"","min":{min},"max":{max},"step":1,"value":{value}}}"#),
    )
}

fn checkbox(key: &str, value: bool) -> Control {
    control(key, &format!(r#"{{"type":"checkbox","text":"","value":{value}}}"#))
}

fn pairs(commands: &[(&str, &str)]) -> Vec<(String, String)> {
    commands
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn the_built_in_set_lists_the_legacy_keys_in_order_with_the_volume_right_after_mute() {
    let keys: Vec<&str> = builtin_set().list.iter().map(|(key, _)| key.as_str()).collect();

    assert_eq!(
        keys,
        [
            "onlyMpv",
            "video-zoom",
            "saturation",
            "hue",
            "sharpen",
            "brightness",
            "contrast",
            "scale-blur",
            "gamma",
            "speed",
            "mute",
            "volume",
            "sid"
        ]
    );
    let volume = &builtin_set().list[11].1;
    assert_eq!(volume.text.as_deref(), Some("Property.Localization.Volume"));
    assert!(
        matches!(
            volume.kind,
            ControlKind::Slider { min, max, step, value } if min == 0.0 && max == 100.0 && step == 1.0 && value == 100.0
        ),
        "{:?}",
        volume.kind
    );
    assert_eq!(builtin_set().listener, "SucrosePropertyListener('{0}', {1});");
}

#[test]
fn a_slider_sets_a_number_and_scale_blur_sets_the_three_other_blurs_too() {
    assert_eq!(
        mpv_commands("brightness", &slider("brightness", -100.0, 100.0, 20.0)),
        Ok(pairs(&[("brightness", "20")]))
    );
    assert_eq!(
        mpv_commands("video-zoom", &slider("video-zoom", -5.0, 5.0, 0.5)),
        Ok(pairs(&[("video-zoom", "0.5")]))
    );
    assert_eq!(
        mpv_commands("scale-blur", &slider("scale-blur", 0.0, 100.0, 30.0)),
        Ok(pairs(&[
            ("scale-blur", "30"),
            ("cscale-blur", "30"),
            ("dscale-blur", "30"),
            ("tscale-blur", "30"),
        ]))
    );
}

#[test]
fn a_numberbox_sets_a_number_inside_its_bounds() {
    let numberbox = |value: f64| {
        control(
            "demuxer-readahead-secs",
            &format!(r#"{{"type":"numberbox","text":"","min":0,"max":10,"places":1,"value":{value}}}"#),
        )
    };

    assert_eq!(
        mpv_commands("demuxer-readahead-secs", &numberbox(2.5)),
        Ok(pairs(&[("demuxer-readahead-secs", "2.5")]))
    );
    assert_eq!(
        mpv_commands("demuxer-readahead-secs", &numberbox(99.0)),
        Ok(pairs(&[("demuxer-readahead-secs", "10")]))
    );
}

#[test]
fn text_controls_set_their_text_and_a_checkbox_sets_yes_or_no_and_sid_auto_or_no() {
    let text = |kind: &str, value: &str| {
        control(
            "osd-color",
            &format!(r#"{{"type":"{kind}","text":"","value":"{value}"}}"#),
        )
    };

    for kind in ["textbox", "colorpicker", "passwordbox"] {
        assert_eq!(
            mpv_commands("osd-color", &text(kind, "#FF112233")),
            Ok(pairs(&[("osd-color", "#FF112233")])),
            "{kind}"
        );
    }
    assert_eq!(
        mpv_commands("mute", &checkbox("mute", true)),
        Ok(pairs(&[("mute", "yes")]))
    );
    assert_eq!(
        mpv_commands("mute", &checkbox("mute", false)),
        Ok(pairs(&[("mute", "no")]))
    );
    assert_eq!(
        mpv_commands("sid", &checkbox("sid", true)),
        Ok(pairs(&[("sid", "auto")]))
    );
    assert_eq!(
        mpv_commands("sid", &checkbox("sid", false)),
        Ok(pairs(&[("sid", "no")]))
    );
}

#[test]
fn a_dropdown_sets_a_long_when_its_text_is_a_number_else_the_lower_case_text() {
    let dropdown = |key: &str, items: &str, value: i64| {
        control(
            key,
            &format!(r#"{{"type":"dropdown","text":"","value":{value},"items":{items}}}"#),
        )
    };

    assert_eq!(
        mpv_commands("video-rotate", &dropdown("video-rotate", r#"["0","90","180"]"#, 2)),
        Ok(pairs(&[("video-rotate", "2")]))
    );
    assert_eq!(
        mpv_commands("scale", &dropdown("scale", r#"["Bilinear","Spline36"]"#, 0)),
        Ok(pairs(&[("scale", "bilinear")]))
    );
    assert_eq!(
        mpv_commands("scale", &dropdown("scale", r#"["Bilinear","Spline36"]"#, 1)),
        Ok(pairs(&[("scale", "spline36")]))
    );
}

#[test]
fn a_label_a_button_a_file_dropdown_and_an_unknown_type_set_nothing() {
    let label = control(
        "onlyMpv",
        r#"{"type":"label","value":"Property.Localization.MpvPlayer"}"#,
    );
    let button = control("go", r#"{"type":"button","value":"Go"}"#);
    let files = control(
        "file",
        r#"{"type":"filedropdown","desc":"","value":"a.png","title":"","folder":"","filter":"*.png"}"#,
    );
    let unknown = control("odd", r#"{"type":"gauge","value":3}"#);

    for (key, control) in [("onlyMpv", label), ("go", button), ("file", files), ("odd", unknown)] {
        assert_eq!(mpv_commands(key, &control), Ok(Vec::new()), "{key}");
    }
}

#[test]
fn a_slider_at_its_bounds_is_applied_as_given_and_a_value_outside_is_clamped() {
    for (key, min, max, value, expected) in [
        ("volume", 0.0, 100.0, 0.0, "0"),
        ("volume", 0.0, 100.0, 100.0, "100"),
        ("speed", 0.25, 2.5, 0.25, "0.25"),
        ("speed", 0.25, 2.5, 2.5, "2.5"),
        ("speed", 0.25, 2.5, 9.0, "2.5"),
        ("speed", 0.25, 2.5, -3.0, "0.25"),
        ("volume", 0.0, 100.0, 140.0, "100"),
    ] {
        let commands = mpv_commands(key, &slider(key, min, max, value)).expect("not refused");

        assert_eq!(commands[0].1, expected, "{key} {value}");
    }
}

#[test]
fn an_mpv_property_name_is_passed_exactly_as_written() {
    for name in ["Video-Zoom", "video-zoom ", " video-zoom", "scale\u{e9}", "a/b"] {
        if is_refused(name) {
            continue;
        }
        let commands = mpv_commands(name, &checkbox(name, true)).expect("not refused");

        assert_eq!(commands, pairs(&[(name, "yes")]), "{name:?}");
    }
}

#[test]
fn every_name_that_writes_files_loads_code_or_opens_a_channel_is_refused() {
    for name in [
        "stream-record",
        "record-file",
        "screenshot-directory",
        "screenshot-template",
        "input-ipc-server",
        "input-ipc-client",
        "script",
        "scripts",
        "script-opts",
        "load-scripts",
        "config-dir",
        "log-file",
        "watch-later-directory",
        "ytdl",
        "ytdl-path",
        "ytdl-raw-options",
        "include",
        "glsl-shaders",
        "glsl-shader",
    ] {
        assert!(REFUSED_PROPERTIES.contains(&name), "{name} is in the list");
        assert!(is_refused(name), "{name}");
        let refused = mpv_commands(name, &checkbox(name, true)).expect_err(name);
        assert_eq!(refused.name, name);
    }
}

#[test]
fn a_refused_name_stays_refused_with_another_case_a_list_suffix_or_an_options_path() {
    for name in [
        "Input-IPC-Server",
        "scripts-append",
        "glsl-shaders-set",
        "script-opts-add",
        "options/input-ipc-server",
        "file-local-options/log-file",
        "SCREENSHOT-DIRECTORY",
        "LAVFI-Complex",
        "file-local-options/dump-stats",
    ] {
        assert!(is_refused(name), "{name}");
    }
    for name in [
        "brightness",
        "video-zoom",
        "scale-blur",
        "mute",
        "volume",
        "sid",
        "speed",
    ] {
        assert!(!is_refused(name), "{name}");
    }
}

#[test]
fn the_effective_level_is_the_wallpaper_volume_times_the_sets_volume_and_mute_mutes() {
    assert_eq!(effective_level(80, 50, false), 40);
    assert_eq!(effective_level(100, 100, false), 100);
    assert_eq!(effective_level(100, 0, false), 0);
    assert_eq!(effective_level(0, 100, false), 0);
    assert_eq!(
        effective_level(100, 100, true),
        0,
        "volume 100 with mute on plays nothing"
    );
    assert_eq!(effective_level(33, 50, false), 17, "rounded to the nearest");
    assert_eq!(
        effective_level(250, 250, false),
        100,
        "never above the player's maximum"
    );
}

/// A player that records what it was told and refuses the names it is given.
struct Recorder {
    writes: Mutex<Vec<(String, String)>>,
    refuses: Vec<&'static str>,
}

impl Recorder {
    fn new(refuses: &[&'static str]) -> Self {
        Self {
            writes: Mutex::new(Vec::new()),
            refuses: refuses.to_vec(),
        }
    }

    fn written(&self) -> Vec<(String, String)> {
        self.writes.lock().expect("lock").clone()
    }
}

impl PropertySink for Recorder {
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        if self.refuses.contains(&name) {
            return Err("property not found".to_owned());
        }
        self.writes
            .lock()
            .expect("lock")
            .push((name.to_owned(), value.to_owned()));
        Ok(())
    }
}

#[test]
fn the_sets_volume_combines_with_the_wallpaper_volume_and_follows_a_new_global_level() {
    let player = Recorder::new(&[]);
    let applier = PropertyApplier::new(80);

    let applied = applier.apply(&player, "volume", &slider("volume", 0.0, 100.0, 50.0));
    applier.set_global(&player, 100).expect("set");

    assert_eq!(
        applied,
        Applied {
            written: 1,
            restored: 0,
            failed: Vec::new(),
            refused: Vec::new()
        }
    );
    assert_eq!(player.written(), pairs(&[("volume", "40"), ("volume", "50")]));
}

#[test]
fn mute_mutes_and_unmuting_brings_the_level_back() {
    let player = Recorder::new(&[]);
    let applier = PropertyApplier::new(100);

    let _ = applier.apply(&player, "mute", &checkbox("mute", true));
    applier.set_global(&player, 60).expect("set");
    let _ = applier.apply(&player, "mute", &checkbox("mute", false));

    assert_eq!(
        player.written(),
        pairs(&[
            ("mute", "yes"),
            ("volume", "0"),
            ("volume", "0"),
            ("mute", "no"),
            ("volume", "60"),
        ])
    );
}

#[test]
fn a_refused_name_is_never_written_and_is_reported() {
    let player = Recorder::new(&[]);
    let applier = PropertyApplier::new(100);

    let applied = applier.apply(&player, "input-ipc-server", &checkbox("input-ipc-server", true));

    assert!(player.written().is_empty());
    assert_eq!(applied.refused, ["input-ipc-server"]);
    assert_eq!(applied.written, 0);
}

/// One test per refused name: the list, `is_refused`, `mpv_commands`, and the applier at the start and live.
macro_rules! refuses {
    ($test:ident, $name:literal) => {
        #[test]
        fn $test() {
            let name: &str = $name;
            assert!(REFUSED_PROPERTIES.contains(&name), "{name} is in the list");
            assert!(is_refused(name), "{name}");
            let refused = mpv_commands(name, &checkbox(name, true)).expect_err(name);
            assert_eq!(refused.name, name);

            // Live: a change of the control.
            let player = Recorder::new(&[]);
            let applied = PropertyApplier::new(100).apply(&player, name, &checkbox(name, true));
            assert!(player.written().is_empty(), "{name} was written live");
            assert_eq!(applied.refused, [name]);
            assert_eq!(applied.written, 0);

            // Start: a set of one control.
            let player = Recorder::new(&[]);
            let mut set = builtin_set().clone();
            set.list = vec![(name.to_owned(), checkbox(name, true))];
            let applied = PropertyApplier::new(100).apply_set(&player, &set);
            assert!(player.written().is_empty(), "{name} was written at the start");
            assert_eq!(applied.refused, [name]);
            assert!(applied.failed.is_empty(), "{applied:?}");
        }
    };
}

refuses!(refuses_vf, "vf");
refuses!(refuses_af, "af");
refuses!(refuses_lavfi_complex, "lavfi-complex");
refuses!(refuses_dump_stats, "dump-stats");
refuses!(refuses_screenshot_dir, "screenshot-dir");
refuses!(refuses_watch_later_dir, "watch-later-dir");
refuses!(refuses_input_file, "input-file");
refuses!(refuses_sub_file, "sub-file");
refuses!(refuses_sub_files, "sub-files");
refuses!(refuses_audio_file, "audio-file");
refuses!(refuses_audio_files, "audio-files");
refuses!(refuses_external_file, "external-file");
refuses!(refuses_external_files, "external-files");
refuses!(refuses_profile, "profile");
refuses!(refuses_audio, "audio");
refuses!(refuses_playlist, "playlist");
refuses!(refuses_cover_art_files, "cover-art-files");
refuses!(refuses_sub_file_paths, "sub-file-paths");
refuses!(refuses_audio_file_paths, "audio-file-paths");
refuses!(refuses_watch_history_path, "watch-history-path");
refuses!(refuses_ordered_chapters_files, "ordered-chapters-files");
refuses!(refuses_chapters_file, "chapters-file");
refuses!(refuses_dvd_device, "dvd-device");
refuses!(refuses_dvda_device, "dvda-device");
refuses!(refuses_bluray_device, "bluray-device");
refuses!(refuses_bluray_key_file, "bluray-key-file");
refuses!(refuses_cookies_file, "cookies-file");
refuses!(refuses_tls_ca_file, "tls-ca-file");
refuses!(refuses_tls_cert_file, "tls-cert-file");
refuses!(refuses_tls_key_file, "tls-key-file");
refuses!(refuses_sub_ass_styles, "sub-ass-styles");
refuses!(refuses_sub_fonts_dir, "sub-fonts-dir");
refuses!(refuses_osd_fonts_dir, "osd-fonts-dir");
refuses!(refuses_ao_pcm_file, "ao-pcm-file");
refuses!(refuses_icc_profile, "icc-profile");
refuses!(refuses_lut, "lut");
refuses!(refuses_image_lut, "image-lut");
refuses!(refuses_target_lut, "target-lut");
refuses!(refuses_o, "o");

#[test]
fn a_name_that_only_starts_with_a_refused_name_is_judged_by_its_own_entry() {
    for name in [
        "video-zoom",
        "sub-file-order",
        "vo-something",
        "profile-restore",
        "sub-files-x",
        "af-x",
    ] {
        assert!(!is_refused(name), "{name} is refused only by its own entry");
    }
    for name in [
        "sub-file-paths",
        "vf-add",
        "options/sub-files-append",
        "AF-Remove",
        "external-files-set",
    ] {
        assert!(is_refused(name), "{name}");
    }
}

#[test]
fn an_empty_name_or_a_bare_suffix_is_not_listed_and_the_player_refuses_it() {
    for name in ["", "-append", "-toggle", "options/"] {
        assert!(!is_refused(name), "{name:?}");
        assert!(!REFUSED_PROPERTIES.contains(&name), "{name:?}");
        let player = Recorder::new(&["", "-append", "-toggle", "options/"]);
        let applied = PropertyApplier::new(100).apply(&player, name, &checkbox(name, true));
        assert!(player.written().is_empty(), "{name:?}");
        assert!(applied.refused.is_empty(), "{name:?}");
        assert_eq!(applied.written, 0);
        assert_eq!(
            applied.failed,
            [(name.to_owned(), "property not found".to_owned())],
            "{name:?}"
        );
    }
}

#[test]
fn a_name_mpv_rejects_gives_its_error_and_changes_nothing_else() {
    let player = Recorder::new(&["no such property"]);
    let applier = PropertyApplier::new(100);
    let mut set = builtin_set().clone();
    let mut odd = checkbox("no such property", true);
    odd.name = "no such property".to_owned();
    set.list.insert(2, ("no such property".to_owned(), odd));

    let applied = applier.apply_set(&player, &set);

    assert_eq!(
        applied.failed,
        [("no such property".to_owned(), "property not found".to_owned())]
    );
    let written = player.written();
    assert!(
        written.iter().any(|(name, value)| name == "video-zoom" && value == "0"),
        "{written:?}"
    );
    assert!(
        written.iter().any(|(name, value)| name == "sid" && value == "no"),
        "{written:?}"
    );
    assert!(!written.iter().any(|(name, _)| name == "no such property"));
}

#[test]
fn the_built_in_set_applies_its_values_in_order_with_the_volume_at_the_wallpaper_level() {
    let player = Recorder::new(&[]);
    let applier = PropertyApplier::new(70);

    let applied = applier.apply_set(&player, builtin_set());

    assert!(applied.failed.is_empty() && applied.refused.is_empty(), "{applied:?}");
    let written = player.written();
    let names: Vec<&str> = written.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "video-zoom",
            "saturation",
            "hue",
            "sharpen",
            "brightness",
            "contrast",
            "scale-blur",
            "cscale-blur",
            "dscale-blur",
            "tscale-blur",
            "gamma",
            "speed",
            "mute",
            "volume",
            "volume",
            "sid"
        ]
    );
    assert_eq!(
        written[13],
        ("volume".to_owned(), "70".to_owned()),
        "the volume key writes the level"
    );
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("mpv-properties")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch folder");
    dir
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).expect("write");
}

#[test]
fn the_start_set_is_the_working_copy_else_the_themes_own_file_else_the_built_in_set() {
    let dir = scratch("start-set");
    let theme = dir.join("theme");
    fs::create_dir_all(&theme).expect("theme");
    let copy = dir.join("themeMpvPlayer");

    let bare = start_set(None, &theme);
    assert_eq!(
        bare.list.len(),
        builtin_set().list.len(),
        "no file at all: the built-in set"
    );

    write(
        &theme.join("SucroseProperties.json"),
        r#"{"PropertyList":{"gamma":{"type":"slider","min":-100,"max":100,"step":1,"value":5}}}"#,
    );
    let own = start_set(None, &theme);
    assert_eq!(own.list.len(), 1, "the theme's own file overrides the built-in set");

    write(
        &copy,
        r#"{"PropertyList":{"hue":{"type":"slider","min":-100,"max":100,"step":1,"value":9},"gamma":{"type":"slider","min":-100,"max":100,"step":1,"value":5}}}"#,
    );
    let working = start_set(Some(&copy), &theme);
    assert_eq!(working.list.len(), 2, "the working copy wins");

    write(&copy, "not json");
    let broken = start_set(Some(&copy), &theme);
    assert_eq!(broken.list.len(), 1, "an unreadable copy falls back to the source");
}

#[test]
fn a_theme_file_without_any_control_gives_an_empty_set_and_nothing_is_applied() {
    let dir = scratch("empty-set");
    write(&dir.join("SucroseProperties.json"), r#"{"PropertyList":{}}"#);
    let set = start_set(None, &dir);
    let player = Recorder::new(&[]);

    let applied = PropertyApplier::new(100).apply_set(&player, &set);

    assert!(set.list.is_empty());
    assert_eq!(applied.written, 0);
    assert!(player.written().is_empty());
}

#[test]
fn a_control_that_is_not_an_object_is_refused_when_it_is_read() {
    assert!(control_from_json("a", "[1]").is_err());
    assert!(control_from_json("a", "not json").is_err());
}

/// A player that remembers what it was given, so that a replacement can read the earlier value back; `hidden` names the
/// properties it cannot report.
struct Memory {
    values: Mutex<BTreeMap<String, String>>,
    writes: Mutex<Vec<(String, String)>>,
    hidden: Vec<&'static str>,
    yields: bool,
}

impl Memory {
    fn new(initial: &[(&str, &str)], hidden: &[&'static str]) -> Self {
        Self {
            values: Mutex::new(
                initial
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                    .collect(),
            ),
            writes: Mutex::new(Vec::new()),
            hidden: hidden.to_vec(),
            yields: false,
        }
    }

    fn value(&self, name: &str) -> Option<String> {
        self.values.lock().expect("lock").get(name).cloned()
    }

    fn writes(&self) -> Vec<(String, String)> {
        self.writes.lock().expect("lock").clone()
    }

    fn forget_writes(&self) {
        self.writes.lock().expect("lock").clear();
    }
}

impl PropertySink for Memory {
    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        if self.yields {
            std::thread::yield_now();
        }
        self.writes
            .lock()
            .expect("lock")
            .push((name.to_owned(), value.to_owned()));
        self.values
            .lock()
            .expect("lock")
            .insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn get(&self, name: &str) -> Option<String> {
        if self.hidden.contains(&name) {
            return None;
        }
        self.value(name)
    }
}

/// A set of sliders (-100 to 100), in the order given.
fn set_of(values: &[(&str, i32)]) -> SucroseProperties {
    let controls: Vec<String> = values
        .iter()
        .map(|(key, value)| {
            format!(
                r#""{key}": {{"type": "slider", "text": "", "min": -100, "max": 100, "step": 1, "value": {value}}}"#
            )
        })
        .collect();
    parse_properties(&format!(r#"{{"PropertyList": {{{}}}}}"#, controls.join(",")))
        .unwrap_or_else(|error| panic!("the test set does not parse: {error}"))
}

fn names(writes: &[(String, String)]) -> Vec<&str> {
    writes.iter().map(|(name, _)| name.as_str()).collect()
}

#[test]
fn replacing_the_set_puts_back_what_only_the_previous_set_wrote() {
    let player = Memory::new(&[("gamma", "0"), ("saturation", "0")], &[]);
    let applier = PropertyApplier::new(100);
    let _ = applier.apply_set(&player, &set_of(&[("gamma", 20), ("saturation", 5)]));
    assert_eq!(player.value("gamma").as_deref(), Some("20"));

    let applied = applier.replace_set(&player, &set_of(&[("saturation", 10)]));

    assert_eq!(applied.restored, 1, "{applied:?}");
    assert!(applied.failed.is_empty(), "{applied:?}");
    assert_eq!(
        player.value("gamma").as_deref(),
        Some("0"),
        "gamma is back to the value the player reported before the first write"
    );
    assert_eq!(player.value("saturation").as_deref(), Some("10"));
}

#[test]
fn replacing_the_set_with_itself_twice_restores_nothing_the_second_time() {
    let player = Memory::new(&[("gamma", "0"), ("hue", "0")], &[]);
    let applier = PropertyApplier::new(100);
    let set = set_of(&[("gamma", 20), ("hue", -5)]);
    let _ = applier.apply_set(&player, &set);

    player.forget_writes();
    let first = applier.replace_set(&player, &set);
    let first_writes = player.writes();
    player.forget_writes();
    let second = applier.replace_set(&player, &set);
    let second_writes = player.writes();

    assert_eq!(first.restored, 0, "{first:?}");
    assert_eq!(second.restored, 0, "{second:?}");
    assert_eq!(second_writes, first_writes, "the player ends in the same state");
    assert_eq!(player.value("gamma").as_deref(), Some("20"));
    assert_eq!(player.value("hue").as_deref(), Some("-5"));
}

#[test]
fn restores_come_first_then_the_new_set_in_its_order() {
    let player = Memory::new(
        &[("hue", "0"), ("contrast", "0"), ("gamma", "0"), ("brightness", "0")],
        &[],
    );
    let applier = PropertyApplier::new(100);
    let _ = applier.apply_set(&player, &set_of(&[("hue", 1), ("contrast", 2), ("gamma", 3)]));

    player.forget_writes();
    let applied = applier.replace_set(&player, &set_of(&[("brightness", 4), ("gamma", 7)]));

    assert_eq!(applied.restored, 2, "{applied:?}");
    assert_eq!(
        names(&player.writes()),
        ["hue", "contrast", "brightness", "gamma", "volume"],
        "the names to put back in the order they were first written, the new set in file order, the volume last"
    );
    assert_eq!(
        player.value("gamma").as_deref(),
        Some("7"),
        "a name both sets write ends with the new value"
    );
    assert_eq!(player.value("hue").as_deref(), Some("0"));
    assert_eq!(player.value("contrast").as_deref(), Some("0"));
}

#[test]
fn a_live_change_and_a_set_replacement_never_interleave() {
    let mut memory = Memory::new(&[], &[]);
    memory.yields = true;
    let player = std::sync::Arc::new(memory);
    let applier = std::sync::Arc::new(PropertyApplier::new(100));
    let next = std::sync::Arc::new(set_of(&[("scale-blur", 3), ("gamma", 1)]));
    let blur = slider("scale-blur", -100.0, 100.0, 3.0);

    let replacing = {
        let (player, applier, next) = (player.clone(), applier.clone(), next.clone());
        std::thread::spawn(move || {
            for _ in 0..60 {
                let _ = applier.replace_set(&*player, &next);
            }
        })
    };
    let live = {
        let (player, applier) = (player.clone(), applier.clone());
        std::thread::spawn(move || {
            for _ in 0..60 {
                let _ = applier.apply(&*player, "scale-blur", &blur);
            }
        })
    };
    replacing.join().expect("the replacing thread ends");
    live.join().expect("the live thread ends");

    // One block per call: apply writes the four blurs; replace_set the four blurs, gamma and the volume.
    let blurs = ["scale-blur", "cscale-blur", "dscale-blur", "tscale-blur"];
    let writes = player.writes();
    let written = names(&writes);
    let mut at = 0;
    let (mut applies, mut replacements) = (0, 0);
    while at < written.len() {
        assert_eq!(
            &written[at..at + 4],
            blurs,
            "a block starts with the four blurs, at write {at}"
        );
        at += 4;
        if written.get(at) == Some(&"gamma") {
            assert_eq!(
                written.get(at + 1),
                Some(&"volume"),
                "the replacement ends with the volume, at write {at}"
            );
            at += 2;
            replacements += 1;
        } else {
            applies += 1;
        }
    }
    assert_eq!((applies, replacements), (60, 60));
}

#[test]
fn a_name_without_an_earlier_value_is_reported_and_not_invented() {
    let player = Memory::new(&[("saturation", "0")], &["gamma"]);
    let applier = PropertyApplier::new(100);
    let _ = applier.apply_set(&player, &set_of(&[("gamma", 20), ("saturation", 5)]));

    player.forget_writes();
    let applied = applier.replace_set(&player, &set_of(&[("saturation", 10)]));

    assert_eq!(applied.restored, 0, "{applied:?}");
    assert_eq!(
        applied.failed,
        [("gamma".to_owned(), "no earlier value to put back".to_owned())]
    );
    assert!(
        !names(&player.writes()).contains(&"gamma"),
        "nothing was written for a name with no earlier value"
    );
}

#[test]
fn a_theme_without_a_copy_gets_its_own_file_else_the_built_in_set_on_a_replacement() {
    let base = std::env::temp_dir().join(format!("sucrose-replace-set-{}", std::process::id()));
    let own = base.join("own");
    let bare = base.join("bare");
    fs::create_dir_all(&own).expect("a scratch folder");
    fs::create_dir_all(&bare).expect("a scratch folder");
    fs::write(
        own.join("SucroseProperties.json"),
        r#"{"PropertyList": {"gamma": {"type": "slider", "text": "", "min": -100, "max": 100, "step": 1, "value": 5}}}"#,
    )
    .expect("the theme's own file");
    let player = Memory::new(&[("gamma", "0"), ("saturation", "0")], &[]);
    let applier = PropertyApplier::new(100);
    let _ = applier.apply_set(&player, &set_of(&[("gamma", 20), ("saturation", 30)]));

    let applied = applier.replace_set(&player, &start_set(None, &own));
    let own_gamma = player.value("gamma");
    let own_saturation = player.value("saturation");
    let _ = applier.replace_set(&player, &start_set(None, &bare));
    let built_in_gamma = player.value("gamma");
    let _ = fs::remove_dir_all(&base);

    assert!(applied.failed.is_empty(), "{applied:?}");
    assert_eq!(own_gamma.as_deref(), Some("5"), "the theme's own file");
    assert_eq!(
        own_saturation.as_deref(),
        Some("0"),
        "what only the first set wrote is put back"
    );
    assert_eq!(built_in_gamma.as_deref(), Some("0"), "the built-in set's default");
    assert_eq!(player.value("saturation").as_deref(), Some("0"));
}

#[test]
fn a_passwordbox_value_is_in_no_report_of_a_replacement() {
    let secret = "hunter2-secret";
    let set = parse_properties(&format!(
        r#"{{"PropertyList": {{"secret-option": {{"type": "passwordbox", "text": "", "value": "{secret}"}}}}}}"#
    ))
    .expect("the set parses");
    let player = Recorder::new(&["secret-option"]);
    let applier = PropertyApplier::new(100);

    let applied = applier.replace_set(&player, &set);

    assert_eq!(applied.failed.len(), 1, "{applied:?}");
    assert!(
        !format!("{applied:?}").contains(secret),
        "the report names the property, never its value"
    );
}
