//! What the OS has not allowed (06-61, D-10): the gate the Audio group asks before it captures, and the board the
//! service tells the Portal from. Both are pure over a [`PermissionSource`], so a test asks no OS. The gate is asked on
//! the data hub's thread, under the sampler's lock, so nothing here waits: the question's answer is one stored value.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

use sucrose_ipc::portal::{PermissionCause, PermissionsView};
use sucrose_platform::{Permission, PermissionState};

/// What a request calls with the person's answer, on any thread.
pub type Answer = Box<dyn FnOnce(bool) + Send>;

/// Sets the gate's flag for a new look at the permission. It takes no lock, so any thread may call it at any time.
pub type LookAgain = Arc<dyn Fn() + Send + Sync>;

/// Where a permission is read and asked for: the OS, or a fake in a test.
pub struct PermissionSource {
    state: Box<dyn Fn() -> Option<PermissionState> + Send>,
    request: Box<dyn Fn(Answer) + Send>,
}

impl PermissionSource {
    /// A source of the two calls: what the OS says now (`None` when it gives no answer), and its question.
    pub fn new(
        state: impl Fn() -> Option<PermissionState> + Send + 'static,
        request: impl Fn(Answer) + Send + 'static,
    ) -> Self {
        Self {
            state: Box::new(state),
            request: Box::new(request),
        }
    }

    /// What the OS of this build answers about `permission`.
    pub fn platform(permission: Permission) -> Self {
        Self::new(
            move || sucrose_platform::current().permission_state(permission),
            move |done| sucrose_platform::current().request_permission(permission, done),
        )
    }
}

/// What the Audio group may do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateStep {
    /// Capture what the computer plays.
    Capture,
    /// Build no capture: the page gets silence.
    Silent,
}

/// No answer to the question has come that the gate has not taken yet.
const NO_ANSWER: u8 = 0;
const ALLOWED: u8 = 1;
const REFUSED: u8 = 2;

/// Decides at each reading of the Audio group whether a capture may run. It reads the OS at the first step and at the
/// first one after [`AudioGate::look_again`], never at each reading, and asks the person at most once in its life,
/// which is the process's: the service keeps one.
pub struct AudioGate {
    source: PermissionSource,
    look: Arc<AtomicBool>,
    answer: Arc<AtomicU8>,
    asked: bool,
    answered: bool,
    /// The state as it stands: `None` before the first reading, `Some(None)` when the OS gives no answer.
    state: Option<Option<PermissionState>>,
    /// A state was read or changed since [`AudioGate::news`] was last called.
    news: bool,
}

impl AudioGate {
    /// A gate that has read nothing yet.
    pub fn new(source: PermissionSource) -> Self {
        Self {
            source,
            look: Arc::default(),
            answer: Arc::default(),
            asked: false,
            answered: false,
            state: None,
            news: false,
        }
    }

    /// Makes the next step read the OS again.
    pub fn look_again(&self) {
        self.look.store(true, Ordering::Release);
    }

    /// [`AudioGate::look_again`] for a thread that does not hold the gate.
    pub fn looker(&self) -> LookAgain {
        let look = Arc::clone(&self.look);
        Arc::new(move || look.store(true, Ordering::Release))
    }

    /// What the Audio group may do now. The question is asked here, the first time a page listens and macOS has no
    /// answer yet; this returns at once, and a later step takes the answer.
    pub fn step(&mut self) -> GateStep {
        let answer = self.answer.swap(NO_ANSWER, Ordering::AcqRel);
        if answer != NO_ANSWER {
            self.answered = true;
            let state = if answer == ALLOWED {
                PermissionState::Granted
            } else {
                PermissionState::Denied
            };
            self.state = Some(Some(state));
            self.news = true;
        }
        if self.look.swap(false, Ordering::AcqRel) || self.state.is_none() {
            let read = (self.source.state)();
            // Once the person answered, "not asked" is macOS repeating what it told this process before the question.
            if !(self.answered && read == Some(PermissionState::NotAsked)) {
                self.state = Some(read);
            }
            self.news = true;
        }
        match self.state.flatten() {
            // Without an answer from the OS the capture is built: a refusal is never guessed, and macOS asks by itself.
            None | Some(PermissionState::Granted) => GateStep::Capture,
            Some(PermissionState::Denied) => GateStep::Silent,
            Some(PermissionState::NotAsked) => {
                if !self.asked {
                    self.asked = true;
                    self.ask();
                }
                GateStep::Silent
            }
        }
    }

