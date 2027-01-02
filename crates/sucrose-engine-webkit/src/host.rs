//! WKWebView on the surface thread: what an engine hands its host, and the host itself by OS. The host in
//! `host/macos.rs` lives on the main thread; on other systems a stub refuses to start (D-002).

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use sucrose_engine_web::{
    js::PageCall,
    origin::WEBKIT_SCHEME,
    pages::{self, YouTubeDocument},
};

use crate::store::DataStore;

/// Called on the main thread after every main-frame load, with its URL and HTTP status (200 for a page of the scheme
/// that was served, 0 when the load failed).
pub type LoadedHook = Arc<dyn Fn(&str, i32) + Send + Sync>;

/// Called on the main thread at the end of every main-frame load, before [`LoadedHook`], with the same values. The
/// scripts it returns run in that page in order (WAPI-01, WAPI-02).
pub type PageCallsHook = Arc<dyn Fn(&str, i32) -> Vec<PageCall> + Send + Sync>;

/// Called on the main thread when a page that had started can no longer be shown, with the reason.
pub type FailedHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Takes the picture and the sound of the screen away from the pages (06-CONTEXT D-61, D-65 (2)). The microphone and the
/// camera stay: every page may ask for them, and macOS asks the person (D-65 (1)).
///
/// Three layers stand against the screen. The switch of WebKit's preferences ([`capture_switch`]) takes the function from
/// every document of the view, also the empty one a new frame starts with. The delegate (`host/macos.rs`) refuses a request
/// that reaches WebKit all the same, which WebKit would else answer with its own choice of a screen. This script refuses
/// inside every document it runs in, whatever a WebKit has of the other two; the empty document of a new frame is one of
/// them (CI run 53189167584), but that is not written down anywhere.
pub const NO_SCREEN_CAPTURE: &str = r"(function () {
  'use strict';
  var devices = window.MediaDevices && window.MediaDevices.prototype;
  if (!devices) { return; }
  Object.defineProperty(devices, 'getDisplayMedia', {
    configurable: false,
    enumerable: true,
    writable: false,
    value: function () {
      return Promise.reject(new DOMException('A wallpaper gets no picture of the screen', 'NotAllowedError'));
    }
  });
})();";

/// Which switch of WebKit's preferences closes the screen for every document of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureSwitch {
    /// The screen capture switch: no document has the screen function, the microphone and the camera stay.
    Screen,
    /// The switch of all media devices: no document has any of them.
    Devices,
    /// This WebKit has neither: the delegate and the script hold alone.
    Missing,
}

/// The switch to set, by which of the two the preferences answer to.
#[must_use]
pub fn capture_switch(has_screen: bool, has_devices: bool) -> CaptureSwitch {
    if has_screen {
        CaptureSwitch::Screen
    } else if has_devices {
        CaptureSwitch::Devices
    } else {
        CaptureSwitch::Missing
    }
}

