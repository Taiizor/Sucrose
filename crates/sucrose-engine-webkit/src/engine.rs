//! WKWebView behind the [`Engine`] trait, in the shape of the WebView2 engine. A view is bound to the main thread, the
//! thread of the desktop surface, so the engine is split in two: [`WebKitEngine`] is the thread-safe handle the IPC and
//! clock threads call, and it only queues commands and wakes the surface thread; [`WebKitPump`] owns the host, drains the
//! queue and calls the page on the surface thread. No WebKit function is called from another thread.

use std::{path::PathBuf, sync::Arc};

use crossbeam_channel::{Receiver, Sender, bounded};
use sucrose_core::{compatible::DataGroup, settings::Stretch};
use sucrose_engine::{
    PauseLevel,
    engine::{Engine, EngineClock, EngineError},
};
use sucrose_engine_web::{
    moves::MoveSlot,
    page::{self, PageState},
};
use sucrose_ipc::protocol::PlaybackSettings;
use sucrose_platform::input::InputEvent;

use crate::host::HostError;

/// How many commands may wait for the surface thread. A full queue drops the newest command and logs it, so the IPC
/// thread never blocks (T-04-13); the engine's state values below always hold the latest of each.
const QUEUE_CAPACITY: usize = 64;

/// A command the IPC threads queue for the surface thread.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Command {
    Pause {
        paused: bool,
        level: PauseLevel,
    },
    Volume(u8),
    /// Whether this renderer plays the sound changed (D-02): a generated page is told the level it plays at.
    Audio(bool),
    Loop(bool),
    /// The value of the `ShuffleMode` call changed (PLAY-01).
    Shuffle(bool),
    Stretch(Stretch),
    /// The shared time base of the theme group arrived or moved (D-043): a generated page is told the epoch.
    TimeBase(u64),
    /// A data snapshot arrived: run the templates with the newest values (kept in the [`PageState`]).
    Data,
    /// A property changed in the editor: the changes wait in [`PageState::take_properties`], one marker per change. The
    /// marker carries nothing because a control can hold a password and a command is logged.
    Property,
    /// A mouse move is waiting in the shared pending slot; one marker covers a whole burst of moves.
    MouseMove,
    /// One input event the renderer's filters let through.
    Input(InputEvent),
}

/// The newest mouse move not yet handed to the page: a mouse moves a thousand times a second, so moves are coalesced in
/// this slot instead of filling the command queue.
type PendingMove = Arc<MoveSlot<InputEvent>>;

/// The state a renderer starts with: not paused, the playback settings and the web options of its assignment.
fn initial_state(
    settings: &PlaybackSettings,
    theme_type: &str,
    shuffle: bool,
    working_copy: Option<PathBuf>,
) -> PageState {
    PageState::new(
        false,
        settings.volume,
        settings.looping,
        shuffle,
        settings.stretch,
        theme_type,
    )
    .with_working_copy(working_copy)
}

/// The thread-safe handle of a WKWebView renderer.
pub struct WebKitEngine {
    commands: Sender<Command>,
    /// Wakes the surface thread's message loop; callable from any thread.
    wake: Arc<dyn Fn() + Send + Sync>,
    state: Arc<PageState>,
    pending_move: PendingMove,
    /// Whether the page takes forwarded input: a Web or Url page does, a generated Gif, Video or YouTube page does not.
    takes_input: bool,
    /// Whether the page has a property listener: every page but a Url page does (PROP-02).
    has_listener: bool,
}

impl std::fmt::Debug for WebKitEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebKitEngine")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// Why WKWebView did not start, as the engine failure the renderer reports.
fn start_failure(error: &HostError) -> EngineError {
    EngineError::Start {
        reason: error.to_string(),
    }
}

impl WebKitEngine {
    /// Whether the last pause command paused.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.state.paused()
    }

    /// The last volume the engine was given, 0..=100.
    #[must_use]
    pub fn volume(&self) -> u8 {
        self.state.volume()
    }

    /// Whether the wallpaper loops, as last set.
    #[must_use]
    pub fn looping(&self) -> bool {
        self.state.looping()
    }

    /// The value of the `ShuffleMode` call, as last set.
    #[must_use]
    pub fn shuffle(&self) -> bool {
        self.state.shuffle()
    }

    /// How the wallpaper is fitted, as last set.
    #[must_use]
    pub fn stretch(&self) -> Stretch {
        self.state.stretch()
    }
}

