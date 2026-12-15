//! The About dialog (UI-05): the author's blurb, the product name, the version, when updates were last checked, a Check for Updates
//! button (it starts a check and opens the Update window, Round E) and the plain links. It has no partners; no donate entry,
//! GitHub sign-in or token field (D-020, D-023).

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _, button::Button, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use sucrose_ipc::portal::PortalRequest;

use super::{ABOUT_WIDTH, body, close_footer, link_row, update, urls};
use crate::{
    i18n::{isolated_value, tr},
    ipc::ServiceLink,
};

/// One link row: its element id, icon, the key of its title and the target.
struct AboutLink {
    id: &'static str,
    icon: IconName,
    title: &'static str,
    url: String,
}

/// The five links, in the legacy order; the release notes belong to this version.
fn links(version: &str) -> [AboutLink; 5] {
    [
        AboutLink {
            id: "about-release-notes",
            icon: IconName::NotebookText,
            title: "Portal.OtherAbout.Update.Notes",
            url: release_notes_url(version),
        },
        AboutLink {
            id: "about-contributors",
            icon: IconName::Users,
            title: "Portal.OtherAbout.Contributors",
            url: urls::CONTRIBUTORS.to_owned(),
        },
        AboutLink {
            id: "about-terms",
            icon: IconName::FileText,
            title: "Portal.OtherAbout.TermsOfService",
            url: urls::TERMS_OF_SERVICE.to_owned(),
        },
        AboutLink {
            id: "about-privacy",
            icon: IconName::Shield,
            title: "Portal.OtherAbout.PrivacyPolicy",
            url: urls::PRIVACY_POLICY.to_owned(),
        },
        AboutLink {
            id: "about-conduct",
            icon: IconName::ClipboardList,
            title: "Portal.OtherAbout.CodeOfConduct",
            url: urls::CODE_OF_CONDUCT.to_owned(),
        },
    ]
}

/// The page of the release notes of a version (the tag is `v{version}`, as in the legacy dialog).
pub fn release_notes_url(version: &str) -> String {
    format!("{}/v{version}", urls::RELEASE_TAG)
}

/// "Version: v{version}" in the current language; the legacy text carries a "{0}" placeholder.
///
/// The version is not isolated on its own in a right-to-left language (`i18n::isolated_value` says why): in every one of
/// the 25 languages it follows a "v", and as digits and dots after that letter it stays one left-to-right token with it,
/// which is how the legacy dialog drew it.
pub fn version_line(version: &str) -> String {
    tr("Portal.OtherAbout.Update").replace("{0}", version)
}

/// "Last Checked: {0}" in the current language with the time as one run of its own (legacy `Portal.OtherAbout.Update.Description`).
pub fn last_checked_line(time: &str) -> String {
    tr("Portal.OtherAbout.Update.Description").replace("{0}", &isolated_value(time))
}

/// The date and time of the last check as the line shows them, from the text the settings keep (`Update.Time`): `None` for no check
/// yet (empty, or the legacy minimum date), the ISO text of a legacy file as "date time", and any other text (the service writes
/// the local time in the user's own format) unchanged.
pub fn last_checked_text(stored: &str) -> Option<String> {
    let text = stored.trim();
    if text.is_empty() {
        return None;
    }
    match iso_parts(text) {
        Some((date, _)) if date.starts_with("0001-01-01") => None,
        Some((date, time)) => Some(format!("{date} {time}")),
        None => Some(text.to_owned()),
    }
}

