//! The shared Restart wallpapers prompt (UI-SPEC "Restart prompt", E12, D-17). A setting that a renderer reads only when it
//! starts (the certificate switch, the CEF arguments, Hardware Acceleration, the WebView2 SmartScreen switch) is saved first; when a wallpaper that reads it
//! runs, this dialog asks whether to restart those wallpapers now. Restart now restarts only the wallpapers on the
//! affected engines, Later, Escape and a click outside keep the saved change for the next start. Nothing here restarts
//! anything by itself.

use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::*;
use sucrose_core::settings::EngineType;
use sucrose_ipc::portal::PortalRequest;

use super::{DIALOG_WIDTH, body, footer};
use crate::{
    i18n::{tr, tr_with},
    ipc::ServiceLink,
    settings::wallpaper::engine_label_key,
};

/// The engines in the order the prompt names them: the web engines first, as the settings page lists them.
const ENGINE_ORDER: [EngineType; 8] = [
    EngineType::WebViewLive,
    EngineType::CefSharpLive,
    EngineType::MpvPlayerLive,
    EngineType::VlcPlayerLive,
    EngineType::NebulaLive,
    EngineType::VexanaLive,
    EngineType::XavierLive,
    EngineType::AuroraLive,
];

/// A setting that raises the prompt: one a renderer reads when it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartSetting {
    /// The user's switches of one web engine; only wallpapers on that engine read them.
    Arguments(EngineType),
    /// Allow invalid certificates; both web engines read it.
    Certificates,
    /// Hardware Acceleration; every engine reads it.
    HardwareAcceleration,
    /// The WebView2 SmartScreen switch (D-041); only WebView2 wallpapers read it.
    SmartScreen,
    /// Default Developer Tools; both web engines read it.
    DeveloperMode,
    /// The debugging port; both web engines read it.
    DeveloperPort,
}

impl RestartSetting {
    /// Whether a wallpaper on `engine` reads this setting when it starts.
    pub fn read_by(self, engine: EngineType) -> bool {
        match self {
            Self::Arguments(own) => engine == own,
            Self::Certificates | Self::DeveloperMode | Self::DeveloperPort => {
                matches!(engine, EngineType::WebViewLive | EngineType::CefSharpLive)
            }
            Self::SmartScreen => engine == EngineType::WebViewLive,
            Self::HardwareAcceleration => true,
        }
    }

    /// The key of the text that names the setting in the body ("The certificate setting").
    fn key(self) -> &'static str {
        match self {
            Self::Arguments(_) => "Portal.RestartPrompt.Setting.Arguments",
            Self::Certificates => "Portal.RestartPrompt.Setting.Certificates",
            Self::HardwareAcceleration => "Portal.RestartPrompt.Setting.HardwareAcceleration",
            Self::SmartScreen => "Portal.RestartPrompt.Setting.SmartScreen",
            Self::DeveloperMode => "Portal.RestartPrompt.Setting.DeveloperMode",
            Self::DeveloperPort => "Portal.RestartPrompt.Setting.DeveloperPort",
        }
    }
}

/// The engines among `running` whose wallpapers read `setting`, each once, in the order the prompt names them.
pub fn affected_engines(setting: RestartSetting, running: &[EngineType]) -> Vec<EngineType> {
    ENGINE_ORDER
        .into_iter()
        .filter(|engine| running.contains(engine) && setting.read_by(*engine))
        .collect()
}

/// Whether a committed change raises the prompt: the committed value differs from the stored one and at least one
/// wallpaper that reads the setting runs (E12: repeat and nothing-affected rows).
pub fn should_prompt<T: PartialEq>(setting: RestartSetting, committed: &T, stored: &T, running: &[EngineType]) -> bool {
    committed != stored && !affected_engines(setting, running).is_empty()
}

/// The engines as the body names them on the OS `os`: "CEF", "WebView2 and CEF" ("WKWebView and CEF" on macOS), "A, B and
/// C". The built-in Gif engines share a label, which is named once.
pub fn engines_text(engines: &[EngineType], os: &str) -> String {
    let mut names: Vec<String> = Vec::new();
    for engine in engines {
        let name = tr(engine_label_key(*engine, os)).to_string();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    match names.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [head @ .., last] => tr_with(
            "Portal.RestartPrompt.Engines.Both",
            &[("first", &head.join(", ")), ("second", last)],
        )
        .to_string(),
    }
}

