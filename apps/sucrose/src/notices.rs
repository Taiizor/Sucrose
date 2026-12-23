//! The service crash notice and the renderer budget notice (SVC-05, D-31).
//!
//! A start marker, `<data>/ServiceRunning`, holds the process id of the service while it runs. A clean exit and the end of the
//! OS session remove it, so a start that still finds it knows the last run did not end cleanly (a crash, or the user ended the
//! process) and keeps a service notice until the user dismisses it. A renderer whose restart budget is used up (3 crashes in
//! 60 s) adds a renderer notice for its monitor. Both reach the Portal as a banner and the tray as one more tooltip line.
//! A notice never opens a window and never starts the Portal.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

use sucrose_core::crash_report::{AppKind, read_reports};
use sucrose_ipc::portal::{NoticeKindView, NoticesView, ServiceNoticeView};

use crate::i18n::{tr, tr_with};

/// The name of the start marker in the data folder.
const MARKER_FILE: &str = "ServiceRunning";

/// What separates the rule line of the tooltip from the notice line.
const TOOLTIP_SEPARATOR: &str = " · ";

/// The service crash notice: the last run did not end cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceNotice {
    /// Whether a crash report of the service was saved after the last run began (it exists only with error reporting on).
    pub report_saved: bool,
}

/// A renderer that used up its restart budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendererNotice {
    /// The slot of the monitor, so Start Wallpaper Again knows which renderer to start.
    pub slot: u8,
    /// The monitor as the status names it.
    pub monitor: String,
}

/// The start marker of the running service. It is removed by [`Marker::end`] and when it is dropped on a normal return; a
/// panic keeps it (a crash is what the marker exists to find).
#[derive(Debug)]
pub struct Marker {
    path: Option<PathBuf>,
}

impl Marker {
    /// Reads the marker the last run left (a service notice is pending then; `report_saved` when a report of the service in
    /// `reports` is newer than that marker), then writes the pid of this run. A folder that cannot be written leaves no marker and
    /// only a warning: the notice is a courtesy, never a reason to stop.
    pub fn begin(data_dir: &Path, reports: Option<&Path>) -> (Self, Option<ServiceNotice>) {
        let path = data_dir.join(MARKER_FILE);
        let notice = match fs::metadata(&path) {
            Ok(meta) => {
                let report_saved = meta
                    .modified()
                    .is_ok_and(|began| reports.is_some_and(|dir| report_newer_than(dir, began)));
                tracing::info!(report_saved, "service notice pending");
                Some(ServiceNotice { report_saved })
            }
            Err(_) => None,
        };
        let written = fs::create_dir_all(data_dir).and_then(|()| fs::write(&path, std::process::id().to_string()));
        if let Err(error) = written {
            tracing::warn!(%error, "the service start marker cannot be written");
            return (Self { path: None }, notice);
        }
        (Self { path: Some(path) }, notice)
    }

    /// Removes the marker: the service ends cleanly, or the OS ends the session. Calling it again does nothing.
    pub fn end(&mut self) {
        if let Some(path) = self.path.take() {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => tracing::warn!(%error, "the service start marker cannot be removed"),
            }
        }
    }
}

impl Drop for Marker {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.end();
        }
    }
}

/// Whether `dir` holds a report of the service written after `since`.
fn report_newer_than(dir: &Path, since: std::time::SystemTime) -> bool {
    let Ok(found) = read_reports(dir) else {
        return false;
    };
    found.valid.iter().any(|(path, report)| {
        report.app_name == AppKind::Service.app_name()
            && fs::metadata(path)
                .and_then(|meta| meta.modified())
                .is_ok_and(|written| written > since)
    })
}

/// The line of the tray tooltip a pending notice stands for; its text is read in the language of the service when it is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Line {
    Service,
    Renderer(String),
}

impl Line {
    fn text(&self) -> String {
        match self {
            Self::Service => tr("Portal.TrayIcon.ServiceNotice"),
            Self::Renderer(monitor) => tr_with("Portal.TrayIcon.RendererNotice", &[("monitor", monitor)]),
        }
    }
}

