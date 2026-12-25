//! The Referer rule of the YouTube hosts: a missing Referer is filled with the virtual origin for the player's own hosts, and
//! nothing else is ever touched. And the script that hides YouTube's controls from inside the player's frame.

use sucrose_engine_web::{
    origin::ORIGIN,
    pages::GeneratedPage,
    youtube::{YOUTUBE_HOSTS, player_frame_script, player_frame_script_for, referer_for, request_filters},
};

#[test]
fn the_youtube_hosts_are_the_player_and_its_privacy_enhanced_twin() {
    assert_eq!(YOUTUBE_HOSTS, ["youtube.com", "youtube-nocookie.com"]);
}

#[test]
fn a_missing_referer_is_the_virtual_origin_for_a_youtube_request() {
    for url in [
        "https://www.youtube.com/embed/x",
        "https://www.youtube.com/iframe_api",
        "https://youtube.com/",
        "https://m.youtube.com/watch?v=x",
        "https://www.youtube-nocookie.com/embed/x?autoplay=1",
        "https://youtube-nocookie.com/embed/x",
        "https://WWW.YouTube.COM/embed/x",
        "https://www.youtube.com:443/embed/x",
        "https://www.youtube.com./embed/x",
    ] {
        assert_eq!(referer_for(url, None).as_deref(), Some(ORIGIN), "{url}");
    }
}

#[test]
fn a_referer_the_request_already_carries_is_never_replaced() {
    assert_eq!(
        referer_for("https://www.youtube.com/embed/x", Some("https://example.com/")),
        None
    );
    assert_eq!(referer_for("https://www.youtube.com/embed/x", Some(ORIGIN)), None);
    assert_eq!(referer_for("https://www.youtube.com/embed/x", Some("")), None);
}

#[test]
fn a_host_outside_the_youtube_list_is_never_touched() {
    for url in [
        "https://example.com/",
        "https://notyoutube.com/",
        "https://youtube.com.example.com/",
        "https://example.com/youtube.com/",
        "https://example.com/?next=https://www.youtube.com/",
        "https://youtube.com@example.com/",
        "https://example.com\\@www.youtube.com/",
        "https://www.youtube.com.evil/",
        "https://youtube-nocookie.com.evil/",
        "https://sucrose.wallpaper.engine/YouTubeContent.html",
        "http://www.youtube.com/embed/x",
        "ftp://www.youtube.com/",
        "www.youtube.com/embed/x",
        "",
    ] {
        assert_eq!(referer_for(url, None), None, "{url}");
    }
}

#[test]
fn the_request_filters_cover_the_hosts_and_their_subdomains_over_https_only() {
    assert_eq!(
        request_filters(),
        [
            "https://*.youtube.com/*",
            "https://youtube.com/*",
            "https://*.youtube-nocookie.com/*",
            "https://youtube-nocookie.com/*",
        ]
    );
}

/// The text only: what the script does in a frame of another origin is checked by `tests/macos_page.rs` of
/// sucrose-engine-webkit on a Mac.
#[test]
fn the_player_frame_script_acts_only_in_a_frame_of_youtube_that_the_page_holds() {
    let script = player_frame_script();
    let lines: Vec<&str> = script.lines().collect();

    // In this order, before anything of the rules: the page itself, a frame inside a frame, another scheme and another
    // host are left alone.
    assert_eq!(
        lines[..6],
        [
            "(function () {",
            "if (window === window.top || window.parent !== window.top || location.protocol !== 'https:') { return; }",
            "var host = location.hostname.toLowerCase().replace(/\\.+$/, '');",
            "var known = ['youtube.com', 'youtube-nocookie.com'].some(function (name) { return host === name || \
             host.endsWith('.' + name); });",
            "if (!known) { return; }",
            "var customBody = null, customPlayer = null;",
        ]
    );
    for host in YOUTUBE_HOSTS {
        assert!(
            script.contains(&format!("'{host}'")),
            "{host} is one of the hosts of the Referer rule"
        );
    }
    assert_eq!(
        player_frame_script_for(&["127.0.0.1"]).replace("'127.0.0.1'", "'youtube.com', 'youtube-nocookie.com'"),
        script,
        "a test's own host changes the hosts and nothing else"
    );
}

/// One source of the rules: what hides YouTube's controls is the text of the page's own functions, which CEF and WebView2
/// run in the page. They get at the player only through the page's `iframe`, and the script stands in for that alone.
#[test]
fn the_player_frame_script_hides_by_the_functions_of_the_youtube_page() {
    let html = GeneratedPage::YouTube.html();
    let script = player_frame_script();
    let start = script
        .find("(function (document) {\n")
        .expect("the stand-in for the page");
    let end = script
        .find("\nhideIframeElement();\n})({ querySelector: function () { return { contentDocument: window.document }; } });")
        .expect("the rules run in the frame's own document");
    let rules = &script[start + "(function (document) {\n".len()..end];

    let (hide, siblings) = rules
        .split_once("\n}\nfunction SucroseHidePlayerSiblings(")
        .expect("the two functions");
    let (hide, siblings) = (
        format!("{hide}\n}}"),
        format!("function SucroseHidePlayerSiblings({siblings}"),
    );
    assert!(hide.starts_with("function hideIframeElement() {"), "{hide}");
    for function in [&hide, &siblings] {
        assert!(html.contains(function.as_str()), "the page's own text: {function}");
        assert!(function.ends_with("\n}"), "whole: {function}");
        assert_eq!(
            function.matches('{').count(),
            function.matches('}').count(),
            "whole: {function}"
        );
    }

    // The bare name `document` is the wallpaper page: only the way to its frame may use it.
    let bare: Vec<&str> = rules
        .match_indices("document")
        .filter(|(at, _)| !rules[..*at].ends_with(|before: char| before == '.' || before.is_alphanumeric()))
        .map(|(at, _)| rules[at..].split(',').next().unwrap_or_default())
        .collect();
    assert_eq!(bare, [r#"document.querySelector("iframe")"#]);
}