/// Keeps a sound or a video with `loop` going. WebKit starts a looping element over with a seek, and hears of the end of the
/// clip from its player a moment after that seek (CI runs 53146296465 to 53260748227, probe runs 53269370071 and
/// 53271927999). Two faults come of it:
///
/// - The player stands still while the element says that it plays, and nothing in WebKit starts it again. Every macOS has
///   this; a sound of 5 s was silent after its first round.
/// - On macOS 15 the length of the element becomes the place it is at then, some millionths of a second. Mostly the sound
///   plays its round to the end all the same and only `currentTime` stands. But each time the seek is over WebKit can find
///   the element at that end again, and seek again, five times a second and without an end.
///
/// The script looks at every looping element that plays twice a second. One that stands still is given a `play()`, which
/// changes nothing for an element that plays and fires no event; one that still stands two seconds later is paused and
/// started again, from its start where it stands at its end, and after that at ever longer distances. One that has lost its
/// length is left to play its round: to start it over would be heard. Only where it seeks more often than its rounds can
/// ask for, two seeks each, or not at all although its round has to be over, it is paused and started again. Every such
/// start waits until the element seeks no more: a player that stands still at the end of a seek is not taken for one at
/// its end, and a start right after a seek can lock macOS 15's own player up, and the page with it (probe run
/// 53278055992). A page that pauses the element meanwhile is obeyed. An element that has not moved since it was started is
/// left alone: it may be loading, or the sound device may be opening. The elements of the page are heard on the document,
/// those outside it from their first `play()` on.
pub const LOOP_GOES_ON: &str = r"(function () {
  'use strict';
  var media = window.HTMLMediaElement && window.HTMLMediaElement.prototype;
  if (!media) { return; }
  var play = media.play;
  var pause = media.pause;
  var later = window.setTimeout;
  var known = new WeakMap();
  var heard = new WeakSet();
  function start(element) {
    play.call(element).catch(function () {});
  }
  function again(element, facts, rewind) {
    var left = 40;
    facts.wanted = true;
    pause.call(element);
    if (rewind) { element.currentTime = 0; }
    (function wait() {
      later(function () {
        left -= 1;
        if (!facts.wanted) {
          facts.watched = false;
          return;
        }
        if (element.seeking && left > 0) { wait(); return; }
        start(element);
        look(element, facts);
      }, 50);
    })();
  }
  function endless(element, facts) {
    var seconds = facts.looks.length / 2;
    var seeks = facts.looks.reduce(function (sum, one) { return sum + one; }, 0);
    return seeks > 2 * seconds * element.playbackRate / facts.length + 3;
  }
  function overdue(element, facts) {
    return facts.stood / 2 > facts.length / element.playbackRate + 1.5 && element.readyState >= 3;
  }
  function look(element, facts) {
    later(function () {
      if (!element.loop || element.paused) {
        facts.watched = false;
        return;
      }
      var now = element.currentTime;
      var length = element.duration;
      var seeks = facts.seeks;
      facts.looks = facts.looks.slice(-3).concat(seeks);
      facts.seeks = 0;
      if (length < facts.length / 2) {
        facts.stood = seeks > 0 ? 0 : facts.stood + 1;
        if (endless(element, facts) || overdue(element, facts)) {
          facts.looks = [];
          facts.stood = 0;
          again(element, facts, false);
          return;
        }
        start(element);
      } else if (now !== facts.position || !facts.moved || element.playbackRate === 0) {
        facts.moved = facts.moved || now !== facts.position;
        facts.position = now;
        facts.stood = 0;
      } else {
        facts.stood += 1;
        if (facts.stood < 4) {
          start(element);
        } else if ((facts.stood & (facts.stood - 1)) === 0 && !element.seeking) {
          var ended = now >= length - 0.25;
          if (ended || element.readyState >= 3) {
            again(element, facts, ended);
            return;
          }
        }
      }
      look(element, facts);
    }, 500);
  }
  function hears(event) {
    var element = event.target;
    if (!(element instanceof HTMLMediaElement)) { return; }
    var facts = known.get(element);
    if (!facts) {
      facts = { length: element.duration || 0, looks: [], seeks: 0, stood: 0, watched: false };
      known.set(element, facts);
    }
    if (facts.event === event) { return; }
    facts.event = event;
    if (event.type === 'durationchange') {
      facts.length = element.duration || 0;
    } else if (event.type === 'seeked') {
      facts.seeks += 1;
    } else if (element.loop && !element.paused && !facts.watched) {
      facts.watched = true;
      facts.position = element.currentTime;
      facts.moved = false;
      facts.looks = [];
      facts.stood = 0;
      look(element, facts);
    }
  }
  function listen(target, early) {
    ['playing', 'timeupdate', 'durationchange', 'seeked'].forEach(function (name) {
      target.addEventListener(name, hears, early);
    });
  }
  listen(document, true);
  media.play = function () {
    if (!heard.has(this)) {
      heard.add(this);
      listen(this, false);
    }
    return play.apply(this, arguments);
  };
  media.pause = function () {
    var facts = known.get(this);
    if (facts) { facts.wanted = false; }
    return pause.apply(this, arguments);
  };
})();";