thread_local! {
    /// The line the tray tooltip carries now. The service's loop thread owns the tray and every tooltip update reads this, so the
    /// many places that refresh the tooltip need no extra argument; a test thread has a copy of its own.
    static SHOWN: RefCell<Option<Line>> = const { RefCell::new(None) };
}

/// The notice line of the tray tooltip while a notice waits, in the language of the service now.
pub fn shown_line() -> Option<String> {
    SHOWN.with(|shown| shown.borrow().as_ref().map(Line::text))
}

/// The notices that wait for the user.
#[derive(Debug, Default)]
pub struct Notices {
    service: Option<ServiceNotice>,
    renderers: Vec<RendererNotice>,
}

impl Notices {
    /// The notices of a start: the service notice the marker found, if any.
    pub fn new(service: Option<ServiceNotice>) -> Self {
        let notices = Self {
            service,
            renderers: Vec::new(),
        };
        notices.show();
        notices
    }

    /// The line for the tooltip: the service notice first, else the first monitor of the renderer notice.
    fn line(&self) -> Option<Line> {
        if self.service.is_some() {
            return Some(Line::Service);
        }
        self.renderers
            .first()
            .map(|notice| Line::Renderer(notice.monitor.clone()))
    }

    /// Hands the tooltip line to the tray's tooltip (see [`shown_line`]).
    fn show(&self) {
        SHOWN.with(|shown| *shown.borrow_mut() = self.line());
    }

    /// A renderer used up its restart budget: one notice per monitor. `true` when the notice is new.
    pub fn add_renderer(&mut self, slot: u8, monitor: &str) -> bool {
        if self.renderers.iter().any(|notice| notice.slot == slot) {
            return false;
        }
        tracing::info!(slot, monitor, "renderer notice monitor={monitor}");
        self.renderers.push(RendererNotice {
            slot,
            monitor: monitor.to_owned(),
        });
        self.show();
        true
    }

    /// The user dismissed a notice (the renderer notice with every monitor of it). `true` when something was cleared.
    pub fn dismiss(&mut self, kind: NoticeKindView) -> bool {
        let cleared = match kind {
            NoticeKindView::Service => self.service.take().is_some(),
            NoticeKindView::Renderer => !std::mem::take(&mut self.renderers).is_empty(),
        };
        if cleared {
            tracing::info!(kind = ?kind, "notice dismissed");
            self.show();
        }
        cleared
    }

    /// Start Wallpaper Again: the renderer notice is cleared and the slots of its monitors are handed back, to start them anew.
    pub fn take_renderer_slots(&mut self) -> Vec<u8> {
        let slots = std::mem::take(&mut self.renderers)
            .into_iter()
            .map(|notice| notice.slot)
            .collect();
        self.show();
        slots
    }

    /// Keeps the renderer notices of the slots `holds` says still have given up: a monitor that is gone, or whose wallpaper plays again
    /// (a Use, a new theme), no longer has its notice. `true` when a notice went.
    pub fn retain_slots(&mut self, holds: impl Fn(u8) -> bool) -> bool {
        let before = self.renderers.len();
        self.renderers.retain(|notice| holds(notice.slot));
        let changed = self.renderers.len() != before;
        if changed {
            self.show();
        }
        changed
    }

    /// What the Portal is told.
    pub fn view(&self) -> NoticesView {
        NoticesView {
            service: self.service.map(|notice| ServiceNoticeView {
                report_saved: notice.report_saved,
            }),
            monitors: self.renderers.iter().map(|notice| notice.monitor.clone()).collect(),
        }
    }

    /// The line the tray tooltip carries while a notice waits: the service notice first, else the first monitor of the renderer
    /// notice; `None` while nothing waits (the tray reads it through [`shown_line`]).
    #[cfg(test)]
    pub fn tooltip_line(&self) -> Option<String> {
        self.line().as_ref().map(Line::text)
    }
}

/// What marks a line of the tooltip that was cut to make room.
const ELLIPSIS: char = '\u{2026}';

