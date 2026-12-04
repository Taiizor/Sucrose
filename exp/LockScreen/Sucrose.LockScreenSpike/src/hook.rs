//! The worker and the hook of the spike (S1): synthetic frames onto the LogonUI lock screen images.
//!
//! `start_worker` is called from `SetUsageScenario` (never from `DllMain`) once per process, only inside `LogonUI.exe` and
//! only while the config is armed. It starts one thread that waits up to 30 s for the window of class
//! `LogonUI Logon Window`, installs a `WH_GETMESSAGE` hook on that window's thread and posts a registered message to it
//! 30 times a second; the hook procedure (running on the XAML UI thread) finds the XAML images `LockLogonImage` and
//! `SwapLockLogonImage`, keeps their original sources, swaps in a 960x540 `WriteableBitmap` and writes a generated frame
//! into it on every tick. Any error, the stop flag, the end of the dead-man time or a vanished window restores the original
//! sources and stops for good (until LogonUI ends).
//!
//! The pure parts (the frame generator, the tree search over plain data, the fail-safe state machine, the give-up rule and
//! the fps meter) are tested here; the XAML and Win32 parts can only run inside LogonUI (05-20).
//!
//! Derived in part from lock-screen-live-wallpaper 1.1.0 by grn15RenS, GPL-3.0,
//! https://github.com/grn15RenS/lock-screen-live-wallpaper; modified: ported from C++/Windhawk to Rust
//! (the LogonUI host check and the crash guard around every entry point), D-19.

use std::time::Duration;

/// The width of the generated frame in pixels.
pub const FRAME_WIDTH: u32 = 960;
/// The height of the generated frame in pixels.
pub const FRAME_HEIGHT: u32 = 540;
/// Frames per second.
pub const FRAME_RATE: u64 = 30;
/// How deep the tree search goes below the root (the legacy hook used the same limit).
pub const MAX_DEPTH: usize = 60;
/// The `x:Name` of the two lock screen images.
pub const TARGET_NAMES: [&str; 2] = ["LockLogonImage", "SwapLockLogonImage"];
/// Give up when no image was ever found this long after the hook started (legacy fail-safe, 30 s).
pub const GIVE_UP_MS: u64 = 30_000;
/// The fps meter reports once after this long.
pub const FPS_WINDOW_MS: u64 = 5_000;

/// Why a frame could not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The buffer is not exactly width x height x 4 bytes (or the size is zero).
    WrongSize {
        /// The bytes the size needs.
        expected: usize,
        /// The bytes the buffer has.
        got: usize,
    },
}

/// Writes the frame at time `t` (seconds) as BGRA into `out`.
pub fn frame(_t: f64, _width: u32, _height: u32, _out: &mut [u8]) -> Result<(), FrameError> {
    unimplemented!("the frame generator")
}

/// A node of a tree to search: a name and its children (a XAML element, or plain data in tests).
pub trait TreeNode: Sized {
    /// The `x:Name` of the node (empty when it has none).
    fn name(&self) -> String;
    /// The direct children.
    fn children(&self) -> Vec<Self>;
}

/// Depth-first search for the first node of each name; the result has one entry per name, in order.
pub fn find_named<N: TreeNode>(_root: &N, _names: &[&str]) -> Vec<Option<N>> {
    unimplemented!("the tree search")
}

/// The names of `names` that were found (the entries of `found` that are `Some`).
pub fn found_names<'a, N>(_names: &[&'a str], _found: &[Option<N>]) -> Vec<&'a str> {
    unimplemented!("the found names")
}

/// The phase of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Not started.
    Idle,
    /// Running: swaps may be recorded.
    Running,
    /// Stopped for good: this process never starts again.
    Stopped,
}

/// What `Session::start` decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartResult {
    /// The session is now running.
    Started,
    /// It already runs: the call changed nothing.
    AlreadyRunning,
    /// The config is not armed: nothing starts.
    Disarmed,
    /// It ran and stopped: it does not start again in this process.
    Finished,
}

/// The fail-safe state machine: which images were swapped and whether the session may run.
#[derive(Debug)]
pub struct Session {
    phase: Phase,
    swapped: Vec<String>,
}

