//! What the OS has not allowed (06-61, D-10): the gate the Audio group asks before it captures, and the board the
//! service tells the Portal from. Both are pure over a [`PermissionSource`], so a test asks no OS. The gate is asked on
//! the data hub's thread, under the sampler's lock, so nothing here waits: the question's answer is one stored value.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU8, Ordering},
};

use sucrose_core::{
    settings::{EngineType, InputType},
    theme::WallpaperType,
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

/// Whether a wallpaper takes the keys typed: a Web or Url page on a web engine.
pub fn takes_keys(kind: WallpaperType, engine: EngineType) -> bool {
    let _ = (kind, engine);
    false
}

/// What a state of Input Monitoring calls for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeysNow {
    /// Ask the person.
    Ask,
    /// Start the pages that take keys again.
    Restart,
    /// Nothing.
    Nothing,
}

/// When the keyboard is asked for.
#[derive(Debug, Default)]
pub struct KeyboardAsk;

impl KeyboardAsk {
    pub fn method_changed(&mut self, before: Option<InputType>, after: InputType) -> bool {
        let _ = (before, after);
        false
    }

    pub fn page_starts(&mut self, takes_input: bool, method: InputType) -> bool {
        let _ = (takes_input, method);
        false
    }

    pub fn answered(&mut self, state: Option<PermissionState>, method: InputType) -> KeysNow {
        let _ = (state, method);
        KeysNow::Nothing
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

    pub fn set_keyboard(&mut self, state: Option<PermissionState>, method: InputType) {
        let _ = (state, method);
    }

    pub fn set_accessibility(&mut self, state: Option<PermissionState>) {
        let _ = state;
    }

    pub fn set_reveal(&mut self, on: Option<bool>, method: InputType) {
        let _ = (on, method);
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

        /// What the OS says now, without counting a reading of the gate.
        pub fn state_now(&self) -> Option<PermissionState> {
            *self.state.lock().unwrap_or_else(PoisonError::into_inner)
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
    use sucrose_core::{
        settings::{
            EngineType,
            InputType::{self, Close, MouseKeyboard, OnlyKeyboard, OnlyMouse},
        },
        theme::WallpaperType,
    };
    use sucrose_ipc::portal::{
        PermissionCause::{
            self, AccessibilityGranted, AccessibilityMissing, InputMonitoringDenied, InputMonitoringNotAsked,
            RevealDesktop, SystemAudioDenied,
        },
        PermissionsView,
    };
    use sucrose_platform::PermissionState::{self, Denied, Granted, NotAsked};

    use super::{AudioGate, GateStep, KeyboardAsk, KeysNow, PermissionBoard, fake::FakePermission, takes_keys};

    /// A page that takes the keys, as the service asks about the job of a renderer that connects.
    fn a_page_starts(keys: &mut KeyboardAsk, method: InputType) -> bool {
        keys.page_starts(takes_keys(WallpaperType::Web, EngineType::CefSharpLive), method)
    }

    /// The state of Input Monitoring as the fake permission says it, read as the service does.
    fn read(fake: &FakePermission, keys: &mut KeyboardAsk, method: InputType) -> KeysNow {
        keys.answered(fake.state_now(), method)
    }

    #[test]
    fn the_keyboard_is_asked_for_when_its_method_is_chosen_and_once() {
        let fake = FakePermission::new(Some(NotAsked));
        let mut keys = KeyboardAsk::default();
        assert!(keys.method_changed(Some(OnlyMouse), MouseKeyboard));
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Ask);
        assert_eq!(
            read(&fake, &mut keys, MouseKeyboard),
            KeysNow::Nothing,
            "the question is open"
        );
        // The same again: one process asks once.
        assert!(!keys.method_changed(Some(MouseKeyboard), OnlyMouse));
        assert!(!keys.method_changed(Some(OnlyMouse), MouseKeyboard));
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);

        // A change between two methods with the keyboard turns nothing on.
        let mut keys = KeyboardAsk::default();
        assert!(!keys.method_changed(Some(MouseKeyboard), OnlyKeyboard));
        assert_eq!(read(&fake, &mut keys, OnlyKeyboard), KeysNow::Nothing);

        // Turned off again before the state was read.
        let mut keys = KeyboardAsk::default();
        assert!(keys.method_changed(Some(Close), OnlyKeyboard));
        assert!(!keys.method_changed(Some(OnlyKeyboard), Close));
        assert_eq!(read(&fake, &mut keys, Close), KeysNow::Nothing);

        // Only a state not asked is asked about, and the look it answered is over.
        for state in [Some(Denied), Some(Granted)] {
            let mut keys = KeyboardAsk::default();
            assert!(keys.method_changed(Some(OnlyMouse), MouseKeyboard));
            assert_eq!(keys.answered(state, MouseKeyboard), KeysNow::Nothing, "{state:?}");
            assert_ne!(keys.answered(Some(NotAsked), MouseKeyboard), KeysNow::Ask, "{state:?}");
        }
        // No answer from macOS is no state: the look is still due.
        let mut keys = KeyboardAsk::default();
        assert!(keys.method_changed(Some(OnlyMouse), MouseKeyboard));
        assert_eq!(keys.answered(None, MouseKeyboard), KeysNow::Nothing);
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Ask);
    }

