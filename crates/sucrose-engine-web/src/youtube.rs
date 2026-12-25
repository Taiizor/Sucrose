//! What the web engines need for YouTube's own hosts: the Referer rule, and the script that hides YouTube's controls from
//! inside the player's frame ([`player_frame_script`]).
//!
//! The Referer rule (D-14, research Findings 12): the generated YouTube page is a real document on the
//! virtual origin, so the browser sends that origin as the Referer of the player's requests by itself; CEF and WebView2
//! still keep a small hook as a safety net that fills a Referer a request lacks, and this is the one rule they share. It
//! fills only a missing Referer, only for the player's own hosts, and only with the virtual origin (T-04-75). No OS code
//! and no unsafe.

use crate::{origin::ORIGIN, pages::GeneratedPage};

/// The hosts whose requests may get a Referer filled in, and whose frame may hide its controls: the YouTube player and its
/// privacy-enhanced twin. A subdomain of one of them counts; a host that merely ends in the same letters does not.
pub const YOUTUBE_HOSTS: [&str; 2] = ["youtube.com", "youtube-nocookie.com"];

/// The host of an `https` address (for a log line or a filter decision), lower case and without its user name, port or a trailing dot; `None` for any other
/// scheme or an address without a host. A backslash ends the authority as a slash does (a browser reads it so), so
/// `https://example.com\@www.youtube.com/` is the host `example.com`.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.get(..8).filter(|scheme| scheme.eq_ignore_ascii_case("https://"))?;
    let rest = &url[rest.len()..];
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = host.rsplit_once(':').map_or(host, |(name, port)| {
        if port.bytes().all(|byte| byte.is_ascii_digit()) {
            name
        } else {
            host
        }
    });
    let host = host.trim_end_matches('.');
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Whether `host` is one of [`YOUTUBE_HOSTS`] or a subdomain of one.
fn is_youtube_host(host: &str) -> bool {
    YOUTUBE_HOSTS
        .iter()
        .any(|known| host == *known || host.strip_suffix(known).is_some_and(|head| head.ends_with('.')))
}

/// The Referer to put on the request for `request_url`: the virtual origin when the request goes to a YouTube host over
/// https and has no Referer yet (`existing` is `None`), otherwise `None`. A Referer the request already carries is
/// never replaced, whatever it says.
#[must_use]
pub fn referer_for(request_url: &str, existing: Option<&str>) -> Option<String> {
    if existing.is_some() {
        return None;
    }
    https_host(request_url)
        .filter(|host| is_youtube_host(host))
        .map(|_| ORIGIN.to_owned())
}

/// The URL filters a web engine registers to see the requests [`referer_for`] applies to: each host of
/// [`YOUTUBE_HOSTS`] and its subdomains, https only (WebView2's `AddWebResourceRequestedFilter` matches the whole URL, and
/// `*.host` does not match the bare host).
#[must_use]
pub fn request_filters() -> Vec<String> {
    YOUTUBE_HOSTS
        .iter()
        .flat_map(|host| [format!("https://*.{host}/*"), format!("https://{host}/*")])
        .collect()
}

/// A script for every frame of the wallpaper of a YouTube theme, for an engine whose page cannot reach into the player's
/// frame: WKWebView has no switch that turns web security off, as CEF and WebView2 have. In the player's frame it hides
/// YouTube's title, controls and panels by the rules of the YouTube page itself; in every other frame it does nothing.
/// It acts as soon as the frame has a player, where the page waits for the player's word that it is ready.
#[must_use]
pub fn player_frame_script() -> String {
    player_frame_script_for(&YOUTUBE_HOSTS)
}

/// [`player_frame_script`] for a player's frame on `hosts` and their subdomains: with a host of its own a test of an
/// engine proves the script without asking YouTube.
///
/// The rules are the text of the page's two functions, so there is one source of them. In the page `document` is the
/// wallpaper, whose one `iframe` holds the player; here the frame is the document itself, so the functions get a
/// `document` whose `iframe` holds it. The player's frame is a direct child of the page and is served over https.
#[must_use]
pub fn player_frame_script_for(hosts: &[&str]) -> String {
    let hosts: Vec<String> = hosts.iter().map(|host| format!("'{host}'")).collect();
    format!(
        "(function () {{
if (window === window.top || window.parent !== window.top || location.protocol !== 'https:') {{ return; }}
var host = location.hostname.toLowerCase().replace(/\\.+$/, '');
var known = [{}].some(function (name) {{ return host === name || host.endsWith('.' + name); }});
if (!known) {{ return; }}
var customBody = null, customPlayer = null;
(function (document) {{
{}
{}
hideIframeElement();
}})({{ querySelector: function () {{ return {{ contentDocument: window.document }}; }} }});
}})();",
        hosts.join(", "),
        page_function("hideIframeElement"),
        page_function("SucroseHidePlayerSiblings"),
    )
}

/// The function `name` of the YouTube page, up to the brace that closes it at the start of a line.
fn page_function(name: &str) -> &'static str {
    const CLOSED: &str = "\n}";
    let html = GeneratedPage::YouTube.html();
    let text = html
        .find(&format!("function {name}("))
        .map(|start| &html[start..])
        .expect("the page is part of this binary and has the function (tests/youtube.rs)");
    let end = text.find(CLOSED).map_or(text.len(), |at| at + CLOSED.len());
    &text[..end]
}
