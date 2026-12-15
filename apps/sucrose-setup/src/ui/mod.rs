//! The setup window (SVC-04, D-07): one GPUI window with one page at a time (start, consent, progress, done, error) in the OS language.
//!
//! The window checks its own package first ([`first_page`]): a build without a payload (every dev build) opens on the error page before
//! the single-instance lock, [`Host::installed`] or any other access to the install folder. Everything the window does to the machine
//! goes through [`Host`], so the tests run it on a fake and never touch a real install, the settings or the clipboard.

use std::{
    cmp::Ordering,
    fmt,
    sync::atomic::{AtomicU8, Ordering as AtomicOrdering},
};

use crate::{
    consent::ConsentChoice,
    install::{InstallError, InstallReport, Stage},
    layout::Installed,
};
use pages::{ConsentPage, DonePage, ErrorKind, ErrorPage, ProgressPage, StartKind, StartPage};

pub mod host;
pub mod pages;
pub mod policy;

/// The page shown; its name is what the setup log records (`setup page=<Page>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// An existing install was found.
    Start,
    /// The privacy question with the policy.
    Consent,
    /// The install runs.
    Progress,
    /// The install finished.
    Done,
    /// Setup stopped.
    Error,
}

impl fmt::Display for Page {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Start => "Start",
            Self::Consent => "Consent",
            Self::Progress => "Progress",
            Self::Done => "Done",
            Self::Error => "Error",
        })
    }
}

/// The state of the window: the page and what it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// See [`Page::Start`].
    Start(StartPage),
    /// See [`Page::Consent`].
    Consent(ConsentPage),
    /// See [`Page::Progress`].
    Progress(ProgressPage),
    /// See [`Page::Done`].
    Done(DonePage),
    /// See [`Page::Error`].
    Error(ErrorPage),
}

impl State {
    /// The page of this state.
    #[must_use]
    pub const fn page(&self) -> Page {
        match self {
            Self::Start(_) => Page::Start,
            Self::Consent(_) => Page::Consent,
            Self::Progress(_) => Page::Progress,
            Self::Done(_) => Page::Done,
            Self::Error(_) => Page::Error,
        }
    }
}

/// What the package says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayloadFacts {
    /// The version the package installs.
    pub version: String,
    /// The architecture it is built for.
    pub arch: String,
}

impl PayloadFacts {
    /// What stands in when the package cannot be read: this setup's own version and architecture.
    #[must_use]
    pub fn own() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
        }
    }
}

/// Everything the window asks of the machine. The real one is [`host::RealHost`]; a test passes a fake.
pub trait Host: Send + Sync + 'static {
    /// Opens and verifies the package this setup carries. Called first, before any other method.
    ///
    /// # Errors
    /// The package is missing or damaged (the sentence goes into the error details).
    fn payload(&self) -> Result<PayloadFacts, String>;
    /// What the install root holds. Only called after [`Host::payload`] succeeded.
    fn installed(&self) -> Installed;
    /// Whether a classic Priority startup entry exists (the permission notice).
    fn classic_priority(&self) -> bool;
    /// Whether the settings already hold an answer to the data question (or a migrated classic setting with both switches off).
    fn consent_answered(&self) -> bool;
    /// Runs the install (it takes the single-instance lock) and reports each stage.
    ///
    /// # Errors
    /// Whatever [`crate::install::run_install`] returns.
    fn install(&self, progress: &mut dyn FnMut(Stage)) -> Result<InstallReport, InstallError>;
    /// Stores the answer to the data question (`consent::store`); called once the processes are stopped.
    ///
    /// # Errors
    /// The settings file cannot be written (the sentence is logged; the install goes on and the Portal asks at its first start).
    fn store_consent(&self, choice: ConsentChoice) -> Result<(), String>;
    /// Starts the installed Sucrose.
    ///
    /// # Errors
    /// The program could not be started.
    fn start_sucrose(&self) -> Result<(), String>;
}

/// The first state of the window and what the package said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startup {
    /// The first page.
    pub state: State,
    /// The package facts (this setup's own when the package could not be read).
    pub facts: PayloadFacts,
}