/// The body of the prompt: "The certificate setting applies when the CEF wallpapers restart."
pub fn prompt_text(setting: RestartSetting, engines: &[EngineType], os: &str) -> String {
    tr_with(
        "Portal.RestartPrompt.Body",
        &[("setting", &tr(setting.key())), ("engines", &engines_text(engines, os))],
    )
    .to_string()
}

/// Opens the prompt for `setting`; `engines` are the affected engines (see [`affected_engines`]). Restart now sends the
/// restart for exactly those engines and closes the dialog; Later closes it. Escape and a click outside mean Later, and
/// the dialog layer returns the focus to the control that raised it.
pub fn open_restart_prompt(
    setting: RestartSetting,
    engines: Vec<EngineType>,
    link: ServiceLink,
    window: &mut Window,
    cx: &mut App,
) {
    let text = prompt_text(setting, &engines, std::env::consts::OS);
    let restart_focus = cx.focus_handle();
    let focus_on_open = restart_focus.clone();
    window.open_dialog(cx, move |dialog, window, _cx| {
        let link = link.clone();
        let engines = engines.clone();
        let (enter_focus, enter_link, enter_engines) = (restart_focus.clone(), link.clone(), engines.clone());
        dialog
            .title(tr("Portal.RestartPrompt.Title"))
            .w(px(DIALOG_WIDTH))
            .child(body(window, [div().text_sm().child(text.clone()).into_any_element()]))
            // The dialog binds Enter to its own confirm action, which the focused button never sees: without this the
            // default only closes the dialog, so Enter on the focused Restart now would act as Later. Enter restarts
            // only while Restart now holds the focus; with the focus elsewhere it is Later.
            .on_ok(move |_, window, cx| {
                let restart = enter_focus.is_focused(window);
                window.close_dialog(cx);
                if restart {
                    enter_link.send(PortalRequest::RestartWallpapers {
                        engines: enter_engines.clone(),
                    });
                }
                false
            })
            .footer(
                footer()
                    .child(
                        Button::new("restart-later")
                            .outline()
                            .label(tr("Portal.RestartPrompt.Later"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("restart-now")
                            .primary()
                            .label(tr("Portal.RestartPrompt.Now"))
                            .track_focus(&restart_focus)
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                link.send(PortalRequest::RestartWallpapers {
                                    engines: engines.clone(),
                                });
                            }),
                    ),
            )
    });
    // Restart now is the focused button when the dialog opens (UI-SPEC).
    window.focus(&focus_on_open, cx);
}

#[cfg(test)]
mod tests {
    use sucrose_core::settings::EngineType::{CefSharpLive, MpvPlayerLive, NebulaLive, VexanaLive, WebViewLive};
    use sucrose_ipc::portal::PortalRequest;

    use super::{RestartSetting, affected_engines, engines_text, open_restart_prompt, prompt_text, should_prompt};

