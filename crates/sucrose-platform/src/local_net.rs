//! Which address lies in the home network, and when a block of it is believed (06-71, D-18, D-65 (8)). macOS 15 and
//! newer ask before a program reaches a device of the home network, and a refusal looks like a device that is off. The
//! rules here are the same on every OS; only macOS has something to look at ([`Platform::look_at_local_network`]).
//! Nothing here logs: an address of the home network is never written anywhere.
//!
//! [`Platform::look_at_local_network`]: crate::Platform::look_at_local_network

use std::{
    net::{Ipv4Addr, Ipv6Addr},
    time::{Duration, Instant},
};

/// The one connection and what macOS says of it.
#[cfg(target_os = "macos")]
#[path = "os_macos/local_network.rs"]
mod connection;

/// How long macOS's answer "local network denied" has to last before it is believed (D-65 (8)).
pub const SECOND_LOOK: Duration = Duration::from_secs(20);

/// The host and the port of `address` when it is a `http` or `https` address of a device in the home network, else
/// `None`.
pub fn lan_target(address: &str) -> Option<(String, u16)> {
    let (scheme, rest) = address.split_once("://")?;
    let default = if scheme.eq_ignore_ascii_case("http") {
        80
    } else if scheme.eq_ignore_ascii_case("https") {
        443
    } else {
        return None;
    };
    // The engines read a backslash of such an address as a slash.
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let authority = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let (host, port) = if let Some(literal) = authority.strip_prefix('[') {
        let (inside, after) = literal.split_once(']')?;
        let port = match after {
            "" => None,
            after => Some(after.strip_prefix(':')?),
        };
        (home_ipv6(inside)?, port)
    } else {
        let (name, port) = authority
            .split_once(':')
            .map_or((authority, None), |(name, port)| (name, Some(port)));
        (home_name(name)?, port)
    };
    let port = match port {
        None | Some("") => default,
        Some(digits) if digits.bytes().all(|byte| byte.is_ascii_digit()) => {
            digits.parse().ok().filter(|port| *port != 0)?
        }
        Some(_) => return None,
    };
    Some((host, port))
}

/// The host of the text between the brackets of an address, when it is a unique local or a link local one. A zone
/// (`%25en0`) stays with it.
fn home_ipv6(inside: &str) -> Option<String> {
    let (address, zone) = match inside.split_once('%') {
        Some((address, zone)) => (address, Some(zone.strip_prefix("25").unwrap_or(zone))),
        None => (inside, None),
    };
    let parsed: Ipv6Addr = address.parse().ok()?;
    let home =
        parsed.is_unique_local() || parsed.is_unicast_link_local() || parsed.to_ipv4_mapped().is_some_and(home_ipv4);
    home.then(|| zone.map_or_else(|| address.to_owned(), |zone| format!("{address}%{zone}")))
}

/// The private ranges (10/8, 172.16/12, 192.168/16) and the link local one (169.254/16).
fn home_ipv4(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local()
}

/// The host of `name` when it is a private IPv4 address, a name ending in `.local` or a name without a dot, in lower
/// case and without a dot at its end.
fn home_name(name: &str) -> Option<String> {
    let name = name.strip_suffix('.').unwrap_or(name).to_ascii_lowercase();
    let plain = |label: &str| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    if !name.split('.').all(plain) {
        return None;
    }
    if let Ok(address) = name.parse::<Ipv4Addr>() {
        return home_ipv4(address).then_some(name);
    }
    // A browser reads a name whose last part is a number as an IPv4 address written another way.
    let last = name.rsplit('.').next().unwrap_or_default();
    let number = last.bytes().all(|byte| byte.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if number || name == "localhost" || name.ends_with(".localhost") {
        return None;
    }
    (!name.contains('.') || name.ends_with(".local")).then_some(name)
}

/// What the network said about the one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// The path is not usable because macOS denies the local network.
    Denied,
    /// The connection was made.
    Ready,
    /// The network answered otherwise: refused, reset, unreachable.
    Refused,
    /// Nothing was said in the time the connection is given.
    TimedOut,
    /// The path is not usable for another reason, or nothing tells why.
    Unknown,
}

