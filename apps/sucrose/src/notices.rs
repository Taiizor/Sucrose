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
            tracing::info!(kind = ?kind, "notice dismissed kind={kind:?}");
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

/// The tooltip with the notice line after the rule line, separated by " · ". The notice line is dropped before the rule line
/// would be cut: when both do not fit the notification area, the rule line stays whole and alone.
pub fn tooltip_with_notice(rule_text: &str, notice_text: Option<&str>) -> String {
    let Some(notice) = notice_text else {
        return rule_text.to_owned();
    };
    let joined = format!("{rule_text}{TOOLTIP_SEPARATOR}{notice}");
    if sucrose_platform::truncate_tooltip(&joined) == joined {
        joined
    } else {
        rule_text.to_owned()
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

    #[test]
    fn the_tooltip_keeps_the_rule_first_and_drops_the_notice_before_cutting_the_rule() {
        assert_eq!(
            tooltip_with_notice("Paused: Session Lock", None),
            "Paused: Session Lock"
        );
        assert_eq!(
            tooltip_with_notice("Paused: Session Lock", Some("Stopped: DISPLAY1 crashed repeatedly")),
            "Paused: Session Lock · Stopped: DISPLAY1 crashed repeatedly"
        );
        // A rule line of 100 units leaves no room for a 40-unit notice: the rule stays whole and alone.
        let rule = "r".repeat(100);
        let notice = "n".repeat(40);
        assert_eq!(tooltip_with_notice(&rule, Some(&notice)), rule);
        // The limit itself is 127 units: a joined text of exactly 127 fits, 128 does not.
        let rule = "r".repeat(60);
        let fits = "n".repeat(127 - 60 - TOOLTIP_SEPARATOR.encode_utf16().count());
        assert_eq!(tooltip_with_notice(&rule, Some(&fits)).encode_utf16().count(), 127);
        let over = format!("{fits}n");
        assert_eq!(tooltip_with_notice(&rule, Some(&over)), rule);
    }
}