/// Whether a page may navigate to an address of `scheme`: the web, the documents a page makes itself and Sucrose's own
/// scheme. Every other scheme would hand the address to another program.
#[must_use]
pub fn may_navigate(scheme: &str) -> bool {
    ["http", "https", "about", "blob", "data", WEBKIT_SCHEME]
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
}

/// `NSURLErrorCancelled`: another load replaced this one.
const CANCELLED: isize = -999;

/// `WebKitErrorFrameLoadInterruptedByPolicyChange`: Sucrose's answer to the navigation or to its response stopped the
/// load, for example because WebKit cannot show the type.
const STOPPED_BY_POLICY: isize = 102;

/// Whether a main-frame load that ended with the error `code` of `domain` is given up without a word: another load
/// replaced it, or a policy stopped it and `shown`, what an earlier load of the view brought, stays. A first load that a
/// policy stops leaves nothing to look at, so it is a failed page like any other.
#[must_use]
pub fn given_up(domain: &str, code: isize, shown: bool) -> bool {
    (domain == "NSURLErrorDomain" && code == CANCELLED)
        || (domain == "WebKitErrorDomain" && code == STOPPED_BY_POLICY && shown)
}

/// How often a page whose web content process ended is loaded again within [`RESTART_WINDOW`].
const RESTARTS: usize = 3;

/// The time in which [`RESTARTS`] are counted.
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// The crash rule of a page: its web content process is started again at most 3 times in 60 s.
#[derive(Debug, Default)]
pub struct Restarts {
    at: VecDeque<Instant>,
}

impl Restarts {
    /// Whether a process that ended at `now` is started again; a `true` is counted.
    pub fn allow(&mut self, now: Instant) -> bool {
        while self
            .at
            .front()
            .is_some_and(|then| now.saturating_duration_since(*then) >= RESTART_WINDOW)
        {
            self.at.pop_front();
        }
        let allowed = self.at.len() < RESTARTS;
        if allowed {
            self.at.push_back(now);
        }
        allowed
    }
}

/// What is registered to run in every new document and frame, before the page's own scripts, in this order: the refusal of
/// the screen, what keeps a looping sound or video going, the time base shim of a page in a theme group, the volume script
/// of a theme page or website, and what hides YouTube's controls in the player's frame.
#[derive(Debug, Clone)]
pub struct DocumentScripts {
    start: Option<String>,
    volume: Option<String>,
    player_frame: Option<String>,
}

impl DocumentScripts {
    /// The scripts of a page: `document_start`, `volume_shim` and `player_frame` as [`HostStart`] names them.
    #[must_use]
    pub fn new(document_start: Option<String>, volume_shim: Option<String>, player_frame: Option<String>) -> Self {
        Self {
            start: document_start,
            volume: volume_shim,
            player_frame,
        }
    }