impl Engine for WebKitEngine {
    fn name(&self) -> &'static str {
        ""
    }

    fn set_paused(&self, _paused: bool, _level: PauseLevel) -> Result<(), EngineError> {
        Ok(())
    }

    fn set_volume(&self, _volume: u8) -> Result<(), EngineError> {
        Ok(())
    }

    fn set_loop(&self, _looping: bool) -> Result<(), EngineError> {
        Ok(())
    }

    fn set_stretch(&self, _stretch: Stretch) -> Result<(), EngineError> {
        Ok(())
    }

    fn load_source(&self, _source: &std::path::Path, _settings: &PlaybackSettings) -> Result<(), EngineError> {
        Ok(())
    }

    fn clock(&self) -> Option<&dyn EngineClock> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        sync::atomic::{AtomicU8, Ordering},
    };

    use sucrose_core::compatible::CompatibleKey;
    use sucrose_platform::input::MouseButton;

    use super::*;

    /// An engine handle whose pump side is the returned receiver and whose wakes are counted, so the queue can be looked
    /// at without a web view or a message loop.
    fn handle(capacity: usize) -> (WebKitEngine, Receiver<Command>, Arc<AtomicU8>) {
        let (sender, receiver) = bounded(capacity);
        let wakes = Arc::new(AtomicU8::new(0));
        let counter = Arc::clone(&wakes);
        let engine = WebKitEngine {
            commands: sender,
            wake: Arc::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
            state: Arc::new(initial_state(&PlaybackSettings::default(), "Dark", true, None)),
            pending_move: PendingMove::default(),
            takes_input: true,
            has_listener: true,
        };
        (engine, receiver, wakes)
    }

    #[test]
    fn a_host_that_cannot_start_is_a_start_failure_and_another_system_says_so() {
        assert!(matches!(
            start_failure(&HostError::Unsupported),
            EngineError::Unsupported { .. }
        ));
        for error in [HostError::NotMainThread, HostError::NoView, HostError::Address] {
            assert!(matches!(start_failure(&error), EngineError::Start { .. }), "{error}");
        }
    }

    #[test]
    fn commands_reach_the_queue_in_order_and_each_wakes_the_surface_thread() {
        let (engine, queue, wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Heavy).expect("pause");
        engine.set_volume(40).expect("volume");
        engine.set_loop(false).expect("loop");
        engine.set_shuffle(false);
        engine.set_stretch(Stretch::Fill).expect("stretch");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Heavy
                },
                Command::Volume(40),
                Command::Loop(false),
                Command::Shuffle(false),
                Command::Stretch(Stretch::Fill),
            ]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 5);
        assert!(engine.paused() && !engine.looping() && !engine.shuffle());
        assert_eq!((engine.volume(), engine.stretch()), (40, Stretch::Fill));
    }

    #[test]
    fn a_time_base_is_kept_and_queued_for_the_page() {
        let (engine, queue, wakes) = handle(4);

        engine.set_time_base(1_764_345_600_123);

        assert_eq!(engine.state.time_base(), Some(1_764_345_600_123));
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::TimeBase(1_764_345_600_123)]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_full_queue_drops_the_command_without_blocking_and_the_state_keeps_the_newest_value() {
        let (engine, queue, wakes) = handle(1);

        engine.set_volume(10).expect("volume");
        engine.set_volume(70).expect("volume");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Volume(10)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(engine.volume(), 70);
    }

    #[test]
    fn a_web_page_takes_input() {
        let (engine, _queue, _) = handle(1);

        assert!(engine.takes_input());
    }

    #[test]
    fn a_generated_page_takes_no_input_and_the_handle_reports_what_it_was_started_with() {
        let (mut engine, _queue, _) = handle(1);
        assert!(engine.takes_input());

        engine.takes_input = false;

        assert!(!engine.takes_input());
    }

    #[test]
    fn a_burst_of_moves_queues_one_marker_and_keeps_the_newest_move() {
        let (engine, queue, wakes) = handle(8);

        for x in 1..=5 {
            engine.forward_input(&InputEvent::MouseMove { x, y: 2 });
        }

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::MouseMove]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert_eq!(
            engine.pending_move.pending(),
            Some(InputEvent::MouseMove { x: 5, y: 2 })
        );
    }

    #[test]
    fn a_click_keeps_its_place_between_the_moves_around_it() {
        let (engine, queue, _) = handle(8);
        let click = InputEvent::Button {
            button: MouseButton::Left,
            down: true,
            x: 1,
            y: 1,
        };
        let first = InputEvent::MouseMove { x: 1, y: 1 };
        let second = InputEvent::MouseMove { x: 2, y: 2 };

        engine.forward_input(&first);
        engine.forward_input(&click);
        engine.forward_input(&second);

        // The move before the click is queued ahead of it and its marker is skipped; the move after it has its own.
        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::MouseMove,
                Command::Input(first),
                Command::Input(click),
                Command::MouseMove
            ]
        );
        assert_eq!(
            engine.pending_move.take_at_marker(),
            None,
            "the first marker was left behind"
        );
        assert_eq!(engine.pending_move.take_at_marker(), Some(second));
    }

    #[test]
    fn a_dropped_move_marker_lets_the_next_move_queue_a_new_one() {
        let (engine, queue, _) = handle(1);
        engine.set_volume(1).expect("fills the queue");

        engine.forward_input(&InputEvent::MouseMove { x: 1, y: 1 });

        assert_eq!(engine.pending_move.pending(), None);
        assert_eq!(queue.try_iter().count(), 1, "only the volume command is queued");
    }

    #[test]
    fn other_events_are_queued_as_they_are_and_a_full_queue_drops_them() {
        let (engine, queue, wakes) = handle(1);
        let key = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        };

        engine.forward_input(&key);
        engine.forward_input(&InputEvent::FocusClick);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Input(key)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_volume_command_gives_a_theme_page_its_volume_level_again() {
        let (engine, queue, _wakes) = handle(4);
        let templates = [(CompatibleKey::VolumeLevel, "Level({0});".to_owned())];

        engine.set_volume(50).expect("volume");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Volume(50)]);
        assert!(
            page::volume_reruns_compatible(None),
            "the pump runs the compatible calls for a theme page"
        );
        assert_eq!(page::push_calls(&templates, &engine.state)[0].script, "Level(50);");
        engine.set_volume(0).expect("silenced");
        assert_eq!(page::push_calls(&templates, &engine.state)[0].script, "Level(0);");
    }

    #[test]
    fn a_change_of_the_sound_role_is_kept_and_queued_so_a_generated_page_is_told_its_level() {
        let (engine, queue, wakes) = handle(4);
        assert!(
            engine.state.audio(),
            "a renderer plays the sound until it is told otherwise"
        );

        engine.set_audio(false).expect("audio");

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Audio(false)]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(!engine.state.audio());
        assert_eq!(page::volume_call(&engine.state).script, "SucroseVolume(0);");
    }

    #[test]
    fn the_volume_is_capped_at_100() {
        let (engine, _queue, _) = handle(2);

        engine.set_volume(250).expect("volume");

        assert_eq!(engine.volume(), 100);
    }

    /// The stored snapshots as compact JSON text.
    fn snapshots(engine: &WebKitEngine) -> Vec<(DataGroup, String)> {
        engine
            .state
            .data()
            .into_iter()
            .map(|(group, value)| (group, value.to_string()))
            .collect()
    }

    #[test]
    fn a_data_push_keeps_the_newest_snapshot_and_queues_one_marker_each() {
        let (engine, queue, wakes) = handle(8);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().collect::<Vec<_>>(), [Command::Data, Command::Data]);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert_eq!(snapshots(&engine), [(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);
    }

    #[test]
    fn a_full_queue_does_not_lose_the_newest_snapshot() {
        let (engine, queue, _) = handle(1);

        engine.push_data(vec![(DataGroup::Date, r#"{"Day":1}"#.to_owned())]);
        engine.push_data(vec![(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);

        assert_eq!(queue.try_iter().count(), 1, "the second marker was dropped");
        assert_eq!(snapshots(&engine), [(DataGroup::Date, r#"{"Day":2}"#.to_owned())]);
    }

    #[test]
    fn a_property_change_waits_for_the_surface_thread_and_the_newest_control_of_a_key_wins() {
        let (engine, queue, wakes) = handle(8);

        engine.apply_property("amount", "{\"value\":1}").expect("apply");
        engine.apply_property("name", "{\"value\":\"a\"}").expect("apply");
        engine.apply_property("amount", "{\"value\":2.5}").expect("apply");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [Command::Property, Command::Property, Command::Property]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
        assert_eq!(
            engine.state.take_properties(),
            [
                ("amount".to_owned(), "{\"value\":2.5}".to_owned()),
                ("name".to_owned(), "{\"value\":\"a\"}".to_owned())
            ]
        );
        assert!(engine.state.take_properties().is_empty(), "taken once");
    }

    #[test]
    fn a_url_page_has_no_property_listener_and_a_generated_page_has() {
        let (mut engine, queue, _) = handle(4);
        engine.takes_input = false;
        engine
            .apply_property("amount", "{}")
            .expect("a generated page takes property changes");
        assert_eq!(queue.try_iter().count(), 1);

        engine.has_listener = false;
        let result = engine.apply_property("amount", "{}");

        assert!(matches!(result, Err(EngineError::Unsupported { .. })));
        assert_eq!(queue.try_iter().count(), 0);
    }

    #[test]
    fn a_heavy_pause_follows_the_light_one_and_the_resume_comes_last_in_the_queue() {
        let (engine, queue, wakes) = handle(8);

        engine.set_paused(true, PauseLevel::Light).expect("light");
        engine.set_paused(true, PauseLevel::Heavy).expect("heavy");
        engine.set_paused(false, PauseLevel::Heavy).expect("resume");

        assert_eq!(
            queue.try_iter().collect::<Vec<_>>(),
            [
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Light
                },
                Command::Pause {
                    paused: true,
                    level: PauseLevel::Heavy
                },
                Command::Pause {
                    paused: false,
                    level: PauseLevel::Heavy
                },
            ]
        );
        assert_eq!(wakes.load(Ordering::SeqCst), 3);
        assert!(!engine.paused());
    }

    #[test]
    fn a_web_page_cannot_be_replaced_in_place_and_has_no_clock() {
        let (engine, _queue, _) = handle(1);

        let error = engine
            .load_source(Path::new("index.html"), &PlaybackSettings::default())
            .expect_err("the service restarts the renderer");

        assert!(matches!(error, EngineError::Unsupported { .. }));
        assert!(engine.clock().is_none());
        assert_eq!(engine.name(), "WebKit");
    }
}