    #[test]
    fn a_stored_keyboard_method_asks_with_the_first_page_that_takes_input() {
        let fake = FakePermission::new(Some(NotAsked));
        let mut keys = KeyboardAsk::default();
        // The first pass of a service only learns the method.
        assert!(!keys.method_changed(None, MouseKeyboard));
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);
        // No page, and a Portal that looks: nothing is asked. A video takes no keys, on whatever engine.
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);
        for engine in [EngineType::MpvPlayerLive, EngineType::CefSharpLive] {
            assert!(!keys.page_starts(takes_keys(WallpaperType::Video, engine), MouseKeyboard));
            assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);
        }
        assert!(!a_page_starts(&mut keys, OnlyMouse), "the method has no keyboard");
        assert_eq!(read(&fake, &mut keys, OnlyMouse), KeysNow::Nothing);

        assert!(a_page_starts(&mut keys, MouseKeyboard));
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Ask);
        assert!(!a_page_starts(&mut keys, MouseKeyboard), "once for each run");
        assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);
        assert_eq!(fake.requests(), 0, "this type asks nobody itself");

        // Which wallpapers take the keys: the Web and Url pages of the two web engines, no other.
        let web = [EngineType::CefSharpLive, EngineType::WebViewLive];
        for engine in web {
            assert!(takes_keys(WallpaperType::Web, engine) && takes_keys(WallpaperType::Url, engine));
            for kind in [
                WallpaperType::Gif,
                WallpaperType::Video,
                WallpaperType::YouTube,
                WallpaperType::Application,
            ] {
                assert!(!takes_keys(kind, engine), "{kind:?} {engine:?}");
            }
        }
        assert!(!takes_keys(WallpaperType::Web, EngineType::MpvPlayerLive));
    }

    #[test]
    fn an_allowed_keyboard_restarts_the_pages_that_want_keys() {
        // Granted at the first reading: every renderer started with it.
        let mut keys = KeyboardAsk::default();
        for _ in 0..2 {
            assert_eq!(keys.answered(Some(Granted), MouseKeyboard), KeysNow::Nothing);
        }

        for before in [NotAsked, Denied] {
            let mut keys = KeyboardAsk::default();
            assert_eq!(keys.answered(Some(before), MouseKeyboard), KeysNow::Nothing);
            assert_eq!(
                keys.answered(None, MouseKeyboard),
                KeysNow::Nothing,
                "no answer is no change"
            );
            assert_eq!(
                keys.answered(Some(Granted), OnlyKeyboard),
                KeysNow::Restart,
                "{before:?}"
            );
            assert_eq!(keys.answered(Some(Granted), OnlyKeyboard), KeysNow::Nothing, "once");
        }

        // Without the keyboard in the method no page wants keys, also when it is turned on after.
        for method in [OnlyMouse, Close] {
            let mut keys = KeyboardAsk::default();
            assert_eq!(keys.answered(Some(Denied), method), KeysNow::Nothing);
            assert_eq!(keys.answered(Some(Granted), method), KeysNow::Nothing);
            assert_eq!(keys.answered(Some(Granted), MouseKeyboard), KeysNow::Nothing);
        }
    }

    #[test]
    fn a_permission_given_later_restarts_the_pages_whoever_read_it() {
        // The request ends without a yes: refused, or no answer in time, and macOS still says not asked.
        for after_the_request in [Denied, NotAsked] {
            let fake = FakePermission::new(Some(NotAsked));
            let mut keys = KeyboardAsk::default();
            assert!(a_page_starts(&mut keys, MouseKeyboard));
            assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Ask);
            fake.say(Some(after_the_request));
            assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);

            // A state granted later, read for ReadPermissions, for a new Portal or for the start of a page.
            fake.say(Some(Granted));
            assert_eq!(
                read(&fake, &mut keys, MouseKeyboard),
                KeysNow::Restart,
                "{after_the_request:?}"
            );
            a_page_starts(&mut keys, MouseKeyboard);
            assert_eq!(
                read(&fake, &mut keys, MouseKeyboard),
                KeysNow::Nothing,
                "read once more"
            );

            // Refused in between and granted again.
            fake.say(Some(Denied));
            assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Nothing);
            fake.say(Some(Granted));
            assert!(!a_page_starts(&mut keys, MouseKeyboard), "asked once");
            assert_eq!(read(&fake, &mut keys, MouseKeyboard), KeysNow::Restart);
        }
    }

    /// The board of a service with a listening theme whose sound is refused.
    fn refused_sound() -> PermissionBoard {
        let mut board = PermissionBoard::default();
        board.set_listening(true);
        board.set_audio(Some(Denied));
        board
    }

    #[test]
    fn the_causes_of_input_and_focus_follow_their_states_in_the_order_of_the_table() {
        let causes = |board: &PermissionBoard| board.causes().causes;
        let keyboard = |state: Option<PermissionState>, method: InputType| {
            let mut board = PermissionBoard::default();
            board.set_keyboard(state, method);
            causes(&board)
        };
        for method in [MouseKeyboard, OnlyKeyboard] {
            assert_eq!(keyboard(Some(NotAsked), method), [InputMonitoringNotAsked]);
            assert_eq!(keyboard(Some(Denied), method), [InputMonitoringDenied]);
            assert!(keyboard(Some(Granted), method).is_empty());
            assert!(keyboard(None, method).is_empty(), "not read yet");
        }
        for method in [OnlyMouse, Close] {
            assert!(keyboard(Some(NotAsked), method).is_empty() && keyboard(Some(Denied), method).is_empty());
        }

        let accessibility = |state: Option<PermissionState>| {
            let mut board = PermissionBoard::default();
            board.set_accessibility(state);
            causes(&board)
        };
        assert_eq!(accessibility(Some(Denied)), [AccessibilityMissing]);
        assert_eq!(accessibility(Some(NotAsked)), [AccessibilityMissing]);
        assert_eq!(accessibility(Some(Granted)), [AccessibilityGranted]);
        assert!(accessibility(None).is_empty());

        let reveal = |on: Option<bool>, method: InputType| {
            let mut board = PermissionBoard::default();
            board.set_reveal(on, method);
            causes(&board)
        };
        for method in [MouseKeyboard, OnlyMouse] {
            assert_eq!(reveal(Some(true), method), [RevealDesktop]);
            assert!(reveal(Some(false), method).is_empty() && reveal(None, method).is_empty());
        }
        for method in [OnlyKeyboard, Close] {
            assert!(reveal(Some(true), method).is_empty(), "{method:?}");
        }

        // Together, in the order of the table, and each one makes the view one that is told.
        let mut board = refused_sound();
        board.set_keyboard(Some(Denied), MouseKeyboard);
        board.set_accessibility(Some(Denied));
        board.set_reveal(Some(true), MouseKeyboard);
        let all: [PermissionCause; 4] = [
            SystemAudioDenied,
            InputMonitoringDenied,
            AccessibilityMissing,
            RevealDesktop,
        ];
        assert_eq!(causes(&board), all);
        board.set_keyboard(Some(NotAsked), MouseKeyboard);
        board.set_accessibility(Some(Granted));
        assert_eq!(
            causes(&board),
            [
                SystemAudioDenied,
                InputMonitoringNotAsked,
                AccessibilityGranted,
                RevealDesktop
            ]
        );
        // A theme that ends takes the sound's cause alone: the others need no theme.
        board.set_listening(false);
        assert_eq!(
            causes(&board),
            [InputMonitoringNotAsked, AccessibilityGranted, RevealDesktop]
        );
        // The method changes and the causes follow without a new look.
        board.set_keyboard(Some(NotAsked), OnlyMouse);
        assert_eq!(causes(&board), [AccessibilityGranted, RevealDesktop]);
        board.set_reveal(Some(true), OnlyKeyboard);
        assert_eq!(causes(&board), [InputMonitoringNotAsked, AccessibilityGranted]);

        // Any one of the three is a state the Portal is told from, without a theme.
        let mut told = [
            PermissionBoard::default(),
            PermissionBoard::default(),
            PermissionBoard::default(),
        ];
        told[0].set_keyboard(Some(Granted), OnlyMouse);
        told[1].set_accessibility(Some(Denied));
        told[2].set_reveal(Some(false), OnlyMouse);
        assert!(told.iter().all(|board| board.view(true).is_some()));
    }

    #[test]
    fn no_cause_exists_where_the_os_asks_nothing() {
        // The service reads no state there: the board knows the method alone.
        let mut board = PermissionBoard::default();
        board.set_keyboard(None, MouseKeyboard);
        board.set_reveal(None, MouseKeyboard);
        board.set_accessibility(None);
        assert_eq!(board.causes(), PermissionsView::default());
        assert!(!board.told());
        assert_eq!((board.view(false), board.view(true)), (None, None));
        // And nothing is ever sent there, whatever the board holds.
        board.set_keyboard(Some(Denied), MouseKeyboard);
        board.set_accessibility(Some(Denied));
        assert_eq!(board.view(false), None);
        assert!(board.view(true).is_some());
    }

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