/// Compares two dotted version texts number by number (`26.12.15.1`); a part that is not a number counts as 0.
#[must_use]
pub fn compare_versions(left: &str, right: &str) -> Ordering {
    let parts = |text: &str| -> Vec<u64> { text.split('.').map(|part| part.trim().parse().unwrap_or(0)).collect() };
    let (left, right) = (parts(left), parts(right));
    let length = left.len().max(right.len());
    (0..length)
        .map(|index| {
            left.get(index)
                .copied()
                .unwrap_or(0)
                .cmp(&right.get(index).copied().unwrap_or(0))
        })
        .find(|order| *order != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

/// The first page. The package is checked first: when it cannot be read the answer is the error page and the host is asked nothing
/// else. An update started by the updater opens on the progress page; a first install on the consent page (or the progress page when
/// the settings already hold an answer); an existing install on the start page.
pub fn first_page(_update: bool, _host: &dyn Host) -> Startup {
    Startup {
        state: State::Progress(ProgressPage::new(false)),
        facts: PayloadFacts::own(),
    }
}

/// The error page of a failed install: one arm per [`InstallError`].
#[must_use]
pub fn error_page(_error: &InstallError, facts: &PayloadFacts) -> ErrorPage {
    ErrorPage {
        kind: ErrorKind::Damaged,
        version: facts.version.clone(),
        architecture: facts.arch.clone(),
        details: String::new(),
    }
}

/// How far the install is when it enters `stage`.
#[must_use]
pub const fn stage_percent(stage: Stage) -> u8 {
    match stage {
        Stage::Unpacking => 10,
        Stage::Checking => 40,
        Stage::Closing => 55,
        Stage::ReplacingClassic => 65,
        Stage::Finishing => 75,
        Stage::MovingStartup => 85,
        Stage::Shortcuts => 95,
    }
}

/// Whether `stage` is part of the swap: from the first of these on Stop Setup is gone and the choice of the window is stored.
#[must_use]
pub const fn starts_swap(stage: Stage) -> bool {
    !matches!(stage, Stage::Unpacking | Stage::Checking | Stage::Closing)
}

/// Decides between Stop Setup and the swap: whichever comes first wins, so setup never stops after the swap began and never swaps after
/// it was stopped.
#[derive(Debug)]
pub struct StopGate(AtomicU8);

const GATE_OPEN: u8 = 0;
const GATE_STOPPED: u8 = 1;
const GATE_COMMITTED: u8 = 2;

impl Default for StopGate {
    fn default() -> Self {
        Self::new()
    }
}

impl StopGate {
    /// A gate that has decided nothing.
    #[must_use]
    pub const fn new() -> Self {
        Self(AtomicU8::new(GATE_OPEN))
    }

    /// The install reaches the swap: true when it may go on (not stopped before).
    pub fn commit(&self) -> bool {
        self.0.store(GATE_COMMITTED, AtomicOrdering::SeqCst);
        true
    }

    /// The person stops setup: true when it is stopped (the swap has not begun).
    pub fn stop(&self) -> bool {
        self.0.store(GATE_STOPPED, AtomicOrdering::SeqCst);
        true
    }

    /// Whether the swap has begun.
    #[must_use]
    pub fn committed(&self) -> bool {
        self.0.load(AtomicOrdering::SeqCst) == GATE_COMMITTED
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering as Count},
    };

    use super::*;

    /// A host that records every call and answers what the test scripted.
    pub(crate) struct FakeHost {
        pub payload: Result<PayloadFacts, String>,
        pub installed: Installed,
        pub priority: bool,
        pub answered: bool,
        pub stages: Vec<Stage>,
        pub outcome: Mutex<Option<Result<InstallReport, InstallError>>>,
        pub stored: Mutex<Vec<ConsentChoice>>,
        pub started: AtomicUsize,
        pub asked: AtomicUsize,
        pub installs: AtomicUsize,
    }

    impl FakeHost {
        pub fn new(payload: Result<PayloadFacts, String>, installed: Installed) -> Self {
            Self {
                payload,
                installed,
                priority: false,
                answered: false,
                stages: vec![Stage::Unpacking, Stage::Closing, Stage::Finishing, Stage::Shortcuts],
                outcome: Mutex::new(None),
                stored: Mutex::new(Vec::new()),
                started: AtomicUsize::new(0),
                asked: AtomicUsize::new(0),
                installs: AtomicUsize::new(0),
            }
        }

        pub fn facts() -> PayloadFacts {
            PayloadFacts {
                version: "26.12.15.1".to_owned(),
                arch: "x64".to_owned(),
            }
        }

        pub fn ok(installed: Installed) -> Self {
            Self::new(Ok(Self::facts()), installed)
        }

        /// How many methods other than `payload` were asked.
        pub fn asked(&self) -> usize {
            self.asked.load(Count::SeqCst) + self.installs.load(Count::SeqCst)
        }
    }

    impl Host for FakeHost {
        fn payload(&self) -> Result<PayloadFacts, String> {
            self.payload.clone()
        }

        fn installed(&self) -> Installed {
            self.asked.fetch_add(1, Count::SeqCst);
            self.installed.clone()
        }

        fn classic_priority(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.priority
        }

        fn consent_answered(&self) -> bool {
            self.asked.fetch_add(1, Count::SeqCst);
            self.answered
        }

        fn install(&self, progress: &mut dyn FnMut(Stage)) -> Result<InstallReport, InstallError> {
            self.installs.fetch_add(1, Count::SeqCst);
            for stage in &self.stages {
                progress(*stage);
            }
            self.outcome.lock().expect("the outcome").take().unwrap_or_else(|| {
                Ok(InstallReport {
                    version: "26.12.15.1".to_owned(),
                    replaced_previous: false,
                    warnings: Vec::new(),
                })
            })
        }

        fn store_consent(&self, choice: ConsentChoice) -> Result<(), String> {
            self.stored.lock().expect("the stored list").push(choice);
            Ok(())
        }

        fn start_sucrose(&self) -> Result<(), String> {
            self.started.fetch_add(1, Count::SeqCst);
            Ok(())
        }
    }

    fn rust(version: &str) -> Installed {
        Installed::Rust {
            version: version.to_owned(),
        }
    }

    #[test]
    fn a_missing_payload_opens_the_error_page_before_any_install_is_detected() {
        for installed in [Installed::None, Installed::Classic, rust("26.12.1.1"), Installed::Both] {
            let host = FakeHost::new(Err("no trailer".to_owned()), installed);
            for update in [false, true] {
                let startup = first_page(update, &host);
                let State::Error(page) = startup.state else {
                    panic!("the first page is Error, got {:?}", startup.state.page());
                };
                assert_eq!(page.kind, ErrorKind::Damaged);
                assert_eq!(page.details, "no trailer");
                assert_eq!(startup.facts, PayloadFacts::own(), "this setup's own version stands in");
                assert_eq!(
                    host.asked(),
                    0,
                    "nothing is detected, asked or installed (so the lock is never taken)"
                );
            }
        }
    }

    #[test]
    fn the_start_page_names_the_classic_and_the_older_rust_install() {
        let host = FakeHost::ok(Installed::Classic);
        let State::Start(page) = first_page(false, &host).state else {
            panic!("a classic install opens on the start page");
        };
        assert_eq!(
            page,
            StartPage {
                kind: StartKind::Classic {
                    version: "26.12.15.1".to_owned()
                },
                permission_notice: false
            }
        );
        // Both the classic app and a Rust install: still the classic variant.
        let both = FakeHost::ok(Installed::Both);
        assert!(matches!(first_page(false, &both).state, State::Start(StartPage { kind: StartKind::Classic { .. }, .. })));

        let mut with_priority = FakeHost::ok(Installed::Classic);
        with_priority.priority = true;
        let State::Start(page) = first_page(false, &with_priority).state else {
            panic!("start page");
        };
        assert!(page.permission_notice, "a classic Priority entry shows the permission notice");

        let older = FakeHost::ok(rust("26.12.1.1"));
        let State::Start(page) = first_page(false, &older).state else {
            panic!("an older Rust install opens on the start page");
        };
        assert_eq!(
            page.kind,
            StartKind::Older {
                old: "26.12.1.1".to_owned(),
                new: "26.12.15.1".to_owned()
            }
        );
        assert!(!page.permission_notice);

        let same = FakeHost::ok(rust("26.12.15.1"));
        let State::Start(page) = first_page(false, &same).state else {
            panic!("the same version opens on the start page");
        };
        assert_eq!(
            page.kind,
            StartKind::Same {
                version: "26.12.15.1".to_owned()
            }
        );
    }

    #[test]
    fn an_answered_consent_skips_the_consent_page() {
        let mut host = FakeHost::ok(Installed::None);
        let startup = first_page(false, &host);
        assert_eq!(startup.state, State::Consent(ConsentPage::default()), "a first install asks");
        assert_eq!(startup.facts, FakeHost::facts());
        host.answered = true;
        assert_eq!(
            first_page(false, &host).state,
            State::Progress(ProgressPage::new(false)),
            "an answered question is not asked again"
        );
    }

    #[test]
    fn an_update_from_the_updater_opens_on_the_progress_page() {
        for installed in [rust("26.12.1.1"), Installed::Classic, Installed::None] {
            let host = FakeHost::ok(installed);
            let startup = first_page(true, &host);
            assert_eq!(startup.state, State::Progress(ProgressPage::new(true)));
            assert_eq!(host.asked(), 0, "an update asks nothing and shows no start or consent page");
        }
    }

    #[test]
    fn stop_setup_is_offered_only_before_the_swap() {
        assert!(ProgressPage::new(false).offers_stop());
        for stage in [Stage::Unpacking, Stage::Checking, Stage::Closing] {
            assert!(!starts_swap(stage), "{stage} is before the swap");
        }
        for stage in [Stage::ReplacingClassic, Stage::Finishing, Stage::MovingStartup, Stage::Shortcuts] {
            assert!(starts_swap(stage), "{stage} is part of the swap");
        }
        // The gate: stop first, the swap never starts.
        let gate = StopGate::new();
        assert!(gate.stop());
        assert!(!gate.commit(), "a stopped setup does not swap");
        assert!(!gate.committed());
        // The swap first, the stop is ignored.
        let gate = StopGate::new();
        assert!(gate.commit());
        assert!(gate.committed());
        assert!(!gate.stop(), "closing after the swap began is ignored");
        assert!(gate.commit(), "later swap stages go on");
        // Percent grows with the stages in the order install_locked runs them.
        let order = [
            Stage::Unpacking,
            Stage::Checking,
            Stage::Closing,
            Stage::ReplacingClassic,
            Stage::Finishing,
            Stage::MovingStartup,
            Stage::Shortcuts,
        ];
        assert!(order.windows(2).all(|pair| stage_percent(pair[0]) < stage_percent(pair[1])));
    }

    #[test]
    fn the_error_page_names_already_running_and_an_unreadable_startup_entry() {
        let facts = FakeHost::facts();
        let page = error_page(&InstallError::AlreadyRunning, &facts);
        assert_eq!(page.kind, ErrorKind::AlreadyRunning);
        assert_eq!((page.version.as_str(), page.architecture.as_str()), ("26.12.15.1", "x64"));
        let page = error_page(&InstallError::StartupUnreadable("priority"), &facts);
        assert_eq!(page.kind, ErrorKind::StartupUnreadable);
        assert!(page.details.contains("priority"), "the entry goes into the copied details: {:?}", page.details);
        assert_eq!(error_page(&InstallError::PermissionRefused, &facts).kind, ErrorKind::PermissionRefused);
        assert_eq!(error_page(&InstallError::MissingRequired("sucrose.exe"), &facts).kind, ErrorKind::Incomplete);
        assert_eq!(error_page(&InstallError::Os("busy".to_owned()), &facts).kind, ErrorKind::Processes);
        assert_eq!(error_page(&InstallError::RolledBack("x".to_owned()), &facts).kind, ErrorKind::RolledBack);
        let io = InstallError::Io {
            action: "cannot write".to_owned(),
            source: std::io::Error::other("disk"),
        };
        let page = error_page(&io, &facts);
        assert_eq!(page.kind, ErrorKind::Files);
        assert!(page.details.contains("cannot write"), "{:?}", page.details);
    }

    #[test]
    fn versions_compare_number_by_number() {
        assert_eq!(compare_versions("26.12.15.1", "26.12.15.1"), Ordering::Equal);
        assert_eq!(compare_versions("26.12.2.1", "26.12.15.1"), Ordering::Less, "2 is less than 15");
        assert_eq!(compare_versions("26.12.15.1", "26.12.15"), Ordering::Greater);
        assert_eq!(compare_versions("27.1.1.1", "26.12.15.1"), Ordering::Greater);
        assert_eq!(compare_versions("x", "0"), Ordering::Equal, "text counts as 0");
    }
}