impl Session {
    /// A session that has not started.
    #[must_use]
    pub fn new() -> Self {
        unimplemented!("a new session")
    }
    /// The current phase.
    #[must_use]
    pub fn phase(&self) -> Phase {
        self.phase
    }
    /// The names swapped so far, oldest first.
    #[must_use]
    pub fn swapped(&self) -> &[String] {
        &self.swapped
    }
    /// Starts when armed and not running or finished.
    pub fn start(&mut self, _armed: bool) -> StartResult {
        unimplemented!("start")
    }
    /// Remembers that `name` was swapped (only while running).
    pub fn record_swap(&mut self, _name: &str) {
        unimplemented!("record_swap")
    }
    /// An error: returns the names to restore, newest first, and stops for good.
    pub fn on_error(&mut self) -> Vec<String> {
        unimplemented!("on_error")
    }
    /// A normal stop: same restore list as an error.
    pub fn stop(&mut self) -> Vec<String> {
        unimplemented!("stop")
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

/// True when no image was ever found and `elapsed_ms` reached [`GIVE_UP_MS`].
#[must_use]
pub fn should_give_up(_elapsed_ms: u64, _ever_found: bool) -> bool {
    unimplemented!("should_give_up")
}

/// One fps report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FpsReport {
    /// Frames counted.
    pub frames: u64,
    /// Milliseconds the count covers.
    pub millis: u64,
}

impl FpsReport {
    /// Frames per second.
    #[must_use]
    pub fn per_second(&self) -> f64 {
        self.frames as f64 * 1000.0 / self.millis as f64
    }
}

/// Counts frames and reports once, after [`FPS_WINDOW_MS`].
#[derive(Debug)]
pub struct FpsMeter {
    start_ms: u64,
    frames: u64,
    reported: bool,
}

impl FpsMeter {
    /// A meter that started at `start_ms`.
    #[must_use]
    pub fn new(_start_ms: u64) -> Self {
        unimplemented!("a new meter")
    }
    /// Counts one frame at `now_ms`; returns the report when the window has just passed.
    pub fn tick(&mut self, _now_ms: u64) -> Option<FpsReport> {
        unimplemented!("tick")
    }
}

/// The interval between ticks.
#[must_use]
pub fn tick_interval() -> Duration {
    Duration::from_millis(1000 / FRAME_RATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake XAML tree: names and children as plain data.
    #[derive(Clone)]
    struct Fake {
        name: &'static str,
        children: Vec<Fake>,
    }

    impl TreeNode for Fake {
        fn name(&self) -> String {
            self.name.to_owned()
        }
        fn children(&self) -> Vec<Self> {
            self.children.clone()
        }
    }

    fn node(name: &'static str, children: Vec<Fake>) -> Fake {
        Fake { name, children }
    }

    #[test]
    fn a_frame_fills_exactly_width_times_height_times_four_bytes_and_moves_with_time() {
        let (w, h) = (16u32, 8u32);
        let mut first = vec![0u8; (w * h * 4) as usize];
        let mut second = vec![0u8; (w * h * 4) as usize];
        frame(0.0, w, h, &mut first).expect("a right-sized buffer");
        frame(1.0, w, h, &mut second).expect("a right-sized buffer");
        assert_ne!(first, second, "the gradient moves between two times");
        assert!(
            first.chunks(4).all(|pixel| pixel[3] == 255),
            "every pixel is opaque (BGRA)"
        );
        assert!(first.iter().any(|&byte| byte != 0), "the frame is not black");
    }

    #[test]
    fn a_frame_is_the_same_for_the_same_time() {
        let mut a = vec![0u8; 4 * 4 * 4];
        let mut b = vec![0u8; 4 * 4 * 4];
        frame(2.5, 4, 4, &mut a).unwrap();
        frame(2.5, 4, 4, &mut b).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn a_frame_refuses_a_buffer_of_the_wrong_size() {
        let mut short = vec![0u8; 10];
        assert_eq!(
            frame(0.0, 4, 4, &mut short),
            Err(FrameError::WrongSize { expected: 64, got: 10 })
        );
        let mut long = vec![0u8; 65];
        assert!(frame(0.0, 4, 4, &mut long).is_err());
        let mut empty: Vec<u8> = Vec::new();
        assert!(frame(0.0, 0, 4, &mut empty).is_err(), "a zero width is refused too");
    }

    #[test]
    fn the_search_finds_both_images_at_any_depth_and_reports_which() {
        let tree = node(
            "root",
            vec![
                node("a", vec![node("b", vec![node("LockLogonImage", vec![])])]),
                node(
                    "c",
                    vec![node("d", vec![node("e", vec![node("SwapLockLogonImage", vec![])])])],
                ),
            ],
        );
        let found = find_named(&tree, &TARGET_NAMES);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].as_ref().map(TreeNode::name).as_deref(), Some("LockLogonImage"));
        assert_eq!(
            found[1].as_ref().map(TreeNode::name).as_deref(),
            Some("SwapLockLogonImage")
        );
        assert_eq!(
            found_names(&TARGET_NAMES, &found),
            vec!["LockLogonImage", "SwapLockLogonImage"]
        );
    }

    #[test]
    fn the_search_reports_only_what_exists() {
        let tree = node("root", vec![node("x", vec![node("SwapLockLogonImage", vec![])])]);
        let found = find_named(&tree, &TARGET_NAMES);
        assert!(found[0].is_none());
        assert!(found[1].is_some());
        assert_eq!(found_names(&TARGET_NAMES, &found), vec!["SwapLockLogonImage"]);
        let empty = find_named(&node("root", vec![]), &TARGET_NAMES);
        assert!(empty.iter().all(Option::is_none));
    }

    #[test]
    fn the_search_stops_at_the_depth_limit() {
        let mut deep = node("LockLogonImage", vec![]);
        for _ in 0..MAX_DEPTH {
            deep = node("wrapper", vec![deep]);
        }
        // The target now sits MAX_DEPTH levels below the root: one level past the last visited depth.
        let found = find_named(&node("root", vec![deep]), &TARGET_NAMES);
        assert!(
            found[0].is_none(),
            "a node deeper than {MAX_DEPTH} levels is not visited"
        );
        let mut near = node("LockLogonImage", vec![]);
        for _ in 0..(MAX_DEPTH - 2) {
            near = node("wrapper", vec![near]);
        }
        assert!(find_named(&node("root", vec![near]), &TARGET_NAMES)[0].is_some());
    }

    #[test]
    fn the_search_takes_the_first_of_two_nodes_with_the_same_name() {
        let tree = node(
            "root",
            vec![
                node("first", vec![node("LockLogonImage", vec![node("marker", vec![])])]),
                node("second", vec![node("LockLogonImage", vec![])]),
            ],
        );
        let found = find_named(&tree, &TARGET_NAMES);
        assert_eq!(
            found[0].as_ref().expect("found").children().len(),
            1,
            "the first match, in depth-first order"
        );
    }

    #[test]
    fn a_disarmed_config_means_no_start() {
        let mut session = Session::new();
        assert_eq!(session.start(false), StartResult::Disarmed);
        assert_eq!(session.phase(), Phase::Idle);
        assert_eq!(session.start(true), StartResult::Started, "arming later still starts");
        assert_eq!(session.phase(), Phase::Running);
    }

    #[test]
    fn a_second_start_while_running_is_ignored() {
        let mut session = Session::new();
        assert_eq!(session.start(true), StartResult::Started);
        session.record_swap("LockLogonImage");
        assert_eq!(session.start(true), StartResult::AlreadyRunning);
        assert_eq!(
            session.swapped(),
            ["LockLogonImage"],
            "the second start changed nothing"
        );
    }

    #[test]
    fn an_error_after_a_swap_restores_every_swapped_source_newest_first_and_stops() {
        let mut session = Session::new();
        session.start(true);
        session.record_swap("LockLogonImage");
        session.record_swap("SwapLockLogonImage");
        assert_eq!(session.on_error(), vec!["SwapLockLogonImage", "LockLogonImage"]);
        assert_eq!(session.phase(), Phase::Stopped);
        assert!(session.swapped().is_empty());
        assert!(session.on_error().is_empty(), "nothing is restored twice");
    }

    #[test]
    fn a_stopped_session_never_starts_again_in_the_same_process() {
        let mut session = Session::new();
        session.start(true);
        session.on_error();
        assert_eq!(session.start(true), StartResult::Finished);
        session.record_swap("LockLogonImage");
        assert!(session.swapped().is_empty(), "no swap is recorded after the stop");
    }

    #[test]
    fn a_normal_stop_restores_like_an_error() {
        let mut session = Session::new();
        session.start(true);
        session.record_swap("LockLogonImage");
        assert_eq!(session.stop(), vec!["LockLogonImage"]);
        assert_eq!(session.phase(), Phase::Stopped);
    }

    #[test]
    fn an_error_before_any_swap_stops_with_nothing_to_restore() {
        let mut session = Session::new();
        session.start(true);
        assert!(session.on_error().is_empty());
        assert_eq!(session.phase(), Phase::Stopped);
    }

    #[test]
    fn the_search_gives_up_after_thirty_seconds_without_ever_finding_an_image() {
        assert!(!should_give_up(29_999, false));
        assert!(should_give_up(30_000, false));
        assert!(
            !should_give_up(120_000, true),
            "once found, a later miss is not a give-up"
        );
    }

    #[test]
    fn the_fps_meter_reports_once_after_five_seconds() {
        let mut meter = FpsMeter::new(1_000);
        for step in 0..100u64 {
            assert_eq!(
                meter.tick(1_000 + step * 33),
                None,
                "still inside the first five seconds"
            );
        }
        let report = meter.tick(6_000).expect("five seconds have passed");
        assert_eq!(report.frames, 101);
        assert_eq!(report.millis, 5_000);
        assert_eq!(meter.tick(6_033), None, "reported once only");
        assert!((report.per_second() - 20.2).abs() < 0.01);
    }
}