    /// Every script, in the order they are registered.
    #[must_use]
    pub fn list(&self) -> Vec<&str> {
        [
            Some(NO_SCREEN_CAPTURE),
            Some(LOOP_GOES_ON),
            self.start.as_deref(),
            self.volume.as_deref(),
            self.player_frame.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Takes the volume script at `level` in place of the one before, and returns the whole list to register again. A
    /// page without a volume script gets none.
    pub fn set_volume(&mut self, level: u8) -> Vec<&str> {
        if self.volume.is_some() {
            self.volume = Some(pages::page_volume_shim(level));
        }
        self.list()
    }
}

/// What the web view loads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    /// An address: of the scheme for a theme's own page and a generated page, the http or https address of a website.
    Address(String),
    /// Sucrose's own YouTube page, loaded as the answer to its https address (06-CONTEXT D-57 (4)).
    YouTube(YouTubeDocument),
}

/// What the host needs to start, besides the surface.
pub struct HostStart {
    /// The folders the scheme serves from, in order: the theme folder, then the generated content (D-14).
    pub roots: Vec<PathBuf>,
    /// The page of the wallpaper.
    pub page: Page,
    /// The scripts a page gets after every main-frame load: they run before `on_loaded`.
    pub page_calls: PageCallsHook,
    /// Called after every main-frame load.
    pub on_loaded: LoadedHook,
    /// A script that runs in every new document before the page's own scripts: the time base shim of a Web or Url page
    /// that is part of a theme group (D-04). `None` for a single wallpaper and for a generated page.
    pub document_start_script: Option<String>,
    /// The page volume script with the level the renderer starts at, for every new document and frame of a theme's own
    /// page (Web or Url); `None` for a generated page, which applies the volume itself.
    pub page_volume_shim: Option<String>,
    /// The script that hides YouTube's title, controls and panels inside the player's frame, which the page of a YouTube
    /// theme cannot reach into here (`youtube::player_frame_script`); `None` for every other wallpaper.
    pub player_frame_script: Option<String>,
    /// The data store the page keeps its data in.
    pub data_store: DataStore,
    /// `General.UserAgent` as the service decided it; empty keeps WebKit's own.
    pub user_agent: String,
    /// `Engine.DeveloperMode`: the view can be opened in Safari's Web Inspector.
    pub developer_mode: bool,
    /// `Engine.AllowInvalidCertificates`: the trust of a server is accepted whatever its certificate (D-037).
    pub allow_invalid_certificates: bool,
    /// Called when a page that had started can no longer be shown.
    pub on_failed: FailedHook,
}

/// Why WKWebView did not start.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// This build or system has no WKWebView.
    #[error("WKWebView is not available on this system")]
    Unsupported,
    /// The call did not come from the main thread, the only one that may use a view.
    #[error("WKWebView runs only on the process main thread")]
    NotMainThread,
    /// The handle names no view.
    #[error("there is no view for the web view to go into")]
    NoView,
    /// The address of the page cannot be read as a URL.
    #[error("the page address is not a URL")]
    Address,
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Host, new_identifier};

#[cfg(not(target_os = "macos"))]
pub use stub::{Host, new_identifier};

#[cfg(not(target_os = "macos"))]
mod stub {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    use sucrose_platform::input::InputEvent;

    use super::{HostError, HostStart};

    /// No system call makes identifiers here, and none is needed: the engine does not start.
    #[must_use]
    pub fn new_identifier() -> [u8; 16] {
        [0; 16]
    }

    /// The host of a system without WKWebView: it never starts, so nothing below is ever called.
    #[derive(Debug)]
    pub struct Host {}

    impl Host {
        /// Always refuses.
        ///
        /// # Errors
        /// [`HostError::Unsupported`].
        pub fn start(_wid: u64, _start: &HostStart) -> Result<Self, HostError> {
            Err(HostError::Unsupported)
        }

        /// No page to run a script in.
        pub fn execute_script(&self, _script: &str) {}

        /// No view to fit.
        pub fn fit(&self) {}

        /// No view to hide.
        pub fn hold(&self) {}

        /// No view to show again, so nothing is left to wait for.
        pub fn release(&self, shown: &Arc<AtomicBool>) {
            shown.store(true, Ordering::SeqCst);
        }

        /// No page to turn down.
        pub fn set_page_volume(&self, _level: u8) {}

        /// No page to hand input to.
        pub fn send_input(&self, _event: &InputEvent) {}