    /// Opens the prompt in a window and returns the window with the requests the dialog sends.
    fn prompt_window(
        cx: &mut gpui_kit::TestAppContext,
    ) -> (
        &mut gpui_kit::VisualTestContext,
        crossbeam_channel::Receiver<PortalRequest>,
    ) {
        use gpui_kit::{AppContext as _, Context, IntoElement, Render, Window, base::Root, div, px, size};

        struct Host;
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }
        cx.update(gpui_kit::init);
        cx.update(crate::theme::install);
        let (link, requests) = crate::ipc::ServiceLink::recording();
        let (_, window) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            Root::new(host, window, cx)
        });
        window.simulate_resize(size(px(700.), px(900.)));
        window.update(|window, cx| {
            open_restart_prompt(RestartSetting::Certificates, vec![CefSharpLive], link, window, cx);
        });
        settle(window);
        (window, requests)
    }

    fn settle(window: &mut gpui_kit::VisualTestContext) {
        window.run_until_parked();
        window.executor().advance_clock(std::time::Duration::from_secs(1));
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        window.run_until_parked();
    }

    fn dialog_open(window: &mut gpui_kit::VisualTestContext) -> bool {
        use gpui_kit::component::WindowExt as _;
        settle(window);
        window.update(|window, cx| window.has_active_dialog(cx))
    }

    /// WR-21: Enter on the focused Restart now restarts (it used to close the dialog as Later).
    #[gpui_kit::test]
    fn restart_enter_on_the_focused_restart_now_sends_the_restart(cx: &mut gpui_kit::TestAppContext) {
        let (window, requests) = prompt_window(cx);
        window.simulate_keystrokes("enter");
        assert!(!dialog_open(window), "Enter closes the dialog");
        assert_eq!(
            requests.try_iter().collect::<Vec<_>>(),
            vec![PortalRequest::RestartWallpapers {
                engines: vec![CefSharpLive]
            }]
        );
    }

    /// WR-21: with the focus off Restart now, Enter is Later: it closes and sends nothing.
    #[gpui_kit::test]
    fn restart_enter_with_the_focus_elsewhere_is_later(cx: &mut gpui_kit::TestAppContext) {
        let (window, requests) = prompt_window(cx);
        window.simulate_keystrokes("shift-tab");
        window.simulate_keystrokes("enter");
        assert!(!dialog_open(window));
        assert!(
            requests.try_iter().next().is_none(),
            "no restart without Restart now focused"
        );
    }

    /// Escape is Later.
    #[gpui_kit::test]
    fn restart_escape_sends_nothing(cx: &mut gpui_kit::TestAppContext) {
        let (window, requests) = prompt_window(cx);
        window.simulate_keystrokes("escape");
        assert!(!dialog_open(window));
        assert!(requests.try_iter().next().is_none());
    }

    #[test]
    fn restart_the_body_names_the_setting_and_the_engines() {
        assert_eq!(
            prompt_text(RestartSetting::Certificates, &[CefSharpLive], "windows"),
            "The certificate setting applies when the CEF wallpapers restart."
        );
        assert_eq!(
            prompt_text(RestartSetting::Certificates, &[WebViewLive, CefSharpLive], "windows"),
            "The certificate setting applies when the WebView2 and CEF wallpapers restart."
        );
        assert_eq!(
            prompt_text(RestartSetting::Arguments(CefSharpLive), &[CefSharpLive], "windows"),
            "The new arguments applies when the CEF wallpapers restart."
        );
        assert_eq!(
            prompt_text(RestartSetting::HardwareAcceleration, &[MpvPlayerLive], "windows"),
            "The hardware acceleration setting applies when the mpv wallpapers restart."
        );
    }

    #[test]
    fn restart_three_engines_are_listed_with_commas_and_the_built_in_gif_engines_once() {
        assert_eq!(
            engines_text(&[WebViewLive, CefSharpLive, MpvPlayerLive], "windows"),
            "WebView2, CEF and mpv"
        );
        assert_eq!(
            engines_text(&[VexanaLive, VexanaLive], "windows"),
            engines_text(&[VexanaLive], "windows")
        );
        assert_eq!(engines_text(&[], "windows"), "");
    }

    #[test]
    fn restart_only_the_engines_that_read_the_setting_are_affected_in_a_fixed_order() {
        let running = [MpvPlayerLive, CefSharpLive, WebViewLive, CefSharpLive];

        assert_eq!(
            affected_engines(RestartSetting::Certificates, &running),
            [WebViewLive, CefSharpLive],
            "the certificate switch is read by the web engines, each named once"
        );
        assert_eq!(
            affected_engines(RestartSetting::HardwareAcceleration, &running),
            [WebViewLive, CefSharpLive, MpvPlayerLive]
        );
        assert_eq!(
            affected_engines(RestartSetting::Arguments(CefSharpLive), &running),
            [CefSharpLive],
            "the CEF arguments restart only the CEF wallpapers"
        );
        assert!(affected_engines(RestartSetting::Certificates, &[MpvPlayerLive, NebulaLive]).is_empty());
    }

    #[test]
    fn restart_webview2_arguments_name_only_the_webview2_wallpapers() {
        let running = [CefSharpLive, WebViewLive, MpvPlayerLive];

        assert_eq!(
            affected_engines(RestartSetting::Arguments(WebViewLive), &running),
            [WebViewLive]
        );
        assert_eq!(
            prompt_text(RestartSetting::Arguments(WebViewLive), &[WebViewLive], "windows"),
            "The new arguments applies when the WebView2 wallpapers restart."
        );
        assert_eq!(engines_text(&[WebViewLive], "windows"), "WebView2");
        assert_eq!(engines_text(&[CefSharpLive], "windows"), "CEF");
        assert_eq!(
            engines_text(&[WebViewLive, CefSharpLive], "windows"),
            "WebView2 and CEF"
        );
        assert!(should_prompt(
            RestartSetting::Arguments(WebViewLive),
            &vec![1],
            &vec![2],
            &running
        ));
        assert!(
            !should_prompt(
                RestartSetting::Arguments(WebViewLive),
                &vec![1],
                &vec![2],
                &[CefSharpLive, MpvPlayerLive]
            ),
            "no WebView2 wallpaper runs: no prompt, the change applies at the next start"
        );
    }

    #[test]
    fn restart_the_smartscreen_setting_names_only_the_webview2_wallpapers() {
        let running = [MpvPlayerLive, CefSharpLive, WebViewLive, CefSharpLive];

        assert_eq!(affected_engines(RestartSetting::SmartScreen, &running), [WebViewLive]);
        assert!(!should_prompt(
            RestartSetting::SmartScreen,
            &true,
            &false,
            &[CefSharpLive, MpvPlayerLive]
        ));
        assert!(!should_prompt(RestartSetting::SmartScreen, &true, &true, &running));
        assert!(should_prompt(RestartSetting::SmartScreen, &true, &false, &running));
        assert_eq!(
            prompt_text(RestartSetting::SmartScreen, &[WebViewLive], "windows"),
            "The SmartScreen setting applies when the WebView2 wallpapers restart."
        );
    }

    #[test]
    fn restart_the_prompt_needs_a_changed_value_and_a_running_wallpaper_that_reads_it() {
        let running = [CefSharpLive];

        assert!(should_prompt(RestartSetting::Certificates, &true, &false, &running));
        assert!(
            !should_prompt(RestartSetting::Certificates, &true, &true, &running),
            "a committed value equal to the stored one raises nothing"
        );
        assert!(
            !should_prompt(RestartSetting::Certificates, &true, &false, &[]),
            "nothing runs: the change applies at the next start"
        );
        assert!(
            !should_prompt(RestartSetting::Certificates, &true, &false, &[MpvPlayerLive]),
            "a player does not read the certificate switch"
        );
        assert!(should_prompt(
            RestartSetting::HardwareAcceleration,
            &false,
            &true,
            &[MpvPlayerLive]
        ));
        assert!(!should_prompt(
            RestartSetting::Arguments(CefSharpLive),
            &vec![1],
            &vec![1],
            &running
        ));
    }

    #[test]
    fn restart_the_developer_settings_prompt_only_while_a_web_engine_wallpaper_runs() {
        for setting in [RestartSetting::DeveloperMode, RestartSetting::DeveloperPort] {
            assert!(should_prompt(setting, &true, &false, &[CefSharpLive]), "{setting:?}");
            assert!(should_prompt(setting, &true, &false, &[WebViewLive]), "{setting:?}");
            assert!(
                !should_prompt(setting, &true, &false, &[MpvPlayerLive, NebulaLive]),
                "{setting:?}: a player has no developer tools"
            );
            assert!(!should_prompt(setting, &true, &false, &[]), "{setting:?}: nothing runs");
            assert!(
                !should_prompt(setting, &true, &true, &[CefSharpLive]),
                "{setting:?}: an unchanged value raises nothing"
            );
        }
        assert!(should_prompt(
            RestartSetting::DeveloperPort,
            &9222_u16,
            &0,
            &[CefSharpLive]
        ));
        assert!(!should_prompt(
            RestartSetting::DeveloperPort,
            &9222_u16,
            &9222,
            &[CefSharpLive]
        ));
    }

    #[test]
    fn restart_prompt_names_wkwebview_on_macos() {
        assert_eq!(engines_text(&[WebViewLive], "macos"), "WKWebView");
        assert_eq!(engines_text(&[CefSharpLive], "macos"), "CEF");
        assert_eq!(engines_text(&[WebViewLive, CefSharpLive], "macos"), "WKWebView and CEF");
        assert_eq!(
            prompt_text(RestartSetting::Certificates, &[WebViewLive, CefSharpLive], "macos"),
            "The certificate setting applies when the WKWebView and CEF wallpapers restart."
        );
        for os in ["windows", "linux"] {
            assert_eq!(engines_text(&[WebViewLive], os), "WebView2", "{os}");
        }
    }
}
