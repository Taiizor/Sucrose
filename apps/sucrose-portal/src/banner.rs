//! The connection banner (UI-SPEC E6): between the header row and the content, full width, 8 x 16 padding. Its text wraps
//! onto more lines instead of being cut.

use gpui_kit::component::{alert::Alert, button::Button};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use sucrose_core::settings::RuleCondition;
use sucrose_ipc::portal::{RuleState, RuntimeState};

use crate::{
    i18n::{tr, tr_with},
    ipc::ConnectionState,
    settings::performance::rule_keys,
    theme::{self, Mirror as _},
};

/// The banner for `state`, or nothing while the Portal is connected. `on_retry` runs when the user presses Try Again,
/// which only the failed state offers.
pub fn connection_banner(
    state: ConnectionState,
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<AnyElement> {
    let (alert, retry) = match state {
        ConnectionState::Connected => return None,
        ConnectionState::Connecting => (
            Alert::info("connection-banner", tr("Portal.Connection.Connecting")),
            false,
        ),
        ConnectionState::Lost { .. } => (Alert::info("connection-banner", tr("Portal.Connection.Lost")), false),
        // Only the failure uses the error look: the destructive color is for what the user has to act on.
        ConnectionState::Failed => (Alert::error("connection-banner", tr("Portal.Connection.Failed")), true),
    };
    Some(
        theme::row()
            .w_full()
            .text_start()
            .px_4()
            .py_2()
            .gap_3()
            .items_center()
            .child(alert.flex_1())
            .when(retry, |row| {
                row.child(
                    Button::new("connection-retry")
                        .label(tr("Portal.Connection.TryAgain"))
                        .on_click(on_retry),
                )
            })
            .into_any_element(),
    )
}

/// The sentence of the rule banner (D-27): what the rule did and what holds the wallpaper, or nothing while no rule acts
/// or the service did not name the condition. The text comes only from the condition enum the service sends, through
/// fixed localized titles; nothing from a theme or a process enters it (T-04-151).
pub fn rule_banner_text(rule: RuleState, condition: Option<RuleCondition>) -> Option<SharedString> {
    let action_key = match rule {
        RuleState::None => return None,
        RuleState::Paused => "Portal.LibraryCard.Paused",
        RuleState::Closed => "Portal.LibraryCard.Closed",
    };
    let condition = tr(rule_keys(condition?).0);
    Some(tr_with(
        "Portal.PerformanceSettingPage.Banner",
        &[("action", &tr(action_key)), ("condition", &condition)],
    ))
}

/// The rule banner for the Performance tab (UI-SPEC E11): an info alert between the header and the content, full width,
/// 8 x 16 padding, wrapping its text. Nothing while no rule acts.
pub fn rule_banner(runtime: Option<&RuntimeState>) -> Option<AnyElement> {
    let runtime = runtime?;
    let text = rule_banner_text(runtime.rule, runtime.rule_condition)?;
    Some(
        theme::row()
            .w_full()
            .text_start()
            .px_4()
            .py_2()
            .child(Alert::info("rule-banner", text).flex_1())
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::RuleCondition;
    use sucrose_ipc::portal::RuleState;

    use super::rule_banner_text;

    #[test]
    fn banner_names_the_action_and_the_condition_and_promises_recovery() {
        assert_eq!(
            rule_banner_text(RuleState::Paused, Some(RuleCondition::Processor))
                .as_deref()
                .map(str::to_owned),
            Some("Paused: Processor Usage. Playback continues when it recovers.".to_owned())
        );
        assert_eq!(
            rule_banner_text(RuleState::Closed, Some(RuleCondition::Lock))
                .as_deref()
                .map(str::to_owned),
            Some("Closed: Session Lock. Playback continues when it recovers.".to_owned())
        );
    }

    #[test]
    fn banner_is_absent_without_an_active_rule_or_without_its_condition() {
        assert!(rule_banner_text(RuleState::None, None).is_none());
        assert!(rule_banner_text(RuleState::None, Some(RuleCondition::Memory)).is_none());
        assert!(rule_banner_text(RuleState::Paused, None).is_none());
    }

    #[test]
    fn banner_and_tray_name_the_same_condition_in_english() {
        // The tray tooltip uses RuleCondition::title; the banner uses the localized row title, which must read the same.
        for condition in RuleCondition::ORDER {
            let text = rule_banner_text(RuleState::Paused, Some(condition)).expect("a named condition has a banner");
            assert!(
                text.contains(condition.title()),
                "{text} does not name {}",
                condition.title()
            );
        }
    }
}