    /// Asks the person. The answer is one stored value: on whatever thread or stack it comes, it takes no lock.
    fn ask(&self) {
        let answer = Arc::clone(&self.answer);
        (self.source.request)(Box::new(move |granted| {
            answer.store(if granted { ALLOWED } else { REFUSED }, Ordering::Release);
        }));
    }

    /// The state, once after each look at it and after the person's answer, for whoever is told; `Some(None)` when the
    /// OS gives no answer.
    pub fn news(&mut self) -> Option<Option<PermissionState>> {
        std::mem::take(&mut self.news).then(|| self.state.flatten())
    }
}

/// What holds now of the causes the Portal is told about. The service keeps one on its main thread.
#[derive(Debug, Default)]
pub struct PermissionBoard {
    /// Whether a page of a running theme wants the Audio group.
    listening: bool,
    audio: Option<PermissionState>,
    told: bool,
}

impl PermissionBoard {
    /// Whether a theme listens. When none does, the state is forgotten, so that an old refusal never shows for a
    /// moment with the next theme; the sampler reads it again before that theme's first capture.
    pub fn set_listening(&mut self, listening: bool) {
        self.listening = listening;
        if !listening {
            self.audio = None;
        }
    }

    /// What the gate read; `None` when the OS gives no answer.
    pub fn set_audio(&mut self, state: Option<PermissionState>) {
        self.audio = state;
        self.told = true;
    }

    /// The causes that hold now.
    pub fn causes(&self) -> PermissionsView {
        let refused = self.listening && self.audio == Some(PermissionState::Denied);
        PermissionsView {
            causes: refused
                .then_some(PermissionCause::SystemAudioDenied)
                .into_iter()
                .collect(),
        }
    }

    /// Whether a state was ever told in this process.
    pub fn told(&self) -> bool {
        self.told
    }

    /// What the Portal is told: nothing before the first state, and nothing where the OS asks for no permission
    /// (`asks` false); else the causes, also when there are none.
    pub fn view(&self, asks: bool) -> Option<PermissionsView> {
        (asks && self.told()).then(|| self.causes())
    }
}

/// The word of a state in the service's log.
pub fn state_word(state: Option<PermissionState>) -> &'static str {
    match state {
        Some(PermissionState::Granted) => "granted",
        Some(PermissionState::Denied) => "denied",
        Some(PermissionState::NotAsked) => "not-asked",
        None => "no-answer",
    }
}