/// [`Platform::look_at_local_network`](crate::Platform::look_at_local_network): macOS is looked at, and everywhere
/// else `done` gets a no at once.
pub(crate) fn look(host: &str, port: u16, done: Box<dyn FnOnce(bool) + Send>) {
    #[cfg(target_os = "macos")]
    connection::look(host, port, done);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (host, port);
        done(false);
    }
}

/// What follows a [`Sign`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Nothing.
    Wait,
    /// Look at the connection again after this time.
    LookAgain(Duration),
    /// macOS keeps Sucrose from the address.
    Blocked,
    /// Nothing tells that it does.
    NotBlocked,
}

/// Follows the signs of one connection: a block is believed only when macOS says so twice, [`SECOND_LOOK`] apart, and
/// one answer is given.
#[derive(Debug, Default)]
pub struct BlockWatch {
    first: Option<Instant>,
    answered: bool,
}

impl BlockWatch {
    /// What follows `sign`, seen at `now`.
    pub fn see(&mut self, sign: Sign, now: Instant) -> Next {
        if self.answered {
            return Next::Wait;
        }
        match (sign, self.first) {
            (Sign::Denied, None) => {
                self.first = Some(now);
                Next::LookAgain(SECOND_LOOK)
            }
            (Sign::Denied, Some(first)) if now.saturating_duration_since(first) < SECOND_LOOK => Next::Wait,
            _ => {
                self.answered = true;
                // "Denied" reaches this only when it has lasted.
                if sign == Sign::Denied {
                    Next::Blocked
                } else {
                    Next::NotBlocked
                }
            }
        }
    }