/// The line the tray tooltip starts with, before the notice line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lead<'a> {
    /// A rule holds the wallpaper ("Paused: …" or "Closed: …"): it is never cut for the notice; the notice line gives way.
    Rule(&'a str),
    /// The status of the wallpaper (playing, no wallpaper, failed): it gives way to the notice line, which is shown whole.
    Status(&'a str),
}

/// The length of `text` in UTF-16 units, the unit of the notification area's limit.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text` when it is at most `limit` UTF-16 units long, else its start cut at a character boundary with "…" at the end, at
/// most `limit` units in all. `None` when `limit` leaves no room for one character and the ellipsis.
fn cut_with_ellipsis(text: &str, limit: usize) -> Option<String> {
    if units(text) <= limit {
        return Some(text.to_owned());
    }
    let room = limit.checked_sub(ELLIPSIS.len_utf16())?;
    let mut used = 0;
    let mut end = 0;
    for (index, character) in text.char_indices() {
        used += character.len_utf16();
        if used > room {
            break;
        }
        end = index + character.len_utf8();
    }
    let kept = text[..end].trim_end();
    if kept.is_empty() {
        return None;
    }
    Some(format!("{kept}{ELLIPSIS}"))
}

/// The tooltip while a notice may wait: the lead line, then the notice line after " · " (SVC-05, D-31). Where the OS cuts a
/// tooltip both stay within what it keeps ([`sucrose_platform::icon::tooltip_limit`], 127 UTF-16 units in the
/// notification area); macOS shows both whole. When both do not fit whole, a rule line stays whole and the notice line is cut with
/// "…" (dropped only when not one character of it fits), while a status line is cut with "…" so the notice line is read
/// whole in every language (debug tray-tooltip-notice-missing: the status line of a wallpaper is free text up to the limit
/// itself, and the longest notice translation is 101 units, so dropping the notice hid it in almost every real state).
pub fn tooltip_with_notice(lead: Lead<'_>, notice_text: Option<&str>) -> String {
    tooltip_within(lead, notice_text, sucrose_platform::icon::tooltip_limit())
}

/// [`tooltip_with_notice`] for an OS whose tray keeps `limit` UTF-16 units of a tooltip; with none both lines are whole.
fn tooltip_within(lead: Lead<'_>, notice_text: Option<&str>, limit: Option<usize>) -> String {
    let (lead_text, rule) = match lead {
        Lead::Rule(text) => (text, true),
        Lead::Status(text) => (text, false),
    };
    let Some(notice) = notice_text else {
        return lead_text.to_owned();
    };
    let joined = format!("{lead_text}{TOOLTIP_SEPARATOR}{notice}");
    let Some(limit) = limit.filter(|&limit| units(&joined) > limit) else {
        return joined;
    };
    let budget = |fixed: &str| limit.saturating_sub(units(fixed) + units(TOOLTIP_SEPARATOR));
    if rule {
        return match cut_with_ellipsis(notice, budget(lead_text)) {
            Some(notice) => format!("{lead_text}{TOOLTIP_SEPARATOR}{notice}"),
            None => lead_text.to_owned(),
        };
    }
    match cut_with_ellipsis(lead_text, budget(notice)) {
        Some(lead_text) => format!("{lead_text}{TOOLTIP_SEPARATOR}{notice}"),
        // A notice that leaves no room for the status (no shipped text does): both in order, cut at the end.
        None => cut_with_ellipsis(&joined, limit).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        time::{Duration, SystemTime},
    };

    use super::*;
    use crate::crash::test_support::{Scratch, sample_report};

    /// Sets the modification time of `path` to `time`.
    fn touch(path: &Path, time: SystemTime) {
        File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(time))
            .expect("set the modified time");
    }

    #[test]
    fn a_marker_left_by_a_run_that_did_not_end_cleanly_gives_the_service_notice() {
        let scratch = Scratch::new("notice-marker");
        let (first, notice) = Marker::begin(&scratch.0, None);
        assert!(notice.is_none(), "a first start finds no marker");
        assert!(scratch.0.join(MARKER_FILE).is_file());
        // The process is killed: the marker stays, nothing runs its end.
        std::mem::forget(first);
        let (second, notice) = Marker::begin(&scratch.0, None);
        assert_eq!(notice, Some(ServiceNotice { report_saved: false }));
        let text = fs::read_to_string(scratch.0.join(MARKER_FILE)).expect("read the marker");
        assert_eq!(
            text,
            std::process::id().to_string(),
            "the marker holds the pid of this run, nothing else"
        );
        drop(second);
    }

    #[test]
    fn a_clean_exit_and_a_session_end_remove_the_marker() {
        let scratch = Scratch::new("notice-clean");
        let marker_path = scratch.0.join(MARKER_FILE);
        // A session end: the loop calls end() and the process is ended afterwards by the OS.
        let (mut marker, _) = Marker::begin(&scratch.0, None);
        assert!(marker_path.is_file());
        marker.end();
        assert!(!marker_path.exists());
        marker.end();
        std::mem::forget(marker);
        let (_, notice) = Marker::begin(&scratch.0, None);
        assert!(notice.is_none(), "the next start finds no notice after a session end");
        // A clean exit: the marker goes when the service returns.
        {
            let (_marker, _) = Marker::begin(&scratch.0, None);
            assert!(marker_path.is_file());
        }
        assert!(!marker_path.exists());
        let (_marker, notice) = Marker::begin(&scratch.0, None);
        assert!(notice.is_none(), "the next start finds no notice after a clean exit");
    }

    #[test]
    fn the_service_notice_says_a_report_was_saved_only_when_one_was() {
        let scratch = Scratch::new("notice-report");
        let reports = scratch.0.join("Report");
        let marker_path = scratch.0.join(MARKER_FILE);
        let hour = Duration::from_secs(3600);
        let now = SystemTime::now();

        // A report older than the marker belongs to an earlier crash.
        let old = sucrose_core::crash_report::write_report(&reports, &sample_report()).expect("write a report");
        touch(&old, now - hour * 3);
        fs::write(&marker_path, "1").expect("write a marker");
        touch(&marker_path, now - hour);
        let (marker, notice) = Marker::begin(&scratch.0, Some(&reports));
        assert_eq!(notice, Some(ServiceNotice { report_saved: false }));
        std::mem::forget(marker);

        // A report of the service written after the marker began.
        touch(&old, now - hour / 2);
        fs::write(&marker_path, "1").expect("write a marker");
        touch(&marker_path, now - hour * 2);
        let (marker, notice) = Marker::begin(&scratch.0, Some(&reports));
        assert_eq!(notice, Some(ServiceNotice { report_saved: true }));
        std::mem::forget(marker);

        // A report of another process does not count.
        let mut other = sample_report();
        other.app_name = AppKind::Portal.app_name().to_owned();
        let other_dir = scratch.0.join("Other");
        sucrose_core::crash_report::write_report(&other_dir, &other).expect("write a report");
        fs::write(&marker_path, "1").expect("write a marker");
        touch(&marker_path, now - hour * 2);
        let (_marker, notice) = Marker::begin(&scratch.0, Some(&other_dir));
        assert_eq!(notice, Some(ServiceNotice { report_saved: false }));
    }

    #[test]
    fn a_renderer_that_used_up_its_budget_gives_one_notice_per_monitor() {
        let mut notices = Notices::new(None);
        assert!(notices.view().monitors.is_empty());
        assert!(notices.tooltip_line().is_none());
        assert!(notices.add_renderer(1, "DISPLAY1"));
        assert!(
            !notices.add_renderer(1, "DISPLAY1"),
            "the same monitor gives no second notice"
        );
        assert!(notices.add_renderer(2, "DISPLAY2"));
        assert_eq!(notices.view().monitors, ["DISPLAY1", "DISPLAY2"]);
        assert_eq!(
            notices.tooltip_line().as_deref(),
            Some("Stopped: DISPLAY1 crashed repeatedly")
        );
        // Dismissing the notice dismisses every monitor of it.
        assert!(notices.dismiss(NoticeKindView::Renderer));
        assert!(notices.view().monitors.is_empty());
        assert!(!notices.dismiss(NoticeKindView::Renderer));

        // Start Wallpaper Again hands back the slots and clears the notice.
        notices.add_renderer(3, "DISPLAY3");
        notices.add_renderer(4, "DISPLAY4");
        assert_eq!(notices.take_renderer_slots(), [3, 4]);
        assert!(notices.view().monitors.is_empty());

        // The service notice has its own line and its own dismissal.
        let mut notices = Notices::new(Some(ServiceNotice { report_saved: true }));
        assert_eq!(notices.view().service, Some(ServiceNoticeView { report_saved: true }));
        assert_eq!(
            notices.tooltip_line().as_deref(),
            Some("Sucrose restarted after a problem. Open Sucrose to read the notice.")
        );
        assert!(notices.dismiss(NoticeKindView::Service));
        assert!(notices.view().service.is_none());
        assert!(notices.tooltip_line().is_none());
    }

    /// The tooltip where the OS keeps 127 units of it (Windows, Linux), whatever OS runs the test.
    fn within_127(lead: Lead<'_>, notice_text: Option<&str>) -> String {
        tooltip_within(lead, notice_text, Some(sucrose_platform::icon::MAX_TOOLTIP_UNITS))
    }

    #[test]
    fn a_macos_tooltip_shows_the_status_and_the_notice_whole() {
        let status = "s".repeat(120);
        let notice = "n".repeat(130);
        for lead in [Lead::Status(&status), Lead::Rule(&status)] {
            assert_eq!(
                tooltip_within(lead, Some(&notice), None),
                format!("{status}{TOOLTIP_SEPARATOR}{notice}")
            );
        }
        assert_eq!(tooltip_within(Lead::Status(&status), None, None), status);
        // The same lines where the OS cuts: not whole.
        let cut = within_127(Lead::Status(&status), Some(&notice));
        assert_eq!(cut.encode_utf16().count(), 127, "{cut}");
    }

    #[test]
    fn the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule() {
        assert_eq!(
            within_127(Lead::Rule("Paused: Session Lock"), None),
            "Paused: Session Lock"
        );
        assert_eq!(
            within_127(
                Lead::Rule("Paused: Session Lock"),
                Some("Stopped: DISPLAY1 crashed repeatedly")
            ),
            "Paused: Session Lock · Stopped: DISPLAY1 crashed repeatedly"
        );
        // The limit itself is 127 units: a joined text of exactly 127 fits whole.
        let sep = TOOLTIP_SEPARATOR.encode_utf16().count();
        let line = "r".repeat(60);
        let fits = "n".repeat(127 - 60 - sep);
        let shown = within_127(Lead::Rule(&line), Some(&fits));
        assert_eq!(shown, format!("{line} · {fits}"));
        assert_eq!(shown.encode_utf16().count(), 127);
        // One unit more: the rule stays whole and the notice gives way, cut with an ellipsis to exactly 127 units.
        let over = format!("{fits}n");
        let shown = within_127(Lead::Rule(&line), Some(&over));
        assert_eq!(shown, format!("{line} · {}…", "n".repeat(127 - 60 - sep - 1)));
        assert_eq!(shown.encode_utf16().count(), 127);
        // A rule line of 100 units leaves room for 23 units of a 40-unit notice.
        let line = "r".repeat(100);
        let notice = "n".repeat(40);
        assert_eq!(
            within_127(Lead::Rule(&line), Some(&notice)),
            format!("{line} · {}…", "n".repeat(127 - 100 - sep - 1))
        );
        // A rule line that leaves no room for one character and the ellipsis keeps the tooltip alone: the notice is dropped.
        for length in [127 - sep - 1, 127 - sep, 127] {
            let line = "r".repeat(length);
            assert_eq!(within_127(Lead::Rule(&line), Some(&notice)), line, "rule of {length}");
        }
        // The smallest room that still shows the notice: one character and the ellipsis.
        let line = "r".repeat(127 - sep - 2);
        assert_eq!(within_127(Lead::Rule(&line), Some(&notice)), format!("{line} · n…"));
    }

    #[test]
    fn a_status_line_gives_way_so_the_notice_line_is_whole() {
        let sep = TOOLTIP_SEPARATOR.encode_utf16().count();
        let notice = "Sucrose restarted after a problem. Open Sucrose to read the notice.";
        let room = 127 - sep - notice.encode_utf16().count();
        // Exactly at the limit the status stays whole; one unit more and it is cut with an ellipsis, the notice never.
        for (length, cut) in [
            (room - 1, false),
            (room, false),
            (room + 1, true),
            (127, true),
            (300, true),
        ] {
            let line = "s".repeat(length);
            let shown = within_127(Lead::Status(&line), Some(notice));
            assert!(shown.ends_with(&format!(" · {notice}")), "status of {length}: {shown}");
            assert!(shown.encode_utf16().count() <= 127, "status of {length}");
            if cut {
                assert_eq!(
                    shown,
                    format!("{}… · {notice}", "s".repeat(room - 1)),
                    "status of {length}"
                );
                assert_eq!(shown.encode_utf16().count(), 127);
            } else {
                assert_eq!(shown, format!("{line} · {notice}"));
            }
        }
        // The cut never splits a surrogate pair and drops the space before the ellipsis.
        let line = format!(
            "{} 😀 end of a long status line {}",
            "a".repeat(room - 3),
            "z".repeat(60)
        );
        let shown = within_127(Lead::Status(&line), Some(notice));
        assert!(shown.starts_with(&format!("{}…", "a".repeat(room - 3))), "{shown}");
        let line = format!("{}😀{}", "a".repeat(room - 2), "z".repeat(60));
        let shown = within_127(Lead::Status(&line), Some(notice));
        assert_eq!(
            shown,
            format!("{}… · {notice}", "a".repeat(room - 2)),
            "the pair does not fit beside the ellipsis"
        );
        // No notice: the status as it is.
        assert_eq!(
            within_127(Lead::Status("Sucrose — playing Cyber Samurai"), None),
            "Sucrose — playing Cyber Samurai"
        );
        // A notice that leaves no room for the status (no shipped text does): status first, cut at the end with the limit.
        let huge = "n".repeat(130);
        let shown = within_127(Lead::Status("Sucrose Wallpaper Engine"), Some(&huge));
        assert_eq!(
            shown,
            format!("Sucrose Wallpaper Engine · {}…", "n".repeat(127 - 24 - sep - 1))
        );
    }

    /// A cloneable in-memory sink for the log formatter.
    #[derive(Clone, Default)]
    struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The service log names the dismissed kind once (the maintainer's log of debug session tray-tooltip-notice-missing had it twice in one line).
    #[test]
    fn dismissing_a_notice_logs_its_kind_once() {
        let sink = Sink::default();
        let writer = sink.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .without_time()
            .with_target(false)
            .with_level(false)
            .finish();
        let mut notices = Notices::new(Some(ServiceNotice { report_saved: false }));
        notices.add_renderer(1, "DISPLAY1");
        let results = crate::test_log::with_subscriber(subscriber, || {
            [
                notices.dismiss(NoticeKindView::Service),
                notices.dismiss(NoticeKindView::Renderer),
                notices.dismiss(NoticeKindView::Service),
            ]
        });
        assert_eq!(results, [true, true, false]);
        let bytes = sink.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let text = String::from_utf8(bytes).expect("the fmt layer writes UTF-8");
        let lines: Vec<&str> = text.lines().filter(|line| line.contains("notice dismissed")).collect();
        assert_eq!(
            lines.len(),
            2,
            "one line per cleared notice, none for an empty dismiss: {text}"
        );
        assert!(lines[0].contains("notice dismissed kind=Service"), "{}", lines[0]);
        assert!(lines[1].contains("notice dismissed kind=Renderer"), "{}", lines[1]);
        for line in lines {
            assert_eq!(line.matches("kind=").count(), 1, "the kind is named once: {line}");
        }
    }
}
