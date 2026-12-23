//! What Finder's preference `CreateDesktop` says about the desktop icons (D-23), without any OS call, so the tests run on
//! every build host.

use crate::IconsSetting;

/// A value of the preference as the preferences database holds it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PreferenceValue {
    /// `defaults write ... -bool`, and what Sucrose writes.
    Bool(bool),
    /// An integer or a real number.
    Number(f64),
    /// A string: what `defaults write` leaves without a type.
    Text(String),
    /// A list, a dictionary, data or a date.
    Other,
}

/// The setting a value of the preference stands for. Finder shows the icons unless the value says no. An absent preference is
/// [`IconsSetting::Default`], and a value that says neither yes nor no is read as absent.
pub(crate) fn setting_of(value: Option<PreferenceValue>) -> IconsSetting {
    let shown = match value {
        None | Some(PreferenceValue::Other) => None,
        Some(PreferenceValue::Bool(flag)) => Some(flag),
        Some(PreferenceValue::Number(number)) => Some(number != 0.0),
        Some(PreferenceValue::Text(text)) => match text.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Some(true),
            "false" | "no" | "0" => Some(false),
            _ => None,
        },
    };
    match shown {
        None => IconsSetting::Default,
        Some(true) => IconsSetting::Shown,
        Some(false) => IconsSetting::Hidden,
    }
}

/// Whether Finder shows the desktop icons with this setting.
pub(crate) fn visible(setting: IconsSetting) -> bool {
    setting != IconsSetting::Hidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finder_preferences_of_every_kind_are_read() {
        let text = |value: &str| Some(PreferenceValue::Text(value.to_owned()));
        assert_eq!(setting_of(None), IconsSetting::Default, "the preference is absent");
        for shown in [
            Some(PreferenceValue::Bool(true)),
            Some(PreferenceValue::Number(1.0)),
            text("true"),
            text("TRUE"),
            text("yes"),
            text("1"),
        ] {
            assert_eq!(setting_of(shown.clone()), IconsSetting::Shown, "{shown:?}");
        }
        for hidden in [
            Some(PreferenceValue::Bool(false)),
            Some(PreferenceValue::Number(0.0)),
            text("false"),
            text("False"),
            text("NO"),
            text("0"),
        ] {
            assert_eq!(setting_of(hidden.clone()), IconsSetting::Hidden, "{hidden:?}");
        }
        for neither in [text(""), text("maybe"), Some(PreferenceValue::Other)] {
            assert_eq!(setting_of(neither.clone()), IconsSetting::Default, "{neither:?}");
        }

        assert!(visible(IconsSetting::Default));
        assert!(visible(IconsSetting::Shown));
        assert!(!visible(IconsSetting::Hidden));
    }
}