    /// Whether the network has said "denied" already: then the second look decides and no time limit does.
    #[must_use]
    pub fn saw_denied(&self) -> bool {
        self.first.is_some()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{BlockWatch, Next, SECOND_LOOK, Sign, lan_target};
    use std::time::{Duration, Instant};

    #[test]
    fn only_addresses_of_the_home_network_are_looked_at() {
        for (address, host, port) in [
            ("http://10.0.0.1", "10.0.0.1", 80),
            ("http://10.255.255.254/lovelace", "10.255.255.254", 80),
            ("http://172.16.0.1:8123/", "172.16.0.1", 8123),
            ("https://172.31.9.9?kiosk", "172.31.9.9", 443),
            ("https://192.168.1.10:8443/a#b", "192.168.1.10", 8443),
            ("HTTP://192.168.1.10", "192.168.1.10", 80),
            ("http://169.254.7.7/", "169.254.7.7", 80),
            ("http://[fc00::1]/", "fc00::1", 80),
            ("http://[fdab:12::5]:8123/x", "fdab:12::5", 8123),
            ("https://[fe80::1]", "fe80::1", 443),
            ("http://[fe80::1%25en0]:80/", "fe80::1%en0", 80),
            ("http://[::ffff:192.168.1.5]/", "::ffff:192.168.1.5", 80),
            ("http://homeassistant.local:8123", "homeassistant.local", 8123),
            ("http://HomeAssistant.Local./", "homeassistant.local", 80),
            ("http://nas", "nas", 80),
            ("http://my-panel:3000/d", "my-panel", 3000),
            ("http://admin:secret@192.168.1.10:81/", "192.168.1.10", 81),
            ("http://user@printer.local/@x", "printer.local", 80),
            ("http://example.com@nas/", "nas", 80),
            ("http://192.168.1.10:/", "192.168.1.10", 80),
            ("http://192.168.1.10\\@example.com/", "192.168.1.10", 80),
        ] {
            assert_eq!(lan_target(address), Some((host.to_owned(), port)), "{address}");
        }
        for address in [
            "http://127.0.0.1/",
            "http://127.8.9.10:8123",
            "http://[::1]:8123/",
            "http://localhost",
            "http://LOCALHOST./",
            "http://panel.localhost/",
            "http://0.0.0.0/",
            "http://[::]/",
            "https://example.com/",
            "https://homeassistant.local.example.com/",
            "http://8.8.8.8/",
            "http://172.15.0.1/",
            "http://172.32.0.1/",
            "http://192.169.0.1/",
            "http://[2001:db8::1]/",
            "http://nas@example.com/",
            "ftp://192.168.1.10/",
            "file://nas/share",
            "sucrose-wallpaper://192.168.1.10/",
            "ws://nas/",
            "192.168.1.10",
            "C:\\wallpapers\\page\\index.html",
            "/Users/someone/theme/index.html",
            "http://",
            "http://:80/",
            "http://.local/",
            "http://a..local/",
            "http://192.168.1.10:0/",
            "http://192.168.1.10:65536/",
            "http://192.168.1.10:8a/",
            "http://fe80::1/",
            "http://[fe80::1/",
            "http://[fe80::1]x/",
            "http://[nas]/",
            // Numbers a browser reads as an address in another form are not taken for a name.
            "http://2130706433/",
            "http://0x7f000001/",
            "http://192.168.1/",
            "http://na%73/",
            "http://na s/",
        ] {
            assert_eq!(lan_target(address), None, "{address}");
        }
    }

    #[test]
    fn a_block_is_believed_when_it_lasts() {
        let start = Instant::now();
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        assert_eq!(SECOND_LOOK, Duration::from_secs(20));

        let mut watch = BlockWatch::default();
        assert!(!watch.saw_denied());
        assert_eq!(watch.see(Sign::Denied, start), Next::LookAgain(SECOND_LOOK));
        assert!(watch.saw_denied());
        assert_eq!(watch.see(Sign::Denied, after(19)), Next::Wait, "too early to believe");
        assert_eq!(watch.see(Sign::Denied, after(20)), Next::Blocked);
        // One answer.
        assert_eq!(watch.see(Sign::Denied, after(40)), Next::Wait);
        assert_eq!(watch.see(Sign::Ready, after(41)), Next::Wait);

        for other in [Sign::Ready, Sign::Refused, Sign::TimedOut, Sign::Unknown] {
            let mut watch = BlockWatch::default();
            assert_eq!(watch.see(Sign::Denied, start), Next::LookAgain(SECOND_LOOK));
            assert_eq!(
                watch.see(other, after(20)),
                Next::NotBlocked,
                "{other:?} at the second look"
            );
            assert_eq!(watch.see(Sign::Denied, after(50)), Next::Wait, "answered");

            // The person allows it before the second look.
            let mut watch = BlockWatch::default();
            assert_eq!(watch.see(Sign::Denied, start), Next::LookAgain(SECOND_LOOK));
            assert_eq!(
                watch.see(other, after(3)),
                Next::NotBlocked,
                "{other:?} before the second look"
            );

            // Anything but "denied" first ends it at once.
            let mut watch = BlockWatch::default();
            assert_eq!(watch.see(other, start), Next::NotBlocked, "{other:?} first");
            assert_eq!(watch.see(Sign::Denied, after(30)), Next::Wait);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nothing_is_looked_at_outside_macos_and_the_answer_comes_at_once() {
        let (sender, answers) = std::sync::mpsc::channel();

        crate::current().look_at_local_network(
            "192.168.1.10",
            80,
            Box::new(move |blocked| sender.send(blocked).expect("the test waits")),
        );

        assert_eq!(answers.try_recv(), Ok(false));
    }

    #[test]
    fn an_enumerator_of_a_c_header_is_read_with_and_without_a_number() {
        let counted = "
            /* a comment with { braces }, commas and nw_path_unsatisfied_reason_wifi_denied = 9 */
            typedef enum {
                nw_path_unsatisfied_reason_not_available, // = 7
            #if 1
                nw_path_unsatisfied_reason_cellular_denied,
            #endif
                nw_path_unsatisfied_reason_wifi_denied,
                nw_path_unsatisfied_reason_local_network_denied,
                nw_path_unsatisfied_reason_vpn_inactive API_AVAILABLE(macos(14.0), ios(17.0)),
            } nw_path_unsatisfied_reason_t;";
        let numbered = "
            typedef enum {
                nw_other_first = 0,
            } nw_other_t;
            typedef NW_ENUM(int, nw_path_unsatisfied_reason_t) {
                /*! @const nw_path_unsatisfied_reason_local_network_denied the reason */
                nw_path_unsatisfied_reason_local_network_denied API_AVAILABLE(macos(11.0), ios(14.2)) = 3,
                nw_path_unsatisfied_reason_vpn_inactive = 0x10,
                nw_path_unsatisfied_reason_later
            };";
        let name = "nw_path_unsatisfied_reason_local_network_denied";
        assert_eq!(enumerator(counted, name), Some(3));
        assert_eq!(enumerator(numbered, name), Some(3));
        assert_eq!(enumerator(counted, "nw_path_unsatisfied_reason_vpn_inactive"), Some(4));
        assert_eq!(
            enumerator(numbered, "nw_path_unsatisfied_reason_vpn_inactive"),
            Some(16)
        );
        assert_eq!(enumerator(numbered, "nw_path_unsatisfied_reason_later"), Some(17));
        assert_eq!(enumerator(counted, "nw_path_unsatisfied_reason_local_network"), None);
        assert_eq!(enumerator("int x;", name), None);
    }

    /// The number of the enumerator `name` in the text of a C header: the number written for it, or one more than the
    /// one before it. Also read by the macOS test that compares a number written by hand with the header of the SDK.
    pub(crate) fn enumerator(header: &str, name: &str) -> Option<i64> {
        let code = without_comments(header);
        let whole = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let at = code
            .match_indices(name)
            .map(|(at, _)| at)
            .find(|at| !code[..*at].ends_with(whole) && !code[at + name.len()..].starts_with(whole))?;
        let open = code[..at].rfind('{')?;
        let close = at + code[at..].find('}')?;
        let mut next = 0;
        for item in items(&code[open + 1..close]) {
            let item = item.trim();
            if item.is_empty() {
                continue;
            }
            let value = match item.split_once('=') {
                Some((_, written)) => number(written.trim())?,
                None => next,
            };
            if item.split(|c| !whole(c)).next() == Some(name) {
                return Some(value);
            }
            next = value + 1;
        }
        None
    }

    /// `code` without its comments and its lines of the preprocessor.
    fn without_comments(code: &str) -> String {
        let mut kept = String::new();
        let mut rest = code;
        while let Some(at) = rest.find('/') {
            let (before, from) = rest.split_at(at);
            kept.push_str(before);
            if let Some(comment) = from.strip_prefix("/*") {
                rest = comment.split_once("*/").map_or("", |(_, after)| after);
                kept.push(' ');
            } else if from.starts_with("//") {
                rest = from.find('\n').map_or("", |end| &from[end..]);
            } else {
                kept.push('/');
                rest = &from[1..];
            }
        }
        kept.push_str(rest);
        kept.lines()
            .filter(|line| !line.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The parts of the body of an enum, split at the commas that stand in no parentheses.
    fn items(body: &str) -> Vec<&str> {
        let (mut items, mut depth, mut start) = (Vec::new(), 0_usize, 0);
        for (at, c) in body.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    items.push(&body[start..at]);
                    start = at + 1;
                }
                _ => {}
            }
        }
        items.push(&body[start..]);
        items
    }

    /// A number as a C header writes it, in base ten or sixteen.
    fn number(written: &str) -> Option<i64> {
        let digits = written.split_whitespace().next()?;
        match digits.strip_prefix("0x") {
            Some(hex) => i64::from_str_radix(hex, 16).ok(),
            None => digits.parse().ok(),
        }
    }
}