/// A permission of the tests: it says what it is told to say, counts what is asked of it and keeps the question until
/// the test answers it. It never asks the OS.
#[cfg(test)]
pub mod fake {
    use std::sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    };

    use super::{Answer, PermissionSource};
    use sucrose_platform::PermissionState;

    #[derive(Default)]
    pub struct FakePermission {
        state: Mutex<Option<PermissionState>>,
        questions: Mutex<Vec<Answer>>,
        reads: AtomicUsize,
        requests: AtomicUsize,
        /// The answer it gives before the request returns, on the caller's own stack.
        at_once: Mutex<Option<bool>>,
    }

    impl FakePermission {
        pub fn new(state: Option<PermissionState>) -> Arc<Self> {
            let fake = Arc::new(Self::default());
            fake.say(state);
            fake
        }

        pub fn say(&self, state: Option<PermissionState>) {
            *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
        }

        pub fn answer_at_once(&self, granted: bool) {
            *self.at_once.lock().unwrap_or_else(PoisonError::into_inner) = Some(granted);
        }

        /// The person answers the question that is open.
        pub fn answer(&self, granted: bool) {
            let done = self
                .questions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop()
                .expect("a question is open");
            done(granted);
        }

        pub fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }

        pub fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }

        pub fn source(self: &Arc<Self>) -> PermissionSource {
            let (state, request) = (Arc::clone(self), Arc::clone(self));
            PermissionSource::new(
                move || {
                    state.reads.fetch_add(1, Ordering::SeqCst);
                    *state.state.lock().unwrap_or_else(PoisonError::into_inner)
                },
                move |done| {
                    request.requests.fetch_add(1, Ordering::SeqCst);
                    let at_once = *request.at_once.lock().unwrap_or_else(PoisonError::into_inner);
                    match at_once {
                        Some(granted) => done(granted),
                        None => request
                            .questions
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(done),
                    }
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use sucrose_ipc::portal::{PermissionCause, PermissionsView};
    use sucrose_platform::PermissionState::{Denied, Granted, NotAsked};

    use super::{AudioGate, GateStep, PermissionBoard, fake::FakePermission};

    fn refused() -> PermissionsView {
        PermissionsView {
            causes: vec![PermissionCause::SystemAudioDenied],
        }
    }

    #[test]
    fn the_question_is_asked_once_and_only_when_a_page_listens() {
        let fake = FakePermission::new(Some(NotAsked));
        let mut gate = AudioGate::new(fake.source());
        gate.look_again();
        assert_eq!(
            (fake.reads(), fake.requests()),
            (0, 0),
            "no reading of Audio asks nothing"
        );

        assert_eq!(gate.step(), GateStep::Silent);
        assert_eq!(fake.requests(), 1);
        for _ in 0..10 {
            assert_eq!(gate.step(), GateStep::Silent, "the question is open");
        }
        gate.look_again();
        assert_eq!(gate.step(), GateStep::Silent);

        assert_eq!(fake.requests(), 1, "one process asks once");
    }

    #[test]
    fn a_permission_taken_back_ends_the_capture_and_one_given_starts_it() {
        let fake = FakePermission::new(Some(Granted));
        let mut gate = AudioGate::new(fake.source());
        assert_eq!(gate.step(), GateStep::Capture);
        assert_eq!(gate.news(), Some(Some(Granted)));

        fake.say(Some(Denied));
        for _ in 0..10 {
            assert_eq!(gate.step(), GateStep::Capture);
        }
        assert_eq!(fake.reads(), 1, "ten steps read the state no second time");
        assert_eq!(gate.news(), None);
        gate.look_again();
        assert_eq!(gate.step(), GateStep::Silent);
        assert_eq!(gate.news(), Some(Some(Denied)));

        fake.say(Some(Granted));
        (gate.looker())();
        assert_eq!(gate.step(), GateStep::Capture);
        assert_eq!((fake.reads(), fake.requests()), (3, 0));
    }

    #[test]
    fn the_persons_answer_stands_until_macos_says_otherwise() {
        let fake = FakePermission::new(Some(NotAsked));
        let mut gate = AudioGate::new(fake.source());
        assert_eq!(gate.step(), GateStep::Silent);
        assert_eq!(gate.news(), Some(Some(NotAsked)));
        fake.answer(true);
        assert_eq!(gate.step(), GateStep::Capture);
        assert_eq!(gate.news(), Some(Some(Granted)));
        // macOS keeps telling a running process what it told it before the question.
        gate.look_again();
        assert_eq!(gate.step(), GateStep::Capture, "\"not asked\" changes nothing");
        assert_eq!(gate.news(), Some(Some(Granted)));
        fake.say(Some(Denied));
        gate.look_again();
        assert_eq!(gate.step(), GateStep::Silent, "\"refused\" does");

        let fake = FakePermission::new(Some(NotAsked));
        let mut gate = AudioGate::new(fake.source());
        assert_eq!(gate.step(), GateStep::Silent);
        fake.answer(false);
        assert_eq!(gate.step(), GateStep::Silent);
        assert_eq!(gate.news(), Some(Some(Denied)));
        gate.look_again();
        assert_eq!(gate.step(), GateStep::Silent);
        assert_eq!(gate.news(), Some(Some(Denied)), "a refusal stands too");
        assert_eq!(fake.requests(), 1);
    }

    #[test]
    fn no_answer_from_macos_builds_the_tap_and_names_no_cause() {
        let fake = FakePermission::new(None);
        let mut gate = AudioGate::new(fake.source());

        assert_eq!(gate.step(), GateStep::Capture, "it never guesses a refusal");
        assert_eq!(gate.news(), Some(None));
        assert_eq!(fake.requests(), 0, "a request would answer for macOS");

        let mut board = PermissionBoard::default();
        board.set_listening(true);
        board.set_audio(None);
        assert!(board.told());
        assert_eq!(board.view(true), Some(PermissionsView::default()));
    }

    #[test]
    fn a_cause_holds_only_while_a_listening_theme_runs() {
        let mut board = PermissionBoard::default();
        assert!(!board.told());
        assert_eq!(board.view(true), None, "nothing is sent before a state was told");
        board.set_audio(Some(Denied));
        assert_eq!(board.causes(), PermissionsView::default(), "no theme listens");

        // The first state arrives in the same pass as the wish of its theme, before the board hears of the wish.
        board.set_listening(true);
        assert_eq!(board.causes(), refused());
        board.set_listening(false);
        assert_eq!(board.causes(), PermissionsView::default());
        board.set_listening(true);
        assert_eq!(
            board.causes(),
            PermissionsView::default(),
            "an old refusal never shows for a moment"
        );
        assert!(board.told());
        board.set_audio(Some(Denied));
        assert_eq!(board.causes(), refused());
        board.set_audio(Some(Granted));
        assert_eq!(board.causes(), PermissionsView::default());
    }
}
