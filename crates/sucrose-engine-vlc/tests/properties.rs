//! The libVLC property set: the legacy keys with the D-06 volume after mute, the legacy mapping of the picture controls,
//! and the fixed-keys-only rule (PROP-05, PROP-02, T-04-161). The player is stubbed: nothing here loads libVLC.

use std::{fs, path::PathBuf, sync::Mutex};

use sucrose_core::properties::{Control, ControlKind};
use sucrose_engine_vlc::properties::{
    Adjust, Applied, Command, SPEED_MAX, SPEED_MIN, VlcApplier, VlcSink, adjust_value, builtin_set, command,
    control_from_json, level_values, speed_value, start_set,
};

fn control(key: &str, json: &str) -> Control {
    control_from_json(key, json).unwrap_or_else(|error| panic!("{key}: {json}: {error}"))
}

fn slider(key: &str, value: f64) -> Control {
    control(
        key,
        &format!(r#"{{"type":"slider","text":"","min":-100,"max":100,"step":1,"value":{value}}}"#),
    )
}

fn checkbox(key: &str, value: bool) -> Control {
    control(key, &format!(r#"{{"type":"checkbox","text":"","value":{value}}}"#))
}

#[derive(Default)]
struct Stub {
    adjusts: Mutex<Vec<(Adjust, f32)>>,
    speeds: Mutex<Vec<f64>>,
    /// Every write in the order it arrived: an adjust option or "speed".
    order: Mutex<Vec<String>>,
    refuse: bool,
}

impl VlcSink for Stub {
    fn set_adjust(&self, adjust: Adjust, value: f32) -> Result<(), String> {
        if self.refuse {
            return Err("refused".to_owned());
        }
        self.adjusts.lock().expect("lock").push((adjust, value));
        self.order.lock().expect("lock").push(format!("{adjust:?}"));
        Ok(())
    }

    fn set_set_speed(&self, speed: f64) -> Result<(), String> {
        if self.refuse {
            return Err("refused".to_owned());
        }
        self.speeds.lock().expect("lock").push(speed);
        self.order.lock().expect("lock").push("speed".to_owned());
        Ok(())
    }
}

#[test]
fn the_built_in_set_lists_the_legacy_keys_in_order_with_the_volume_right_after_mute() {
    let keys: Vec<&str> = builtin_set().list.iter().map(|(key, _)| key.as_str()).collect();

    assert_eq!(
        keys,
        [
            "onlyVlc",
            "saturation",
            "hue",
            "brightness",
            "contrast",
            "gamma",
            "speed",
            "mute",
            "volume"
        ]
    );
    let (volume, muted) = level_values(builtin_set());
    assert_eq!((volume, muted), (100.0, false));
    let ControlKind::Slider { min, max, step, value } = &builtin_set().list[8].1.kind else {
        panic!("volume is a slider");
    };
    assert_eq!((*min, *max, *step, *value), (0.0, 100.0, 1.0, 100.0));
}

#[test]
fn every_picture_control_maps_zero_to_its_neutral_value_and_the_ends_to_the_legacy_range() {
    // (key, option, value at -100, neutral, value at 100)
    let table = [
        ("saturation", Adjust::Saturation, 0.0, 1.0, 3.0),
        ("hue", Adjust::Hue, -180.0, 0.0, 180.0),
        ("brightness", Adjust::Brightness, 0.0, 1.0, 2.0),
        ("contrast", Adjust::Contrast, 0.0, 1.0, 2.0),
        ("gamma", Adjust::Gamma, 0.01, 1.0, 10.0),
    ];
    for (key, option, low, neutral, high) in table {
        assert_eq!(adjust_value(key, 0.0), Some((option, neutral)), "{key} at 0");
        assert_eq!(option.neutral(), neutral, "{key} neutral");
        // Single precision like the legacy float arithmetic: the gamma end is 0.00999999, not 0.01.
        for (value, end) in [(-100.0, low), (100.0, high)] {
            let (found, mapped) = adjust_value(key, value).expect("a value");
            assert_eq!(found, option, "{key}");
            assert!((mapped - end).abs() < 1e-5, "{key} at {value}: {mapped}");
        }
        let (_, half) = adjust_value(key, 50.0).expect("a value");
        assert!(
            (half - (neutral + (high - neutral) / 2.0)).abs() < 1e-4,
            "{key} at 50: {half}"
        );
        let (_, below) = adjust_value(key, -50.0).expect("a value");
        assert!(
            (below - (neutral + (low - neutral) / 2.0)).abs() < 1e-4,
            "{key} at -50: {below}"
        );
    }
}

#[test]
fn a_value_beyond_the_range_is_clamped_and_a_value_that_is_no_number_sets_nothing() {
    assert_eq!(adjust_value("brightness", 500.0), Some((Adjust::Brightness, 2.0)));
    assert_eq!(adjust_value("brightness", -500.0), Some((Adjust::Brightness, 0.0)));
    assert_eq!(adjust_value("brightness", f64::NAN), None);
    assert_eq!(adjust_value("brightness", f64::INFINITY), None);
    assert_eq!(speed_value(100.0), Some(SPEED_MAX));
    assert_eq!(speed_value(0.0), Some(SPEED_MIN));
    assert_eq!(speed_value(1.5), Some(1.5));
    assert_eq!(speed_value(f64::NAN), None);
}

#[test]
fn only_the_fixed_ascii_keys_act_and_the_comparison_is_exact() {
    for key in [
        "Brightness",
        "BRIGHTNESS",
        "brightness ",
        "bright\u{0131}ness",
        "video-zoom",
        "vo",
        "script",
        "--vo",
        ":input-repeat=1",
    ] {
        assert_eq!(adjust_value(key, 10.0), None, "{key:?}");
        assert_eq!(command(key, &slider(key, 10.0)), Command::NotApplied, "{key:?}");
    }
    assert_eq!(
        command("brightness", &slider("brightness", 0.0)),
        Command::Adjust(Adjust::Brightness, 1.0)
    );
    assert_eq!(command("speed", &slider("speed", 2.0)), Command::Speed(2.0));
    assert_eq!(command("volume", &slider("volume", 30.0)), Command::Carried);
    assert_eq!(command("mute", &checkbox("mute", true)), Command::Carried);
}

#[test]
fn a_control_of_the_wrong_kind_for_its_key_sets_nothing_and_labels_and_buttons_are_skipped() {
    let text = control("brightness", r#"{"type":"textbox","text":"","value":"5"}"#);
    assert_eq!(command("brightness", &text), Command::NotApplied);
    assert_eq!(command("mute", &slider("mute", 1.0)), Command::NotApplied);
    assert_eq!(command("volume", &checkbox("volume", true)), Command::NotApplied);
    let label = control(
        "onlyVlc",
        r#"{"type":"label","value":"Property.Localization.VlcPlayer"}"#,
    );
    assert_eq!(command("onlyVlc", &label), Command::Ignored);
    let button = control("brightness", r#"{"type":"button","value":"x"}"#);
    assert_eq!(command("brightness", &button), Command::Ignored);
}

#[test]
fn the_built_in_set_applies_the_picture_controls_and_the_speed_and_carries_the_volume_and_mute() {
    let stub = Stub::default();

    let applied = VlcApplier.apply_set(&stub, builtin_set());

    assert_eq!(applied.written, 6, "five picture controls and the speed: {applied:?}");
    assert_eq!(applied.carried, ["mute", "volume"]);
    assert!(
        applied.failed.is_empty() && applied.not_applied.is_empty(),
        "{applied:?}"
    );
    let adjusts = stub.adjusts.lock().expect("lock");
    assert_eq!(adjusts.len(), 5);
    assert!(
        adjusts
            .iter()
            .all(|(adjust, value)| (*value - adjust.neutral()).abs() < 1e-6)
    );
    assert_eq!(*stub.speeds.lock().expect("lock"), [1.0]);
}

#[test]
fn replacing_the_vlc_set_puts_the_picture_and_the_speed_back_before_the_new_set() {
    let stub = Stub::default();
    let set = control_set(
        r#"{"PropertyList":{"saturation":{"type":"slider","text":"S","min":-100,"max":100,"step":1,"value":-100},"speed":{"type":"slider","text":"P","min":-100,"max":100,"step":1,"value":0}}}"#,
    );

    let applied = VlcApplier.replace_set(&stub, &set);

    assert_eq!(applied.restored, 6, "five picture controls and the speed: {applied:?}");
    assert_eq!(applied.written, 2, "the new set's own two writes: {applied:?}");
    assert!(applied.failed.is_empty(), "{applied:?}");
    let order = stub.order.lock().expect("lock").clone();
    assert_eq!(
        order,
        [
            "Contrast",
            "Brightness",
            "Hue",
            "Saturation",
            "Gamma",
            "speed",
            "Saturation",
            "speed"
        ],
        "the neutral writes come first, then the set in its order"
    );
    let adjusts = stub.adjusts.lock().expect("lock");
    assert!(
        adjusts[..5]
            .iter()
            .all(|(adjust, value)| (*value - adjust.neutral()).abs() < 1e-6),
        "{adjusts:?}"
    );
    assert_eq!(adjusts[5], (Adjust::Saturation, 0.0), "saturation -100 maps to 0");
    assert_eq!(adjusts.len(), 6);
    assert_eq!(stub.speeds.lock().expect("lock")[0], 1.0);
}

#[test]
fn replacing_the_vlc_set_names_a_refused_write_by_key_and_still_applies_nothing_invented() {
    let stub = Stub {
        refuse: true,
        ..Stub::default()
    };

    let applied = VlcApplier.replace_set(&stub, builtin_set());

    assert_eq!(applied.restored, 0);
    assert_eq!(applied.written, 0);
    let keys: Vec<&str> = applied.failed.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        &keys[..6],
        ["contrast", "brightness", "hue", "saturation", "gamma", "speed"]
    );
    assert!(stub.order.lock().expect("lock").is_empty());
}

#[test]
fn a_refused_write_is_reported_by_key_and_never_by_value() {
    let stub = Stub {
        refuse: true,
        ..Stub::default()
    };

    let applied = VlcApplier.apply(&stub, "brightness", &slider("brightness", 77.0));

    assert_eq!(applied.written, 0);
    assert_eq!(applied.failed, [("brightness".to_owned(), "refused".to_owned())]);
    assert!(!format!("{applied:?}").contains("77"));
}

#[test]
fn a_theme_key_that_names_a_libvlc_option_is_not_applied() {
    let stub = Stub::default();
    let mut set = builtin_set().clone();
    set.list.push((
        "sout".to_owned(),
        control("sout", r##"{"type":"textbox","text":"","value":"#file{dst=C:/x}"}"##),
    ));

    let applied: Applied = VlcApplier.apply_set(&stub, &set);

    assert_eq!(applied.not_applied, ["sout"]);
    assert_eq!(applied.written, 6, "the fixed keys still act");
}

#[test]
fn the_start_set_is_the_working_copy_else_the_themes_own_file_else_the_built_in_set() {
    let root: PathBuf = std::env::temp_dir().join(format!("sucrose-vlc-start-set-{}", std::process::id()));
    let theme = root.join("theme");
    fs::create_dir_all(&theme).expect("theme folder");

    let bare = start_set(None, &theme);
    assert_eq!(bare.list.len(), builtin_set().list.len(), "no file: the built-in set");

    fs::write(
        theme.join("SucroseProperties.json"),
        r#"{"PropertyList":{"brightness":{"type":"slider","text":"B","min":-100,"max":100,"step":1,"value":9}}}"#,
    )
    .expect("own file");
    let own = start_set(None, &theme);
    assert_eq!(own.list.len(), 1, "the theme's own file overrides the built-in set");

    let copy = root.join("themeVlcPlayer");
    fs::write(
        &copy,
        r#"{"PropertyList":{"speed":{"type":"slider","text":"S","min":0.25,"max":2.5,"step":0.1,"value":2}}}"#,
    )
    .expect("working copy");
    let working = start_set(Some(&copy), &theme);
    assert_eq!(working.list[0].0, "speed", "the working copy comes first");

    fs::write(&copy, "not json").expect("broken copy");
    let broken = start_set(Some(&copy), &theme);
    assert_eq!(
        broken.list[0].0, "brightness",
        "a broken copy falls back to the theme's file"
    );

    fs::write(theme.join("SucroseProperties.json"), r#"{"PropertyList":{}}"#).expect("empty file");
    let empty = start_set(None, &theme);
    assert!(empty.list.is_empty(), "a theme file with no control gives an empty set");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_levels_of_a_set_default_to_full_volume_and_not_muted_and_are_held_inside_the_range() {
    let own = control_set(
        r#"{"PropertyList":{"volume":{"type":"slider","text":"V","min":0,"max":100,"step":1,"value":250},"mute":{"type":"checkbox","text":"M","value":true}}}"#,
    );
    assert_eq!(level_values(&own), (100.0, true));
    let low = control_set(
        r#"{"PropertyList":{"volume":{"type":"slider","text":"V","min":0,"max":100,"step":1,"value":-5}}}"#,
    );
    assert_eq!(level_values(&low), (0.0, false));
    assert_eq!(level_values(&control_set(r#"{"PropertyList":{}}"#)), (100.0, false));
}

fn control_set(text: &str) -> sucrose_core::properties::SucroseProperties {
    sucrose_core::properties::parse_properties(text).expect("a property file")
}