/// The date and the time of day of an ISO text `YYYY-MM-DDTHH:MM:SS` that may go on with a fraction or an offset.
fn iso_parts(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 || !text.is_char_boundary(19) {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    let shaped = digits(0..4)
        && bytes[4] == b'-'
        && digits(5..7)
        && bytes[7] == b'-'
        && digits(8..10)
        && matches!(bytes[10], b'T' | b' ')
        && digits(11..13)
        && bytes[13] == b':'
        && digits(14..16)
        && bytes[16] == b':'
        && digits(17..19);
    let rest = &text[19..];
    let ends_well = rest.is_empty() || rest.starts_with(['.', '+', '-', 'Z']);
    (shaped && ends_well).then(|| (&text[..10], &text[11..19]))
}

/// Opens the About dialog.
pub fn open(link: ServiceLink, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, window, cx| {
        let version = crate::version_text();
        let muted = cx.theme().muted_foreground;
        let last_checked = update::last_checked(cx).and_then(|stored| last_checked_text(&stored));
        let link = link.clone();
        let intro = v_flex()
            .gap_2()
            .pb_2()
            .child(div().text_color(muted).text_sm().child(tr("Portal.OtherAbout.About")))
            .child(div().text_2xl().font_semibold().child(crate::window_title()))
            .child(
                div()
                    .debug_selector(|| "about-version".to_string())
                    .text_sm()
                    .child(version_line(&version)),
            )
            .when_some(last_checked, |column, time| {
                column.child(
                    div()
                        .debug_selector(|| "about-last-checked".to_string())
                        .text_sm()
                        .text_color(muted)
                        .child(last_checked_line(&time)),
                )
            })
            .child(
                // The wrapper gives the view tests the button's bounds and keeps it as wide as its label.
                div()
                    .flex_none()
                    .self_start()
                    .pt_1()
                    .debug_selector(|| "about-check-updates".to_string())
                    .child(
                        Button::new("about-check-updates")
                            .outline()
                            .icon(IconName::RefreshCw)
                            .label(tr("Portal.OtherAbout.CheckForUpdates"))
                            .on_click(move |_, window, cx| {
                                // About gives way to the Update window; the check starts as it opens.
                                link.send(PortalRequest::CheckForUpdates);
                                window.close_dialog(cx);
                                update::open_modal(link.clone(), window, cx);
                            }),
                    ),
            )
            .into_any_element();
        let rows = std::iter::once(intro).chain(
            links(&version)
                .into_iter()
                .map(|link| link_row(link.id, link.icon, tr(link.title), None, link.url, true, cx)),
        );
        dialog
            .title(tr("Portal.OtherAbout.Title"))
            .w(px(ABOUT_WIDTH))
            .child(body(window, rows))
            .footer(close_footer(tr("Portal.OtherAbout.Close")))
    });
}

#[cfg(test)]
mod tests {
    use super::{links, release_notes_url, version_line};

    use gpui_kit::{
        AppContext as _, Context, Modifiers, Render, TestAppContext, VisualTestContext, Window, base::Root, div, px,
        size,
    };
    use sucrose_core::language::{Language, Source};
    use sucrose_ipc::portal::PortalRequest;

    use super::last_checked_text;
    use crate::{i18n, ipc::ServiceLink, theme};