        /// Nothing to close.
        pub fn close(self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_navigates_to_the_web_and_to_its_own_documents_only() {
        for scheme in ["http", "HTTPS", "about", "blob", "data", "sucrose-wallpaper"] {
            assert!(may_navigate(scheme), "{scheme}");
        }
        for scheme in [
            "file",
            "mailto",
            "tel",
            "javascript",
            "facetime",
            "x-apple.systempreferences",
            "",
        ] {
            assert!(!may_navigate(scheme), "{scheme}");
        }
    }

    /// The text only: what the script does in a page is checked by `tests/macos_page.rs` on a Mac.
    #[test]
    fn the_first_script_takes_the_screen_away_and_leaves_the_devices() {
        assert_eq!(
            DocumentScripts::new(None, None, None).list(),
            [NO_SCREEN_CAPTURE, LOOP_GOES_ON]
        );
        assert_eq!(NO_SCREEN_CAPTURE.matches("'getDisplayMedia'").count(), 1);
        // The microphone and the camera are the page's to ask for (06-CONTEXT D-65 (1)).
        assert!(!NO_SCREEN_CAPTURE.contains("getUserMedia"), "{NO_SCREEN_CAPTURE}");
        for rule in [
            "window.MediaDevices.prototype",
            "configurable: false",
            "writable: false",
            "'NotAllowedError'",
        ] {
            assert!(NO_SCREEN_CAPTURE.contains(rule), "{rule}");
        }
    }

    #[test]
    fn the_best_switch_there_is_closes_the_screen() {
        assert_eq!(capture_switch(true, true), CaptureSwitch::Screen, "the devices stay");
        assert_eq!(capture_switch(true, false), CaptureSwitch::Screen);
        assert_eq!(capture_switch(false, true), CaptureSwitch::Devices);
        assert_eq!(capture_switch(false, false), CaptureSwitch::Missing);
    }

    #[test]
    fn a_level_change_replaces_the_registered_volume_script() {
        let (at_50, at_30) = (pages::page_volume_shim(50), pages::page_volume_shim(30));
        let mut scripts = DocumentScripts::new(Some("time();".to_owned()), Some(at_50.clone()), None);
        assert_eq!(
            scripts.list(),
            [NO_SCREEN_CAPTURE, LOOP_GOES_ON, "time();", at_50.as_str()]
        );

        assert_eq!(
            scripts.set_volume(30),
            [NO_SCREEN_CAPTURE, LOOP_GOES_ON, "time();", at_30.as_str()]
        );
        assert_eq!(
            scripts.list(),
            [NO_SCREEN_CAPTURE, LOOP_GOES_ON, "time();", at_30.as_str()],
            "kept"
        );

        // A generated page registers no volume script and gets none.
        let mut generated = DocumentScripts::new(None, None, None);
        assert_eq!(generated.set_volume(30), [NO_SCREEN_CAPTURE, LOOP_GOES_ON]);

        // Every script is registered again, so what hides YouTube's controls stays.
        let mut youtube = DocumentScripts::new(None, None, Some("hide();".to_owned()));
        assert_eq!(youtube.list(), [NO_SCREEN_CAPTURE, LOOP_GOES_ON, "hide();"]);
        assert_eq!(youtube.set_volume(30), [NO_SCREEN_CAPTURE, LOOP_GOES_ON, "hide();"]);
    }

    #[test]
    fn a_first_load_that_a_policy_stopped_is_a_failed_page() {
        assert!(!given_up("WebKitErrorDomain", 102, false), "nothing was shown before");
        assert!(given_up("WebKitErrorDomain", 102, true), "the page stays");
        // Another load took its place, and that one is reported when it ends.
        assert!(given_up("NSURLErrorDomain", -999, false));
        assert!(given_up("NSURLErrorDomain", -999, true));
        // A server that is not found, and the same numbers of another domain.
        for (domain, code) in [
            ("NSURLErrorDomain", -1003),
            ("NSURLErrorDomain", 102),
            ("WebKitErrorDomain", -999),
        ] {
            for shown in [false, true] {
                assert!(!given_up(domain, code, shown), "{domain} {code} {shown}");
            }
        }
    }

    #[test]
    fn a_page_is_started_again_three_times_in_a_minute() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut restarts = Restarts::default();

        assert!(restarts.allow(at(0)) && restarts.allow(at(1)) && restarts.allow(at(2)));
        assert!(!restarts.allow(at(59)), "a fourth in the same minute");
        assert!(restarts.allow(at(60)), "the first one is a minute old");
        assert!(!restarts.allow(at(60)));
    }
}