    /// The root of a test window: the dialogs open over it.
    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
            div()
        }
    }

    /// A window in English with About open, the update time the Portal knows set to `stored`, and the requests it sends.
    fn about_window<'a>(
        stored: &str,
        cx: &'a mut TestAppContext,
    ) -> (&'a mut VisualTestContext, crossbeam_channel::Receiver<PortalRequest>) {
        cx.update(gpui_kit::init);
        cx.update(theme::install);
        cx.update(|cx| {
            i18n::apply_language(Language::from_code("EN").expect("English"), Source::Settings, cx);
            crate::dialogs::update::remember_time(stored, cx);
        });
        let (link, requests) = ServiceLink::recording();
        let (_, window) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| Host), window, cx));
        window.simulate_resize(size(px(900.), px(900.)));
        window.update(|window, cx| super::open(link, window, cx));
        settle(window);
        (window, requests)
    }

    fn settle(window: &mut VisualTestContext) {
        window.run_until_parked();
        window.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        window.run_until_parked();
        window.update(|window, cx| {
            _ = window.draw(cx);
        });
    }

    #[gpui_kit::test]
    fn about_shows_last_checked_and_check_for_updates_sends_the_request(cx: &mut TestAppContext) {
        let (window, requests) = about_window("2026-12-15T03:11:09.1234567", cx);
        i18n::test_log::start();
        settle(window);
        let line = window
            .debug_bounds("about-last-checked")
            .expect("the Last Checked line");
        let version = window.debug_bounds("about-version").expect("the version line");
        assert!(version.bottom() <= line.top(), "Last Checked is under the version line");
        let log = i18n::test_log::take();
        assert!(
            log.iter().any(|(key, _)| key == "Portal.OtherAbout.Update.Description"),
            "the legacy text of the line is used"
        );
        assert!(window.debug_bounds("update-icon").is_none(), "no update window yet");
        // Check for Updates asks the service for a check and opens the Update window, in place of About.
        let at = window.debug_bounds("about-check-updates").expect("the button").center();
        window.simulate_click(at, Modifiers::none());
        settle(window);
        assert_eq!(
            requests.try_iter().collect::<Vec<_>>(),
            [PortalRequest::CheckForUpdates]
        );
        assert!(
            window.debug_bounds("update-icon").is_some(),
            "the Update window is open"
        );
        assert!(window.debug_bounds("about-check-updates").is_none(), "About is closed");
    }

    #[gpui_kit::test]
    fn about_shows_no_last_checked_line_for_the_legacy_minimum(cx: &mut TestAppContext) {
        for stored in ["0001-01-01T00:00:00", "", "  "] {
            let (window, _requests) = about_window(stored, cx);
            assert!(window.debug_bounds("about-last-checked").is_none(), "{stored:?}");
            assert!(window.debug_bounds("about-version").is_some(), "{stored:?}");
            assert!(window.debug_bounds("about-check-updates").is_some(), "{stored:?}");
        }
    }

    #[test]
    fn about_last_checked_text_is_the_stored_time_as_local_text() {
        // The legacy file's ISO text becomes a date and a time; a text the service wrote in the user's own format stays as it is.
        assert_eq!(
            last_checked_text("2026-12-15T03:11:09.1234567").as_deref(),
            Some("2026-12-15 03:11:09")
        );
        assert_eq!(
            last_checked_text("2026-12-15T03:11:09+03:00").as_deref(),
            Some("2026-12-15 03:11:09")
        );
        assert_eq!(
            last_checked_text("15.12.2026 03:11:09").as_deref(),
            Some("15.12.2026 03:11:09")
        );
        assert_eq!(
            last_checked_text(" 12/15/2026 3:11 AM ").as_deref(),
            Some("12/15/2026 3:11 AM")
        );
        for none in ["0001-01-01T00:00:00", "0001-01-01T00:00:00.0000000", "", "   "] {
            assert_eq!(last_checked_text(none), None, "{none:?}");
        }
        // Not an ISO text after all: unchanged.
        assert_eq!(last_checked_text("2026-12-15Tnoon").as_deref(), Some("2026-12-15Tnoon"));
    }

    #[test]
    fn the_release_notes_belong_to_the_running_version() {
        assert_eq!(
            release_notes_url("26.11.22.1"),
            "https://github.com/Taiizor/Sucrose/releases/tag/v26.11.22.1"
        );
    }

    #[test]
    fn the_version_line_names_the_version_once() {
        assert_eq!(version_line("26.11.22.1"), "Version: v26.11.22.1");
    }

    #[test]
    fn rtl_the_version_stays_one_token_with_its_v() {
        // The sentence is one right-to-left run and the version continues the "v" inside it, with no isolate between
        // the two: an isolate there would be drawn on the far side of the "v".
        for (locale, text) in [("ar", "الإصدار: v26.11.22.1"), ("he", "גרסה: v26.11.22.1")] {
            crate::i18n::test_log::set_locale(locale);
            assert_eq!(
                version_line("26.11.22.1"),
                format!("\u{202B}{text}\u{202C}"),
                "{locale}"
            );
        }
        crate::i18n::test_log::set_locale("en");
        // Every language has the "v" right before the placeholder, which is what keeps the version in place.
        for language in sucrose_core::language::ALL {
            let template = rust_i18n::t!("Portal.OtherAbout.Update", locale = language.locale());
            assert!(template.contains("v{0}"), "{}: {template}", language.code());
        }
    }

    #[test]
    fn about_has_the_five_links_and_no_update_or_partner_row() {
        let rows = links("1.2.3.4");
        assert_eq!(rows.len(), 5);
        for row in &rows {
            assert!(row.url.starts_with("https://"), "{}", row.url);
            assert_ne!(
                rust_i18n::t!(row.title, locale = "en"),
                row.title,
                "{} has no text",
                row.title
            );
            for forbidden in ["Partners", "Update.Description"] {
                assert!(!row.title.contains(forbidden), "{}", row.title);
            }
        }
    }
}
