//! Service mode: owns the endpoint (single instance, D-023), starts a renderer and listens to it.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::Entry},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

pub(crate) mod properties;

use anyhow::Context as _;
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use sucrose_config::{
    migrate::{keep_legacy_library, migrate},
    model::{Engine, Settings, Warehouse},
    store::LoadOutcome,
};
use sucrose_core::{
    APP_LONG_NAME,
    compatible::DataGroup,
    library,
    paths::{
        data_dir, legacy_data_dir, legacy_properties_cache_dir, legacy_setting_dir, properties_cache_dir,
        properties_dir, setting_dir,
    },
    theme::{SelectedTheme, ThemeRejection, ThemeSource, WallpaperType, check_selected},
    version::app_version,
};
use sucrose_ipc::{
    Checked, Connection, EndpointKeeper, IpcError, Listener, blob,
    frame::{MAX_FRAME, encoded_len},
    portal::{
        CreateFailure, CreateStageView, DeleteOutcome, DisplayView, EngineReportView, ExportOutcome, Launch,
        LaunchReply, MAX_ADAPTERS, MAX_IMPORT_FILES, MAX_PATH_TEXT, MaintainReport, MoveOutcome, MoveRefusal,
        NoticesView, PermissionsView, PortalEvent, PortalPage, PortalRequest, PropertiesFailure, PropertiesView,
        PropertyFileOutcome, PublishStageView, ReportStateView, RuleState, RuntimeState, SaveOutcome, SettingChange,
        StartupMode, StoreCardRef, StoreInstallFailure, StoreInstallView, SystemActionView, SystemFailureView,
        UseOutcome, UseRefusal,
    },
    protocol::{
        Assignment, ClockTick, InputSettings, PROTOCOL_VERSION, PlaybackSettings, Role, ToRenderer, ToService,
        WebOptions,
    },
    service_endpoint,
};
use sucrose_platform::{
    AutostartState, EventLoop, Flow, GpuPreferenceChange, LoopEnd, LoopEvent, LoopProxy, LoopSignals, LoopTimers,
    MonitorInfo, Permission, PermissionState, PlatformError, PowerEvent, RectPx, SessionEvent, Tray, TrayAction,
    TrayEntry, TrayImages,
};
// ScreenArea is read below to choose the surface rectangle.
use sucrose_core::settings::{
    DisplayScreenType, EngineType, GpuPreference, PauseKind, PerformanceType, RuleCondition, ScreenArea, ThemeMode,
};
use sucrose_engine::EngineId;
use sucrose_engine_web::{args, profile::ProfileKind};

use self::properties::{OpenError, PropertiesHost, ensure_imported};
use crate::{
    backup,
    busy::BusyHold,
    clean, crash,
    cycling::{self, CYCLING_TIMER, CyclingModule},
    data_hub::{DataModule, DataSettings, Delivery, Thumbnails, system_sampling_with_thumbnails},
    desktop_icons::IconsKeeper,
    discord::{DiscordModule, unix_now},
    engines::{self, EngineReport, FallbackCause, FallbackNote, Fallbacks},
    fullscreen::{RuleAction, covered_monitors, covered_surfaces},
    governor::{GOVERNOR_POLL_MS, GOVERNOR_TIMER, Governor, RuleSet, Signals, desktop_has_focus},
    i18n,
    install::{InstallStage, InstallWorker, Prerequisite, SystemSteps},
    keep_awake::{self, KeepAwake},
    library_ops::{self, FinishStats, MaintainInput, MoveFailure, MovePlanDone, MoveStats, RealOps},
    lifecycle::{Closing, should_exit, start_actions},
    lock_screen::{self, LockScreenWorker},
    logs,
    modules::{
        MEMORY_TIMER, MemoryModule, ModuleAction, PortalEnd, end_portal, module_off, pids_by_slot, start_module,
        tray_action,
    },
    notices::{self, Marker, Notices},
    os_wallpaper::{self, Driver as OsPicture, Hold, PlanTarget, Wanted as OsPictureWanted},
    permissions::{
        KeyboardAsk, KeysNow, Looks, PermissionBoard, PermissionReading, PermissionSource, follow_method, has_keyboard,
        spawn_look, state_word, takes_keys,
    },
    placement::{self, Placement, PlacementAction, SPAN_TARGET, Target},
    portal_link::{
        PortalAdmission, PortalLink, PortalRegistry, ask_service_to_open_portal, clip, editor_only_args, portal_args,
        runtime_state, spawn_pending,
    },
    power_override::{self, PowerOverrideWorker},
    privacy,
    settings_host::{SettingsHost, arguments_answer, check_in_library, describe},
    signals::{GraphicTarget, NetworkTarget, SignalWorker, Wants, graphic_targets},
    sound::{SOUND_TIMER, Scanner, Silence, SoundModule, SoundRules, heard_volume},
    startup::{self, ReadStamp, StartupDone, StartupRead, StartupRequests, StartupWork, SystemStartup},
    store_ops::{StoreFetch, StoreParams, StoreWorker, SystemStore, take_cards, take_preview},
    supervisor::{
        Decision, Exhausted, ExitClass, Exited, RestartBudget, START_FAILED, ShellRestart, Supervisor, classify_exit,
        decide_exit,
    },
    system_ops::{self, Queued, SystemJob, SystemReport, SystemWorker},
    telemetry::TelemetryHost,
    theme_ops::{self, ThemeDirs, ThemeWorker},
    topology::{
        Debounce, SlotMap, TOPOLOGY_DEBOUNCE, TOPOLOGY_SETTLE, TimerCommand, primary, web_profile_owner, with_area,
    },
    tray_menu::{self, MenuChange, RunningWallpaper, TrayCommand, TrayState},
    update::{self, CheckKind, UpdateDeps, UpdateModule},
};

/// What the threads of the service tell its main thread.
#[derive(Debug)]
enum Event {
    /// A message from the renderer of `slot`, started as process `pid`. Both are the ones verified at its Hello, never
    /// read from the message.
    Renderer { slot: u8, pid: u32, message: ToService },
    /// A renderer process ended.
    Exited(Exited),
    /// The shutdown worker finished closing every renderer.
    ShutdownDone,
    /// The user chose an item of the tray menu, or double-clicked the icon.
    Tray(TrayAction),
    /// A Portal said hello on a connection of its own. The main thread decides whether it is the one Portal.
    PortalConnected {
        /// The writer of that connection.
        link: PortalLink,
        /// The Portal protocol version it announced.
        version: u16,
        /// Where the main thread tells the reader thread whether this Portal was turned away because another is
        /// open (`true`), in which case the connection is read for the foreground grant instead of for requests.
        turned_away: Sender<bool>,
    },
    /// The foreground right was passed on (a second `sucrose` or a second Portal): the registered Portal comes to the
    /// front.
    PortalFocus {
        /// The page to show.
        page: Option<PortalPage>,
    },
    /// A request of the Portal on `connection`.
    Portal {
        /// Identifies the connection, as in [`PortalLink::connection`].
        connection: u64,
        /// What it asks.
        request: PortalRequest,
    },
    /// The Portal on `connection` disconnected.
    PortalGone {
        /// Identifies the connection.
        connection: u64,
    },
    /// The watcher of the process of the Portal that Close Applications told to close found it ended, or found it cannot watch it
    /// ([`watch_portal_process`]).
    PortalProcess {
        /// The Portal's process id, as it said in its hello.
        pid: u32,
        /// What the watcher found.
        watch: PortalWatch,
    },
    /// A launcher (a second `sucrose`) asked the service to open the Portal. The answer goes back through `reply`.
    Launch {
        /// The page the Portal is to show.
        page: Option<PortalPage>,
        /// Where the main thread puts the answer for the launcher's connection.
        reply: Sender<LaunchReply>,
    },
    /// The person opened the app while it runs ([`LoopEvent::Reopen`]): handled as a launch without a page, with no
    /// launcher that waits for an answer.
    Reopen,
    /// A `sucrose --login` found this service running (macOS, [`Launch::LoginStart`]).
    LoginStart,
    /// The wait for the login start of a newly registered login item is over ([`LOGIN_TIMER`]).
    LoginCheckDue,
    /// The worker that puts the LaunchAgent file in the login item's place ended; why it could not, if so.
    LoginReplaced(Result<(), String>),
    /// A launcher (the setup at its Closing stage) asked the service to close every Sucrose application for its install
    /// ([`Launch::CloseForUpdate`], 05-103). The answer goes back through `reply`.
    SetupClose {
        /// Where the main thread puts the answer for the launcher's connection.
        reply: Sender<LaunchReply>,
        /// Closed once the connection's thread has written the answer, which the end of the service waits for
        /// ([`answers_written`]).
        written: Receiver<()>,
    },
    /// A look at a wallpaper's home network address ended (06-71); it names the look, never the address.
    LocalNetwork { look: u64, blocked: bool },
    /// The library-ops worker finished a maintenance run.
    LibraryOps(LibraryDone),
    /// The library-ops worker finished a step of the library move.
    LibraryMove(MoveStep),
    /// The `startup-legacy` worker read the stored startup mode's own entry and whether the C# app has a start entry.
    StartupLegacy(StartupRead),
    /// The `startup-change` worker finished the OS steps of a startup request.
    StartupChange(StartupDone),
    /// The install worker reached a stage of the install the Portal asked for.
    Install(InstallStage),
    /// The store worker answered a store request of the Portal (STOR-01, STOR-02): a [`PortalEvent::StoreIndex`] or a
    /// [`PortalEvent::StoreCard`], sent to the Portal as it is. A job's last answer carries the job's hold: the store worker counts
    /// as busy until the main thread has handled that answer ([`crate::busy`]).
    Store(PortalEvent, Option<BusyHold>),
    /// The theme worker answered a request of the Portal (Round C): a [`PortalEvent::ThemeDeleted`], an import row, a create stage or a
    /// [`PortalEvent::ThemeSaved`], sent to the Portal as it is. A job's last answer carries the job's hold, as for [`Event::Store`].
    Theme(PortalEvent, Option<BusyHold>),
    /// The system worker answered a job (Round D, SVC-07) or read a restore (SVC-08), or the main loop asked itself to reset: see
    /// [`SystemReport`]. A job's answer carries the job's hold, as for [`Event::Store`], and so does the reset ([`reset_event`]).
    System(SystemReport, Option<BusyHold>),
    /// The update module reported (Round E, SVC-03): a stage of the check for the Portal, or the check time to save.
    Update(update::UpdateReport),
    /// The lock screen worker has an event for the Portal (05-115): a progress step, an outcome or a fresh view.
    LockScreen(PortalEvent),
    /// The person chose where the tray's Create Log File writes the bundle in the native save dialog.
    LogFile(PathBuf),
    /// The sound scan thread found that another application started or stopped playing sound (PLAY-04).
    SoundOthers(bool),
    /// The data hub read what the OS says about the sound permission, or the person answered its question (06-61).
    /// `None` when the OS gives no answer.
    Permission(Option<PermissionState>),
    /// The thread `permission-read` read Input Monitoring, Accessibility and the setting about a click on the wallpaper
    /// (D-11, D-13, D-26).
    PermissionRead(PermissionReading),
    /// The request for Input Monitoring ended: what holds is read again, the request's own answer is not taken for it.
    PermissionAnswered,
    /// The worker that imports the C# property caches (D-20) finished: how many files it copied, or why it stopped.
    PropertiesImported(Result<usize, String>),
    /// The desktop icons keeper finished a change the Portal asked for (macOS, D-23): the answer, with the state read back
    /// after the file manager was restarted.
    DesktopIcons(PortalEvent),
    /// The OS-wallpaper worker finished a job (DESK-09).
    OsPicture(os_wallpaper::Finished),
    /// The OS-wallpaper worker saves the picture the user had before it changes anything (DESK-09): the setting is
    /// written on the main thread, and the worker waits for the answer.
    OsPictureSave {
        /// The user's own picture, as the OS reported it.
        path: String,
        /// Where the answer goes.
        reply: Sender<Result<(), String>>,
    },
    /// The worker that checks Windows Slideshow turned on with the OS finished (DESK-09).
    OsSlideshow {
        /// The Portal connection that asked.
        connection: u64,
        /// The change that waited for the answer.
        change: SettingChange,
        /// Whether the slideshow could be turned off.
        result: Result<(), String>,
    },
    /// The worker that copies a file into a filedropdown's folder finished.
    PropertyFile {
        /// The theme's library folder.
        folder: String,
        /// The filedropdown's property name.
        key: String,
        /// The name of the file now in the folder, or why it was not copied.
        result: Result<String, PropertyFileOutcome>,
    },
}

/// What the library-ops worker reports: the counts for the Portal and the showcase names for the settings.
#[derive(Debug)]
struct LibraryDone {
    report: MaintainReport,
    /// Showcase folder names that are in the library now and must be recorded in `Warehouse.Showcase`.
    copied: Vec<String>,
}

/// The report of a maintenance that did nothing.
const NOTHING_MAINTAINED: MaintainReport = MaintainReport {
    showcase_copied: 0,
    corrupt_moved: 0,
    corrupt_skipped: 0,
};

/// What a MaintainLibrary request does given what else touches the library (WR-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaintenanceDecision {
    /// Start a library-ops run.
    Start,
    /// A run is going: its report answers this request too.
    Wait,
    /// A library move runs: nothing is maintained and the Portal is told so at once.
    AnswerNothing,
}

/// Logs one `monitor identified` line per monitor, so the ids settings remember a monitor by (D-08) can be read from
/// the Service log.
fn log_monitors_identified(monitors: &[MonitorInfo]) {
    for monitor in monitors {
        tracing::info!(
            device = %monitor.id,
            stable_id = %monitor.stable_id(),
            edid = ?monitor.edid,
            friendly = ?monitor.friendly,
            "monitor identified"
        );
    }
}

/// What a MaintainLibrary request does: maintenance and a library move never run together (WR-01); the move side is
/// `MoveEnv::start`'s Busy refusal. `running` is a library-ops run that is going, `moving` a library move.
fn maintenance_decision(running: bool, moving: bool) -> MaintenanceDecision {
    if running {
        MaintenanceDecision::Wait
    } else if moving {
        MaintenanceDecision::AnswerNothing
    } else {
        MaintenanceDecision::Start
    }
}

/// What the main thread does when a Portal connection ends (WR-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PortalGoneEffect {
    /// Re-check the exit rule: the service may have been kept alive only by this Portal.
    check_exit: bool,
    /// Tell the closing sequence its Portal's connection ended (the Portal's process may still run). Only the registered Portal is the
    /// one it waits for.
    tell_closing: bool,
}

/// What a Portal connection that ended asks of the main thread. `was_registered` is whether it was the registered
/// one: every ended connection re-checks the exit rule, but only the registered Portal counts for the closing
/// sequence.
fn portal_gone_effect(was_registered: bool) -> PortalGoneEffect {
    PortalGoneEffect {
        check_exit: true,
        tell_closing: was_registered,
    }
}

/// The OS recycle bin or trash for the library-ops, theme and system workers.
pub(crate) struct OsBin;

impl library_ops::Trash for OsBin {
    fn move_to_trash(&self, path: &std::path::Path) -> Result<(), String> {
        sucrose_platform::move_to_trash(path).map_err(|error| error.to_string())
    }
}

/// The sentence a Windows Slideshow change that could not be carried out is answered with.
const SLIDESHOW_REFUSED: &str = "The Windows slideshow could not be turned off.";

/// What the Windows picture and the slideshow rule are asked for now: the settings and the wallpapers placed on each monitor.
/// No monitor counts as playing once the wallpaper was stopped: the user closed it from the tray, a performance rule holds
/// the wallpaper of every monitor closed, or the service is closing (`closing`). While Background Image is on that puts the
/// saved picture back ([`os_wallpaper::Driver`]), as every stop of the legacy engine does (`Kill.Stop` calls
/// `ResetDefault`: the tray Close, the rule Close, the exit); Open Wallpaper and a rule that lets go place the wallpaper
/// again, which applies the thumbnails again. A rule that closes the wallpaper of some monitors only (the fullscreen rule
/// with the scope "Only that screen") changes nothing while another monitor still plays: the legacy app had one engine and
/// one picture for every monitor, so its rule Close always stopped everything, and here the pictures stay as they are
/// until no monitor plays.
fn os_picture_wanted(
    settings: &Settings,
    fleet: &Fleet,
    library: PathBuf,
    cache: PathBuf,
    closing: bool,
    slideshow: bool,
) -> OsPictureWanted {
    let targets = if closing || os_picture_stopped(fleet) {
        Vec::new()
    } else {
        fleet
            .targets
            .iter()
            .map(|(id, theme)| PlanTarget {
                device_path: fleet
                    .connected
                    .iter()
                    .find(|monitor| monitor.id == *id)
                    .and_then(|monitor| monitor.device_path.clone()),
                theme: theme.clone(),
            })
            .collect()
    };
    OsPictureWanted {
        background: settings.engine.background_image,
        // Where the OS has no call for its slideshow (macOS) the two wishes are cut here, and the stored values stay: an
        // apply stops at the first error of that call, so settings brought over from Windows would otherwise turn
        // Background Image off at once (D-29).
        disable_slideshow: slideshow && settings.engine.disable_slideshow,
        live: slideshow && settings.engine.disable_slideshow_live,
        mode: fleet.placement.mode,
        targets,
        library,
        cache,
    }
}

/// Whether no wallpaper counts as placed for the Windows picture: none is, the user closed it from the tray, or a
/// performance rule holds the wallpaper of every monitor closed.
fn os_picture_stopped(fleet: &Fleet) -> bool {
    let closed_by_rule = |monitor: &String| fleet.governor.as_ref().is_some_and(|governor| governor.closes(monitor));
    fleet.closed_by_user || fleet.targets.keys().all(closed_by_rule)
}

/// Starts a job of the OS-wallpaper driver on its worker. When the thread cannot start the job is dropped and the driver is
/// told it ended, so the next request is not held back.
fn start_os_picture(driver: &mut OsPicture, generation: u64, job: os_wallpaper::Job, saved: &str, notifier: &Notifier) {
    let done = notifier.clone();
    let saver = notifier.clone();
    let started = os_wallpaper::spawn_job(
        generation,
        job,
        move |finished| {
            done.send(Event::OsPicture(finished));
        },
        move |path| {
            let (reply, answer) = crossbeam_channel::bounded(1);
            if !saver.send(Event::OsPictureSave {
                path: path.to_owned(),
                reply,
            }) {
                return Err(os_wallpaper::OsWallpaperError::new("the service is closing"));
            }
            match answer.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(reason)) => Err(os_wallpaper::OsWallpaperError::new(reason)),
                Err(_) => Err(os_wallpaper::OsWallpaperError::new(
                    "the picture could not be saved in time",
                )),
            }
        },
    );
    if !started {
        let _ = driver.done(
            &os_wallpaper::Finished {
                generation,
                failed: None,
                not_ready: false,
                set: Vec::new(),
                previous_unknown: false,
                owed_spaces: driver.owes_spaces(),
                copies_left: false,
                restored: false,
            },
            saved,
        );
    }
}

/// Looks at the pictures of the open Spaces while one is watched, and starts the restore they call for. `true` when they
/// were read and none was a copy of Sucrose's, which macOS may still answer for the Space that is being left.
fn look_at_open_spaces(
    driver: &mut OsPicture,
    saved: &str,
    data_root: Option<&Path>,
    platform: &dyn sucrose_platform::Platform,
    notifier: &Notifier,
) -> bool {
    let shows_a_copy = || {
        data_root.is_some_and(|root| {
            platform
                .os_wallpapers()
                .is_ok_and(|shown| os_wallpaper::shows_a_copy(root, &shown))
        })
    };
    let (started, saw_none) = driver.space_looked(saved, shows_a_copy);
    if let Some((generation, job)) = started {
        start_os_picture(driver, generation, job, saved, notifier);
    }
    saw_none
}

/// Looks at what the Windows picture and the slideshow rule are asked for and starts the worker when that changed
/// (DESK-09). A service that closes (`quitting`) asks for what a stopped wallpaper asks for: with Background Image on
/// and a wallpaper placed that is one restore of the saved picture, and nothing else is started from then on.
fn follow_os_picture(
    driver: &mut OsPicture,
    host: &mut SettingsHost,
    fleet: &Fleet,
    data_root: Option<&Path>,
    notifier: &Notifier,
    quitting: bool,
    slideshow: bool,
) {
    let (Some(root), Some(cache)) = (data_root, sucrose_core::paths::cache_dir()) else {
        return;
    };
    let settings = host.settings();
    let library = settings.library_location(root);
    let wanted = os_picture_wanted(settings, fleet, library, cache, quitting, slideshow);
    let saved = settings.engine.background_image_path.clone();
    if let Some((generation, job)) = driver.follow(wanted, &saved) {
        start_os_picture(driver, generation, job, &saved, notifier);
    }
}

/// Windows Slideshow turned on while a wallpaper is applied is checked with the OS first, on a worker; the change waits for
/// the answer (UI-SPEC E2). Every other request, and a change the worker approved, goes on as it is.
fn os_slideshow_gate(
    request: PortalRequest,
    connection: u64,
    driver: &mut OsPicture,
    (fleet, notifier): (&Fleet, &Notifier),
) -> Option<PortalRequest> {
    let PortalRequest::Change(change) = &request else {
        return Some(request);
    };
    let applied = fleet.has_jobs() && !os_picture_stopped(fleet);
    if driver.hold_toggle(change, applied) == Hold::Pass {
        return Some(request);
    }
    let waiting = change.clone();
    let answer = notifier.clone();
    let started = os_wallpaper::spawn_toggle(move |result| {
        answer.send(Event::OsSlideshow {
            connection,
            change: waiting,
            result: result.map_err(|error| error.to_string()),
        });
    });
    // Without a thread the change goes on unchecked: the slideshow rule still turns the slideshow off at the next wallpaper.
    if started { None } else { Some(request) }
}

/// Starts the `library-ops` thread for one maintenance run (T-03-50): copying and moving never run on the main thread.
/// The result comes back as `Event::LibraryOps`, also when the worker panics. `false` when the thread cannot start.
fn start_library_ops(input: MaintainInput, notifier: &Notifier) -> bool {
    let notifier = notifier.clone();
    let started = thread::Builder::new().name("library-ops".to_owned()).spawn(move || {
        let done = std::panic::catch_unwind(|| library_ops::maintain(&input, &OsBin)).map_or_else(
            |_| {
                tracing::error!("the library maintenance panicked");
                LibraryDone {
                    report: NOTHING_MAINTAINED,
                    copied: Vec::new(),
                }
            },
            |(report, copied)| LibraryDone { report, copied },
        );
        notifier.send(Event::LibraryOps(done));
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the library-ops thread");
            false
        }
    }
}

/// Starts the `startup-legacy` thread that reads Sucrose's own start entry of the `stored` mode and looks for a start
/// entry of the C# app. Neither runs on the main thread: the first asks the Task Scheduler, which has no time limit
/// (on macOS a system daemon), and the second may start a short-lived process. With `repair` (the read at the service's
/// start) the entry is put right before it is read. The answer comes back as `Event::StartupLegacy` and carries
/// `stamp`, which says when the read was ordered: one that a startup request overtook is not used for the entry.
/// `false` when the thread cannot start.
fn start_legacy_check(stored: StartupMode, stamp: ReadStamp, exe: &Path, repair: bool, notifier: &Notifier) -> bool {
    let notifier = notifier.clone();
    let exe = exe.to_path_buf();
    let started = thread::Builder::new().name("startup-legacy".to_owned()).spawn(move || {
        let read = std::panic::catch_unwind(|| StartupRead {
            stored,
            stamp,
            state: startup::read_entry(&SystemStartup, stored, &exe, repair),
            legacy: sucrose_platform::legacy_entry(),
        })
        .unwrap_or_else(|_| {
            tracing::error!("the read of the start entries panicked");
            StartupRead {
                stored,
                stamp,
                state: AutostartState::default(),
                legacy: false,
            }
        });
        notifier.send(Event::StartupLegacy(read));
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the startup-legacy thread");
            false
        }
    }
}

/// Starts the `login-replace` thread that puts the LaunchAgent file in the place of a login item macOS does not start
/// ([`sucrose_platform::replace_login_item_with_file`]). The outcome comes back as `Event::LoginReplaced`. `false` when
/// the thread cannot start.
fn start_login_replace(exe: &Path, notifier: &Notifier) -> bool {
    let notifier = notifier.clone();
    let exe = exe.to_path_buf();
    let started = thread::Builder::new().name("login-replace".to_owned()).spawn(move || {
        let done = sucrose_platform::replace_login_item_with_file(&exe).map_err(|error| error.to_string());
        notifier.send(Event::LoginReplaced(done));
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the login-replace thread");
            false
        }
    }
}

/// Starts the `startup-change` thread for the OS steps of a startup request (`startup::run`): writing, reading back and
/// removing start entries asks the registry and the Task Scheduler, and a mode behind a permission prompt waits for the
/// user, so none of it runs on the main thread. The outcome comes back as `Event::StartupChange`, also when the worker
/// panics. `false` when the thread cannot start.
fn start_startup_change(work: StartupWork, exe: &Path, notifier: &Notifier) -> bool {
    let notifier = notifier.clone();
    let exe = exe.to_path_buf();
    let lost = work.lost();
    let started = thread::Builder::new().name("startup-change".to_owned()).spawn(move || {
        let done = std::panic::catch_unwind(|| startup::run(work, &exe, &SystemStartup)).unwrap_or_else(|_| {
            tracing::error!("the startup change panicked");
            lost
        });
        notifier.send(Event::StartupChange(done));
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the startup-change thread");
            false
        }
    }
}

/// The loop timer of a library move (1 and 2 belong to the topology debounce, 3 to the performance governor, 4 to the memory
/// report, 5 to Close Applications): the renderers get this long to leave before the move ends them.
const MOVE_TIMER: u32 = 6;

/// How long the renderers get to close for a library move before they are ended.
const MOVE_CLOSE_GRACE_MS: u32 = 4000;

/// The loop timer that ends the wait for a renderer's answer to Open DevTools (7; 1 to 6 are taken above).
const DEVTOOLS_TIMER: u32 = 7;

/// The loop timer that ends the exit's wait for a startup request (10; 9 is the sound module's): Priority startup runs
/// behind the OS's elevation prompt, which waits for the user, so a service that is closing may not wait for it without a
/// limit.
const STARTUP_EXIT_TIMER: u32 = 10;

/// How long a closing service waits for a startup request on its worker (a prompt left open, or an elevated step that
/// hangs) before it exits anyway.
const STARTUP_EXIT_WAIT_MS: u32 = 20_000;

/// The loop timer of the property writes (8): the working copy of an edited theme is written at most every 300 ms.
const PROPERTIES_TIMER: u32 = 8;

/// The loop timer that keeps the endpoint files of a Unix service (12; 1 to 11 are taken): first 5 s after the start, then
/// every hour, which is one wake of an idle service an hour (D-080). Where the endpoint is no file, on Windows, it is
/// never set.
const ENDPOINT_TIMER: u32 = 12;

/// The loop timer of the second look at a Space (macOS): armed once by a Space change whose first look saw no copy of
/// Sucrose's, and gone when it has fired ([`os_wallpaper::Driver::space_looked`]).
const SPACE_TIMER: u32 = 13;

/// The loop timer of the wait for the login start of a newly registered login item (macOS): armed once for a
/// registration and gone when it has fired ([`startup::LoginCheck`]).
const LOGIN_TIMER: u32 = 14;

/// How long that wait is. launchd runs the item the moment it is registered, so a start that works takes a second or
/// two; the rest is margin for a busy Mac.
const LOGIN_CHECK_MS: u32 = 30_000;

/// How long after that change the Space is looked at again.
const SPACE_LOOK_AGAIN_MS: u32 = 1_000;

/// When the endpoint files are looked at first.
const ENDPOINT_FIRST_MS: u32 = 5_000;

/// How often the endpoint files are looked at after that: far below the three days after which macOS removes a file of the
/// temporary folder.
const ENDPOINT_EVERY_MS: u32 = 60 * 60 * 1000;

/// Where the one-time import of the C# property caches (D-20) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImportPhase {
    /// No property request came yet.
    Idle,
    /// The worker copies the files; property requests wait.
    Running,
    /// The import is over (or was not needed); requests run at once.
    Done,
}

/// How long the Portal's Open DevTools waits for the renderer to say that the developer tools are open; later it is
/// answered as failed.
const DEVTOOLS_WAIT_MS: u32 = 5000;

/// What the Portal is told when the service has no library folder to work with.
const LIBRARY_UNAVAILABLE: &str = "the library folder is not available";

/// A library move that is going on (LIB-09, D-07). The renderers close first so no file is held open, then the content
/// moves on the library-ops worker, the setting is written on the main thread, the old copy is removed and the
/// wallpaper starts again from wherever the library is now.
#[derive(Debug)]
struct LibraryMove {
    source: PathBuf,
    destination: PathBuf,
    /// Whether the content moves along (`Library.Move`); otherwise only the location changes.
    carry: bool,
    stage: MoveStage,
    /// The renderer slots this move closed: the ones it brings back.
    closed: Vec<u8>,
    /// Set when this is not a move but a clear of the cache or the library (SVC-08): the wallpapers are stopped the way a move
    /// stops them, the system worker runs the job and the wallpapers start again.
    clear: Option<ClearFlow>,
}

/// The clear a [`LibraryMove`] stands in for.
#[derive(Debug)]
struct ClearFlow {
    /// What the Portal asked for.
    action: SystemActionView,
    /// The job the system worker runs once the renderers have ended; taken when it is queued.
    job: Option<SystemJob>,
}

/// What a Clear Cache or Clear Library hands the main loop.
struct ClearStart {
    action: SystemActionView,
    job: SystemJob,
    /// Whether the selection is emptied first (Clear Library).
    unselect: bool,
}

/// Where a [`LibraryMove`] waits.
#[derive(Debug)]
enum MoveStage {
    /// For the renderers to end.
    Closing,
    /// For the worker to move the content.
    Copying,
    /// For the worker to remove the old copy, after the setting was written.
    Finishing,
    /// For the worker to put the content back after the setting could not be written.
    RollingBack { reason: String },
    /// For the system worker to end the clear (the renderers have ended).
    Clearing,
}

/// What the library-ops worker reports of a move step.
#[derive(Debug)]
enum MoveStep {
    /// The content is in the destination and verified, or why not (and everything is back).
    Copied(Result<MovePlanDone, MoveFailure>),
    /// The old copy is removed.
    Finished { moved: MoveStats, finish: FinishStats },
    /// The content is back in the old folder, or not entirely.
    RolledBack { restored: bool },
}

/// Runs `work` on a `library-ops` thread and reports its step. `on_panic` is reported when it panics. `false` when the
/// thread cannot start.
fn spawn_move_step(notifier: &Notifier, on_panic: MoveStep, work: impl FnOnce() -> MoveStep + Send + 'static) -> bool {
    let notifier = notifier.clone();
    let started = thread::Builder::new().name("library-ops".to_owned()).spawn(move || {
        let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_else(|_| {
            tracing::error!("a step of the library move panicked");
            on_panic
        });
        notifier.send(Event::LibraryMove(step));
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the library-ops thread");
            false
        }
    }
}

/// The folder a Portal's text names: an absolute path of a sane length without `..` parts. Anything else cannot be a
/// folder the service moves into (T-03-53).
fn parse_destination(text: &str) -> Result<PathBuf, MoveOutcome> {
    let path = Path::new(text);
    let plain = text.len() <= MAX_PATH_TEXT
        && !text.contains('\0')
        && path.is_absolute()
        && !path.components().any(|part| matches!(part, Component::ParentDir));
    if plain {
        Ok(path.to_path_buf())
    } else {
        Err(MoveOutcome::Refused(MoveRefusal::Missing))
    }
}

/// Brings the keep-awake module in step with the state of the service (DESK-11): the setting, whether the OS can keep
/// the system awake at all, and the wallpapers that play with no rule pausing or closing them
/// ([`Fleet::awake_inputs`]). The one place that starts, holds, releases or drops it; a service that is closing wants
/// nothing held. Where the OS has no such request the module never exists, whatever the stored setting says (D-002,
/// D-008).
fn refresh_keep_awake(
    module: &mut Option<KeepAwake>,
    host: &SettingsHost,
    platform: &dyn sucrose_platform::Platform,
    fleet: &Fleet,
    quitting: bool,
) {
    let stay_awake = host.settings().engine.stay_awake && !quitting && platform.capabilities().keep_awake;
    let (playing, rule) = fleet.awake_inputs();
    keep_awake::follow(module, stay_awake, playing, rule);
}

/// The keep-awake module at the start of the service. Its thread exists only while Stay Awake is on (D-008) and the OS
/// can keep the system awake (D-002): with the setting off, or stored as on where the OS cannot do it (a settings file
/// carried over from another OS), nothing is created, and the service says so once.
fn start_keep_awake(
    host: &SettingsHost,
    platform: &dyn sucrose_platform::Platform,
    fleet: &Fleet,
) -> Option<KeepAwake> {
    if host.settings().engine.stay_awake && !platform.capabilities().keep_awake {
        tracing::warn!(
            os = platform.name(),
            "this OS cannot keep the system awake: Stay Awake stays off"
        );
    }
    let mut module = None;
    refresh_keep_awake(&mut module, host, platform, fleet, false);
    if module.is_none() {
        module_off(keep_awake::MODULE);
    }
    module
}

/// The answer to a [`PortalRequest::GetDesktopIcons`] (`wanted` is `None`: the state is only read) or a
/// [`PortalRequest::SetDesktopIcons`] (`wanted` is the state asked for). Where the OS has no such state the answer says
/// so (`visible: None`); a change that could not be carried out answers the state read again with `failed` set, and
/// the Portal shows that state (DESK-08).
fn desktop_icons_answer(platform: &dyn sucrose_platform::Platform, wanted: Option<bool>) -> PortalEvent {
    let live = || {
        platform
            .capabilities()
            .desktop_icons
            .then(|| platform.desktop_icons_visible())
            .flatten()
    };
    let Some(visible) = wanted else {
        return PortalEvent::DesktopIcons {
            visible: live(),
            failed: false,
        };
    };
    match platform.set_desktop_icons_visible(visible) {
        Ok(now) => {
            tracing::info!(visible = now, "desktop icons set");
            PortalEvent::DesktopIcons {
                visible: Some(now),
                failed: now != visible,
            }
        }
        Err(error) => {
            tracing::warn!(reason = %error, "desktop icons not changed");
            PortalEvent::DesktopIcons {
                visible: live(),
                failed: true,
            }
        }
    }
}

/// What replaces every setting at once (SVC-08): a restore that was read and checked, or a reset.
enum WholeSettings {
    /// The backup the system worker read.
    Restore(Box<backup::RestoreSet>),
    /// The legacy defaults.
    Reset,
}

impl WholeSettings {
    /// The action the Portal's answer names.
    const fn action(&self) -> SystemActionView {
        match self {
            Self::Restore(_) => SystemActionView::Restore,
            Self::Reset => SystemActionView::Reset,
        }
    }

    /// What the backup was read from, for the log.
    fn source(&self) -> &'static str {
        match self {
            Self::Restore(set) => set.source(),
            Self::Reset => "defaults",
        }
    }

    /// Whether a `Properties` folder comes with it.
    fn has_properties(&self) -> bool {
        matches!(self, Self::Restore(set) if set.has_properties())
    }
}

/// Whether the service acts on a Portal request once it is closing (WR-02): only the startup read, which changes nothing.
/// Nothing that starts, moves or changes anything is acted on after the renderers were told to close.
fn acts_while_quitting(request: &PortalRequest) -> bool {
    matches!(request, PortalRequest::RefreshStartup)
}

/// The answer a Portal gets to a request that is not acted on while the service closes: a move was asked for and is
/// refused Busy, so the Portal does not wait for a result that never comes; the other requests have no answer.
fn quitting_answer(request: &PortalRequest) -> Option<PortalEvent> {
    match request {
        PortalRequest::MoveLibrary { .. } => Some(PortalEvent::MoveResult(MoveOutcome::Refused(MoveRefusal::Busy))),
        _ => None,
    }
}

/// Whether the service may exit: what it waits for is over, no library move runs and no startup request is on its
/// worker. Leaving in the middle of a move could leave the library split between two folders; leaving while the worker
/// writes a start entry would leave the entry without its setting.
fn may_exit(done: bool, moving: bool, startup_running: bool) -> bool {
    done && !moving && !startup_running
}

/// Whether a startup request on its worker still holds the exit: it does until it ends or the exit gave up waiting for
/// it ([`STARTUP_EXIT_WAIT_MS`]), whatever its mode (a prompt left open, a Task Scheduler call that hangs, a
/// take-back). Giving up lets the service exit while the worker still runs: the worker ends with the process, its
/// take-back never runs, and start entries can stay that the setting does not name. Leaving Priority is the certain
/// case: the new Run value or task is written before the prompt that removes the token, so both stay and RunStartup
/// stays 2. Entering Priority, a token the elevated step writes after the service left stays next to the old entry.
/// Nothing here looks for or removes such entries (a service with another data folder must not delete an entry another
/// install relies on); the next mode chosen in the Portal settles them, as every request removes the other modes'
/// entries (`docs/FEATURES.md`, the startup row).
fn startup_holds_exit(running: bool, gave_up: bool) -> bool {
    running && !gave_up
}

/// Whether the bounded wait for a startup request has to be armed now: once, when the service is ready to exit and only
/// the startup request holds it back.
fn arm_startup_exit_wait(done: bool, startup_holds: bool, armed: &mut bool) -> bool {
    if done && startup_holds && !*armed {
        *armed = true;
        return true;
    }
    false
}

/// Whether what the route that closes the service waits for is over. Close Applications waits for the renderers and the
/// Portal (`closing`); Quit has no `closing` and waits for the renderers only (`quit_done`). Both wait while the
/// Windows picture, or on macOS the desktop icons, are still being put back (`picture_held`): that hold ends when no job
/// of either runs any more, and at the latest when the shutdown worker stopped waiting for it ([`OS_PICTURE_EXIT_WAIT`]),
/// so a service with no renderer to close does not exit before the restore it owes has run.
fn exit_work_done(quit_done: bool, closing: Option<&Closing>, picture_held: bool) -> bool {
    !picture_held && (quit_done || closing.is_some_and(Closing::done))
}

/// What the end of the bounded wait for a startup request ([`STARTUP_EXIT_TIMER`]) comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StartupExitWaitOver {
    /// The request still runs: the exit stops waiting for it from now on, and the service says so.
    gave_up: bool,
    /// The service exits now.
    exit: bool,
}

/// The decision when [`STARTUP_EXIT_TIMER`] fires. A request that still runs (`running`: an elevation prompt left
/// open) is given up, so it no longer holds the exit; the service then exits when it is closing (`quitting`), what
/// its route waits for is over (`finished`, see [`exit_work_done`]) and no library move runs (`moving`), which the
/// wait never overrides.
fn startup_exit_wait_over(running: bool, quitting: bool, finished: bool, moving: bool) -> StartupExitWaitOver {
    let gave_up = running;
    StartupExitWaitOver {
        gave_up,
        exit: quitting && may_exit(finished, moving, startup_holds_exit(running, gave_up)),
    }
}

/// The exit check of the main loop: [`may_exit`], saying once what the exit waits for.
fn settle_exit(done: bool, moving: bool, startup_running: bool, held: &mut bool) -> bool {
    if may_exit(done, moving, startup_running) {
        return true;
    }
    if done && !*held {
        *held = true;
        tracing::info!(
            moving,
            startup_running,
            "the service waits for the library move or the startup request before it exits"
        );
    }
    false
}

/// Whether the end of a library move starts the wallpaper again: not while the service closes, the renderers are gone
/// for good and nothing may start.
fn resume_after_move(quitting: bool) -> bool {
    !quitting
}

/// Everything a step of a library move touches on the main thread.
struct MoveEnv<'a> {
    host: &'a mut SettingsHost,
    fleet: &'a mut Fleet,
    data_root: Option<&'a Path>,
    ctx: &'a Ctx<'a>,
    notifier: &'a Notifier,
    timers: &'a LoopTimers,
    portals: &'a mut PortalRegistry,
    /// Runs the clears once the wallpapers are stopped.
    system: &'a SystemWorker,
    /// The service is closing: the end of the move starts no renderer.
    quitting: bool,
}

/// How a move ends whose copy failed: macOS keeping the new folder from Sucrose, with everything put back, is a refusal
/// of that folder (06-71, D-18); anything else failed.
fn failed_move(failure: MoveFailure) -> MoveOutcome {
    if failure.refused {
        MoveOutcome::Refused(MoveRefusal::Denied)
    } else {
        MoveOutcome::Failed { reason: failure.reason }
    }
}

/// What a step of a library move changed for the main loop.
#[derive(Default)]
struct MoveProgress {
    /// The move is over, whatever its outcome.
    ended: bool,
    /// The tray status after the wallpaper started again.
    status: Option<Status>,
}

impl MoveEnv<'_> {
    /// Handles the Portal's MoveLibrary: a refusal is answered at once, otherwise the move starts by closing the
    /// renderers and its answer comes when it ends. `maintenance_running` is a library-ops run that is going.
    fn begin(&mut self, destination: &str, maintenance_running: bool) {
        if let Err(outcome) = self.start(destination, maintenance_running) {
            tracing::info!(?outcome, "library move refused");
            self.portals.send(PortalEvent::MoveResult(outcome));
        }
    }

    fn start(&mut self, destination: &str, maintenance_running: bool) -> Result<(), MoveOutcome> {
        if self.fleet.library_move.is_some() || maintenance_running {
            return Err(MoveOutcome::Refused(MoveRefusal::Busy));
        }
        let Some(root) = self.data_root else {
            return Err(MoveOutcome::Failed {
                reason: LIBRARY_UNAVAILABLE.to_owned(),
            });
        };
        let destination = parse_destination(destination)?;
        let (source, carry) = {
            let settings = self.host.settings();
            (settings.library_location(root), settings.library.move_library)
        };
        let checked = if carry {
            library_ops::check_destination(&source, &destination)
        } else {
            library_ops::check_location(&source, &destination)
        };
        checked.map_err(MoveOutcome::Refused)?;
        let closed = close_for_move(self.fleet, self.ctx);
        if !closed.is_empty() {
            self.timers.set(MOVE_TIMER, MOVE_CLOSE_GRACE_MS);
        }
        tracing::info!(carry, renderers = closed.len(), "library move started");
        self.fleet.library_move = Some(LibraryMove {
            source,
            destination,
            carry,
            stage: MoveStage::Closing,
            closed,
            clear: None,
        });
        Ok(())
    }

    /// Clear Cache and Clear Library (SVC-08): the wallpapers stop the way a library move stops them (every renderer closes and is
    /// awaited, so no file is held open), then `start.job` runs on the system worker and the wallpapers start again when it
    /// answers. Clear Library empties the selection first (D-30). The caller has checked [`clean::gate`].
    fn begin_clear(&mut self, start: ClearStart) {
        let ClearStart { action, job, unselect } = start;
        if unselect {
            if let Err(reason) = self.host.update(clean::clear_selection) {
                tracing::warn!(%reason, "the selection cannot be saved, nothing was cleared");
                self.portals.send(system_ops::failed(action, SystemFailureView::Other));
                return;
            }
            self.fleet.placement.selected.clear();
            if let Some(list) = &mut self.fleet.placement.assignments {
                list.clear();
            }
            self.fleet.jobs.clear();
            self.fleet.fallbacks.clear();
        }
        let closed = close_for_move(self.fleet, self.ctx);
        if !closed.is_empty() {
            self.timers.set(MOVE_TIMER, MOVE_CLOSE_GRACE_MS);
        }
        tracing::info!(
            ?action,
            renderers = closed.len(),
            unselect,
            "a clear started, the wallpapers are stopped"
        );
        self.fleet.library_move = Some(LibraryMove {
            source: PathBuf::new(),
            destination: PathBuf::new(),
            carry: false,
            stage: MoveStage::Closing,
            closed,
            clear: Some(ClearFlow { action, job: Some(job) }),
        });
    }

    /// The renderers of a clear have ended: the job goes to the system worker, or the clear ends at once when the worker takes
    /// none (the service is closing, no thread).
    fn run_clear(&mut self) -> MoveProgress {
        let Some(clear) = self.fleet.library_move.as_mut().and_then(|flow| {
            let clear = flow.clear.as_mut()?;
            let job = clear.job.take()?;
            flow.stage = MoveStage::Clearing;
            Some((clear.action, job))
        }) else {
            return MoveProgress::default();
        };
        let (action, job) = clear;
        let queued = if self.quitting {
            Queued::Closing
        } else {
            self.system.queue(job)
        };
        if queued == Queued::Taken {
            MoveProgress::default()
        } else {
            self.end_clear(system_ops::refused(action))
        }
    }

    /// The system worker answered the clear `answer`: the wallpapers start again, the answer goes to the Portal. Clear Library
    /// leaves no theme to start (the selection is empty), so its renderers are not brought back and the tray says so.
    fn end_clear(&mut self, answer: PortalEvent) -> MoveProgress {
        self.timers.kill(MOVE_TIMER);
        let (closed, action) = self
            .fleet
            .library_move
            .take()
            .map(|flow| (flow.closed, flow.clear.map(|clear| clear.action)))
            .unwrap_or_default();
        let library = action == Some(SystemActionView::ClearLibrary);
        let status = if !resume_after_move(self.quitting) {
            self.fleet.pending_snapshot = None;
            None
        } else if library {
            for slot in &closed {
                self.fleet.rule_closed.want_back(*slot);
            }
            self.fleet.jobs.clear();
            self.fleet.fallbacks.clear();
            self.fleet.finish_move(self.ctx);
            (!closed.is_empty()).then(|| Status::NoWallpaper {
                reason: WALLPAPER_REMOVED.to_owned(),
            })
        } else {
            resume_wallpaper(self.host, self.fleet, self.data_root, &closed, self.ctx)
        };
        if library {
            // The selection and the assignments changed: every Portal sees the whole view.
            self.portals.send(PortalEvent::Settings(self.host.view()));
        }
        self.portals.send(answer);
        MoveProgress { ended: true, status }
    }

    /// Goes on once every renderer has ended: the content moves, or with `Move` off only the location is written.
    fn drive(&mut self) -> MoveProgress {
        let closing = self
            .fleet
            .library_move
            .as_ref()
            .is_some_and(|flow| matches!(flow.stage, MoveStage::Closing));
        if !closing || self.fleet.rule_closed.any_awaiting() {
            return MoveProgress::default();
        }
        self.timers.kill(MOVE_TIMER);
        if self
            .fleet
            .library_move
            .as_ref()
            .is_some_and(|flow| flow.clear.is_some())
        {
            return self.run_clear();
        }
        let Some(flow) = self.fleet.library_move.as_mut() else {
            return MoveProgress::default();
        };
        let (source, destination, carry) = (flow.source.clone(), flow.destination.clone(), flow.carry);
        if !carry {
            let location = destination.to_string_lossy().into_owned();
            let outcome = match self.host.update(|settings| settings.library.location = location) {
                Ok(()) => MoveOutcome::Changed,
                Err(reason) => MoveOutcome::Failed { reason },
            };
            return self.end(outcome);
        }
        flow.stage = MoveStage::Copying;
        let started = spawn_move_step(
            self.notifier,
            MoveStep::Copied(Err(MoveFailure {
                reason: "the move stopped unexpectedly".to_owned(),
                refused: false,
            })),
            move || {
                let refused = sucrose_platform::folder_refused;
                MoveStep::Copied(library_ops::move_library(&source, &destination, &RealOps, refused))
            },
        );
        if started {
            MoveProgress::default()
        } else {
            self.end(MoveOutcome::Failed {
                reason: "the move could not be started".to_owned(),
            })
        }
    }

    /// Handles what the worker reported.
    fn step(&mut self, step: MoveStep) -> MoveProgress {
        match step {
            MoveStep::Copied(Ok(done)) => self.commit(done),
            MoveStep::Copied(Err(failure)) => {
                // The reason holds the OS's error number and no path.
                tracing::warn!(reason = %failure.reason, "the library move failed and was rolled back");
                self.end(failed_move(failure))
            }
            MoveStep::Finished { moved, finish } => {
                tracing::info!(
                    entries = moved.entries,
                    renamed = moved.renamed,
                    files = moved.files,
                    bytes = moved.bytes,
                    left_behind = finish.failed,
                    "library moved"
                );
                self.end(MoveOutcome::Moved)
            }
            MoveStep::RolledBack { restored } => {
                if !restored {
                    tracing::warn!("the library move was rolled back only in part");
                }
                let reason = match self.fleet.library_move.as_ref().map(|flow| &flow.stage) {
                    Some(MoveStage::RollingBack { reason }) => reason.clone(),
                    _ => "the move failed".to_owned(),
                };
                self.end(MoveOutcome::Failed { reason })
            }
        }
    }

    /// The content is in the destination and verified: the location is written now, and only after that the old copy
    /// goes. When the write fails everything is put back.
    fn commit(&mut self, done: MovePlanDone) -> MoveProgress {
        let Some(flow) = self.fleet.library_move.as_mut() else {
            // Nobody waits for this move any more; put the content back rather than leave it where nothing looks.
            tracing::error!("a library move finished without a move in progress, putting it back");
            library_ops::rollback_move(done, &RealOps);
            return MoveProgress::default();
        };
        let moved = done.stats();
        let location = flow.destination.to_string_lossy().into_owned();
        let shared = Arc::new(Mutex::new(Some(done)));
        match self.host.update(|settings| settings.library.location = location) {
            Ok(()) => {
                flow.stage = MoveStage::Finishing;
                let worker = Arc::clone(&shared);
                let started = spawn_move_step(
                    self.notifier,
                    MoveStep::Finished {
                        moved,
                        finish: FinishStats::default(),
                    },
                    move || {
                        let finish = take_done(&worker).map(|done| library_ops::finish_move(done, &RealOps));
                        MoveStep::Finished {
                            moved,
                            finish: finish.unwrap_or_default(),
                        }
                    },
                );
                if started {
                    MoveProgress::default()
                } else {
                    // The new location is saved and the content is there: the old copy stays, nothing is lost.
                    tracing::warn!("the old library folder could not be cleaned up");
                    self.end(MoveOutcome::Moved)
                }
            }
            Err(reason) => {
                tracing::warn!(%reason, "the new location cannot be saved, putting the library back");
                flow.stage = MoveStage::RollingBack { reason: reason.clone() };
                let worker = Arc::clone(&shared);
                let started = spawn_move_step(self.notifier, MoveStep::RolledBack { restored: false }, move || {
                    let restored = take_done(&worker).is_none_or(|done| library_ops::rollback_move(done, &RealOps));
                    MoveStep::RolledBack { restored }
                });
                if started {
                    MoveProgress::default()
                } else if let Some(done) = take_done(&shared) {
                    // The content must not stay where the settings do not look: put it back here.
                    let restored = library_ops::rollback_move(done, &RealOps);
                    self.step(MoveStep::RolledBack { restored })
                } else {
                    self.end(MoveOutcome::Failed { reason })
                }
            }
        }
    }

    /// Ends the move: the renderers it closed start again from the library as the settings say now, `library_moving`
    /// clears and the Portal gets its answer.
    fn end(&mut self, outcome: MoveOutcome) -> MoveProgress {
        self.timers.kill(MOVE_TIMER);
        let closed = self
            .fleet
            .library_move
            .take()
            .map(|flow| flow.closed)
            .unwrap_or_default();
        let status = if resume_after_move(self.quitting) {
            resume_wallpaper(self.host, self.fleet, self.data_root, &closed, self.ctx)
        } else {
            // The renderers are being closed for good: nothing is kept for later and nothing starts.
            self.fleet.pending_snapshot = None;
            None
        };
        self.portals.send(PortalEvent::MoveResult(outcome));
        MoveProgress { ended: true, status }
    }
}

/// The library a store install writes into, or `None` while the library is being moved or has no place: the install is
/// refused then (WR-04), because it would finish in the library the move leaves.
fn store_install_library(moving: bool, data_root: Option<&Path>, settings: &Settings) -> Option<PathBuf> {
    data_root
        .filter(|_| !moving)
        .map(|root| settings.library_location(root))
}

/// What holds a clear back right now (see [`clean::gate`]).
fn clear_busy(
    fleet: &Fleet,
    maintenance: bool,
    store: &StoreWorker,
    themes: &ThemeWorker,
    system: &SystemWorker,
    update: &update::LatestState,
    install: bool,
) -> clean::ClearBusy {
    clean::ClearBusy {
        moving: fleet.library_move.is_some(),
        maintenance,
        store: store.busy(),
        themes: themes.busy(),
        system: system.busy(),
        update: update.downloading(),
        install,
    }
}

/// The event by which the main loop asks itself to apply Reset Settings (SVC-08, D-29) where a restore is applied. It holds the
/// system worker busy until the loop has handled it, as a job's answer does ([`crate::busy`]): a restore, a reset or a clear the loop
/// takes while the reset waits in its channel is Busy, as one taken while a restore is read.
fn reset_event(system: &SystemWorker) -> Event {
    Event::System(SystemReport::Reset, Some(system.hold()))
}

/// Whether `event` is the system worker's answer to the clear the wallpapers were stopped for: the clear waits in
/// [`MoveStage::Clearing`] and the answer is its own action's.
fn clear_waits_for(fleet: &Fleet, event: &PortalEvent) -> bool {
    let PortalEvent::System(result) = event else {
        return false;
    };
    fleet.library_move.as_ref().is_some_and(|flow| {
        matches!(flow.stage, MoveStage::Clearing)
            && flow.clear.as_ref().is_some_and(|clear| clear.action == result.action)
    })
}

/// The content of `cell`, once.
fn take_done(cell: &Mutex<Option<MovePlanDone>>) -> Option<MovePlanDone> {
    cell.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// Closes every renderer that runs, so no file of the library is held open, and returns their slots. A renderer that is
/// closed already is not touched: whoever closed it brings it back, not the move.
fn close_for_move(fleet: &mut Fleet, ctx: &Ctx<'_>) -> Vec<u8> {
    let mut closed = Vec::new();
    for slot in ctx.supervisor.slots() {
        if fleet.rule_closed.is_closed(slot) {
            continue;
        }
        fleet.rule_closed.close(slot, false);
        // A renderer that has not connected yet is told at its Hello (catch_up_renderer).
        send_to(ctx.renderers, slot, &ToRenderer::Close);
        closed.push(slot);
    }
    closed
}

/// Starts the wallpaper again after a library move, from the library the settings name now: the job is made again for
/// the selected theme and the renderers the move closed come back. A theme that is not in that library any more leaves
/// no wallpaper, which the status says. Returns the new tray status when something was closed.
fn resume_wallpaper(
    host: &SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    closed: &[u8],
    ctx: &Ctx<'_>,
) -> Option<Status> {
    let root = data_root?;
    let gate = selected_job(host.settings(), root, &fleet.engines);
    for slot in closed {
        fleet.rule_closed.want_back(*slot);
    }
    let (title, no_wallpaper) = match gate {
        Ok(job) => {
            let title = (job.title.clone(), job.fallback.clone());
            if fleet.has_jobs() || !closed.is_empty() {
                fleet.adopt_job(job);
            }
            (Some(title), None)
        }
        Err(rejection) => {
            let selected = fleet.placement.selected.clone();
            fleet.jobs.remove(&selected);
            fleet.fallbacks.clear();
            (None, Some(rejection.to_string()))
        }
    };
    // The other themes of the placement name the new library too.
    let others = other_jobs(host.settings(), root, &fleet.engines);
    for (_, job) in others {
        fleet.adopt_job(job);
    }
    // The job names the new library now: the monitor change of the move is applied and the closed slots come back (with
    // no job they are forgotten instead of started).
    let applied = fleet.finish_move(ctx);
    match (title, no_wallpaper) {
        (Some((title, fallback)), _) if !closed.is_empty() || applied.started > 0 => {
            Some(Status::Starting { title, fallback })
        }
        (None, Some(reason)) if !closed.is_empty() => Some(Status::NoWallpaper { reason }),
        _ => None,
    }
}

/// Folds what a library move step did into the tray status and the exit check.
fn settle_move(
    progress: MoveProgress,
    status: &mut Status,
    tray: Option<&Tray>,
    rule: ActiveRule,
    check_exit: &mut bool,
) {
    if let Some(next) = progress.status {
        *status = next;
        if status.is_failure() {
            tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
        } else {
            tracing::info!(status = %status.text(), "wallpaper status");
        }
        if let Some(tray) = tray {
            show_tray(tray, status, rule);
        }
    }
    if progress.ended {
        // The service may have been kept alive only by the move.
        *check_exit = true;
    }
}

/// The job for the theme the settings select, in the library the settings name.
fn selected_job(settings: &Settings, data_root: &Path, engines: &EngineReport) -> Result<Job, ThemeRejection> {
    let folder = &settings.library.selected;
    check_selected(&settings.library_location(data_root), folder, &app_version(), PLAYABLE).and_then(|theme| {
        job_for(
            &theme,
            &settings.engine,
            settings.backgroundog.pause,
            settings.portal.theme_mode,
            &settings.general.user_agent,
            engines,
        )
        .map_err(|reason| ThemeRejection::SourceInvalid {
            folder: folder.clone(),
            reason,
        })
    })
}

/// Sends events to the main thread and wakes its message loop, so the loop never polls.
#[derive(Clone)]
struct Notifier {
    sender: Sender<Event>,
    proxy: LoopProxy,
}

impl Notifier {
    /// Queues `event` and wakes the loop. `false` once the main thread is gone.
    fn send(&self, event: Event) -> bool {
        if self.sender.send(event).is_err() {
            return false;
        }
        self.proxy.wake();
        true
    }
}

/// Opens the native save dialog of the tray's Create Log File on a thread of its own, so the service loop never waits for the person,
/// and tells the loop the path they chose; a cancelled dialog, or one the OS could not show, sends nothing. `available` is `Capabilities::save_dialog`: an OS
/// without the dialog does nothing and says so once per click (D-002). Only one dialog is open at a time: a second click while it is
/// open is ignored.
fn open_log_file_dialog(available: bool, notifier: &Notifier, open: &Arc<AtomicBool>) {
    if !available {
        tracing::info!("Create Log File chosen, this OS has no save dialog yet");
        return;
    }
    if open.swap(true, Ordering::AcqRel) {
        tracing::debug!("Create Log File chosen while its dialog is open, ignored");
        return;
    }
    /// Frees the one-dialog flag when the dialog thread ends, even by a panic.
    struct Release(Arc<AtomicBool>);
    impl Drop for Release {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let release = Release(Arc::clone(open));
    let notifier = notifier.clone();
    let spawned = thread::Builder::new()
        .name("log-file-dialog".to_owned())
        .spawn(move || {
            let _release = release;
            let Some(stamp) = sucrose_platform::local_stamp(SystemTime::now()) else {
                tracing::warn!("Create Log File: the OS cannot tell the time, no dialog is shown");
                return;
            };
            let chosen = logs::choose_destination(
                |request| sucrose_platform::pick_save_path(&request.title, &request.filter, &request.default_name),
                stamp,
            );
            if let Some(path) = chosen {
                notifier.send(Event::LogFile(path));
            } else {
                // Cancelled, or no dialog could be shown, which the platform has logged.
                tracing::info!("Create Log File: the save dialog gave no file");
            }
        });
    if let Err(error) = spawned {
        // The closure (and the flag guard inside it) is dropped with the failed spawn, so the flag is free again.
        tracing::warn!(%error, "cannot start the save dialog thread");
    }
}

/// How many messages may wait for one renderer that does not read. The service sends a handful of control messages and
/// one clock reading per second, so a full queue means a renderer that is stuck, not a busy one.
pub(crate) const OUTGOING_CAPACITY: usize = 64;

/// What became of a message offered to a [`Link`] or a `PortalLink`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Offer {
    /// Queued; the writer thread sends it.
    Queued,
    /// A reading dropped because the peer is behind: the next reading replaces it anyway.
    Dropped,
    /// Not queued: the queue is full of messages that cannot be skipped, or the writer thread has ended (the
    /// connection is broken).
    Failed,
}

/// The write side of one renderer's connection (WR-13). Messages go into a bounded queue that a writer thread of its
/// own drains, so a renderer that stops reading blocks that thread only: the main thread and the other renderers
/// never wait for it, and nothing blocks while the `Renderers` lock is held. One writer per connection also keeps
/// the order of the messages and never interleaves two frames (WR-12).
struct Link {
    /// The renderer process on the other end, as verified at its Hello. Reports and exits carry a pid too, so one of
    /// a renderer that has been replaced is never taken for its replacement's.
    pid: u32,
    queue: Sender<ToRenderer>,
}

impl Link {
    /// Starts the writer thread `name`, which calls `write` for each queued message and ends when `write` says the
    /// connection is broken or the link is dropped (after sending what was queued).
    fn start(
        name: String,
        pid: u32,
        mut write: impl FnMut(ToRenderer) -> bool + Send + 'static,
    ) -> std::io::Result<Self> {
        let (queue, receiver) = crossbeam_channel::bounded::<ToRenderer>(OUTGOING_CAPACITY);
        thread::Builder::new().name(name).spawn(move || {
            while let Ok(message) = receiver.recv() {
                if !write(message) {
                    break;
                }
            }
        })?;
        Ok(Self { pid, queue })
    }

    /// The writer of `connection`, a clone of the handle the reader thread keeps.
    fn for_connection(slot: u8, pid: u32, mut connection: Connection) -> std::io::Result<Self> {
        Self::start(format!("ipc-writer-{slot}"), pid, move |message| {
            match connection.send(&message) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, slot, "cannot send a message to a renderer, its writer stops");
                    false
                }
            }
        })
    }

    /// Queues `message` without ever waiting. A clock reading or data snapshot that finds the queue full is dropped; any other message
    /// that does is a failure, because losing it would leave the renderer in a wrong state.
    fn offer(&self, message: ToRenderer) -> Offer {
        // A clock reading or a data snapshot that finds the queue full is replaced by the next one anyway.
        let skippable = matches!(message, ToRenderer::Clock(_) | ToRenderer::Data(_));
        match self.queue.try_send(message) {
            Ok(()) => Offer::Queued,
            Err(crossbeam_channel::TrySendError::Full(_)) if skippable => Offer::Dropped,
            Err(_) => Offer::Failed,
        }
    }
}

/// The channels to the renderers this service started.
#[derive(Default)]
struct Renderers {
    /// The write side of each connected renderer, by slot.
    connections: HashMap<u8, Link>,
    /// Set when shutdown begins: a renderer that connects later is told to close at once.
    closing: bool,
    /// The group each renderer slot belongs to: the folder of the theme it plays. Renderers of one theme share a
    /// master clock and one sound; two themes are two groups (D-04, D-05, D-030).
    groups: HashMap<u8, String>,
    /// The slot of the master clock of each group (D-02); the others of the group are followers. Kept under the same
    /// lock as the connections so a role is never sent from a stale election.
    masters: HashMap<String, u8>,
}

impl Renderers {
    /// The slot of the master clock of the group `slot` belongs to.
    fn master_of(&self, slot: u8) -> Option<u8> {
        self.masters
            .get(self.groups.get(&slot).map_or("", String::as_str))
            .copied()
    }

    /// The connected slots that share a group with `slot`, `slot` included.
    fn group_mates(&self, slot: u8) -> Vec<u8> {
        let group = self.groups.get(&slot);
        self.connections
            .keys()
            .copied()
            .filter(|other| self.groups.get(other) == group)
            .collect()
    }
}

type SharedRenderers = Arc<Mutex<Renderers>>;

/// The job of every renderer slot that has a monitor, shared with the threads that answer a renderer's Hello.
type SharedAssignments = Arc<Mutex<HashMap<u8, Assignment>>>;

fn lock_assignments(assignments: &Mutex<HashMap<u8, Assignment>>) -> MutexGuard<'_, HashMap<u8, Assignment>> {
    assignments.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lock(renderers: &Mutex<Renderers>) -> MutexGuard<'_, Renderers> {
    renderers.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long a renderer gets to leave after Close before it is killed.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(2);

/// The pictures of the tray icon ([`TrayImages`]): the two ICO files of Windows and the Brand kit's template image of the
/// macOS menu bar.
const TRAY_IMAGES: TrayImages = TrayImages {
    ico: include_bytes!("../assets/TrayIcon.ico"),
    ico_paused: include_bytes!("../assets/TrayIconGray.ico"),
    template_png: include_bytes!("../assets/TrayIconTemplate.png"),
};

/// What the governor timer does after a performance setting changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GovernorTimer {
    /// A governor was built: the timer has to run.
    Start,
    /// The governor is gone: the timer goes.
    Stop,
    /// The timer stays as it is.
    Keep,
}

/// What the governor needs from the loop now: its 1 s timer and the session and power notifications.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct InputWish {
    timer: bool,
    session: bool,
    power: bool,
}

/// What the loop has to run for `governor` (D-008, D-24). Nothing exists without a governor or while the service quits;
/// the notifications are only registered for armed rules (and where the OS has them, `signals_available`); the timer
/// runs while a sampled condition is armed or any rule holds the wallpaper, so a rule that holds still recovers (also
/// after it was set to Resume), and a set of event-only rules has no timer at all.
fn input_wish(governor: Option<&Governor>, signals_available: bool, quitting: bool) -> InputWish {
    let Some(governor) = governor.filter(|_| !quitting) else {
        return InputWish::default();
    };
    let needs = governor.needs();
    // Without OS support the screen saver cannot be read, so it alone is no reason for a timer.
    let sampled = needs.timer()
        && (signals_available
            || needs
                .polled
                .iter()
                .any(|condition| *condition != RuleCondition::ScreenSaver));
    InputWish {
        timer: sampled || governor.state().is_some(),
        session: needs.session && signals_available,
        power: needs.power && signals_available,
    }
}

/// The governor's loop inputs as they are now, so a change is only made when the wish differs.
#[derive(Debug, Default)]
struct GovernorInputs {
    now: InputWish,
    /// The log line that says the OS cannot announce the rules has been written.
    warned: bool,
}

impl GovernorInputs {
    /// Brings the timer and the notifications in step with the armed rules; the one place that sets or kills the governor
    /// timer. The state of the session is read once when its notifications go on.
    fn sync(
        &mut self,
        fleet: &mut Fleet,
        quitting: bool,
        platform: &dyn sucrose_platform::Platform,
        timers: &LoopTimers,
        signals: &LoopSignals,
    ) {
        let available = platform.capabilities().performance_signals;
        if !available
            && !self.warned
            && !quitting
            && let Some(governor) = fleet.governor.as_ref()
        {
            let needs = governor.needs();
            if needs.session || needs.power || needs.polled.contains(&RuleCondition::ScreenSaver) {
                self.warned = true;
                tracing::warn!(
                    os = platform.name(),
                    "this OS cannot announce lock, sleep, user switch, log out or the screen saver: those rules cannot act"
                );
            }
        }
        fleet.sync_signal_worker(quitting);
        let wish = input_wish(fleet.governor.as_ref(), available, quitting);
        if wish.session != self.now.session {
            // A refused registration is logged by the platform; it is not retried on every event.
            signals.watch_session(wish.session);
            if wish.session {
                fleet.read_session(platform);
            }
        }
        if wish.power != self.now.power {
            signals.watch_power(wish.power);
        }
        if wish.timer != self.now.timer {
            if wish.timer {
                timers.set(GOVERNOR_TIMER, GOVERNOR_POLL_MS);
            } else {
                timers.kill(GOVERNOR_TIMER);
            }
        }
        self.now = wish;
    }
}

/// The rule that holds the wallpaper: its condition and what it does.
type ActiveRule = Option<(RuleCondition, PerformanceType)>;

/// The tray tooltip while `condition` pauses or closes the wallpaper: the action and the condition first (D-27), cut
/// to what the notification area keeps.
fn rule_tooltip(action: PerformanceType, condition: RuleCondition) -> String {
    let verb = if action == PerformanceType::Close {
        i18n::tr("Launcher.ClosedText")
    } else {
        i18n::tr("Launcher.PausedText")
    };
    sucrose_platform::truncate_tooltip(&i18n::tr_with(
        "Service.Tooltip.Rule",
        &[
            ("action", &verb),
            ("condition", &i18n::tr(i18n::condition_key(condition))),
        ],
    ))
}

/// The tooltip the tray shows: the rule that holds the wallpaper, else the status.
/// While a notice waits (SVC-05, D-31) its line follows after " · ": the rule line is never cut for it, a status line is cut
/// so the notice line is whole (`notices::tooltip_with_notice`).
fn tray_tooltip(status: &Status, rule: ActiveRule) -> String {
    let notice = notices::shown_line();
    match rule {
        Some((condition, action)) => {
            notices::tooltip_with_notice(notices::Lead::Rule(&rule_tooltip(action, condition)), notice.as_deref())
        }
        None => notices::tooltip_with_notice(notices::Lead::Status(&status.tooltip()), notice.as_deref()),
    }
}

/// Whether the tray shows its paused look, the grey icon or the dimmed one of macOS: while a rule holds the wallpaper.
fn tray_paused(rule: ActiveRule) -> bool {
    rule.is_some()
}

/// Shows the rule on the tray when it differs from `shown`, the one the tray shows now: the paused look with the rule's
/// tooltip while a rule holds the wallpaper, as before when it lets go (D-27).
fn sync_tray_rule(tray: Option<&Tray>, status: &Status, rule: ActiveRule, shown: &mut ActiveRule) {
    if rule == *shown {
        return;
    }
    *shown = rule;
    if let Some(tray) = tray {
        show_tray(tray, status, rule);
    }
    match rule {
        Some((condition, action)) => {
            tracing::info!(tooltip = %rule_tooltip(action, condition), "tray shows the rule");
        }
        None => tracing::info!("tray restored"),
    }
}

/// Puts the look of the tray in step with the status and the rule, the one place every tooltip update goes through.
fn show_tray(tray: &Tray, status: &Status, rule: ActiveRule) {
    tray.set_tooltip(&tray_tooltip(status, rule));
    tray.set_paused(tray_paused(rule));
}

/// Why no wallpaper plays while the OS reports no monitor.
const NO_MONITOR: &str = "the OS reports no monitor";

/// Why no wallpaper plays while monitors are connected but none has a wallpaper assigned (Per display, D-01).
const NOTHING_PLACED: &str = "no connected monitor has a wallpaper assigned";

/// The hint for a failure that has no repair step of its own.
const CHECK_THE_LOG: &str = "Check the log for details.";

/// Why no wallpaper plays when a start was tried for the theme and no renderer process could be started.
const NO_RENDERER_STARTED: &str = "no renderer could be started for the theme";

/// The reasons and hints the service words itself, each with the key of its text in the service's locale set. The
/// constants are the English wording: the log keeps it, and the code compares against it.
const FIXED_TEXTS: [(&str, &str); 6] = [
    (NO_MONITOR, "Service.Reason.NoMonitor"),
    (NOTHING_PLACED, "Service.Reason.NothingPlaced"),
    (WALLPAPER_REMOVED, "Service.Reason.WallpaperRemoved"),
    (WALLPAPER_CLOSED, "Service.Reason.WallpaperClosed"),
    (NO_RENDERER_STARTED, "Service.Reason.NoRendererStarted"),
    (CHECK_THE_LOG, "Service.Hint.CheckTheLog"),
];

/// A reason or hint as the tray tooltip shows it: in the service's language when it is one of [`FIXED_TEXTS`]. Any other
/// text is the sentence of the theme gate, of a renderer or of a spent restart budget: it has no key, stays as it is
/// and passes through [`printable`].
fn tooltip_text(text: &str) -> String {
    match FIXED_TEXTS.iter().find(|(fixed, _)| *fixed == text) {
        Some((_, key)) => i18n::tr(key),
        None => printable(text),
    }
}

/// The longest reason or hint taken from a renderer, so a misbehaving renderer cannot flood the log (T-02-19).
const MAX_REPORT_CHARS: usize = 300;

/// The theme that plays now, as the status transitions need it: its title and the fallback it plays with.
#[derive(Debug, Clone, Copy)]
struct Current<'a> {
    title: &'a str,
    fallback: Option<&'a FallbackNote>,
}

/// What the service tells the user about the wallpaper: one value, shown in the tray tooltip and written to the log.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Status {
    /// A renderer was started for this theme and has not reported playback yet. `fallback` is set when another engine
    /// than the configured one plays it (D-11).
    Starting {
        title: String,
        fallback: Option<FallbackNote>,
    },
    /// The wallpaper plays, with the fallback engine when `fallback` is set.
    Playing {
        title: String,
        fallback: Option<FallbackNote>,
    },
    /// No renderer was started: the theme is rejected (D-13) or no monitor can be used.
    NoWallpaper { reason: String },
    /// The renderer could not start its wallpaper, for example because libmpv is missing (D-20).
    Failed { reason: String, hint: String },
    /// The restart budget of a monitor is spent (D-22): its renderer is not started again until Sucrose restarts.
    RendererStopped { monitor: String, reason: String },
}

impl Status {
    /// The sentence for the log. Every free-text field passes through [`printable`] here, in the one place that builds
    /// the sentence, so no constructor can forget it (WR-07): a theme name from `Library.Selected` cannot forge a log
    /// line or garble the tooltip.
    fn text(&self) -> String {
        match self {
            Self::Starting { .. } => APP_LONG_NAME.to_owned(),
            Self::Playing { title, .. } => format!("Sucrose — playing {}", printable(title)),
            Self::NoWallpaper { reason } => format!("Sucrose — no wallpaper: {}", printable(reason)),
            Self::Failed { reason, hint } => {
                format!("Sucrose — no wallpaper: {} {}", printable(reason), printable(hint))
            }
            Self::RendererStopped { monitor, reason } => {
                format!(
                    "Sucrose — no wallpaper on {}: {}",
                    printable(monitor),
                    printable(reason)
                )
            }
        }
    }

    /// The tray tooltip: the same sentence, cut to what the notification area keeps. While another engine than the
    /// configured one plays because that one is not available, it says so instead (D-11); the theme title is left out, so
    /// nothing important is cut. A file the configured engine cannot decode leaves the ordinary sentence: the engine is
    /// there, and the Portal says why another plays.
    fn tooltip(&self) -> String {
        match self {
            Self::Starting {
                fallback: Some(note), ..
            }
            | Self::Playing {
                fallback: Some(note), ..
            } if note.cause == FallbackCause::Unavailable => sucrose_platform::truncate_tooltip(&i18n::tr_with(
                "Service.Tooltip.Fallback",
                &[
                    ("playing", &engines::tray_label(note.playing)),
                    ("configured", &engines::tray_label(note.configured)),
                ],
            )),
            // The sentence of the log, in the service's language: a reason or hint the service words itself reads from
            // its key, and the free text of a theme, the gate or a renderer passes through `printable` as it does in
            // `text` (`tooltip_text`).
            Self::Starting { .. } => sucrose_platform::truncate_tooltip(&i18n::tr("Launcher.TrayText")),
            Self::Playing { title, .. } => sucrose_platform::truncate_tooltip(&i18n::tr_with(
                "Service.Tooltip.Playing",
                &[("title", &printable(title))],
            )),
            Self::NoWallpaper { reason } => sucrose_platform::truncate_tooltip(&i18n::tr_with(
                "Service.Tooltip.NoWallpaper",
                &[("reason", &tooltip_text(reason))],
            )),
            Self::Failed { reason, hint } => sucrose_platform::truncate_tooltip(&i18n::tr_with(
                "Service.Tooltip.Failed",
                &[("reason", &tooltip_text(reason)), ("hint", &tooltip_text(hint))],
            )),
            Self::RendererStopped { monitor, reason } => sucrose_platform::truncate_tooltip(&i18n::tr_with(
                "Service.Tooltip.RendererStopped",
                &[("monitor", &printable(monitor)), ("reason", &tooltip_text(reason))],
            )),
        }
    }

    /// Whether no renderer runs only because no monitor was connected.
    fn is_waiting_for_a_monitor(&self) -> bool {
        matches!(self, Self::NoWallpaper { reason } if reason == NO_MONITOR)
    }

    /// Whether the user has to be told that no wallpaper plays.
    fn is_failure(&self) -> bool {
        matches!(
            self,
            Self::NoWallpaper { .. } | Self::Failed { .. } | Self::RendererStopped { .. }
        )
    }

    /// The status while a crashed renderer is started again: a playing wallpaper is starting once more, and so is
    /// one that failed (the new renderer may well start). `title` is the selected theme's, which a failure does not
    /// carry.
    fn restarting(&self, current: Option<Current<'_>>) -> Option<Self> {
        match self {
            Self::Playing { title, fallback } => Some(Self::Starting {
                title: title.clone(),
                fallback: fallback.clone(),
            }),
            Self::Failed { .. } => current.map(|current| Self::Starting {
                title: current.title.to_owned(),
                fallback: current.fallback.cloned(),
            }),
            _ => None,
        }
    }

    /// The status while the renderer that ended with `class` is started again. A failed start keeps its failure: the
    /// reason the renderer reported is what the user needs, and the restart may fail the same way (WR-17).
    fn restarting_after(&self, class: ExitClass, current: Option<Current<'_>>) -> Option<Self> {
        if class == ExitClass::StartFailed && matches!(self, Self::Failed { .. }) {
            return None;
        }
        self.restarting(current)
    }

    /// Why the monitor's renderer is not started again once its budget is spent: the reason of the last failed start
    /// when the status still holds it (the sentence is cut at the end for the tooltip, so it comes first), otherwise
    /// the budget's own.
    fn stopped_reason(&self, exhausted: Exhausted) -> String {
        match self {
            Self::Failed { reason, .. } => format!("{reason} ({})", exhausted.reason()),
            _ => exhausted.reason(),
        }
    }

    /// The status a renderer message leads to, or `None` when it changes nothing. A renderer that plays replaces a
    /// failure too: after a restart, or while another monitor's renderer failed, the wallpaper does play. Only a
    /// status that says no renderer was wanted ([`Status::NoWallpaper`]) stays.
    fn after(&self, message: &ToService, current: Option<Current<'_>>) -> Option<Self> {
        match message {
            ToService::Playing => match (self, current) {
                (Self::Starting { title, fallback }, _) => Some(Self::Playing {
                    title: title.clone(),
                    fallback: fallback.clone(),
                }),
                (Self::Failed { .. } | Self::RendererStopped { .. }, Some(current)) => Some(Self::Playing {
                    title: current.title.to_owned(),
                    fallback: current.fallback.cloned(),
                }),
                _ => None,
            },
            ToService::Failed { reason, hint } => Some(Self::Failed {
                reason: limit(reason),
                hint: limit(hint),
            }),
            ToService::Hello { .. }
            | ToService::Clock(_)
            | ToService::PortalHello { .. }
            | ToService::Launch(_)
            | ToService::DataWanted(_)
            | ToService::DevToolsOpened(_) => None,
        }
    }
}

/// `text` cut to [`MAX_REPORT_CHARS`] characters, with control characters made visible (see [`printable`]).
fn limit(text: &str) -> String {
    printable(&text.chars().take(MAX_REPORT_CHARS).collect::<String>())
}

/// The memory load in percent (the legacy `MemoryLoad`), `None` when the OS cannot say.
fn memory_load() -> Option<f32> {
    let snapshot = sucrose_sysinfo::memory_snapshot().ok()?;
    snapshot["MemoryLoad"].as_f64().map(|load| load as f32)
}

/// `text` with every control character (a newline, an escape sequence) replaced by U+FFFD. Text that comes from a
/// theme or a renderer reaches the log and the tray tooltip, where it must not forge a log line or garble a tooltip
/// (IN-08).
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// Starts, stops or retunes the sound module for the sound rules saved in the Engine section and applies what it says
/// (PLAY-03, PLAY-04).
fn follow_sound(
    sound: &mut SoundModule,
    engine: &Engine,
    platform: &dyn sucrose_platform::Platform,
    timers: &LoopTimers,
    notifier: &Notifier,
    fleet: &mut Fleet,
    renderers: &SharedRenderers,
) {
    let rules = SoundRules::from_engine(engine);
    let own = std::process::id();
    let commands = sound.follow(
        rules,
        engine.volume_silent_sensitivity,
        platform.capabilities().other_audio_detection,
        |period| {
            let notifier = notifier.clone();
            let mut failed = false;
            Scanner::start(
                period,
                move || match sucrose_platform::current().other_audio_playing(own) {
                    Ok(playing) => {
                        failed = false;
                        playing
                    }
                    Err(error) => {
                        // Nothing is named: only that the sessions could not be read, once until a read works again.
                        if !failed {
                            failed = true;
                            tracing::warn!(%error, "the audio sessions cannot be read, the silent rule sees no sound");
                        }
                        false
                    }
                },
                move |playing| {
                    notifier.send(Event::SoundOthers(playing));
                },
            )
        },
    );
    run_timers(timers, commands);
    if rules.desktop {
        // The first reading is taken now, not after the first tick of the timer.
        let foreground = platform.foreground_window();
        sound.poll_desktop(foreground.as_ref().map(|window| window.class_name.as_str()));
    }
    sync_sound(sound, fleet, renderers);
}

/// Tells the renderers what the sound rules say when it differs from what they were last told, and logs it.
fn sync_sound(sound: &SoundModule, fleet: &mut Fleet, renderers: &SharedRenderers) {
    let silence = sound.silence();
    if silence == fleet.silence {
        return;
    }
    match silence {
        Some(reason) => tracing::info!(
            muted = true,
            reason = %reason.reason(),
            volume = sound.effective_volume(fleet.volume),
            "sound rules"
        ),
        None => tracing::info!(
            muted = false,
            volume = sound.effective_volume(fleet.volume),
            "sound rules"
        ),
    }
    let told = fleet.set_sound(None, silence, renderers);
    tracing::debug!(renderers = told.len(), "the sound rules were sent to the renderers");
}

/// Starts the performance governor through the module gate (D-008): with PerformanceCounter off, every action Resume
/// or no wallpaper to act on, nothing is built and the module logs that it is off. `true` when the governor is on and
/// its timer has to run.
fn start_governor(fleet: &mut Fleet, rules: &RuleSet, pause: PauseKind) -> bool {
    let wanted = rules.armed() && fleet.has_jobs();
    start_module(
        "performance",
        wanted,
        || Ok(fleet.enable_governor(rules.clone(), pause)),
    )
    .unwrap_or(false)
}

/// Keeps the graphics adapter in step with the stored `GraphicAdapter` (PERF-06): the data hub is told the stored name, and
/// while the Graphic rule is armed the adapter it measures is resolved: the stored one when the machine has it, else the
/// first adapter that is not the software renderer, which is saved (the legacy auto-fill) and announced to the Portal.
/// `resolved_for` is the stored name the last resolution was made for, so the adapter list is read only when the setting
/// or the rule changes, never on every event.
fn sync_graphic_adapter(
    resolved_for: &mut Option<String>,
    fleet: &mut Fleet,
    host: &mut SettingsHost,
    platform: &dyn sucrose_platform::Platform,
    data: &DataSettings,
    portals: &mut PortalRegistry,
    quitting: bool,
) {
    let stored = host.settings().backgroundog.graphic_adapter.clone();
    data.set_graphic_adapter(&stored);
    let armed = !quitting
        && fleet
            .governor
            .as_ref()
            .is_some_and(|governor| governor.reads(RuleCondition::Graphic));
    if !armed {
        *resolved_for = None;
        fleet.graphic_target = None;
        return;
    }
    if resolved_for.as_deref() == Some(stored.as_str()) {
        return;
    }
    *resolved_for = Some(stored.clone());
    let adapters = graphic_targets(&platform.gpu_adapters());
    let Some((target, replaced)) = sucrose_sysinfo::resolve_adapter(&stored, &adapters) else {
        tracing::warn!("no graphics adapter to measure: the Graphic rule sees no load");
        fleet.graphic_target = None;
        return;
    };
    if replaced {
        tracing::info!(adapter = %target.name, previous = %stored, "graphics adapter chosen");
        match host.apply(SettingChange::GraphicAdapter(target.name.clone())) {
            Ok(saved) => {
                if let SettingChange::GraphicAdapter(name) = &saved {
                    data.set_graphic_adapter(name);
                    *resolved_for = Some(name.clone());
                }
                portals.send(PortalEvent::Changed(saved));
            }
            Err(reason) => {
                tracing::warn!(%reason, adapter = %target.name, "the chosen graphics adapter could not be saved")
            }
        }
    }
    fleet.graphic_target = Some(target);
}

/// What lists the adapters for [`sync_network_adapter`] on this OS.
const RULE_ADAPTERS: Option<&dyn Fn() -> Vec<String>> = if sucrose_sysinfo::SAMPLER_FINDS_ADAPTER {
    None
} else {
    Some(&network_adapters)
};

/// The adapter names of the machine's network interface counters; a machine whose counters cannot be listed has none.
fn network_adapters() -> Vec<String> {
    sucrose_sysinfo::adapters().unwrap_or_else(|error| {
        tracing::warn!(%error, "the network adapters cannot be listed");
        Vec::new()
    })
}

/// The answer to a [`PortalRequest::GetAdapters`]: the graphics and network adapters of the machine and the ones the rules
/// measure. A selection the settings did not hold (empty, or an adapter the machine no longer has) is the first adapter,
/// which is saved before the answer, so the Portal learns it as a [`PortalEvent::Changed`] ahead of the lists (the legacy
/// auto-fill); on macOS the first network adapter is the one of the default route now, and it is shown but not saved. The
/// software renderer is left out of the graphics list.
fn adapters_events(
    host: &mut SettingsHost,
    platform: &dyn sucrose_platform::Platform,
    network: &dyn Fn() -> Vec<String>,
) -> Vec<PortalEvent> {
    let mut events = Vec::new();
    let graphics = graphic_targets(&platform.gpu_adapters());
    let stored = host.settings().backgroundog.graphic_adapter.clone();
    let mut graphic_selected = String::new();
    if let Some((target, replaced)) = sucrose_sysinfo::resolve_adapter(&stored, &graphics) {
        graphic_selected.clone_from(&target.name);
        if replaced {
            tracing::info!(adapter = %target.name, previous = %stored, "graphics adapter chosen");
            match host.apply(SettingChange::GraphicAdapter(target.name.clone())) {
                Ok(saved) => events.push(PortalEvent::Changed(saved)),
                Err(reason) => {
                    tracing::warn!(%reason, adapter = %target.name, "the chosen graphics adapter could not be saved");
                }
            }
        }
    }
    let network_list = network();
    let stored = host.settings().backgroundog.network_adapter.clone();
    let mut network_selected = String::new();
    if let Some((name, replaced)) = sucrose_sysinfo::resolve_network_adapter(&stored, &network_list) {
        network_selected.clone_from(&name);
        if replaced {
            tracing::info!(adapter = %name, previous = %stored, "network adapter chosen");
            match host.apply(SettingChange::NetworkAdapter(name.clone())) {
                Ok(saved) => events.push(PortalEvent::Changed(saved)),
                Err(reason) => {
                    tracing::warn!(%reason, adapter = %name, "the chosen network adapter could not be saved");
                }
            }
        }
    }
    events.push(PortalEvent::Adapters {
        graphics: graphics
            .iter()
            .filter(|adapter| sucrose_sysinfo::vendor_name(adapter.vendor_id) != "Microsoft")
            .take(MAX_ADAPTERS)
            .map(|adapter| adapter.name.clone())
            .collect(),
        network: network_list.into_iter().take(MAX_ADAPTERS).collect(),
        graphic_selected,
        network_selected,
    });
    events
}

/// What [`sync_network_adapter`] last resolved: the stored adapter, the stored ping host and whether the ping is on.
type NetworkKey = (String, String, bool);

/// Keeps the network adapter and the ping in step with the stored settings (PERF-07, WAPI-03): the data hub is told the
/// stored adapter and host, and while the Network rule is armed the adapter it measures is resolved: the stored one when
/// the machine lists it, else the first, which is saved (the legacy auto-fill) and announced to the Portal. The host is
/// pinged only while the ping threshold is above 0. `resolved_for` is what the last resolution was made for, so the adapter
/// list is read only when a setting or the rule changes, never on every event. `adapters` lists the machine's interfaces;
/// it is `None` where the sampler finds the adapter of a stored name itself
/// ([`sucrose_sysinfo::SAMPLER_FINDS_ADAPTER`]): the stored name is then handed on as it is, nothing is saved, and the main
/// loop never waits for a list.
fn sync_network_adapter(
    resolved_for: &mut Option<NetworkKey>,
    fleet: &mut Fleet,
    host: &mut SettingsHost,
    data: &DataSettings,
    portals: &mut PortalRegistry,
    quitting: bool,
    adapters: Option<&dyn Fn() -> Vec<String>>,
) {
    let (stored, ping_type, pinging) = {
        let backgroundog = &host.settings().backgroundog;
        (
            backgroundog.network_adapter.clone(),
            backgroundog.ping_type.clone(),
            backgroundog.ping_value > 0,
        )
    };
    data.set_network(&stored, &ping_type);
    let armed = !quitting
        && fleet
            .governor
            .as_ref()
            .is_some_and(|governor| governor.reads(RuleCondition::Network));
    if !armed {
        *resolved_for = None;
        fleet.network_target = None;
        return;
    }
    let key = (stored.clone(), ping_type.clone(), pinging);
    if resolved_for.as_ref() == Some(&key) {
        return;
    }
    *resolved_for = Some(key);
    let ping_host = pinging.then(|| ping_type.clone());
    let Some(adapters) = adapters else {
        fleet.network_target = Some(NetworkTarget {
            adapter: Some(stored),
            ping_host,
        });
        return;
    };
    let adapter = match sucrose_sysinfo::resolve_network_adapter(&stored, &adapters()) {
        Some((chosen, replaced)) => {
            if replaced {
                tracing::info!(adapter = %chosen, previous = %stored, "network adapter chosen");
                match host.apply(SettingChange::NetworkAdapter(chosen.clone())) {
                    Ok(saved) => {
                        if let SettingChange::NetworkAdapter(name) = &saved {
                            data.set_network(name, &ping_type);
                            *resolved_for = Some((name.clone(), ping_type.clone(), pinging));
                        }
                        portals.send(PortalEvent::Changed(saved));
                    }
                    Err(reason) => {
                        tracing::warn!(%reason, adapter = %chosen, "the chosen network adapter could not be saved");
                    }
                }
            }
            Some(chosen)
        }
        None => {
            tracing::warn!("no network adapter to measure: the Network rule sees no traffic");
            None
        }
    };
    fleet.network_target = Some(NetworkTarget { adapter, ping_host });
}

/// The loop timer of Close Applications (1 and 2 belong to the topology debounce, 3 to the performance governor, 4 to the
/// memory report): the Portal gets this long to close before it is ended.
const CLOSE_TIMER: u32 = 5;

/// How long the Portal has to close after it was told to (TRAY-05, about 2 s).
const CLOSE_GRACE_MS: u32 = 2000;

/// How long the watcher of the closing Portal's process waits for its end: past [`CLOSE_GRACE_MS`], whose timer ends a Portal that is
/// still there, so the watcher also sees the end of one the timer ended (the timer has completed the Portal's part by then anyway).
const PORTAL_EXIT_WATCH: Duration = Duration::from_millis(CLOSE_GRACE_MS as u64 + 1000);

/// What the watcher of the closing Portal's process found ([`watch_portal_process`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PortalWatch {
    /// The process has ended.
    Ended,
    /// The OS cannot wait for a process here: the Portal's connection decides, as it did before the watch.
    Unwatched,
}

/// Watches the process `pid` of the Portal that Close Applications told to close, on a thread of its own, and tells the main thread
/// when it has ended ([`Event::PortalProcess`]). The Portal ends its connection the moment it reads the Close, before its window has
/// quit, so the connection says nothing about the process; a service that exited at the disconnect left the compact Update window
/// running for the setup to wait for and terminate (debug session update-window-outlives-close). A process still running at the end of
/// [`PORTAL_EXIT_WATCH`] is not reported: [`CLOSE_TIMER`] has ended it or left it alone by then. `false` when the thread cannot
/// start; the connection then decides.
fn watch_portal_process(pid: u32, notifier: &Notifier) -> bool {
    let notifier = notifier.clone();
    let started = thread::Builder::new().name("portal-exit".to_owned()).spawn(move || {
        let watch = match sucrose_platform::install::wait_gone(&[pid], PORTAL_EXIT_WATCH) {
            Ok(true) => PortalWatch::Ended,
            Ok(false) => return,
            Err(error) => {
                tracing::debug!(%error, pid, "the Portal's process cannot be watched, its connection decides");
                PortalWatch::Unwatched
            }
        };
        notifier.send(Event::PortalProcess { pid, watch });
    });
    match started {
        Ok(_) => true,
        Err(error) => {
            tracing::warn!(%error, "cannot start the thread that watches the Portal's process, its connection decides");
            false
        }
    }
}

/// What the tray tooltip says when Open Sucrose cannot start the Portal (UI-SPEC E14), in the service's language.
fn open_failed_tooltip() -> String {
    i18n::tr("Service.Tooltip.OpenFailed")
}

/// What the tray menu needs the service to remember between two events.
#[derive(Default)]
struct TrayMemo {
    /// The entries the tray shows now.
    shown: Vec<TrayEntry>,
    /// The last look at whether a theme Open Wallpaper would start can start.
    startable: Option<StartableCheck>,
    /// The folders cycling may pick from, for Change Wallpaper and the Portal's cycling view.
    cycle_themes: cycling::ThemeCache,
    /// Where the update module is, for the Check for Updates item.
    update: tray_menu::TrayUpdate,
    /// The update state the shown menu was built with (set wherever `shown` is).
    shown_update: tray_menu::TrayUpdate,
}

/// One answer of the gate for the themes Open Wallpaper would start. The menu state is built after every loop event and
/// must not read the themes' files each time on the loop thread (D-012), so the answer is kept until the library
/// location or the themes asked about change, or until [`TrayMemo::invalidate`]: no clock asks again.
struct StartableCheck {
    location: PathBuf,
    folders: Vec<String>,
    startable: bool,
}

/// The themes Open Wallpaper would start. After a tray Close: the ones the stored placement puts on the connected
/// monitors, because every closed monitor gets its own theme back. Otherwise the selected one (`Library.Selected`),
/// which Open Wallpaper starts through the Use path, as the legacy tray starts the selected theme.
fn open_candidates(host: &SettingsHost, fleet: &Fleet) -> Vec<String> {
    if fleet.closed_by_user {
        let themes: BTreeSet<String> = fleet
            .placement
            .targets(&fleet.connected, fleet.one_window)
            .into_iter()
            .map(|target| target.theme)
            .collect();
        themes.into_iter().collect()
    } else {
        Some(host.settings().library.selected.clone())
            .filter(|selected| !selected.is_empty())
            .into_iter()
            .collect()
    }
}

impl TrayMemo {
    /// Forgets the last look at the themes Open Wallpaper would start, so the next menu state asks the gate again. For
    /// every event that can change the answer without changing the library location or the themes asked about: a Use,
    /// a Remove Wallpaper, a tray Close or Open Wallpaper, a finished library maintenance or move. A plan that adds
    /// another way to change theme files (delete, import, edit) calls it there too.
    fn invalidate(&mut self) {
        self.startable = None;
        self.cycle_themes.invalidate();
    }

    /// Whether the library holds a theme Open Wallpaper can start: it exists and its version is one the app can use
    /// (the legacy rule of the item).
    fn startable(&mut self, host: &SettingsHost, fleet: &Fleet, data_root: Option<&Path>) -> bool {
        self.startable_by(host, fleet, data_root, |location, folder| {
            check_selected(location, folder, &app_version(), PLAYABLE).is_ok()
        })
    }

    /// [`TrayMemo::startable`] with `gate` deciding whether the theme `folder` of the library `location` can start. The
    /// gate reads files, so it is asked only when no answer is kept for this location and these themes.
    fn startable_by(
        &mut self,
        host: &SettingsHost,
        fleet: &Fleet,
        data_root: Option<&Path>,
        gate: impl Fn(&Path, &str) -> bool,
    ) -> bool {
        let folders = open_candidates(host, fleet);
        let Some(root) = data_root.filter(|_| !folders.is_empty()) else {
            return false;
        };
        let location = host.settings().library_location(root);
        if let Some(check) = &self.startable
            && check.location == location
            && check.folders == folders
        {
            return check.startable;
        }
        let startable = folders.iter().any(|folder| gate(&location, folder));
        self.startable = Some(StartableCheck {
            location,
            folders,
            startable,
        });
        startable
    }
}

/// Whether the theme `folder` plays on a monitor now: it is the wallpaper of at least one running renderer that the service has
/// not closed (a delete of such a theme is refused, D-27).
fn theme_is_playing(fleet: &Fleet, running: &[u8], folder: &str) -> bool {
    running_wallpapers(fleet, running)
        .iter()
        .any(|wallpaper| wallpaper.theme == folder)
}

/// The monitors that run a wallpaper now: the renderer of the monitor's slot is one of `running` (the slots with a
/// renderer process) and the service has not closed it, or closed it only to start it again. One entry per renderer:
/// two monitors that play the same theme are two, and a Span, one renderer over every monitor, is one.
///
/// A renderer that restarts (Reload, an engine change, a Use that restarts) keeps counting, so the menu keeps Close and
/// Reload through the restart: for the user the wallpaper runs, and a menu that offered Open Wallpaper for that moment
/// would change its items twice per restart for nothing.
///
/// Each entry also carries what Customize Wallpaper needs: the renderer's slot, the number the monitor shows, and the
/// theme's folder and title with whether it has a property set. All of it is read from the jobs the service holds; no file
/// is read here, because this runs after every loop event.
fn running_wallpapers(fleet: &Fleet, running: &[u8]) -> Vec<RunningWallpaper> {
    let ordered = placement::ordered_monitors(&fleet.monitors);
    fleet
        .monitors
        .iter()
        .filter_map(|monitor| {
            let slot = fleet.slots.slot_of(&monitor.id)?;
            let plays =
                running.contains(&slot) && (!fleet.rule_closed.is_closed(slot) || fleet.rule_closed.coming_back(slot));
            plays.then(|| {
                let theme = fleet.theme_of_monitor(&monitor.id);
                let job = fleet.jobs.get(&theme);
                let position = ordered
                    .iter()
                    .position(|other| other.id == monitor.id)
                    .map_or(1, |index| index + 1);
                RunningWallpaper {
                    monitor_id: monitor.id.clone(),
                    slot: u32::from(slot),
                    number: placement::display_number(&monitor.id, position),
                    title: job.map_or_else(|| theme.clone(), |job| job.title.clone()),
                    customizable: job.is_some_and(|job| job.properties_kind.is_some()),
                    theme,
                }
            })
        })
        .collect()
}

/// The monitor a tray Customize names to the Portal for `monitor_id`, the monitor of the renderer the item stands for.
/// The Portal looks the theme up among the displays it was told about, which are the connected monitors. A Span of one
/// window is one renderer on a surface that is no monitor ([`SPAN_TARGET`]), and the Portal sees every connected monitor
/// playing its theme ([`placement::spread_span`]): the span is named by one of them, the primary, else the lowest device name. Any
/// other id is a monitor's device name and stays, and so does the span id while no monitor is connected (the Portal then
/// answers with its "no settings" toast).
fn editor_monitor(fleet: &Fleet, monitor_id: String) -> String {
    if monitor_id != SPAN_TARGET {
        return monitor_id;
    }
    placement::target_monitor(&fleet.connected, "").map_or(monitor_id, |monitor| monitor.id.clone())
}

/// A tray Customize for the wallpaper on `monitor_id`: the Portal is asked for the properties editor of the theme that
/// monitor shows ([`editor_monitor`] names the monitor). A registered Portal gets the event now. Without one the event
/// is held and sent right after the Welcome of the Portal that starts ([`PortalRegistry::deliver_held`]), and the answer
/// says whether the caller has to start that Portal: `false` while one the service started at `portal_spawned` is still
/// expected to register.
fn customize_from_tray(
    portals: &mut PortalRegistry,
    fleet: &Fleet,
    monitor_id: String,
    portal_spawned: Option<Instant>,
    now: Instant,
) -> bool {
    // The Portal knows monitors, not the one surface of a Span.
    let monitor_id = editor_monitor(fleet, monitor_id);
    tracing::info!(%monitor_id, "tray customize");
    let event = PortalEvent::OpenEditor { monitor_id };
    if portals.registered_pid().is_some() {
        portals.send(event);
        return false;
    }
    portals.hold(event, now);
    !spawn_pending(portal_spawned, now)
}

/// What the tray menu is built from, read from the state the service holds now.
fn tray_state(
    host: &SettingsHost,
    fleet: &Fleet,
    supervisor: &Supervisor,
    portal_running: bool,
    memo: &mut TrayMemo,
    data_root: Option<&Path>,
) -> TrayState {
    let running = running_wallpapers(fleet, &supervisor.slots());
    let startable_selected = running.is_empty() && memo.startable(host, fleet, data_root);
    // Change Wallpaper: the library is looked at only while cycling is on and a wallpaper runs (D-008).
    let can_change = !running.is_empty()
        && host.settings().cycling.active
        && cycle_input(host, fleet, data_root, &mut memo.cycle_themes)
            .is_some_and(|input| tray_menu::can_change(true, &input));
    TrayState {
        running,
        rule: fleet.rule_state(),
        portal_running,
        startable_selected,
        app_exit: host.settings().general.app_exit,
        can_change,
        update: memo.update,
    }
}

/// Builds the tray icon with the tooltip of `status` and the menu of `entries`. What the user chooses reaches the main
/// thread as `Event::Tray`. Without the icon Sucrose can only be stopped from Task Manager, so a failure says so.
fn create_tray(
    status: &Status,
    rule: ActiveRule,
    entries: &[TrayEntry],
    notifier: &Notifier,
) -> Result<Tray, PlatformError> {
    let notifier = notifier.clone();
    let tooltip = tray_tooltip(status, rule);
    // A tray built while a rule holds the wallpaper starts with the paused look.
    let tray = Tray::new(TRAY_IMAGES, tray_paused(rule), &tooltip, entries, move |action| {
        notifier.send(Event::Tray(action));
    })
    .inspect_err(|_| {
        tracing::error!("without the tray icon Sucrose can only be stopped from Task Manager");
    })?;
    tracing::info!(
        locale = i18n::locale(),
        items = ?tray_menu::actions(entries),
        "tray menu built"
    );
    show_direction(&tray);
    Ok(tray)
}

/// The tray as a module (D-008): not built at all when `enabled` is false. The menu is built from `state`; `memo` then
/// holds what the tray shows.
fn build_tray(
    enabled: bool,
    status: &Status,
    rule: ActiveRule,
    state: &TrayState,
    memo: &mut TrayMemo,
    notifier: &Notifier,
) -> Option<Tray> {
    let entries = tray_menu::build(state);
    let tray = start_module("tray", enabled, || create_tray(status, rule, &entries, notifier));
    memo.shown = if tray.is_some() { entries } else { Vec::new() };
    memo.shown_update = state.update;
    tray
}

/// Puts the tray menu in step with `state` after an event: nothing when the entries are the ones shown, the items changed in
/// place when only texts or enabled flags differ, the menu filled again in the new order when the sequence of items differs
/// (an action keeps its item either way). Runs on the loop thread only (muda items belong to the thread that pumps the loop).
/// A rebuild and every relabel are logged at INFO, except a relabel that only moves the percent of the Check for Updates item
/// during a download (up to four a second): that one is logged at DEBUG (G-05-14).
fn refresh_tray(tray: Option<&mut Tray>, memo: &mut TrayMemo, state: &TrayState) {
    let Some(tray) = tray else {
        return;
    };
    let entries = tray_menu::build(state);
    let change = tray_menu::changes(&memo.shown, &entries);
    if change == MenuChange::Same {
        return;
    }
    match tray.apply(&entries) {
        Ok(()) => {
            let items = tray_menu::actions(&entries);
            if change == MenuChange::Rebuild {
                tracing::info!(locale = i18n::locale(), ?items, "tray menu built");
            } else if tray_menu::progress_only(&memo.shown, &entries, memo.shown_update, state.update) {
                tracing::debug!(locale = i18n::locale(), update = ?state.update, "tray menu updated");
            } else {
                tracing::info!(locale = i18n::locale(), ?items, "tray menu updated");
            }
            memo.shown = entries;
            memo.shown_update = state.update;
        }
        Err(error) => tracing::warn!(%error, "cannot update the tray menu"),
    }
}

/// Mirrors the tray menu for a right-to-left language of the service and puts it back for any other (D-23). Runs when the tray is
/// built and after every language change.
fn show_direction(tray: &Tray) {
    let rtl = i18n::direction().is_rtl();
    tray.set_rtl(rtl);
    tracing::info!(rtl, "tray direction");
}

/// The Portal executable that sits next to this one.
fn portal_path() -> std::io::Result<std::path::PathBuf> {
    let exe = std::env::current_exe()?;
    let folder = exe
        .parent()
        .ok_or_else(|| std::io::Error::other("the Sucrose executable has no folder"))?;
    Ok(folder.join(format!("sucrose-portal{}", std::env::consts::EXE_SUFFIX)))
}

/// Starts the Portal that sits next to this executable (T-03-34): the fixed name, the argument vector chosen from a
/// page enum or the editor-only constant here, never text from a request, and never a PATH lookup. `editor_only` is the
/// tray's Customize Wallpaper: the Portal then opens its main window hidden and shows only the properties editor (TRAY-02),
/// and no page is named.
fn open_portal(page: Option<PortalPage>, editor_only: bool) -> std::io::Result<()> {
    let path = portal_path()?;
    let mut command = std::process::Command::new(&path);
    if editor_only {
        command.args(editor_only_args());
    } else {
        command.args(portal_args(page));
    }
    let child = sucrose_platform::spawn_detached(&mut command)?;
    tracing::info!(path = %path.display(), ?page, editor_only, "started the Portal");
    reap(child);
    Ok(())
}

/// Waits for a program the service started with [`sucrose_platform::spawn_detached`], on a thread of its own. On Unix a
/// child that has ended stays in the process table until its parent waits for it, so every Portal that closed would stay
/// a zombie of the service for as long as it runs. Windows keeps nothing once the handle is closed: there `child` is only
/// dropped.
fn reap(mut child: std::process::Child) {
    if !cfg!(unix) {
        return;
    }
    let pid = child.id();
    let started = thread::Builder::new()
        .name("reap".to_owned())
        .spawn(move || match child.wait() {
            Ok(status) => tracing::info!(pid, %status, "a program the service started has ended"),
            Err(error) => tracing::debug!(pid, %error, "cannot wait for a program the service started"),
        });
    if let Err(error) = started {
        tracing::debug!(%error, pid, "no thread to wait for a program the service started");
    }
}

/// Starts the Update window as a Portal of its own (the compact mode, `sucrose-portal.exe UpdateWindow`) for a check of the service's
/// making; returns the process id. The arguments come from the page enum, never from text (T-03-34).
fn open_update_window() -> std::io::Result<u32> {
    let path = portal_path()?;
    let mut command = std::process::Command::new(&path);
    command.args(portal_args(Some(PortalPage::Update)));
    let child = sucrose_platform::spawn_detached(&mut command)?;
    let pid = child.id();
    tracing::info!(pid, "update window started");
    reap(child);
    Ok(pid)
}

/// Puts the Update window up for a check: a Portal that is open gets it as a dialog, otherwise the compact window starts. A Portal that
/// is starting already shows it when it registers (the state it is sent is the running one).
fn show_update_window(
    portals: &mut PortalRegistry,
    portal_spawned: &mut Option<Instant>,
    window_pid: &mut Option<u32>,
) {
    let now = Instant::now();
    if portals.registered_pid().is_some() {
        portals.send(PortalEvent::Focus {
            page: Some(PortalPage::Update),
        });
    } else if portals.hold_focus(Some(PortalPage::Update), now) {
        tracing::info!("the Update window waits for the editor-only Portal that starts");
    } else if spawn_pending(*portal_spawned, now) {
        tracing::debug!("the Update window is wanted while the Portal starts, ignored");
    } else {
        match open_update_window() {
            Ok(pid) => {
                *portal_spawned = Some(now);
                *window_pid = Some(pid);
            }
            Err(error) => tracing::warn!(%error, "cannot start the Update window"),
        }
    }
}

/// What a launch of Sucrose while it runs does about the Portal, and the answer a launcher gets: an open Portal is left
/// to be raised ([`LaunchReply::PortalRunning`]), one that is starting shows itself, and otherwise `open` starts one. While
/// the service stops the launch is refused.
fn launch_portal(
    page: Option<PortalPage>,
    quitting: bool,
    portals: &mut PortalRegistry,
    portal_spawned: &mut Option<Instant>,
    now: Instant,
    open: impl FnOnce(Option<PortalPage>) -> std::io::Result<()>,
) -> LaunchReply {
    if quitting {
        LaunchReply::Refused {
            reason: "Sucrose is stopping".to_owned(),
        }
    } else if let Some(pid) = portals.registered_pid() {
        LaunchReply::PortalRunning { pid }
    } else if portals.hold_focus(page, now) {
        tracing::info!("a launch while the editor-only Portal starts, its window shows once it registers");
        LaunchReply::Opened
    } else if spawn_pending(*portal_spawned, now) {
        LaunchReply::Opened
    } else {
        match open(page) {
            Ok(()) => {
                *portal_spawned = Some(now);
                LaunchReply::Opened
            }
            Err(error) => {
                tracing::warn!(%error, "cannot start the Portal for a launcher");
                LaunchReply::Refused {
                    reason: "the Portal could not be started".to_owned(),
                }
            }
        }
    }
}

/// The app was opened while it runs (macOS's reopen event): the Portal is opened or raised as for a second `sucrose`.
/// There is no launcher to pass the foreground on, so an open Portal is told from here to come to the front. Nothing
/// happens while the service stops.
fn reopen_portal(
    quitting: bool,
    portals: &mut PortalRegistry,
    portal_spawned: &mut Option<Instant>,
    now: Instant,
    open: impl FnOnce(Option<PortalPage>) -> std::io::Result<()>,
) {
    let answer = launch_portal(None, quitting, portals, portal_spawned, now, open);
    tracing::info!(?answer, "reopen: the app was opened while Sucrose runs");
    if matches!(answer, LaunchReply::PortalRunning { .. }) {
        portals.send(PortalEvent::Focus { page: None });
    }
}

/// Starts a check of `kind` on the module's thread; the reports come back to the loop as [`Event::Update`]. `false` when one runs.
fn start_update(updates: &mut UpdateModule, kind: CheckKind, host: &SettingsHost, notifier: &Notifier) -> bool {
    let reporter = notifier.clone();
    updates.start(
        kind,
        update::Snapshot::of(host.settings()),
        UpdateDeps::product(&host.settings().general.user_agent),
        Arc::new(move |report| {
            reporter.send(Event::Update(report));
        }),
    )
}

/// Runs the service until Close Applications is chosen from the tray or nothing needs it any more (D-13).
/// `portal_wanted` is false for a service the Portal started itself (`--no-portal`, D-12): neither it nor a second `sucrose` of that kind asks for another Portal.
pub fn run(portal_wanted: bool) -> anyhow::Result<()> {
    let awareness = sucrose_platform::init_dpi_awareness();
    let endpoint = service_endpoint().context("cannot identify the current user")?;
    let listener = match Listener::bind(&endpoint.name, endpoint.owner.as_deref()) {
        Ok(listener) => listener,
        Err(IpcError::AlreadyRunning) => {
            if portal_wanted {
                // This is a second `sucrose` (D-12): the running service opens or raises the Portal for it.
                match ask_service_to_open_portal(&endpoint.name) {
                    Ok(reply) => tracing::info!(?reply, "Sucrose is already running"),
                    Err(error) => tracing::warn!(%error, "Sucrose is already running, but its answer was not read"),
                }
            } else {
                tracing::info!("Sucrose is already running; exiting");
            }
            return Ok(());
        }
        Err(error) => return Err(error).context("cannot open the service endpoint"),
    };

    let platform = sucrose_platform::current();
    tracing::info!(
        pid = std::process::id(),
        version = sucrose_core::VERSION,
        app_version = %app_version(),
        os = platform.name(),
        capabilities = ?platform.capabilities(),
        endpoint = %endpoint.name,
        dpi = ?awareness,
        "service started"
    );
    // The start marker (SVC-05, D-31): written here, once this process is the one service (a second `sucrose` returned above), and
    // removed at a clean exit and when the OS ends the session. One that is still there says the last run did not end cleanly.
    let (mut marker, service_notice) = match sucrose_core::paths::data_dir() {
        Some(dir) => {
            let (marker, notice) = Marker::begin(&dir, sucrose_core::crash_report::report_dir().as_deref());
            (Some(marker), notice)
        }
        None => (None, None),
    };
    // What waits for the user; the tray tooltip reads its line from here on (`notices::shown_line`).
    let mut notices = Notices::new(service_notice);
    // The notice line the tray shows now, and the notices the Portal was told, so that only a change is shown or sent.
    let mut tray_notice_line = notices::shown_line();
    let mut last_notices = NoticesView::default();
    // What the Portal was last told about cycling (the clock's epoch and the parts of the view that are not the countdown).
    let mut last_cycling: Option<cycling::ViewKey> = None;
    // D-20: the C# property caches are copied once before the first wallpaper starts, so that a renderer finds the
    // customizations the user made in the C# app (the property worker would race the first assignment). Later runs find
    // the folder and do nothing.
    if let Some(to) = properties_dir() {
        match ensure_imported(legacy_properties_cache_dir().as_deref(), &to) {
            Ok(0) => {}
            Ok(copied) => tracing::info!(copied, "the C# property caches were imported"),
            Err(error) => tracing::warn!(%error, "the C# property caches could not be imported"),
        }
    }
    // The settings host owns the file for the whole run: it is the only writer (D-11).
    // What can play, from files and the registry only: no engine is loaded here (D-028).
    let engines = engines::detect(&engines::exe_dir(), &*platform);
    let (plan, mut host) = plan_wallpapers(&engines);
    // The language of the tray menu and its tooltip: the stored one, else the OS language, else English (UI-06).
    let (language, source) = i18n::effective(host.settings(), platform.os_ui_language().as_deref());
    i18n::apply(language, source);
    let assignments = SharedAssignments::default();
    let mut fleet = Fleet::new(
        plan.job,
        host.settings().engine.volume,
        Arc::clone(&assignments),
        engines,
    );
    fleet.configure(Placement::from_settings(host.settings()), plan.others);
    let mut status = plan.status;

    // The main thread only pumps messages and drains the channel (D-012): IPC reads and child waits run on threads
    // of their own and wake it through the proxy.
    let mut event_loop = EventLoop::new().context("cannot start the message loop")?;
    // The service closes its renderers before it ends; a renderer keeps the OS's own answer to such a request.
    event_loop.quit_on_termination();
    // False only on macOS with separate Spaces; the setting changes only with a log out, so it is read once (D-075).
    // Read after the message loop exists: on macOS that is when the process has its NSApplication.
    fleet.one_window = platform.one_window_spans_monitors();
    if !fleet.one_window {
        tracing::info!("one window cannot show a picture over several monitors, Span uses one renderer per monitor");
    }
    let (sender, receiver) = crossbeam_channel::unbounded();
    let notifier = Notifier {
        sender,
        proxy: event_loop.proxy(),
    };
    let renderers: SharedRenderers = Arc::default();
    let supervisor = Supervisor::new({
        let notifier = notifier.clone();
        move |exited| {
            notifier.send(Event::Exited(exited));
        }
    })?;
    // One renderer per connected monitor (D-01), each playing the same video on its own monitor's surface.
    if let Some(screen) = fleet.screen() {
        // Before the first renderer exists: Windows reads the per-app GPU preference when a process creates its
        // Direct3D device, and every renderer runs this same executable.
        apply_gpu_preference(&*platform, plan.gpu);
        let monitors = with_area(platform.monitors(), screen);
        if monitors.is_empty() {
            status = Status::NoWallpaper {
                reason: NO_MONITOR.to_owned(),
            };
        }
        let primary_id = primary(&monitors).map(|monitor| monitor.id.clone());
        // What a migrated legacy file means (D-03): stored once below, once the snapshot is applied.
        let derived = fleet
            .placement
            .derived(&monitors)
            .filter(|_| fleet.jobs.contains_key(&fleet.placement.selected));
        let applied = fleet.apply_snapshot(
            monitors.clone(),
            &Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            },
        );
        if applied.started == 0 && applied.failed > 0 {
            anyhow::bail!("cannot start a renderer for any monitor");
        }
        if applied.started == 0 && !monitors.is_empty() {
            status = Status::NoWallpaper {
                reason: NOTHING_PLACED.to_owned(),
            };
        }
        let placed: Vec<&str> = fleet.monitors.iter().map(|monitor| monitor.id.as_str()).collect();
        tracing::info!(
            count = applied.started,
            monitors = ?placed,
            connected = monitors.len(),
            primary = ?primary_id,
            web_profile_owner = ?fleet.web_owner,
            "renderers started"
        );
        if let Some(list) = derived {
            let entries = list.len();
            match host.update(|settings| settings.engine.display_assignments = Some(list.clone())) {
                Ok(()) => {
                    tracing::info!(entries, "the legacy placement is stored as display assignments");
                    fleet.placement.assignments = Some(list);
                }
                Err(reason) => {
                    tracing::warn!(%reason, "the display assignments cannot be saved, the legacy placement stays")
                }
            }
        }
    }
    // With nothing to play no snapshot is applied, and the monitors are only taken note of.
    if fleet.screen().is_none() {
        fleet.note_connected(&with_area(platform.monitors(), host.settings().engine.screen));
    }
    let accept = Accept {
        renderers: Arc::clone(&renderers),
        supervisor: Arc::clone(&supervisor),
        assignments: Arc::clone(&assignments),
        notifier: notifier.clone(),
    };
    // What keeps the endpoint's files where it has any (Unix); taken before the listener moves to its thread.
    let mut endpoint_keeper = listener.keeper();
    let endpoint_timer = endpoint_first_timer(endpoint_keeper.as_ref());
    start_accepting(listener, accept.clone()).context("cannot start the accept thread")?;
    let mut endpoint_warned = false;

    let tray_proxy = event_loop.proxy();
    // The data folder the service runs on (`SUCROSE_DATA_DIR` when set): an empty library location means its `Library` folder.
    let data_root = data_dir();
    // Only where hiding the desktop icons is a preference that has to be given back (macOS, D-23): elsewhere there is no
    // keeper, nothing is written and the icons are switched on this thread as before. Its thread exists only while a
    // request runs (D-008).
    let icons = IconsKeeper::for_platform(sucrose_platform::current(), data_root.as_deref());
    // What a killed service left to give back (D-23).
    if let Some(keeper) = &icons {
        keeper.adopt();
    }
    // General.json AppVisible (D-15): with it false no icon, no menu and none of their resources exist (D-008).
    let mut tray_memo = TrayMemo::default();
    let first_menu = tray_state(&host, &fleet, &supervisor, false, &mut tray_memo, data_root.as_deref());
    // tray-icon asks for a running loop before the macOS icon is made (fullscreen applications), so macOS builds it on the
    // loop's first turn; the wake before `run` makes sure that there is one. Elsewhere it is built here.
    let mut tray_waits_for_the_loop = cfg!(target_os = "macos");
    let mut tray = if tray_waits_for_the_loop {
        None
    } else {
        build_tray(
            plan.app_visible,
            &status,
            fleet.rule(),
            &first_menu,
            &mut tray_memo,
            &notifier,
        )
    };
    // The rule the tray shows, so that only a change of it touches the icon.
    let mut tray_rule: ActiveRule = None;
    // Startup with the OS: the entry is always this executable's own. Whatever asks the OS about the entries runs on a
    // worker (`start_startup_change`, `start_legacy_check`), never on this thread; `startup` keeps which request runs
    // and what the workers last read. The C# entry is looked up only when the Portal asks (the General page opens).
    let startup_exe = std::env::current_exe().unwrap_or_default();
    let mut startup = StartupRequests::default();
    // macOS only: a newly registered login item has to start Sucrose, else the file takes its place (D-079).
    let mut login_check = startup::LoginCheck::default();
    // macOS only: the start entry is put right once, on the worker that also reads it (06-23). Without that worker the
    // next start tries again, and nobody is told: no Portal is registered before the loop runs. The worker's answer
    // (`Event::StartupLegacy`) comes later and goes to the Portal that is registered by then: the one that started this
    // service can already be connected here, and it is told what the repair came to without having asked.
    if cfg!(target_os = "macos") {
        // No wait runs yet, so there is no timer to stop.
        login_check.ordered();
        let _ = startup.refresh(&host, |stored, stamp| {
            start_legacy_check(stored, stamp, &startup_exe, true, &notifier)
        });
    }
    if status.is_failure() {
        tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
    }

    let mut quitting = false;
    // Set while Close Applications waits for the renderers and the Portal; the service exits when it is done.
    let mut closing: Option<Closing> = None;
    // The pid of the Portal that Close Applications told to close: its process is watched (the Portal is gone when it ends,
    // not when it ends its connection on the Close), and it can be ended after the grace even when its connection was
    // already given up.
    let mut closing_portal: Option<u32> = None;
    // The renderers ended on the Quit path, which has no `closing`; the service still waits for a library move.
    let mut quit_done = false;
    // Whether the exit waiting for a library move was logged already.
    let mut exit_held = false;
    // The exit waits for a startup request on its worker for at most STARTUP_EXIT_WAIT_MS: whether that timer runs, and
    // whether it ran out.
    let mut startup_exit_armed = false;
    let mut startup_exit_gave_up = false;
    // The one Portal that is open, if any; owned by this thread so two that connect together are decided here.
    let mut portals = PortalRegistry::default();
    // When this service last started a Portal that has not registered yet, so a launcher that comes in the meantime
    // does not start a second one (T-03-35).
    let mut portal_spawned: Option<Instant> = None;
    // Whether the library-ops worker runs; one maintenance at a time.
    let mut library_job = false;
    // The prerequisite install the Portal asked for, while it runs: one at a time (T-04-44), and the stage it reached,
    // so a second request is answered with where the running one is.
    let mut install: Option<InstallWorker> = None;
    let mut install_stage: Option<InstallStage> = None;
    // The store worker (STOR-01, STOR-02): a thread that exists only while store work is queued and ends when idle (D-008).
    let store = {
        let reporter = notifier.clone();
        StoreWorker::new(
            Arc::new(|user_agent: &str| Box::new(SystemStore::new(user_agent)) as Box<dyn StoreFetch>),
            Arc::new(move |event, hold| {
                reporter.send(Event::Store(event, hold));
            }),
        )
    };
    // The theme worker (THEM-03): a thread that exists only while theme work is queued and ends when idle (D-008).
    let themes = {
        let reporter = notifier.clone();
        ThemeWorker::new(
            Arc::new(OsBin),
            Arc::new(move |event, hold| {
                reporter.send(Event::Theme(event, hold));
            }),
        )
    };
    // The store worker clears no leftover staging folder while the theme worker imports or creates in the library (WR-02).
    store.set_library_busy(themes.busy_probe());
    // The system worker (SVC-07): a thread that exists only while a System job is queued and ends after the last one (D-008).
    let system = {
        let reporter = notifier.clone();
        SystemWorker::new(Arc::new(move |event, hold| {
            reporter.send(Event::System(event, hold));
        }))
    };
    // Whether the native save dialog of Create Log File is open: one at a time.
    let log_dialog = Arc::new(AtomicBool::new(false));
    // The legacy Launcher rule (D-12): what the service itself starts besides the wallpaper that the plan already
    // started above.
    let start = start_actions(plan.selected_exists, plan.app_visible, portal_wanted);
    tracing::info!(?start, "start rule");
    if start.open_portal {
        match open_portal(None, false) {
            Ok(()) => portal_spawned = Some(Instant::now()),
            Err(error) => tracing::warn!(%error, "cannot open the Portal at start"),
        }
    }
    // The slot whose renderer was asked to open its developer tools and has not answered yet (Open DevTools, D-13).
    let mut devtools_pending: Option<u8> = None;
    // The properties the Portal's editor has open (PROP-02): the service is the only writer of property files (Pattern 6).
    let mut props = PropertiesHost::new(properties_dir());
    // The one-time import of the C# caches runs on a worker at the first property request; requests wait for it.
    let mut props_import = ImportPhase::Idle;
    let mut props_waiting: Vec<PortalRequest> = Vec::new();
    let mut props_timer_armed = false;
    // The runtime state last offered to the Portal, so that only a change is sent (D-23).
    let mut last_runtime: Option<RuntimeState> = None;
    // The engine report last offered to the Portal, so that only a change is sent; reset when a Portal registers or asks.
    let mut last_engines: Option<EngineReportView> = None;
    let timers = event_loop.timers();
    run_timers(&timers, endpoint_timer.into_iter().collect());
    // The memory report exists only while a Portal is connected (D-19): nothing runs until one registers.
    let mut memory = MemoryModule::default();
    module_off("memory");
    // The keep-awake thread exists only while Stay Awake is on and the OS can keep the system awake (D-008, D-002):
    // otherwise nothing is created, and the module says so once.
    let mut keep_awake = start_keep_awake(&host, platform.as_ref(), &fleet);
    // The Stay Awake override (D-065): the one place that hands the OS's elevation call to the worker. The worker's thread
    // exists only while a request runs, and a request is made only by an accepted Stay Awake change below.
    let power_override = PowerOverrideWorker::new(Arc::new(sucrose_platform::run_elevated));
    // The lock screen's Apply (DESK-10): the one place that hands the OS's elevation call, the medium pipe server and the installed-state
    // reader to the worker. Its thread exists only while an Apply runs, and an Apply is made only by the Portal's request below.
    let lock_screen = LockScreenWorker::new(lock_screen::Deps::product(
        {
            let notifier = notifier.clone();
            Arc::new(move |event| {
                notifier.send(Event::LockScreen(event));
            })
        },
        data_root.clone(),
    ));
    // The update module exists only while a check runs (D-008): nothing is created until the Portal asks for one.
    let mut updates = UpdateModule::new();
    // The latest update state, sent to a Portal that registers while a check or an update runs.
    let mut last_update = update::LatestState::default();
    // Update.State is false at every start (legacy), and one check starts by itself when Update.Auto is on (SVC-03); with it off no
    // update module starts (D-008). What the check shows is decided as its states arrive (`update::WindowGate`).
    update::reset_state(&mut host);
    let mut update_window = update::WindowGate::default();
    // The Update window this service started, so an automatic check that fails can close it again.
    let mut update_window_pid: Option<u32> = None;
    if host.settings().update.auto {
        tracing::info!(mode = %host.settings().update.auto_type.legacy_name(), "update automatic check");
        start_update(&mut updates, CheckKind::Automatic, &host, &notifier);
    } else {
        module_off(update::MODULE);
    }
    // The telemetry module exists only while the person answered the data question and allowed statistics (D-008, D-42):
    // otherwise nothing is created, and the module says so once.
    let mut telemetry = TelemetryHost::start(host.settings());
    // The Discord module exists only while Hook.DiscordConnect is on (D-008, SVC-02): otherwise no thread is created and the
    // module says so once. The presence shows the time the service started.
    let mut discord = DiscordModule::new(unix_now());
    discord.follow(&host.settings().hook, false);
    // The panic hook learns the consent answer and the installation ID from the same settings (SVC-05): until here, and while the
    // answer is missing or error reporting is off, a panic writes no report.
    crash::follow(host.settings());
    // The Windows picture and slideshow rows (DESK-09): nothing is written while Background Image is off and no slideshow
    // is active; an OS without the capability is never asked.
    let mut os_picture = OsPicture::new(platform.capabilities().os_wallpaper);
    // What an earlier run could not put back because its Space was not open (macOS, D-51): the open ones get it at the
    // first look when Background Image is off, the others when they are opened.
    if platform.os_wallpaper_is_per_space() && data_root.as_deref().is_some_and(os_wallpaper::records_left) {
        os_picture.records_found();
    }
    // Whether the change of the open Space is watched, which it is only while a Space is owed its picture (D-008).
    let mut watching_spaces = false;
    // Held from the moment the service starts to close until the Windows picture worker has nothing left to do, and on macOS
    // until the desktop icons are given back (D-23): the shutdown worker waits for it, for at most OS_PICTURE_EXIT_WAIT,
    // before it repaints the desktop (`start_shutdown`).
    let mut os_picture_exit: Option<Sender<()>> = None;
    // The answers to close requests of the setup that their connections' threads may still have to write.
    let mut answers_due: Vec<Receiver<()>> = Vec::new();
    // The sound rules exist only while one of them is on (D-008): nothing runs until the user turns one on.
    let mut sound = SoundModule::new();
    // Cycling exists only while Cycling.Active is on (D-008): off, nothing is created and the module says so once. The cycle
    // starts from zero with the service (D-21).
    let mut cycling = CyclingModule::default();
    if host.settings().cycling.active {
        let cycle = &host.settings().cycling;
        run_timers(
            &timers,
            cycling
                .follow(true, cycle.transition_time, Instant::now())
                .into_iter()
                .collect(),
        );
    } else {
        module_off(cycling::MODULE);
    }
    // The data hub exists only while a running page needs system data (D-24): nothing runs until one asks.
    let data_settings = DataSettings::default();
    // The Audio group asks the person before its first capture (D-10). The board holds what macOS has not allowed and
    // the Portal is told from it; this thread never reads a permission of macOS itself.
    let (data_sample, data_release, data_take, look_at_permissions) = system_sampling_with_thumbnails(
        data_settings.clone(),
        PermissionSource::platform(Permission::SystemAudio),
        {
            let notifier = notifier.clone();
            Box::new(move |state| {
                notifier.send(Event::Permission(state));
            })
        },
    );
    let has_permissions = platform.has_permissions();
    let mut permissions = PermissionBoard::default();
    // What the Portal was told last; `None` while nothing was, and again when a Portal registers.
    let mut last_permissions: Option<PermissionsView> = None;
    // Input Monitoring, Accessibility and the setting about a click on the wallpaper (D-11, D-13, D-26): what the last
    // look found, the looks that are wanted, and when the keyboard is asked for. All stay empty where the OS asks nothing.
    let mut reading = PermissionReading::default();
    let mut looks = Looks::default();
    let mut keys = KeyboardAsk::default();
    let mut last_method = None;
    // The wallpapers of a home network address that were looked at for a block (D-65 (8)); empty while none runs.
    let mut local_looks = LocalNetworkLooks::default();
    follow_method(
        &mut keys,
        &mut looks,
        &mut last_method,
        host.settings().engine.input_type,
    );
    // The stored graphics adapter the Graphic rule last resolved its adapter for (see `sync_graphic_adapter`).
    let mut graphic_resolved: Option<String> = None;
    // What the Network rule last resolved its adapter and ping for (see `sync_network_adapter`).
    let mut network_resolved: Option<NetworkKey> = None;
    let mut data = DataModule::new(data_sample, {
        let renderers = Arc::clone(&renderers);
        Arc::new(move |slot, batch| deliver_data(&renderers, slot, batch))
    })
    .with_release(data_release)
    .with_thumbnails(Thumbnails {
        take: data_take,
        deliver: {
            let renderers = Arc::clone(&renderers);
            Arc::new(move |slot, id, bytes| deliver_blob(&renderers, slot, id, bytes))
        },
    });
    start_governor(&mut fleet, &plan.rules, plan.pause);
    // The governor's timer and the session and power notifications are owned by one place: they exist exactly while the
    // armed rules need them (D-008).
    let mut inputs = GovernorInputs::default();
    let loop_signals = event_loop.signals();
    sync_graphic_adapter(
        &mut graphic_resolved,
        &mut fleet,
        &mut host,
        platform.as_ref(),
        &data_settings,
        &mut portals,
        false,
    );
    sync_network_adapter(
        &mut network_resolved,
        &mut fleet,
        &mut host,
        &data_settings,
        &mut portals,
        false,
        RULE_ADAPTERS,
    );
    inputs.sync(&mut fleet, false, platform.as_ref(), &timers, &loop_signals);
    // The renderers above started with the saved volume; the rules that are on silence them from here on.
    if SoundRules::from_engine(&host.settings().engine).any() {
        follow_sound(
            &mut sound,
            &host.settings().engine,
            platform.as_ref(),
            &timers,
            &notifier,
            &mut fleet,
            &renderers,
        );
    } else {
        module_off("sound");
    }
    if tray_waits_for_the_loop {
        event_loop.proxy().wake();
    }
    let loop_end = event_loop.run(|event| {
        // Before the event is looked at, so that whatever it does finds the tray in place.
        if std::mem::take(&mut tray_waits_for_the_loop) {
            tray = build_tray(
                plan.app_visible,
                &status,
                fleet.rule(),
                &first_menu,
                &mut tray_memo,
                &notifier,
            );
        }
        let flow = (|| match event {
        LoopEvent::Wake => {
            // Set by what can leave the service with nothing to do: the Portal going, a renderer ending, the tray
            // switch (D-13).
            let mut check_exit = false;
            for event in receiver.try_iter() {
                match event {
                    Event::Renderer {
                        slot,
                        message: ToService::Hello { pid, .. },
                        ..
                    } => {
                        tracing::info!(pid, slot, "renderer connected");
                        // A renderer that reconnects asks for its data again once its page has loaded.
                        data.release(slot, None);
                        fleet.catch_up_renderer(slot, &renderers);
                        // A page that takes input starts: a keyboard that is on already is asked about now (D-65 (4)),
                        // and a permission given meanwhile is seen.
                        let takes_input = fleet
                            .job_of_slot(slot)
                            .is_some_and(|job| takes_keys(job.kind, job.engine));
                        let method = host.settings().engine.input_type;
                        keys.page_starts(takes_input, method);
                        if takes_input && has_keyboard(method) {
                            looks.want();
                        }
                    }
                    Event::Renderer {
                        slot,
                        pid,
                        message: ToService::DataWanted(groups),
                    } => {
                        // Only the renderer that holds the slot counts, and not while the service quits.
                        let holds = lock(&renderers)
                            .connections
                            .get(&slot)
                            .is_some_and(|link| link.pid == pid);
                        if holds && !quitting {
                            data.want(slot, pid, &groups);
                            // A theme that listens starts: the permission may have changed since the last one.
                            if groups.contains(&DataGroup::Audio) {
                                look_at_permissions();
                            }
                        } else {
                            tracing::debug!(slot, pid, "ignoring a data request of a renderer that is gone or replaced");
                        }
                    }
                    Event::Renderer {
                        slot,
                        pid,
                        message: ToService::DevToolsOpened(opened),
                    } => {
                        // Only the renderer that was asked counts; a late answer after the timeout is dropped.
                        let holds = lock(&renderers)
                            .connections
                            .get(&slot)
                            .is_some_and(|link| link.pid == pid);
                        if holds && devtools_pending == Some(slot) {
                            devtools_pending = None;
                            timers.kill(DEVTOOLS_TIMER);
                            tracing::info!(slot, opened, "the renderer answered Open DevTools");
                            portals.send(PortalEvent::DevToolsResult { opened });
                        } else {
                            tracing::debug!(slot, pid, "ignoring an answer to Open DevTools that nobody waits for");
                        }
                    }
                    Event::Renderer { slot, pid, message } => {
                        let link_pid = lock(&renderers).connections.get(&slot).map(|link| link.pid);
                        // A report can be handled after the Exited of the same renderer (two threads feed the
                        // channel), or after the slot got another renderer; handle_report decides what still
                        // counts (WR-15, WR-18).
                        let running = supervisor.pids();
                        let holder = SlotState {
                            link_pid,
                            running: &running,
                            assigned: fleet.slot_assigned(slot),
                        };
                        let Some(effect) = handle_report(
                            &status,
                            &holder,
                            slot,
                            pid,
                            &message,
                            fleet.current_of(slot),
                        ) else {
                            tracing::debug!(
                                slot,
                                pid,
                                assigned = holder.assigned,
                                "ignoring a report of a renderer that is gone, was replaced or lost its monitor"
                            );
                            continue;
                        };
                        // The wallpaper has started, or failed to: only now is its own home network address looked
                        // at, so that macOS's question comes from the wallpaper and never ahead of it (D-65 (8)).
                        if has_permissions
                            && !quitting
                            && matches!(message, ToService::Playing | ToService::Failed { .. })
                            && let Some(job) = fleet.job_of_slot(slot)
                            && let Some((look, host, port)) = local_looks.started(slot, pid, &job.source)
                        {
                            let notifier = notifier.clone();
                            platform.look_at_local_network(
                                &host,
                                port,
                                Box::new(move |blocked| {
                                    notifier.send(Event::LocalNetwork { look, blocked });
                                }),
                            );
                        }
                        if effect.first_frame && fleet.playing.insert(slot) && !quitting {
                            // Its first frame is shown: only now can it be the master clock.
                            tracing::debug!(slot, "a renderer shows its first frame");
                            fleet.elect(&Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            });
                        }
                        if let Some(next) = effect.status {
                            status = next;
                            if status.is_failure() {
                                tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
                            } else {
                                tracing::info!(status = %status.text(), "wallpaper status");
                            }
                            if let Some(tray) = &tray {
                                show_tray(tray, &status, fleet.rule());
                            }
                        }
                    }
                    Event::Exited(exited) => {
                        check_exit = true;
                        // Its data is no longer wanted; the hub stops with the last renderer that wanted any.
                        data.release(exited.slot, Some(exited.pid));
                        let old_link_removed = {
                            let mut state = lock(&renderers);
                            let is_old = state
                                .connections
                                .get(&exited.slot)
                                .is_some_and(|link| link.pid == exited.pid);
                            if is_old {
                                state.connections.remove(&exited.slot);
                            }
                            is_old
                        };
                        // A replacement already runs for the slot (it was started in the gap between the old one
                        // ending and this event): this exit says nothing about the new renderer.
                        if exit_is_stale(&supervisor.pids(), exited.slot, exited.pid) {
                            tracing::info!(
                                slot = exited.slot,
                                pid = exited.pid,
                                "a replaced renderer ended, nothing to do"
                            );
                            // The old renderer's connection was still registered, so its replacement could not
                            // connect yet and its first frame cannot have been reported: the entry in `playing` is
                            // the old renderer's and must not count for the replacement (WR-16).
                            if forget_replaced_playing(&mut fleet.playing, exited.slot, old_link_removed) && !quitting {
                                fleet.elect(&Ctx {
                                    supervisor: &supervisor,
                                    renderers: &renderers,
                                });
                            }
                            continue;
                        }
                        // A renderer that ended plays no more and cannot stay the master; its replacement counts
                        // again once it shows its first frame.
                        let was_playing = fleet.playing.remove(&exited.slot);
                        if quitting {
                            fleet.note_exit_while_quitting(exited.slot);
                            continue;
                        }
                        if was_playing {
                            fleet.elect(&Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            });
                        }
                        if fleet.slots.release(exited.slot) {
                            // The monitor was unplugged: this exit is the answer to the Close, nothing to restart.
                            fleet.budgets.remove(&exited.slot);
                            fleet.stopped.remove(&exited.slot);
                            fleet.shell.forget(exited.slot);
                            fleet.rule_closed.forget(exited.slot);
                            tracing::info!(slot = exited.slot, "the renderer of a removed monitor ended");
                            continue;
                        }
                        if fleet.rule_closed.note_exit(exited.slot) {
                            // The service closed this renderer on purpose (fullscreen rule, restart transition or
                            // library move), so its exit is neither a crash nor restarted by the supervisor; whoever
                            // closed it asks for it back (D-06, D-26).
                            fleet.stopped.insert(exited.slot);
                            fleet.shell.forget(exited.slot);
                            tracing::info!(slot = exited.slot, "a renderer the service closed has ended");
                            // A switch by restart (D-26) wants its renderers back as soon as the old ones are gone.
                            fleet.respawn_closed(&Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            });
                            continue;
                        }
                        let budget = fleet.budgets.entry(exited.slot).or_default();
                        let class = classify_exit(exited.code);
                        let decision = decide_exit(budget, &mut fleet.shell, class, exited.slot, Instant::now());
                        tracing::info!(slot = exited.slot, ?class, ?decision, "a renderer ended");
                        match decision {
                            Decision::Leave | Decision::GiveUp(_) => {
                                fleet.stopped.insert(exited.slot);
                            }
                            Decision::Restart(after) => {
                                fleet.stopped.remove(&exited.slot);
                                tracing::warn!(slot = exited.slot, ?class, ?after, "restarting the renderer");
                                // The respawn reads the copy as it is when it starts, not as it was (WR-01).
                                fleet.refresh_working_copies();
                                supervisor.restart_after(exited.slot, after, i32::from(START_FAILED));
                            }
                        }
                        let monitor = fleet
                            .slots
                            .monitor_of(exited.slot)
                            .map_or_else(|| format!("slot {}", exited.slot), str::to_owned);
                        let monitor_for_notice = monitor.clone();
                        let next = status_after_exit(
                            &status,
                            decision,
                            class,
                            fleet.current_of(exited.slot),
                            monitor,
                        );
                        if let (Some(next), Decision::GiveUp(_)) = (&next, decision) {
                            tracing::warn!(status = %next.text(), "no wallpaper, the service waits in the tray");
                        }
                        // A renderer that crashed three times in a minute gives its monitor a notice that waits for the user (D-31);
                        // one that lost its surface too often, and a renderer inside its budget, stay silent.
                        if matches!(decision, Decision::GiveUp(Exhausted::Crashes)) {
                            notices.add_renderer(exited.slot, &monitor_for_notice);
                        }
                        if let Some(next) = next {
                            status = next;
                            if let Some(tray) = &tray {
                                show_tray(tray, &status, fleet.rule());
                            }
                        }
                    }
                    // The Quit path leaves once nothing else holds it; Close Applications also waits for the Portal. Both
                    // wait for a library move (the exit check at the end of this pass).
                    Event::ShutdownDone => {
                        // The shutdown worker no longer waits for the Windows picture, so the exit does not either.
                        os_picture_exit = None;
                        match &mut closing {
                            Some(closing) => closing.renderers_ended(),
                            None => quit_done = true,
                        }
                    }
                    Event::PortalConnected {
                        link,
                        version,
                        turned_away,
                    } => {
                        let pid = link.pid();
                        let runtime = current_runtime(&host, &fleet, &supervisor, tray.is_some());
                        let admission = portals.admit(link, version, quitting, || PortalEvent::Welcome {
                            settings: host.view(),
                            runtime: runtime.clone(),
                        });
                        // The reader thread of this connection waits for this; it never matters to anything else.
                        let _ = turned_away.send(matches!(admission, PortalAdmission::AlreadyOpen { .. }));
                        match admission {
                            PortalAdmission::Register => {
                                // The Welcome carries this state, so it is what the Portal knows.
                                last_runtime = Some(runtime);
                                // The engine report follows the Welcome (announced at the end of this pass), and so do the notices.
                                last_engines = None;
                                last_notices = NoticesView::default();
                                last_permissions = None;
                                local_looks.greet(&mut portals);
                                looks.want();
                                last_cycling = None;
                                portal_spawned = None;
                                tracing::info!(pid, "portal registered");
                                // The update events first: a window opened during a check shows where it is, and the Update window
                                // this service started for its check is told so and asks for none (261216-mot).
                                for event in last_update.after_welcome(update_window_pid == Some(pid)) {
                                    portals.send(event);
                                }
                                // Then what a tray click asked of the Portal that was started for it.
                                portals.deliver_held(Instant::now());
                            }
                            PortalAdmission::AlreadyOpen { existing_pid } => {
                                tracing::info!(pid, existing_pid, "a second portal was told the first one is open");
                            }
                            PortalAdmission::Close => {
                                tracing::info!(pid, "a portal connected while the service stops, it was told to close");
                            }
                            PortalAdmission::Refuse(reason) => tracing::warn!(pid, %reason, "refusing a portal"),
                        }
                    }
                    Event::Portal { connection, request } => {
                        if !portals.is_registered(connection) {
                            tracing::debug!("ignoring a request of a portal that is not registered");
                        } else if quitting && !acts_while_quitting(&request) {
                            // WR-02: nothing starts or changes once the renderers were told to close.
                            tracing::debug!("a portal request was ignored, the service is closing");
                            if let Some(answer) = quitting_answer(&request) {
                                portals.send(answer);
                            }
                        } else if let Some(request) = os_slideshow_gate(
                            request,
                            connection,
                            &mut os_picture,
                            (&fleet, &notifier),
                        ) {
                            match request {
                                PortalRequest::Change(change) => {
                                    // One request at a time on this thread: the last change wins, and the Portal
                                    // only shows what comes back as Changed.
                                    // Add to Cycle takes only a theme folder of the library (T-05-135).
                                    let in_library = data_root.as_deref().map_or(Ok(()), |root| {
                                        check_in_library(&host.settings().library_location(root), &change)
                                    });
                                    let stay_awake_before = host.settings().engine.stay_awake;
                                    match in_library.and_then(|()| host.apply(change.clone())) {
                                        Ok(stored) => {
                                            tracing::info!(setting = %describe(&stored), "setting changed");
                                            // Stay Awake turned off or on asks the helper for the power override or its removal,
                                            // through the OS's own prompt, on the worker's thread. Only this accepted change asks:
                                            // a start, Reset Settings, Restore Settings and the migration never do (legacy).
                                            // The override is Windows' own, so an OS without the elevated helper asks for
                                            // none: the accepted change is all there is (D-002).
                                            if matches!(stored, SettingChange::StayAwake(_))
                                                && platform.capabilities().priority_startup
                                                && let Some(verb) = power_override::wanted_verb(
                                                    stay_awake_before,
                                                    host.settings().engine.stay_awake,
                                                )
                                            {
                                                power_override.request(verb);
                                            }
                                            // A download that runs reads its limit again within a second (the settings have no
                                            // change for the limit yet, so this keeps the value of the settings in step).
                                            updates.set_limit(update::limit_bytes(
                                                host.settings().update.limit_value,
                                                &host.settings().update.limit_type,
                                            ));
                                            // Notification Area Icon: the tray appears or goes at once. Changes are
                                            // handled one at a time here, so quick toggles end in the last value.
                                            if let SettingChange::AppVisible(visible) = &stored {
                                                check_exit = true;
                                                match tray_action(tray.is_some(), *visible) {
                                                    ModuleAction::Create => {
                                                        let menu = tray_state(
                                                            &host,
                                                            &fleet,
                                                            &supervisor,
                                                            portals.main_window_open(),
                                                            &mut tray_memo,
                                                            data_root.as_deref(),
                                                        );
                                                        tray = build_tray(
                                                            true,
                                                            &status,
                                                            fleet.rule(),
                                                            &menu,
                                                            &mut tray_memo,
                                                            &notifier,
                                                        );
                                                    }
                                                    ModuleAction::Drop => {
                                                        tray = None;
                                                        module_off("tray");
                                                    }
                                                    ModuleAction::Keep => {}
                                                }
                                            }
                                            // The exit item says Close Applications or Exit, live: the menu is rebuilt from the
                                            // state at the end of this pass.
                                            // The language: every text of the service follows in the same loop turn. The menu is
                                            // relabelled at the end of this pass; the tooltip is set here.
                                            if matches!(stored, SettingChange::Culture(_)) {
                                                let os = platform.os_ui_language();
                                                if i18n::language_changed(host.settings(), os.as_deref()) {
                                                    let (language, source) = i18n::effective(host.settings(), os.as_deref());
                                                    i18n::apply(language, source);
                                                }
                                                if let Some(tray) = &tray {
                                                    show_tray(tray, &status, fleet.rule());
                                                    show_direction(tray);
                                                }
                                            }
                                            // The wallpaper of that type restarts on the new engine, and the report
                                            // (fallbacks) is sent again at the end of this pass.
                                            if let Some(kind) = engine_change_kind(&stored) {
                                                restart_for_engine(
                                                    kind,
                                                    &host,
                                                    &mut fleet,
                                                    data_root.as_deref(),
                                                    &renderers,
                                                );
                                                last_engines = None;
                                            }
                                            // Loop Mode, Shuffle Mode, Stretch Mode and the Pause Rule reach the playing wallpapers at once; the other
                                            // Wallpaper settings are read when the next wallpaper starts.
                                            if let Some(message) = live_message(&stored) {
                                                let told = fleet.apply_live(&message, &renderers);
                                                tracing::info!(renderers = told.len(), "a live setting was sent to the renderers");
                                            }
                                            // The performance rules follow the change at once: the governor is reconfigured,
                                            // started or released (PERF-01, D-24).
                                            if matches!(
                                                stored,
                                                SettingChange::PerformanceCounter(_)
                                                    | SettingChange::PerformanceAction { .. }
                                            ) {
                                                let backgroundog = &host.settings().backgroundog;
                                                // What the governor needs (its timer, the notifications) follows after this event.
                                                let _ = fleet.performance_changed(
                                                    RuleSet::from_settings(backgroundog),
                                                    backgroundog.pause,
                                                    platform.as_ref(),
                                                    &Ctx {
                                                        supervisor: &supervisor,
                                                        renderers: &renderers,
                                                    },
                                                );
                                                sync_tray_rule(tray.as_ref(), &status, fleet.rule(), &mut tray_rule);
                                            }
                                            // The Engine Volume reaches every wallpaper at once (PLAY-02); the two sound rules
                                            // start, stop or retune their module (PLAY-03, PLAY-04).
                                            match &stored {
                                                SettingChange::WallpaperVolume(volume) => {
                                                    let silence = fleet.silence;
                                                    let told = fleet.set_sound(Some(*volume), silence, &renderers);
                                                    tracing::info!(
                                                        volume = *volume,
                                                        renderers = told.len(),
                                                        "the wallpaper volume was sent to the renderers"
                                                    );
                                                }
                                                SettingChange::VolumeDesktop(_)
                                                | SettingChange::VolumeSilent(_)
                                                | SettingChange::VolumeSilentSensitivity(_) => {
                                                    follow_sound(
                                                        &mut sound,
                                                        &host.settings().engine,
                                                        platform.as_ref(),
                                                        &timers,
                                                        &notifier,
                                                        &mut fleet,
                                                        &renderers,
                                                    );
                                                }
                                                _ => {}
                                            }
                                            // The Screen Layout moves every surface onto its new area, no restart (DESK-04).
                                            if let SettingChange::ScreenType(screen) = &stored {
                                                fleet.change_screen(
                                                    *screen,
                                                    platform.monitors(),
                                                    quitting,
                                                    &Ctx {
                                                        supervisor: &supervisor,
                                                        renderers: &renderers,
                                                    },
                                                );
                                            }
                                            // The target monitor only decides where the next Use goes: no renderer changes.
                                            if let SettingChange::ScreenDevice(device) = &stored {
                                                fleet.placement.screen_device.clone_from(device);
                                            }
                                            // The display mode is saved and applied at once (DESK-02, D-02).
                                            if let SettingChange::DisplayScreenType(mode) = &stored {
                                                fleet.placement.mode = *mode;
                                                fleet.replan(
                                                    platform.as_ref(),
                                                    quitting,
                                                    &Ctx {
                                                        supervisor: &supervisor,
                                                        renderers: &renderers,
                                                    },
                                                );
                                            }
                                            portals.send(PortalEvent::Changed(stored));
                                        }
                                        Err(reason) => {
                                            tracing::warn!(setting = %describe(&change), %reason, "setting change refused");
                                            portals.send(PortalEvent::Rejected { change, reason });
                                        }
                                    }
                                }
                                PortalRequest::Use { folder } => {
                                    let done = handle_use(
                                        &folder,
                                        &mut host,
                                        &mut fleet,
                                        data_root.as_deref(),
                                        platform.as_ref(),
                                        &Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        },
                                    );
                                    if let Some(next) = done.status {
                                        status = next;
                                        if status.is_failure() {
                                            tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
                                        } else {
                                            tracing::info!(status = %status.text(), "wallpaper status");
                                        }
                                        if let Some(tray) = &tray {
                                            show_tray(tray, &status, fleet.rule());
                                        }
                                    }
                                    // The Use looked at the theme's files itself: the tray asks about them again.
                                    tray_memo.invalidate();
                                    portals.send(PortalEvent::UseResult {
                                        folder,
                                        outcome: done.outcome,
                                    });
                                }
                                PortalRequest::RemoveWallpaper { monitor_id } => {
                                    let next = handle_remove(
                                        monitor_id.as_deref(),
                                        &mut host,
                                        &mut fleet,
                                        &Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        },
                                    );
                                    if let Some(next) = next {
                                        status = next;
                                        tracing::info!(status = %status.text(), "wallpaper status");
                                        if let Some(tray) = &tray {
                                            show_tray(tray, &status, fleet.rule());
                                        }
                                    }
                                    tray_memo.invalidate();
                                }
                                PortalRequest::DetectEngines => {
                                    // Look again: an engine installed or repaired meanwhile is used from the next start of
                                    // a wallpaper (D-11); the answer is sent at the end of this pass.
                                    fleet.engines = engines::detect(&engines::exe_dir(), platform.as_ref());
                                    last_engines = None;
                                }
                                PortalRequest::InstallPrerequisite { prerequisite } => {
                                    // The user confirmed in the install dialog (D-15). One install runs at a time: a
                                    // second request is told where the running one is.
                                    if install.is_some() {
                                        if let Some(stage) = install_stage {
                                            portals.send(PortalEvent::InstallProgress(stage.view()));
                                        }
                                    } else if let Some(root) = sucrose_core::paths::cache_dir() {
                                        let prerequisite = Prerequisite::from_view(prerequisite);
                                        let reporter = notifier.clone();
                                        match InstallWorker::start(prerequisite, Arc::new(SystemSteps::new(&host.settings().general.user_agent)), root, move |stage| {
                                            reporter.send(Event::Install(stage));
                                        }) {
                                            Ok(worker) => {
                                                tracing::info!(?prerequisite, "install started");
                                                install = Some(worker);
                                                install_stage = None;
                                            }
                                            Err(error) => {
                                                tracing::warn!(%error, "cannot start the install thread");
                                                portals.send(PortalEvent::InstallProgress(
                                                    InstallStage::Failed(crate::install::InstallFailure::Installer).view(),
                                                ));
                                            }
                                        }
                                    } else {
                                        tracing::warn!("no data folder, so no installer can be downloaded");
                                        portals.send(PortalEvent::InstallProgress(
                                            InstallStage::Failed(crate::install::InstallFailure::Download).view(),
                                        ));
                                    }
                                }
                                PortalRequest::CancelInstall => {
                                    if let Some(worker) = &install {
                                        worker.cancel();
                                    }
                                }
                                // The store is read by the service only; the Portal reads the cache files the answers name.
                                PortalRequest::StoreRefresh => {
                                    store.refresh(StoreParams::from_settings(host.settings()));
                                }
                                PortalRequest::StoreCards { cards } => {
                                    store.cards(
                                        take_cards(cards),
                                        StoreParams::from_settings(host.settings()),
                                    );
                                }
                                PortalRequest::StorePreview { card } => {
                                    if let Some(card) = take_preview(card) {
                                        store.preview(
                                            card,
                                            StoreParams::from_settings(host.settings()),
                                        );
                                    }
                                }
                                PortalRequest::StoreInstall { card } => {
                                    // The library folder is read from the settings now, so a move of the library that
                                    // happens later does not change where this install goes.
                                    // During a library move nothing is installed: the theme would land in the old library (WR-04).
                                    let moving = fleet.library_move.is_some();
                                    let library = store_install_library(moving, data_root.as_deref(), host.settings());
                                    match (take_preview(card.clone()), library) {
                                        (Some(card), Some(library)) => store.install(
                                            card,
                                            library,
                                            StoreParams::from_settings(host.settings()),
                                        ),
                                        (_, library) => {
                                            tracing::info!(
                                                reason = if moving {
                                                    "the library is being moved"
                                                } else if library.is_none() {
                                                    "no library"
                                                } else {
                                                    "name too long"
                                                },
                                                "store install failed"
                                            );
                                            portals.send(PortalEvent::StoreInstall {
                                                card,
                                                stage: StoreInstallView::Failed(StoreInstallFailure::Library),
                                            });
                                        }
                                    }
                                }
                                // A settled search of the Portal: the Search post goes out only while Share Usage Statistics is
                                // on, read now so what the person chose at the time of the search counts (SVC-06, D-32). The
                                // text is passed on and never logged here.
                                PortalRequest::Searched { page, query } => {
                                    store.search(
                                        page,
                                        &query,
                                        StoreParams::from_settings(host.settings()),
                                    );
                                }
                                // The person's click on Send Report (STOR-05, D-020): the worker checks, then posts, and tells the dialog each
                                // step. It is not Share Usage Statistics: the person asked for this one. The email and the notes are
                                // passed on and never logged here (only `request.kind()` is).
                                PortalRequest::ReportTheme {
                                    card,
                                    reason,
                                    email,
                                    notes,
                                } => match take_preview(card) {
                                    Some(card) => store.report(
                                        card,
                                        reason,
                                        email,
                                        notes,
                                        StoreParams::from_settings(host.settings()),
                                    ),
                                    None => {
                                        tracing::info!(reason = "name too long", "report refused");
                                        portals.send(PortalEvent::Report(ReportStateView::Failed { status: None }));
                                    }
                                },
                                PortalRequest::SnoozeFallback { engine } => {
                                    // "Don't remind me for a day" (D-16): the quiet time goes into the Warehouse field of
                                    // that engine, by this thread, the only writer. Any other engine changes nothing on disk
                                    // (T-04-34); the report is sent again at the end of this pass with notify false.
                                    let engine = EngineId::from_legacy(engine);
                                    if engines::can_snooze(engine) {
                                        let now = engines::unix_now();
                                        match host.update(|settings| {
                                            engines::snooze(&mut settings.warehouse, engine, now);
                                        }) {
                                            Ok(()) => {
                                                tracing::info!(engine = engines::label(engine), "fallback toast snoozed for a day");
                                            }
                                            Err(reason) => tracing::warn!(%reason, "the snooze could not be saved"),
                                        }
                                    }
                                    last_engines = None;
                                }
                                PortalRequest::DeleteTheme { folder } => {
                                    let refusal = if !theme_ops::is_library_folder(&folder) {
                                        Some((DeleteOutcome::Missing, "not a library folder"))
                                    } else if fleet.library_move.is_some() {
                                        Some((DeleteOutcome::Failed, "the library is being moved"))
                                    } else if theme_is_playing(&fleet, &supervisor.slots(), &folder) {
                                        Some((DeleteOutcome::Playing, "playing"))
                                    } else if data_root.is_none() {
                                        Some((DeleteOutcome::Failed, "no library"))
                                    } else {
                                        None
                                    };
                                    match (refusal, data_root.as_deref()) {
                                        (Some((outcome, reason)), _) => {
                                            tracing::info!(%folder, reason, "theme delete refused");
                                            portals.send(PortalEvent::ThemeDeleted { folder, outcome });
                                        }
                                        (None, Some(root)) => {
                                            // An editor that has the theme's properties open must not write them back
                                            // after the delete.
                                            if let Some(result) = props.close(&folder) {
                                                log_property_writes(vec![(folder.clone(), result)]);
                                            }
                                            themes.delete(
                                                folder,
                                                ThemeDirs {
                                                    library: host.settings().library_location(root),
                                                    properties_cache: properties_cache_dir(),
                                                    properties: properties_dir(),
                                                },
                                            );
                                        }
                                        (None, None) => {}
                                    }
                                }
                                PortalRequest::ImportThemes { mut paths } => {
                                    if paths.len() > MAX_IMPORT_FILES {
                                        tracing::warn!(
                                            asked = paths.len(),
                                            kept = MAX_IMPORT_FILES,
                                            "an import asked for more files than one run takes; the rest are cut"
                                        );
                                        paths.truncate(MAX_IMPORT_FILES);
                                    }
                                    match data_root.as_deref() {
                                        Some(root) if fleet.library_move.is_none() => {
                                            themes.import(paths, host.settings().library_location(root));
                                        }
                                        _ => {
                                            tracing::info!("an import is refused: the library is being moved or has no place");
                                            for event in theme_ops::import_unavailable(&paths) {
                                                portals.send(event);
                                            }
                                        }
                                    }
                                }
                                PortalRequest::CreateTheme(view) => match data_root.as_deref() {
                                    Some(root) if fleet.library_move.is_none() => {
                                        themes.create(view, host.settings().library_location(root));
                                    }
                                    _ => {
                                        tracing::info!("a create is refused: the library is being moved or has no place");
                                        portals.send(PortalEvent::CreateProgress(CreateStageView::Failed(
                                            CreateFailure::Library,
                                        )));
                                    }
                                },
                                PortalRequest::SaveTheme { folder, edit } => {
                                    // Only the kind of the request is logged: the texts are the person's own words.
                                    let refusal = if !theme_ops::is_library_folder(&folder) {
                                        Some((SaveOutcome::Missing, "not a library folder"))
                                    } else if fleet.library_move.is_some() {
                                        Some((SaveOutcome::Failed, "the library is being moved"))
                                    } else if data_root.is_none() {
                                        Some((SaveOutcome::Failed, "no library"))
                                    } else {
                                        None
                                    };
                                    match (refusal, data_root.as_deref()) {
                                        (Some((outcome, reason)), _) => {
                                            tracing::info!(%folder, reason, "theme save refused");
                                            portals.send(PortalEvent::ThemeSaved { folder, outcome });
                                        }
                                        // A theme that plays is saved too: only SucroseInfo.json changes, nothing restarts.
                                        (None, Some(root)) => {
                                            themes.save(folder, edit, host.settings().library_location(root));
                                        }
                                        (None, None) => {}
                                    }
                                }
                                PortalRequest::ExportTheme { folder, destination } => {
                                    // The destination is the person's own path: only the kind of the request and the folder are logged.
                                    let refusal = if !theme_ops::is_library_folder(&folder) {
                                        Some("not a library folder")
                                    } else if destination.len() > MAX_PATH_TEXT || !Path::new(&destination).is_absolute() {
                                        Some("the destination is not an absolute path")
                                    } else if data_root.is_none() {
                                        Some("no library")
                                    } else {
                                        None
                                    };
                                    match (refusal, data_root.as_deref()) {
                                        (Some(reason), _) => {
                                            tracing::info!(%folder, reason, "theme export refused");
                                            portals.send(PortalEvent::ExportResult {
                                                folder,
                                                outcome: ExportOutcome::Failed,
                                            });
                                        }
                                        // Reading the library while it moves is no harm to the export: the folder is checked on the disk.
                                        (None, Some(root)) => {
                                            themes.export(folder, destination, host.settings().library_location(root));
                                        }
                                        (None, None) => {}
                                    }
                                }
                                PortalRequest::PublishTheme { folder, category } => {
                                    // The category is a store key and the folder a theme of the person: only the kind of the request and the
                                    // folder (a random key) are logged; the worker checks the category and the theme's marks.
                                    let refusal = if !theme_ops::is_library_folder(&folder) {
                                        Some("not a library folder")
                                    } else if data_root.is_none() {
                                        Some("no library")
                                    } else {
                                        None
                                    };
                                    match (refusal, data_root.as_deref()) {
                                        (Some(reason), _) => {
                                            tracing::info!(%folder, reason, "theme publish refused");
                                            portals.send(PortalEvent::Publish(PublishStageView::Failed { status: None }));
                                        }
                                        (None, Some(root)) => {
                                            themes.publish(
                                                folder,
                                                category,
                                                host.settings().library_location(root),
                                                host.settings().general.user_agent.clone(),
                                                host.settings().general.installation_id.clone(),
                                            );
                                        }
                                        (None, None) => {}
                                    }
                                }
                                PortalRequest::CancelPublish => {
                                    // Stop Upload: the theme worker stops the publish that runs or waits; one that ended is left as it is.
                                    themes.cancel_publish();
                                }
                                // Make New ID (D-43): the service stores a new random ID and every Portal sees the new view. The ID
                                // is never logged; the next request of the store or theme worker reads it from the settings.
                                PortalRequest::NewInstallationId => match privacy::replace_installation_id(&mut host) {
                                    Ok(_) => {
                                        tracing::info!("installation id replaced");
                                        portals.send(PortalEvent::Settings(host.view()));
                                    }
                                    Err(reason) => tracing::warn!(reason, "the installation ID was not replaced"),
                                },
                                // The log bundle (SVC-07): the destination is the person's own choice and is never logged.
                                PortalRequest::CreateLogBundle { path } => {
                                    let job = system_ops::bundle_job(&path);
                                    if let Some(answer) = system.submit(job, SystemActionView::LogBundle) {
                                        portals.send(answer);
                                    }
                                }
                                // Back Up Settings (SVC-08, D-28): the destination is the person's own choice and is never logged.
                                PortalRequest::BackUpSettings { path } => {
                                    let job = system_ops::backup_job(&path);
                                    if let Some(answer) = system.submit(job, SystemActionView::Backup) {
                                        portals.send(answer);
                                    }
                                }
                                // Restore (SVC-08, D-28): the worker only reads and checks the backup; the settings are applied on this
                                // loop when it reports. Busy during a library move or while another system job runs.
                                PortalRequest::RestoreSettings(source) => {
                                    if fleet.library_move.is_some() || system.busy() {
                                        portals.send(system_ops::busy(SystemActionView::Restore));
                                    } else {
                                        let job = system_ops::restore_job(&source);
                                        if let Some(answer) = system.submit(job, SystemActionView::Restore) {
                                            portals.send(answer);
                                        }
                                    }
                                }
                                // Reset (SVC-08, D-29): nothing is read, so the loop asks itself to apply it where a restore is applied,
                                // and the system worker is busy until it has.
                                PortalRequest::ResetSettings => {
                                    if fleet.library_move.is_some() || system.busy() {
                                        portals.send(system_ops::busy(SystemActionView::Reset));
                                    } else {
                                        notifier.send(reset_event(&system));
                                    }
                                }
                                // Dismiss Notice (SVC-05, D-31): the notice and its tooltip line go; the end of this pass tells the Portal.
                                PortalRequest::DismissNotice(kind) => {
                                    notices.dismiss(kind);
                                }
                                // The Portal's window became active: the person may have been in the system settings (06-61). The
                                // next reading of a listening page looks; without one no cause can hold.
                                PortalRequest::ReadPermissions => {
                                    look_at_permissions();
                                    looks.want();
                                }
                                // The button for Accessibility, the one thing that ever asks for it (D-13).
                                PortalRequest::AskAccessibility => looks.want_with_question(),
                                // Start Wallpaper Again (SVC-05, D-31): every monitor of the renderer notice gets its renderer back with a
                                // fresh budget, and the notice is gone.
                                PortalRequest::StartWallpaperAgain => {
                                    let slots = notices.take_renderer_slots();
                                    let started = fleet.restart_stopped(&slots, &supervisor);
                                    tracing::info!(monitors = slots.len(), started, "Start Wallpaper Again");
                                }
                                // Clear Logs (SVC-07): the files of the processes that run now stay.
                                PortalRequest::ClearLogs => {
                                    let job = system_ops::clear_job(
                                        SystemTime::now(),
                                        portals.registered_pid().is_some(),
                                        &supervisor.slots(),
                                    );
                                    if let Some(answer) = system.submit(job, SystemActionView::ClearLogs) {
                                        portals.send(answer);
                                    }
                                }
                                // Clear Cache (SVC-08, D-30): the wallpapers stop, the system worker empties the cache folder, the
                                // wallpapers start again. Busy while the store worker, the theme worker, another system job or a
                                // library move holds work (the legacy Clear Cache killed every process instead).
                                PortalRequest::ClearCache => {
                                    let action = SystemActionView::ClearCache;
                                    let busy_now = clear_busy(&fleet, library_job, &store, &themes, &system, &last_update, install.is_some());
                                    if let Some(answer) = clean::gate(action, busy_now) {
                                        portals.send(answer);
                                    } else if let Some(job) = system_ops::clear_cache_job() {
                                        MoveEnv {
                                    host: &mut host,
                                    fleet: &mut fleet,
                                    data_root: data_root.as_deref(),
                                    ctx: &Ctx {
                                        supervisor: &supervisor,
                                        renderers: &renderers,
                                    },
                                    notifier: &notifier,
                                    timers: &timers,
                                    portals: &mut portals,
                                    system: &system,
                                    quitting,
                                }
                                        .begin_clear(ClearStart {
                                            action,
                                            job,
                                            unselect: false,
                                        });
                                    } else {
                                        portals.send(system_ops::refused(action));
                                    }
                                }
                                // Clear Store Cache: only the store cache folder, no wallpaper stops; installed themes stay.
                                PortalRequest::ClearStore => {
                                    let action = SystemActionView::ClearStore;
                                    let busy_now = clear_busy(&fleet, library_job, &store, &themes, &system, &last_update, install.is_some());
                                    if let Some(answer) = clean::gate(action, busy_now) {
                                        portals.send(answer);
                                    } else if let Some(answer) = system.submit(system_ops::clear_store_job(), action) {
                                        portals.send(answer);
                                    }
                                }
                                // Clear Library (D-30): the wallpapers stop and the selection is emptied, every theme folder goes to the
                                // recycle bin with its property copies. The Portal asked the person first.
                                PortalRequest::ClearLibrary => {
                                    let action = SystemActionView::ClearLibrary;
                                    let library = data_root
                                        .as_deref()
                                        .map(|root| host.settings().library_location(root))
                                        .filter(|library| {
                                            clean::library_is_safe(library, sucrose_core::paths::data_dir().as_deref())
                                        });
                                    let busy_now = clear_busy(&fleet, library_job, &store, &themes, &system, &last_update, install.is_some());
                                    if let Some(answer) = clean::gate(action, busy_now) {
                                        portals.send(answer);
                                    } else if let Some(library) = library {
                                        // An editor that has a theme's properties open must not write them back after the clear.
                                        log_property_writes(props.close_all());
                                        MoveEnv {
                                    host: &mut host,
                                    fleet: &mut fleet,
                                    data_root: data_root.as_deref(),
                                    ctx: &Ctx {
                                        supervisor: &supervisor,
                                        renderers: &renderers,
                                    },
                                    notifier: &notifier,
                                    timers: &timers,
                                    portals: &mut portals,
                                    system: &system,
                                    quitting,
                                }
                                        .begin_clear(ClearStart {
                                            action,
                                            job: system_ops::clear_library_job(library),
                                            unselect: true,
                                        });
                                    } else {
                                        tracing::info!("library clear refused, there is no library folder a clear may work on");
                                        portals.send(system_ops::refused(action));
                                    }
                                }
                                // The sizes of the System page: a sizes job that is queued or running answers this request too, and a
                                // request that cannot be queued is not answered (the Portal asks again in 3 s).
                                PortalRequest::GetSystemSizes => {
                                    let library = data_root
                                        .as_deref()
                                        .map(|root| host.settings().library_location(root));
                                    system.queue(system_ops::sizes_job(
                                        SystemTime::now(),
                                        portals.registered_pid().is_some(),
                                        &supervisor.slots(),
                                        library,
                                    ));
                                }
                                // Check for Updates (SVC-03): one check at a time on a thread of its own; the Update post, the time and the
                                // states come back to this loop as Event::Update.
                                PortalRequest::CheckForUpdates => {
                                    // The Portal shows the dialog itself: no second window for this check.
                                    update_window.asked();
                                    if !start_update(&mut updates, CheckKind::Manual, &host, &notifier)
                                        && let Some(event) = last_update.shown()
                                    {
                                        // A check runs already: it is the person's now, so the Portal shows its state with its errors.
                                        portals.send(event);
                                    }
                                }
                                // Stop Update (SVC-03): the download of the check that runs ends and the check says Stopped.
                                PortalRequest::StopUpdate => updates.stop(),
                                // The lock screen's state, read from the install folder without elevation.
                                PortalRequest::GetLockScreen => {
                                    portals.send(PortalEvent::LockScreen(lock_screen.view()));
                                }
                                // Apply to Lock Screen: one Apply at a time on a thread of its own; the events come back as Event::LockScreen.
                                PortalRequest::ApplyLockScreen(choice) => {
                                    if let Some(library) = data_root
                                        .as_deref()
                                        .map(|root| host.settings().library_location(root))
                                    {
                                        lock_screen.apply(choice, library, lock_screen::sync_theme(host.settings()));
                                    } else {
                                        portals.send(PortalEvent::LockScreenApplied(
                                            sucrose_ipc::portal::LockApplyOutcome::MediumMissing,
                                        ));
                                    }
                                }
                                PortalRequest::CancelCreate => {
                                    // Stop Creating: the theme worker stops the create that runs or waits; one that finished is left as it is.
                                    themes.cancel_create();
                                }
                                PortalRequest::MaintainLibrary => {
                                    match maintenance_decision(library_job, fleet.library_move.is_some()) {
                                        MaintenanceDecision::Wait => {
                                            // The one registered Portal gets the report of the run that is going.
                                            tracing::debug!("library maintenance is running, the answer comes when it ends");
                                        }
                                        MaintenanceDecision::AnswerNothing => {
                                            tracing::debug!("library maintenance skipped: the library is being moved");
                                            portals.send(PortalEvent::LibraryMaintained(NOTHING_MAINTAINED));
                                        }
                                        MaintenanceDecision::Start => {
                                            if let Some(root) = data_root.as_deref() {
                                                let input = MaintainInput::from_settings(host.settings(), root);
                                                if start_library_ops(input, &notifier) {
                                                    library_job = true;
                                                } else {
                                                    portals.send(PortalEvent::LibraryMaintained(NOTHING_MAINTAINED));
                                                }
                                            } else {
                                                portals.send(PortalEvent::LibraryMaintained(NOTHING_MAINTAINED));
                                            }
                                        }
                                    }
                                }
                                PortalRequest::MoveLibrary { destination } => {
                                    let mut env = MoveEnv {
                                        host: &mut host,
                                        fleet: &mut fleet,
                                        data_root: data_root.as_deref(),
                                        ctx: &Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        },
                                        notifier: &notifier,
                                        timers: &timers,
                                        portals: &mut portals,
                                        system: &system,
                                        quitting,
                                    };
                                    // A store install or a theme job that runs writes into the library the move is about to copy: the move
                                    // waits like it does for a maintenance run (WR-04).
                                    env.begin(&destination, library_job || store.busy() || themes.busy());
                                }
                                PortalRequest::SetStartup(mode) => {
                                    // The answer comes with `Event::StartupChange`; a request that starts no worker
                                    // (another one runs, or no thread) changes nothing and is answered here.
                                    let now = startup.request(mode, &host, |work| {
                                        if login_check.ordered() {
                                            timers.kill(LOGIN_TIMER);
                                        }
                                        start_startup_change(work, &startup_exe, &notifier)
                                    });
                                    if let Some(info) = now {
                                        portals.send(PortalEvent::Startup(info));
                                    }
                                }
                                PortalRequest::RefreshStartup => {
                                    // The answer comes with `Event::StartupLegacy`, or with the answer of the request
                                    // that runs; without a thread the last read is used.
                                    let now = startup.refresh(&host, |stored, stamp| {
                                        start_legacy_check(stored, stamp, &startup_exe, false, &notifier)
                                    });
                                    if let Some(info) = now {
                                        portals.send(PortalEvent::Startup(info));
                                    }
                                }
                                PortalRequest::GetAdapters => {
                                    for event in adapters_events(&mut host, platform.as_ref(), &network_adapters) {
                                        portals.send(event);
                                    }
                                }
                                // The state of the desktop icons is the OS's, never stored (DESK-08): the answer carries
                                // the state read just now, after the change when there was one.
                                PortalRequest::GetDesktopIcons => {
                                    portals.send(desktop_icons_answer(platform.as_ref(), None));
                                }
                                PortalRequest::SetDesktopIcons(visible) => match &icons {
                                    // Restarting the file manager takes seconds: the keeper's thread does it and the
                                    // answer comes with `Event::DesktopIcons`.
                                    Some(keeper) => {
                                        let notifier = notifier.clone();
                                        keeper.set(visible, move |answer| {
                                            notifier.send(Event::DesktopIcons(answer));
                                        });
                                    }
                                    None => portals.send(desktop_icons_answer(platform.as_ref(), Some(visible))),
                                },
                                PortalRequest::GetArguments { engine } => {
                                    // The rules and the storage format of the switches are this service's (D-17): the
                                    // Portal gets the lists ready to show.
                                    let mac = platform.name() == "macos";
                                    let build = sucrose_platform::os_build();
                                    portals.send(arguments_answer(engine, host.settings(), build, mac));
                                }
                                PortalRequest::OpenDevTools { monitor } => {
                                    // Only this button opens DevTools (D-13): the renderer of that monitor, and only when
                                    // it plays a web wallpaper on a web engine (T-04-39).
                                    let running = supervisor.slots();
                                    let job = fleet.job_of_monitor(&monitor).map(|job| (job.kind, job.engine));
                                    let target = devtools_slot(job, &fleet.slots, &running, &monitor);
                                    match target {
                                        // A second click while the renderer is still answering waits for the same answer.
                                        Some(slot) if devtools_pending == Some(slot) => {
                                            tracing::debug!(slot, "Open DevTools is already on its way to this renderer");
                                        }
                                        Some(slot) if devtools_pending.is_none() && send_to(&renderers, slot, &ToRenderer::OpenDevTools) => {
                                            devtools_pending = Some(slot);
                                            timers.set(DEVTOOLS_TIMER, DEVTOOLS_WAIT_MS);
                                            tracing::info!(slot, "Open DevTools was sent to the renderer");
                                        }
                                        _ => {
                                            tracing::info!(%monitor, "Open DevTools has no web wallpaper to open");
                                            portals.send(PortalEvent::DevToolsResult { opened: false });
                                        }
                                    }
                                }
                                request @ (PortalRequest::OpenProperties { .. }
                                | PortalRequest::ChangeProperty { .. }
                                | PortalRequest::CloseProperties { .. }
                                | PortalRequest::RestoreProperties { .. }
                                | PortalRequest::DeletePropertyCopy { .. }
                                | PortalRequest::AddPropertyFile { .. }
                                | PortalRequest::DeletePropertyFile { .. }
                                | PortalRequest::EditorClosed) => {
                                    // The first property request starts the one-time import of the C# caches on a
                                    // worker (D-20); requests wait for it so the order of the editor's messages holds.
                                    if props_import == ImportPhase::Idle {
                                        props_import = ImportPhase::Running;
                                        start_properties_import(&notifier);
                                    }
                                    if props_import == ImportPhase::Done {
                                        handle_property_request(
                                            request,
                                            &mut props,
                                            &mut PropertyEnv {
                                                host: &host,
                                                fleet: &mut fleet,
                                                running: &supervisor.slots(),
                                                renderers: &renderers,
                                                data_root: data_root.as_deref(),
                                                notifier: &notifier,
                                            },
                                            &mut portals,
                                            Instant::now(),
                                        );
                                        arm_properties_timer(&props, &timers, &mut props_timer_armed);
                                    } else {
                                        props_waiting.push(request);
                                    }
                                }
                                PortalRequest::RestartWallpapers { engines } => {
                                    // "Restart now" of the restart prompt: only the wallpapers on the listed engines
                                    // restart, with the settings as saved now (T-04-38).
                                    match restart_wallpapers(
                                        |_, engine| restart_affects(Some(engine), &engines),
                                        &host,
                                        &mut fleet,
                                        data_root.as_deref(),
                                        &renderers,
                                    ) {
                                        Ok(closed) => tracing::info!(
                                            ?engines,
                                            renderers = closed,
                                            "wallpapers restart to apply a saved setting"
                                        ),
                                        Err(reason) => {
                                            tracing::warn!(?engines, %reason, "the wallpapers could not be restarted");
                                            portals.send(PortalEvent::RestartFailed { reason });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Event::LibraryOps(done) => {
                        library_job = false;
                        // The maintenance may have moved a damaged theme away.
                        tray_memo.invalidate();
                        // Recorded only now, after the copies succeeded; a failed save only means the next run finds the
                        // folders there and records them.
                        if !done.copied.is_empty()
                            && let Err(reason) =
                                host.update(|settings| library_ops::record_names(&mut settings.warehouse.showcase, &done.copied))
                        {
                            tracing::warn!(%reason, "the copied showcase names could not be saved");
                        }
                        tracing::info!(
                            showcase_copied = done.report.showcase_copied,
                            corrupt_moved = done.report.corrupt_moved,
                            corrupt_skipped = done.report.corrupt_skipped,
                            "library maintained"
                        );
                        portals.send(PortalEvent::LibraryMaintained(done.report));
                    }
                    Event::Install(stage) => {
                        portals.send(PortalEvent::InstallProgress(stage.view()));
                        if stage.is_final() {
                            install = None;
                            install_stage = None;
                            if stage == InstallStage::Done {
                                // Look again: the engine is used from the next start of a wallpaper (D-11); the new
                                // report is sent at the end of this pass.
                                fleet.engines = engines::detect(&engines::exe_dir(), platform.as_ref());
                                last_engines = None;
                            }
                        } else {
                            install_stage = Some(stage);
                        }
                    }
                    Event::Store(event, hold) => {
                        let (event, next) = store_auto_start(
                            event,
                            &mut host,
                            &mut fleet,
                            data_root.as_deref(),
                            platform.as_ref(),
                            &Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            },
                        );
                        if let Some(next) = next {
                            status = next;
                            if status.is_failure() {
                                tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
                            } else {
                                tracing::info!(status = %status.text(), "wallpaper status");
                            }
                            if let Some(tray) = &tray {
                                show_tray(tray, &status, fleet.rule());
                            }
                            // The Use looked at the theme's files itself: the tray asks about them again.
                            tray_memo.invalidate();
                        }
                        portals.send(event);
                        // The answer went out and its Auto Start ran: the job no longer makes a clear Busy (SVC-08).
                        drop(hold);
                    }
                    Event::System(report, hold) => {
                        let whole = match report {
                            // The Portal that asked (or none: the tray's bundle has no one to tell) sees how the job ended.
                            SystemReport::Answer(event) => {
                                if clear_waits_for(&fleet, &event) {
                                    // The clear the wallpapers were stopped for ended: they start again, then the answer goes out.
                                    let progress = MoveEnv {
                                        host: &mut host,
                                        fleet: &mut fleet,
                                        data_root: data_root.as_deref(),
                                        ctx: &Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        },
                                        notifier: &notifier,
                                        timers: &timers,
                                        portals: &mut portals,
                                        system: &system,
                                        quitting,
                                    }
                                    .end_clear(*event);
                                    if progress.ended {
                                        tray_memo.invalidate();
                                    }
                                    settle_move(progress, &mut status, tray.as_ref(), fleet.rule(), &mut check_exit);
                                } else {
                                    portals.send(*event);
                                }
                                None
                            }
                            SystemReport::Restore(Err(failure)) => {
                                portals.send(system_ops::failed(SystemActionView::Restore, failure.view()));
                                None
                            }
                            SystemReport::Restore(Ok(set)) => Some(WholeSettings::Restore(set)),
                            SystemReport::Reset => Some(WholeSettings::Reset),
                        };
                        // A restore or a reset replaces every setting at once, on this loop, the only settings writer (SVC-08).
                        if let Some(whole) = whole {
                            let action = whole.action();
                            if quitting {
                                tracing::debug!("settings were not replaced, the service is closing");
                            } else if fleet.library_move.is_some() {
                                tracing::info!("settings were not replaced, the library moves");
                                portals.send(system_ops::busy(action));
                            } else {
                                let source = whole.source();
                                if whole.has_properties() {
                                    // What the editor changed last is saved before the folder is swapped.
                                    log_property_writes(props.close_all());
                                }
                                let selected_before = fleet.placement.selected.clone();
                                let result = match whole {
                                    WholeSettings::Restore(set) => match sucrose_core::paths::data_dir() {
                                        Some(dir) => backup::restore_into(&mut host, *set, &dir),
                                        None => Err(backup::RestoreFailure::Access),
                                    },
                                    WholeSettings::Reset => {
                                        backup::reset_into(&mut host).map_err(|_| backup::RestoreFailure::Access)
                                    }
                                };
                                match result {
                                    Err(failure) => {
                                        tracing::warn!(reason = failure.reason(), "restore refused");
                                        portals.send(system_ops::failed(action, failure.view()));
                                    }
                                    Ok(()) => {
                                        if action == SystemActionView::Reset {
                                            tracing::info!("settings reset");
                                        } else {
                                            tracing::info!(source, "settings restored");
                                        }
                                        check_exit = true;
                                        // The Notification Area Icon appears or goes at once.
                                        match tray_action(tray.is_some(), host.settings().general.app_visible) {
                                            ModuleAction::Create => {
                                                let menu = tray_state(
                                                    &host,
                                                    &fleet,
                                                    &supervisor,
                                                    portals.main_window_open(),
                                                    &mut tray_memo,
                                                    data_root.as_deref(),
                                                );
                                                tray = build_tray(
                                                    true,
                                                    &status,
                                                    fleet.rule(),
                                                    &menu,
                                                    &mut tray_memo,
                                                    &notifier,
                                                );
                                            }
                                            ModuleAction::Drop => {
                                                tray = None;
                                                module_off("tray");
                                            }
                                            ModuleAction::Keep => {}
                                        }
                                        // Every text of the service follows the restored language in the same loop turn.
                                        let os = platform.os_ui_language();
                                        if i18n::language_changed(host.settings(), os.as_deref()) {
                                            let (language, language_source) = i18n::effective(host.settings(), os.as_deref());
                                            i18n::apply(language, language_source);
                                        }
                                        if let Some(tray) = &tray {
                                            show_tray(tray, &status, fleet.rule());
                                            show_direction(tray);
                                        }
                                        // The display choices follow, and the wallpapers restart on the new settings: the restored
                                        // theme when it is another one, else the themes that play, built again from the settings.
                                        let wanted = Placement::from_settings(host.settings());
                                        fleet.placement.mode = wanted.mode;
                                        fleet.placement.assignments = wanted.assignments;
                                        fleet.placement.screen_device = wanted.screen_device;
                                        let ctx = Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        };
                                        let selected = host.settings().library.selected.clone();
                                        let installed = data_root.as_deref().is_some_and(|root| {
                                            host.settings().library_location(root).join(&selected).is_dir()
                                        });
                                        if !selected.is_empty() && selected != selected_before && installed {
                                            let done = handle_use(
                                                &selected,
                                                &mut host,
                                                &mut fleet,
                                                data_root.as_deref(),
                                                platform.as_ref(),
                                                &ctx,
                                            );
                                            if let Some(next) = done.status {
                                                status = next;
                                                if let Some(tray) = &tray {
                                                    show_tray(tray, &status, fleet.rule());
                                                }
                                            }
                                        } else {
                                            match reload_wallpapers(&host, &mut fleet, data_root.as_deref(), &renderers) {
                                                Ok(closed) => tracing::info!(renderers = closed, "the wallpapers restart on the new settings"),
                                                Err(reason) => tracing::warn!(%reason, "the wallpapers could not be reloaded"),
                                            }
                                        }
                                        last_engines = None;
                                        // The Engine Volume, the sound rules and the performance rules follow at once.
                                        let volume = host.settings().engine.volume;
                                        let silence = fleet.silence;
                                        fleet.set_sound(Some(volume), silence, &renderers);
                                        follow_sound(
                                            &mut sound,
                                            &host.settings().engine,
                                            platform.as_ref(),
                                            &timers,
                                            &notifier,
                                            &mut fleet,
                                            &renderers,
                                        );
                                        let backgroundog = &host.settings().backgroundog;
                                        let _ = fleet.performance_changed(
                                            RuleSet::from_settings(backgroundog),
                                            backgroundog.pause,
                                            platform.as_ref(),
                                            &ctx,
                                        );
                                        sync_tray_rule(tray.as_ref(), &status, fleet.rule(), &mut tray_rule);
                                        tray_memo.invalidate();
                                        // The Portal replaces the whole view it shows, then hears how the job ended.
                                        portals.send(PortalEvent::Settings(host.view()));
                                        portals.send(system_ops::done(action));
                                    }
                                }
                            }
                        }
                        // The answer went out, a restore was applied and a clear's wallpapers started again: only now does the job
                        // stop making a restore, a reset or a clear Busy (SVC-08). Dropped earlier, a request the loop takes before
                        // this event would start a second job on a result that is not applied yet.
                        drop(hold);
                    }
                    Event::LogFile(path) => {
                        // The path is the person's own choice in the native dialog and is never logged.
                        let job = system_ops::bundle_job(&path.to_string_lossy());
                        if let Some(answer) = system.submit(job, SystemActionView::LogBundle) {
                            portals.send(answer);
                        }
                    }
                    Event::Update(
                        report @ (update::UpdateReport::State(_)
                        | update::UpdateReport::SaveTime(_)
                        | update::UpdateReport::SetState(_)),
                    ) => {
                        // The check time is saved here, on the only settings writer (D-032); a state goes to the Portal as it is.
                        if let Some(event) = update::handle_report(&mut host, report) {
                            last_update.note(&event);
                            let step = match &event {
                                PortalEvent::UpdateState(view) => {
                                    tray_memo.update = tray_menu::TrayUpdate::of(view);
                                    update_window.on_state(view, host.settings().update.auto_type)
                                }
                                _ => update::WindowStep::None,
                            };
                            // An automatic check that fails shows no error: the window this service started for it closes instead.
                            let withdrawn = step == update::WindowStep::Withdraw
                                && update_window_pid.is_some()
                                && portals.registered_pid() == update_window_pid;
                            if withdrawn {
                                portals.send(PortalEvent::Close);
                            } else {
                                portals.send(event);
                            }
                            if step == update::WindowStep::Raise && !quitting {
                                show_update_window(&mut portals, &mut portal_spawned, &mut update_window_pid);
                            }
                        }
                    }
                    Event::LockScreen(event) => {
                        portals.send(event);
                    }
                    Event::Theme(event, hold) => {
                        // A deleted theme can be the one the tray's Open Wallpaper would start: it asks about the files again.
                        tray_memo.invalidate();
                        // A created theme with Auto Start on is applied where Use would put it, here on the service loop.
                        let (event, next) = create_auto_start(
                            event,
                            &mut host,
                            &mut fleet,
                            data_root.as_deref(),
                            platform.as_ref(),
                            &Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            },
                        );
                        if let Some(next) = next {
                            status = next;
                            if status.is_failure() {
                                tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
                            } else {
                                tracing::info!(status = %status.text(), "wallpaper status");
                            }
                            if let Some(tray) = &tray {
                                show_tray(tray, &status, fleet.rule());
                            }
                            tray_memo.invalidate();
                        }
                        portals.send(event);
                        // The answer went out and its Auto Start ran: the job no longer makes a clear Busy (SVC-08).
                        drop(hold);
                    }
                    Event::StartupLegacy(read) => {
                        if let Some(info) = startup.on_read(read, &host) {
                            portals.send(PortalEvent::Startup(info));
                        }
                        // The repair at the start may have gone back to the item inside the app.
                        if login_check.registered(sucrose_platform::login_item_newly_registered()) {
                            timers.set(LOGIN_TIMER, LOGIN_CHECK_MS);
                        }
                    }
                    Event::LoginStart => {
                        tracing::info!("start at login: a login start reached the service");
                        if login_check.login_start() {
                            timers.kill(LOGIN_TIMER);
                            check_exit = true;
                        }
                    }
                    Event::LoginCheckDue => {
                        let stored = StartupMode::from_run_startup(host.settings().general.run_startup);
                        if login_check.waited(stored == StartupMode::Normal)
                            && !start_login_replace(&startup_exe, &notifier)
                        {
                            login_check.replaced();
                        }
                        check_exit = true;
                    }
                    Event::LoginReplaced(done) => {
                        if let Err(error) = done {
                            tracing::warn!(%error, "start at login: the file could not take the login item's place");
                        }
                        login_check.replaced();
                        check_exit = true;
                    }
                    Event::StartupChange(done) => {
                        // The setting is saved here, on this thread; the answer goes to whichever Portal is connected
                        // now, and the outcome is in the settings also when none is.
                        let ended = startup.on_done(done, &mut host, |work| {
                            start_startup_change(work, &startup_exe, &notifier)
                        });
                        if let Some((_, info)) = ended {
                            // The exit no longer waits for the request that just ended.
                            timers.kill(STARTUP_EXIT_TIMER);
                            startup_exit_armed = false;
                            portals.send(PortalEvent::Startup(info));
                        }
                        // After the answer: the switch in the Portal does not wait for the login start.
                        if login_check.registered(sucrose_platform::login_item_newly_registered()) {
                            timers.set(LOGIN_TIMER, LOGIN_CHECK_MS);
                        }
                    }
                    Event::Permission(state) => {
                        permissions.set_audio(state);
                        if has_permissions {
                            tracing::info!("permission system-audio state={}", state_word(state));
                        }
                    }
                    Event::PermissionRead(read) => {
                        looks.done();
                        if read.input != reading.input {
                            tracing::info!("permission input-monitoring state={}", state_word(read.input));
                        }
                        if read.accessibility != reading.accessibility {
                            tracing::info!("permission accessibility state={}", state_word(read.accessibility));
                        }
                        reading = read;
                        // Every state goes the same way, so no look can miss a grant (D-65 (5)).
                        match keys.answered(read.input, host.settings().engine.input_type) {
                            KeysNow::Ask if !quitting => {
                                let notifier = notifier.clone();
                                platform.request_permission(
                                    Permission::InputMonitoring,
                                    Box::new(move |_| {
                                        notifier.send(Event::PermissionAnswered);
                                    }),
                                );
                            }
                            KeysNow::Restart if !quitting => {
                                // A library move or a clear refuses, and nothing is lost: it brings every renderer back
                                // as a new process.
                                match restart_wallpapers(
                                    takes_keys,
                                    &host,
                                    &mut fleet,
                                    data_root.as_deref(),
                                    &renderers,
                                ) {
                                    Ok(closed) => {
                                        tracing::info!(renderers = closed, "a permission started wallpapers again");
                                    }
                                    Err(reason) => {
                                        tracing::info!(%reason, "no wallpaper was started again for a permission");
                                    }
                                }
                            }
                            KeysNow::Ask | KeysNow::Restart | KeysNow::Nothing => {}
                        }
                    }
                    Event::PermissionAnswered => looks.want(),
                    Event::LocalNetwork { look, blocked } => {
                        tracing::info!("local network: blocked={blocked}");
                        local_looks.answered(look, blocked, &mut portals);
                    }
                    Event::SoundOthers(playing) => {
                        sound.set_others(playing);
                        sync_sound(&sound, &mut fleet, &renderers);
                    }
                    Event::LibraryMove(step) => {
                        let progress = MoveEnv {
                            host: &mut host,
                            fleet: &mut fleet,
                            data_root: data_root.as_deref(),
                            ctx: &Ctx {
                                supervisor: &supervisor,
                                renderers: &renderers,
                            },
                            notifier: &notifier,
                            timers: &timers,
                            portals: &mut portals,
                            system: &system,
                            quitting,
                        }
                        .step(step);
                        if progress.ended {
                            tray_memo.invalidate();
                        }
                        settle_move(progress, &mut status, tray.as_ref(), fleet.rule(), &mut check_exit);
                    }
                    Event::PropertiesImported(result) => {
                        props_import = ImportPhase::Done;
                        match result {
                            Ok(copied) => tracing::info!(copied, "the C# property caches were imported"),
                            Err(reason) => tracing::warn!(%reason, "the C# property caches could not be imported"),
                        }
                        for request in std::mem::take(&mut props_waiting) {
                            handle_property_request(
                                request,
                                &mut props,
                                &mut PropertyEnv {
                                    host: &host,
                                    fleet: &mut fleet,
                                    running: &supervisor.slots(),
                                    renderers: &renderers,
                                    data_root: data_root.as_deref(),
                                    notifier: &notifier,
                                },
                                &mut portals,
                                Instant::now(),
                            );
                        }
                        arm_properties_timer(&props, &timers, &mut props_timer_armed);
                    }
                    Event::OsPicture(finished) => {
                        if finished.not_back_everywhere() {
                            tracing::info!(
                                previous_unknown = finished.previous_unknown,
                                owed_spaces = finished.owed_spaces,
                                "the desktop picture is not back everywhere"
                            );
                        }
                        let saved = host.settings().engine.background_image_path.clone();
                        let next = os_picture.done(&finished, &saved);
                        if next.turn_off {
                            // The apply failed and nothing newer was asked: Background Image goes off and the Portal says so.
                            for event in os_wallpaper::background_failed(&mut host) {
                                portals.send(event);
                            }
                        }
                        if next.tell_previous_unknown {
                            portals.send(PortalEvent::BackgroundImagePreviousUnknown);
                        }
                        if let Some((generation, job)) = next.job {
                            start_os_picture(&mut os_picture, generation, job, &saved, &notifier);
                        }
                    }
                    Event::OsPictureSave { path, reply } => {
                        // The worker waits for this before it writes anything to the OS.
                        let saved = host.update(|settings| settings.engine.background_image_path = path);
                        let _ = reply.send(saved);
                    }
                    Event::OsSlideshow {
                        connection,
                        change,
                        result,
                    } => match result {
                        Ok(()) => {
                            // The slideshow is off (or was not on): the change goes through the usual path, once.
                            os_picture.approve_toggle();
                            notifier.send(Event::Portal {
                                connection,
                                request: PortalRequest::Change(change),
                            });
                        }
                        Err(_) => {
                            tracing::warn!("Windows Slideshow stays off: the slideshow could not be turned off");
                            portals.send(PortalEvent::Rejected {
                                change,
                                reason: SLIDESHOW_REFUSED.to_owned(),
                            });
                        }
                    },
                    Event::PropertyFile { folder, key, result } => {
                        finish_file_add(
                            (&folder, &key),
                            result,
                            &mut props,
                            &PropertyEnv {
                                host: &host,
                                fleet: &mut fleet,
                                running: &supervisor.slots(),
                                renderers: &renderers,
                                data_root: data_root.as_deref(),
                                notifier: &notifier,
                            },
                            &mut portals,
                            Instant::now(),
                        );
                        arm_properties_timer(&props, &timers, &mut props_timer_armed);
                    }
                    Event::PortalGone { connection } => {
                        let was_registered = portals.gone(connection);
                        if was_registered {
                            // The editor went with the Portal: what it changed is saved now.
                            props_waiting.clear();
                            log_property_writes(props.close_all());
                        }
                        let effect = portal_gone_effect(was_registered);
                        if was_registered {
                            tracing::info!("the portal disconnected");
                        } else {
                            tracing::debug!("a portal connection ended that was not the registered one");
                        }
                        // A Portal the service dropped (WR-04) or never registered can still be the only thing that
                        // kept the service alive: the exit rule is checked whichever connection ended.
                        check_exit |= effect.check_exit;
                        if effect.tell_closing
                            && let Some(closing) = &mut closing
                        {
                            closing.portal_disconnected();
                        }
                    }
                    Event::PortalProcess { pid, watch } => {
                        if closing_portal == Some(pid)
                            && let Some(closing) = &mut closing
                        {
                            match watch {
                                PortalWatch::Ended => {
                                    if !closing.portal_done {
                                        tracing::info!(pid, "the Portal process ended");
                                    }
                                    closing.portal_gone();
                                }
                                PortalWatch::Unwatched => closing.portal_unwatched(),
                            }
                        }
                    }
                    Event::PortalFocus { page } => {
                        portals.send(PortalEvent::Focus { page });
                    }
                    Event::DesktopIcons(answer) => portals.send(answer),
                    Event::Tray(TrayAction::Open) => {
                        if quitting {
                            tracing::debug!("Open chosen while the service stops, ignored");
                        } else if portals.registered_pid().is_some() {
                            // The item is greyed out while the Portal is open, but a double-click is not: bring the
                            // open Portal to the front.
                            portals.send(PortalEvent::Focus { page: None });
                        } else if portals.hold_focus(None, Instant::now()) {
                            // The Portal that starts for Customize Wallpaper shows only the editor: the main window
                            // shows when it registers.
                            tracing::info!("Open chosen while the editor-only Portal starts, its window shows once it registers");
                        } else if spawn_pending(portal_spawned, Instant::now()) {
                            tracing::debug!("Open chosen while the Portal is starting, ignored");
                        } else {
                            match open_portal(None, false) {
                                Ok(()) => portal_spawned = Some(Instant::now()),
                                Err(error) => {
                                    tracing::error!(%error, "cannot open the Portal from the tray");
                                    if let Some(tray) = &tray {
                                        tray.set_tooltip(&open_failed_tooltip());
                                    }
                                }
                            }
                        }
                    }
                    // The Exit item, or the setup's close request: Close Applications either way, whatever AppExit says for the item, so
                    // that the setup finds no Sucrose process running.
                    event @ (Event::Tray(TrayAction::Exit) | Event::SetupClose { .. }) => {
                        let mut setup_closes = false;
                        if let Event::SetupClose { reply, written } = event {
                            tracing::info!("the setup asked Sucrose to close for its install");
                            let answer = setup_close_reply(quitting, fleet.library_move.is_some());
                            setup_closes = answer == LaunchReply::Closing;
                            // The setup's connection thread may have given up waiting; nothing to do then.
                            let _ = reply.send(answer);
                            answers_due.push(written);
                        }
                        if quitting {
                            tracing::debug!("Exit chosen while the service stops, ignored");
                        } else if fleet.library_move.is_some() {
                            // Leaving in the middle of a move could leave the library split between two folders.
                            tracing::info!("Exit chosen while the library moves, ignored");
                        } else if host.settings().general.app_exit || setup_closes {
                            // Close Applications (TRAY-05): the renderers, the Portal, then the service.
                            quitting = true;
                            if let Some(worker) = &install {
                                worker.cancel();
                            }
                            store.stop();
                            themes.stop();
                            system.stop();
                            tracing::info!("Close Applications chosen, closing the renderers and the Portal");
                            for id in [
                    TOPOLOGY_DEBOUNCE,
                    TOPOLOGY_SETTLE,
                    GOVERNOR_TIMER,
                    MEMORY_TIMER,
                    SOUND_TIMER,
                    CYCLING_TIMER,
                    ENDPOINT_TIMER,
                    SPACE_TIMER,
                    LOGIN_TIMER,
                ] {
                                timers.kill(id);
                            }
                            closing_portal = portals.registered_pid();
                            closing = Some(Closing::new(supervisor.pids().len(), closing_portal.is_some()));
                            let (hold, os_picture_done) = crossbeam_channel::bounded(0);
                            // The exit waits for the desktop icons as it does for the Windows picture (D-23).
                            if let Some(keeper) = &icons {
                                let proxy = notifier.proxy.clone();
                                keeper.quit(hold.clone(), move || proxy.wake());
                            }
                            os_picture_exit = Some(hold);
                            start_shutdown(&renderers, &supervisor, &notifier, os_picture_done);
                            if let Some(pid) = closing_portal {
                                portals.send(PortalEvent::Close);
                                timers.set(CLOSE_TIMER, CLOSE_GRACE_MS);
                                // The Portal is gone when its process has ended, not when it ends its connection on the Close.
                                if watch_portal_process(pid, &notifier)
                                    && let Some(closing) = &mut closing
                                {
                                    closing.watch_portal();
                                }
                            }
                        } else {
                            // Exit (AppExit off): only the tray goes. The wallpaper keeps playing and the exit rule
                            // (D-13) decides about the service.
                            tracing::info!("Exit chosen, removing the tray");
                            tray = None;
                            module_off("tray");
                            check_exit = true;
                        }
                    }
                    // The other items: what each means comes from `tray_menu::route`, from the state the menu was built from.
                    Event::Tray(action) => {
                        let menu = tray_state(
                            &host,
                            &fleet,
                            &supervisor,
                            portals.main_window_open(),
                            &mut tray_memo,
                            data_root.as_deref(),
                        );
                        let command = tray_menu::route(action, &menu);
                        if quitting {
                            tracing::debug!(?command, "a tray item was chosen while the service stops, ignored");
                        } else {
                            match command {
                                TrayCommand::OpenPortal(page) => {
                                    if portals.registered_pid().is_some() {
                                        // The item is greyed out while the Portal is open, but a click that was already
                                        // on its way is not: bring the open Portal to the page.
                                        portals.send(PortalEvent::Focus { page: Some(page) });
                                    } else if portals.hold_focus(Some(page), Instant::now()) {
                                        tracing::info!(
                                            "Settings chosen while the editor-only Portal starts, its window shows the page once it registers"
                                        );
                                    } else if spawn_pending(portal_spawned, Instant::now()) {
                                        tracing::debug!("Settings chosen while the Portal is starting, ignored");
                                    } else {
                                        match open_portal(Some(page), false) {
                                            Ok(()) => portal_spawned = Some(Instant::now()),
                                            Err(error) => {
                                                tracing::error!(%error, "cannot open the Portal from the tray");
                                                if let Some(tray) = &tray {
                                                    tray.set_tooltip(&open_failed_tooltip());
                                                }
                                            }
                                        }
                                    }
                                }
                                TrayCommand::OpenUrl(url) => match platform.open_url(url) {
                                    Ok(()) => tracing::info!("the issue page was opened in the browser"),
                                    Err(error) => tracing::warn!(%error, "cannot open the issue page"),
                                },
                                TrayCommand::Close(monitors) => {
                                    tracing::info!(monitors = monitors.len(), "Close Wallpaper chosen from the tray");
                                    // A stop for this run: no setting is written (legacy: the engine stops).
                                    let closed = close_wallpapers(
                                        &monitors,
                                        &mut fleet,
                                        &Ctx {
                                            supervisor: &supervisor,
                                            renderers: &renderers,
                                        },
                                    );
                                    if let Some(next) = closed {
                                        status = next;
                                        tracing::info!(status = %status.text(), "wallpaper status");
                                        if let Some(tray) = &tray {
                                            show_tray(tray, &status, fleet.rule());
                                        }
                                    }
                                    tray_memo.invalidate();
                                }
                                TrayCommand::Reload(monitors) => {
                                    match reload_wallpapers(&host, &mut fleet, data_root.as_deref(), &renderers) {
                                        Ok(closed) => tracing::info!(
                                            monitors = monitors.len(),
                                            renderers = closed,
                                            "Reload Wallpaper chosen from the tray, the wallpapers restart"
                                        ),
                                        Err(reason) => tracing::warn!(%reason, "the wallpapers could not be reloaded"),
                                    }
                                }
                                // Change Wallpaper (TRAY-02, D-20, D-33): the cycling step by the monitor choice, at once, and the
                                // interval starts again. A click that was on its way when cycling went off or a rule paused it does
                                // nothing.
                                TrayCommand::ChangeWallpaper => {
                                    if cycling.exists() {
                                        tracing::info!("Change Wallpaper chosen from the tray");
                                        change_wallpaper_now(
                                            &mut cycling,
                                            &timers,
                                            &mut host,
                                            &mut fleet,
                                            data_root.as_deref(),
                                            platform.as_ref(),
                                            &Ctx {
                                                supervisor: &supervisor,
                                                renderers: &renderers,
                                            },
                                            &mut status,
                                            tray.as_ref(),
                                        );
                                        tray_memo.invalidate();
                                    } else {
                                        tracing::debug!("Change Wallpaper chosen while cycling is off, ignored");
                                    }
                                }
                                TrayCommand::OpenWallpaper => {
                                    let ctx = Ctx {
                                        supervisor: &supervisor,
                                        renderers: &renderers,
                                    };
                                    let selected = host.settings().library.selected.clone();
                                    let next = if fleet.closed_by_user {
                                        // After a tray Close: the stored placement comes back, every monitor with its
                                        // own theme.
                                        open_wallpapers(
                                            &host,
                                            &mut fleet,
                                            data_root.as_deref(),
                                            platform.as_ref(),
                                            &ctx,
                                        )
                                    } else if selected.is_empty() {
                                        None
                                    } else {
                                        // Nothing runs and nothing was closed from the tray: the selected theme starts
                                        // through the Use path, as the legacy tray starts it.
                                        let done = handle_use(
                                            &selected,
                                            &mut host,
                                            &mut fleet,
                                            data_root.as_deref(),
                                            platform.as_ref(),
                                            &ctx,
                                        );
                                        tracing::info!(outcome = ?done.outcome, "Open Wallpaper chosen from the tray");
                                        done.status
                                    };
                                    if let Some(next) = next {
                                        status = next;
                                        if status.is_failure() {
                                            tracing::warn!(status = %status.text(), "no wallpaper, the service waits in the tray");
                                        } else {
                                            tracing::info!(status = %status.text(), "wallpaper status");
                                        }
                                        if let Some(tray) = &tray {
                                            show_tray(tray, &status, fleet.rule());
                                        }
                                    }
                                    // Whatever the start found: the tray asks about the themes again.
                                    tray_memo.invalidate();
                                }
                                TrayCommand::Customize(None) => {
                                    tracing::debug!("Customize chosen for a monitor the menu no longer offers, ignored");
                                }
                                TrayCommand::Customize(Some(monitor_id)) => {
                                    // An open Portal has the event now. Without one it is held for the Portal that is
                                    // started here, unless one is starting already. The Portal started here shows only the
                                    // editor (the legacy tray started only the Property window).
                                    if customize_from_tray(&mut portals, &fleet, monitor_id, portal_spawned, Instant::now())
                                    {
                                        match open_portal(None, true) {
                                            Ok(()) => {
                                                let now = Instant::now();
                                                portal_spawned = Some(now);
                                                portals.expect_editor_only(now);
                                            }
                                            Err(error) => {
                                                tracing::error!(%error, "cannot open the Portal from the tray");
                                                portals.drop_held();
                                                if let Some(tray) = &tray {
                                                    tray.set_tooltip(&open_failed_tooltip());
                                                }
                                            }
                                        }
                                    }
                                }
                                // Create Log File (SVC-07, TRAY-02): the native save dialog on a thread of its own, one at a time.
                                TrayCommand::CreateLogFile => {
                                    open_log_file_dialog(platform.capabilities().save_dialog, &notifier, &log_dialog);
                                }
                                // Open and the exit item are handled by their own arms above.
                                // Check for Updates (TRAY-02): a manual check; its first state brings the Update window up (a Portal
                                // that is open shows the dialog, otherwise the compact window starts).
                                TrayCommand::CheckForUpdates => {
                                    if !start_update(&mut updates, CheckKind::Manual, &host, &notifier)
                                        && let Some(event) = last_update.shown()
                                    {
                                        portals.send(event);
                                    }
                                }
                                TrayCommand::Open | TrayCommand::Exit => {}
                            }
                        }
                    }
                    event @ (Event::Launch { .. } | Event::Reopen) => {
                        // A launch while the tray is wanted but was removed by Exit shows it again (the legacy
                        // relaunch does the same).
                        if !quitting && tray.is_none() && host.settings().general.app_visible {
                            let menu = tray_state(
                                &host,
                                &fleet,
                                &supervisor,
                                portals.main_window_open(),
                                &mut tray_memo,
                                data_root.as_deref(),
                            );
                            tray = build_tray(true, &status, fleet.rule(), &menu, &mut tray_memo, &notifier);
                        }
                        let open = |page| open_portal(page, false);
                        if let Event::Launch { page, reply } = event {
                            let answer =
                                launch_portal(page, quitting, &mut portals, &mut portal_spawned, Instant::now(), open);
                            // The launcher's connection thread may have given up waiting; nothing to do then.
                            let _ = reply.send(answer);
                        } else {
                            reopen_portal(quitting, &mut portals, &mut portal_spawned, Instant::now(), open);
                        }
                    }
                }
            }
            // A library move goes on once the renderers it closed have ended.
            let progress = MoveEnv {
                host: &mut host,
                fleet: &mut fleet,
                data_root: data_root.as_deref(),
                ctx: &Ctx {
                    supervisor: &supervisor,
                    renderers: &renderers,
                },
                notifier: &notifier,
                timers: &timers,
                portals: &mut portals,
                system: &system,
                quitting,
            }
            .drive();
            if progress.ended {
                tray_memo.invalidate();
            }
            settle_move(progress, &mut status, tray.as_ref(), fleet.rule(), &mut check_exit);
            let finished = exit_work_done(quit_done, closing.as_ref(), os_picture_exit.is_some());
            let startup_holds = startup_holds_exit(startup.running(), startup_exit_gave_up);
            if settle_exit(finished, fleet.library_move.is_some(), startup_holds, &mut exit_held) {
                tracing::info!("the renderers ended and the Portal is gone, the service exits");
                return Flow::Exit;
            }
            if arm_startup_exit_wait(finished, startup_holds, &mut startup_exit_armed) {
                timers.set(STARTUP_EXIT_TIMER, STARTUP_EXIT_WAIT_MS);
            }
            if check_exit
                && !quitting
                && fleet.library_move.is_none()
                && !login_check.holds_exit()
                && should_exit(
                    tray.is_some(),
                    fleet.wallpaper_wanted(),
                    portals.registered_pid().is_some() || spawn_pending(portal_spawned, Instant::now()),
                )
            {
                tracing::info!("nothing needs the service, exiting");
                tray_proxy.quit();
            }
            // The memory report follows the Portal: started when one is registered, stopped when it is gone.
            if !quitting {
                run_timers(&timers, memory.follow(portals.registered_pid().is_some()).into_iter().collect());
            }
            // Whatever the events changed (a Use, an exit, a first frame, a setting) reaches the Portal once.
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            publish_engines(&mut portals, &mut last_engines, fleet.engine_view(&host.settings().warehouse));
            // A renderer that plays again (a Use, a new theme, a monitor change) no longer holds its notice; the tray and the Portal
            // follow what the notices are now (SVC-05, D-31).
            notices.retain_slots(|slot| fleet.stopped.contains(&slot));
            let line = notices::shown_line();
            if line != tray_notice_line {
                tray_notice_line = line;
                if let Some(tray) = &tray {
                    show_tray(tray, &status, fleet.rule());
                }
            }
            publish_notices(&mut portals, &mut last_notices, notices.view());
            // A wallpaper that changed or ended takes what was found about its address with it.
            if !local_looks.is_empty() {
                let running = supervisor.pids();
                local_looks.retain(|slot, pid| {
                    (running.get(&pid) == Some(&slot) && fleet.slot_assigned(slot))
                        .then(|| fleet.job_of_slot(slot).map(|job| job.source.as_str()))
                        .flatten()
                });
            }
            // The select, a restore and a reset all pass here: a changed Interaction Method wants a look (D-11).
            let method = host.settings().engine.input_type;
            follow_method(&mut keys, &mut looks, &mut last_method, method);
            if has_permissions
                && !quitting
                && let Some(question) = looks.start()
            {
                let notifier = notifier.clone();
                let told = move |read| {
                    notifier.send(Event::PermissionRead(read));
                };
                if let Err(error) = spawn_look(question, told) {
                    looks.done();
                    tracing::warn!(%error, "cannot read the permissions");
                }
            }
            permissions.set_keyboard(reading.input, method);
            permissions.set_accessibility(reading.accessibility);
            permissions.set_reveal(reading.reveal, method);
            // A cause holds only while a listening page runs (06-61); the end of a pass knows whether one does.
            permissions.set_listening(data.wants(DataGroup::Audio));
            publish_permissions(&mut portals, &mut last_permissions, permissions.view(has_permissions));
            Flow::Continue
        }
        LoopEvent::EndSession => {
            // A shutdown or log off is a session end, not a crash: the next start must not find the marker (SVC-05, D-31).
            if let Some(marker) = &mut marker {
                marker.end();
            }
            tracing::info!("the OS ends the session");
            // The process ends right after this: the desktop icons preference goes back here, on the loop, and the
            // file manager is not restarted (D-23).
            if let Some(keeper) = &icons {
                keeper.end_session();
            }
            Flow::Continue
        }
        LoopEvent::Quit => {
            if !quitting {
                quitting = true;
                if let Some(worker) = &install {
                    worker.cancel();
                }
                store.stop();
                themes.stop();
                system.stop();
                tracing::info!("Quit chosen, closing the renderers");
                // No monitor change is applied while the renderers are being closed.
                for id in [
                    TOPOLOGY_DEBOUNCE,
                    TOPOLOGY_SETTLE,
                    GOVERNOR_TIMER,
                    MEMORY_TIMER,
                    SOUND_TIMER,
                    CYCLING_TIMER,
                    ENDPOINT_TIMER,
                    SPACE_TIMER,
                    LOGIN_TIMER,
                ] {
                    timers.kill(id);
                }
                let (hold, os_picture_done) = crossbeam_channel::bounded(0);
                // The exit waits for the desktop icons as it does for the Windows picture (D-23).
                if let Some(keeper) = &icons {
                    let proxy = notifier.proxy.clone();
                    keeper.quit(hold.clone(), move || proxy.wake());
                }
                os_picture_exit = Some(hold);
                start_shutdown(&renderers, &supervisor, &notifier, os_picture_done);
            }
            Flow::Continue
        }
        // The app was opened again (macOS): handled beside the launches of a second `sucrose`, on the next wake.
        LoopEvent::Reopen => {
            notifier.send(Event::Reopen);
            Flow::Continue
        }
        // Monitors and DPI are the service's to watch: a surface parented into the desktop no longer hears about
        // them. The events come in bursts, so they only (re)start the debounce.
        LoopEvent::DisplayChanged => {
            if !quitting && fleet.has_jobs() {
                run_timers(&timers, fleet.debounce.display_changed().timers);
            }
            Flow::Continue
        }
        // The Portal had its grace to close: end it if it is still there and is the sibling Portal executable.
        LoopEvent::Timer(CLOSE_TIMER) => {
            timers.kill(CLOSE_TIMER);
            if let Some(closing) = &mut closing {
                if !closing.portal_done
                    && let Some(pid) = closing_portal
                {
                    match portal_path() {
                        Ok(sibling) => {
                            let end = end_portal(pid, &sibling);
                            match end {
                                PortalEnd::Ended => tracing::warn!(pid, "the Portal did not close in time, it was ended"),
                                PortalEnd::Gone => tracing::info!(pid, "the Portal was already gone"),
                                PortalEnd::NotThePortal => {
                                    tracing::warn!(pid, "the process is not the Portal executable, it is left alone");
                                }
                                PortalEnd::Failed => tracing::warn!(pid, "the Portal could not be ended"),
                            }
                        }
                        Err(error) => tracing::warn!(pid, %error, "cannot tell where the Portal lives, it is left alone"),
                    }
                    // Whatever the outcome, there is nothing more to wait for: a process that is not ours is not
                    // waited for, and one that was ended is gone.
                    closing.portal_gone();
                }
                let startup_holds = startup_holds_exit(startup.running(), startup_exit_gave_up);
                let finished = exit_work_done(false, Some(&*closing), os_picture_exit.is_some());
                if settle_exit(finished, fleet.library_move.is_some(), startup_holds, &mut exit_held) {
                    tracing::info!("Close Applications is done, the service exits");
                    return Flow::Exit;
                }
                if arm_startup_exit_wait(finished, startup_holds, &mut startup_exit_armed) {
                    timers.set(STARTUP_EXIT_TIMER, STARTUP_EXIT_WAIT_MS);
                }
            }
            Flow::Continue
        }
        // A closing service waited long enough for a startup request of any mode (an elevation prompt that stays open,
        // a Task Scheduler call that hangs, a take-back): it exits now and the worker ends with the process. What that
        // can leave behind is listed at `startup_holds_exit`: the new entry next to the Priority token when the prompt
        // that removes the token was still open, or a token written after the exit. Nothing is reconciled here; the
        // next mode chosen in the Portal settles it.
        LoopEvent::Timer(STARTUP_EXIT_TIMER) => {
            timers.kill(STARTUP_EXIT_TIMER);
            startup_exit_armed = false;
            let over = startup_exit_wait_over(
                startup.running(),
                quitting,
                exit_work_done(quit_done, closing.as_ref(), os_picture_exit.is_some()),
                fleet.library_move.is_some(),
            );
            if over.gave_up {
                tracing::warn!(
                    "the startup request did not end in time, the service exits without it; an entry it writes later has no setting until the mode is chosen again"
                );
                startup_exit_gave_up = true;
            }
            if over.exit {
                tracing::info!("the wait for the startup request is over, the service exits");
                return Flow::Exit;
            }
            Flow::Continue
        }
        // The renderers did not leave for the library move in time: end the ones that are left.
        LoopEvent::Timer(MOVE_TIMER) => {
            timers.kill(MOVE_TIMER);
            if fleet.library_move.is_some() && fleet.rule_closed.any_awaiting() {
                tracing::warn!("the renderers did not close for the library move in time, ending them");
                supervisor.kill_survivors();
            }
            Flow::Continue
        }
        LoopEvent::Timer(MEMORY_TIMER) => {
            let portal = portals.registered_pid();
            if quitting {
                timers.kill(MEMORY_TIMER);
            } else if portal.is_none() {
                // The Portal went away between two messages: the module stops with it.
                run_timers(&timers, memory.follow(false).into_iter().collect());
            } else if let Some(report) =
                memory.sample(std::process::id(), &pids_by_slot(&supervisor.pids()), portal)
            {
                // The writer drops a Memory event when the Portal is slow, the next reading replaces it (D-19).
                portals.send(PortalEvent::Memory(report));
            }
            Flow::Continue
        }
        LoopEvent::Timer(GOVERNOR_TIMER) => {
            if quitting {
                timers.kill(GOVERNOR_TIMER);
            } else if fleet.library_move.is_none() {
                fleet.governor_tick(
                    platform.as_ref(),
                    &Ctx {
                        supervisor: &supervisor,
                        renderers: &renderers,
                    },
                );
                // The tray turns grey while a rule holds the wallpaper and comes back with it (D-27).
                sync_tray_rule(tray.as_ref(), &status, fleet.rule(), &mut tray_rule);
            }
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            Flow::Continue
        }
        LoopEvent::Timer(CYCLING_TIMER) => {
            if quitting || !cycling.exists() {
                timers.kill(CYCLING_TIMER);
            } else {
                change_wallpaper_now(
                    &mut cycling,
                    &timers,
                    &mut host,
                    &mut fleet,
                    data_root.as_deref(),
                    platform.as_ref(),
                    &Ctx {
                        supervisor: &supervisor,
                        renderers: &renderers,
                    },
                    &mut status,
                    tray.as_ref(),
                );
                // The change looked at the theme's files itself: the tray asks about them again.
                tray_memo.invalidate();
            }
            Flow::Continue
        }
        LoopEvent::Timer(SOUND_TIMER) => {
            if quitting || !sound.polling() {
                timers.kill(SOUND_TIMER);
            } else {
                let foreground = platform.foreground_window();
                sound.poll_desktop(foreground.as_ref().map(|window| window.class_name.as_str()));
                sync_sound(&sound, &mut fleet, &renderers);
            }
            Flow::Continue
        }
        LoopEvent::Timer(PROPERTIES_TIMER) => {
            timers.kill(PROPERTIES_TIMER);
            props_timer_armed = false;
            let written = props.flush_due(Instant::now());
            if written.iter().any(|(_, result)| result.is_ok()) {
                // A copy that did not exist before is in the next assignment a renderer reads (WR-01).
                fleet.refresh_working_copies();
            }
            log_property_writes(written);
            arm_properties_timer(&props, &timers, &mut props_timer_armed);
            Flow::Continue
        }
        LoopEvent::Timer(DEVTOOLS_TIMER) => {
            timers.kill(DEVTOOLS_TIMER);
            // The renderer did not confirm in time: the Portal is told it failed instead of waiting for ever.
            if devtools_pending.take().is_some() {
                tracing::warn!("a renderer did not answer Open DevTools in time");
                portals.send(PortalEvent::DevToolsResult { opened: false });
            }
            Flow::Continue
        }
        // The endpoint files of a Unix service stay young, and a lost socket is bound again (D-080).
        // Once: only the next Space change arms it again.
        LoopEvent::Timer(SPACE_TIMER) => {
            timers.kill(SPACE_TIMER);
            if !quitting {
                let saved = &host.settings().engine.background_image_path;
                look_at_open_spaces(&mut os_picture, saved, data_root.as_deref(), platform.as_ref(), &notifier);
            }
            Flow::Continue
        }
        // Once for a registration; what follows is decided where the events are.
        LoopEvent::Timer(LOGIN_TIMER) => {
            timers.kill(LOGIN_TIMER);
            notifier.send(Event::LoginCheckDue);
            Flow::Continue
        }
        LoopEvent::Timer(ENDPOINT_TIMER) => {
            if let Some(keeper) = &mut endpoint_keeper {
                timers.set(ENDPOINT_TIMER, ENDPOINT_EVERY_MS);
                keep_endpoint(
                    keeper.check(),
                    |listener| start_accepting(listener, accept.clone()),
                    &mut endpoint_warned,
                );
            } else {
                timers.kill(ENDPOINT_TIMER);
            }
            Flow::Continue
        }
        LoopEvent::Timer(id) => {
            let Some(screen) = fleet.screen() else {
                timers.kill(id);
                return Flow::Continue;
            };
            let step = match id {
                TOPOLOGY_DEBOUNCE => fleet.debounce.debounce_fired(with_area(platform.monitors(), screen)),
                TOPOLOGY_SETTLE => fleet.debounce.settle_fired(with_area(platform.monitors(), screen)),
                other => {
                    tracing::debug!(id = other, "an unknown timer fired, stopping it");
                    timers.kill(other);
                    return Flow::Continue;
                }
            };
            run_timers(&timers, step.timers);
            // No renderer starts for a monitor while the library moves: it would open files of the old folder. The
            // snapshot waits for the end of the move.
            if let Some(monitors) = step.apply {
                // The displays changed and have settled: an apply the shell was not ready for is tried again (DESK-09).
                os_picture.shell_changed();
                let applied = fleet.apply_or_defer(
                    monitors,
                    quitting,
                    &Ctx {
                        supervisor: &supervisor,
                        renderers: &renderers,
                    },
                );
                if applied.started > 0 && status.is_waiting_for_a_monitor() {
                    if let Some(job) = fleet.any_job() {
                        status = Status::Starting {
                            title: job.title.clone(),
                            fallback: job.fallback.clone(),
                        };
                    }
                    if let Some(tray) = &tray {
                        show_tray(tray, &status, fleet.rule());
                    }
                }
            }
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            Flow::Continue
        }
        // Another Space is open on a display: one that shows a copy gets its picture from before (D-51).
        LoopEvent::SpaceChanged => {
            if !quitting {
                let saved = &host.settings().engine.background_image_path;
                if look_at_open_spaces(&mut os_picture, saved, data_root.as_deref(), platform.as_ref(), &notifier) {
                    timers.set(SPACE_TIMER, SPACE_LOOK_AGAIN_MS);
                }
            }
            Flow::Continue
        }
        // Only a renderer registers for raw input; the service never does.
        LoopEvent::Input(_) => Flow::Continue,
        // Lock, user switch, log off and remote connections act at once through the governor (PERF-02).
        LoopEvent::Session(event) => {
            if !quitting {
                fleet.session_event(
                    event,
                    platform.as_ref(),
                    &Ctx {
                        supervisor: &supervisor,
                        renderers: &renderers,
                    },
                );
                sync_tray_rule(tray.as_ref(), &status, fleet.rule(), &mut tray_rule);
            }
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            Flow::Continue
        }
        // Sleep: the renderers are only queued the action, nothing waits for them before the suspend (T-04-130).
        LoopEvent::Power(event) => {
            if !quitting {
                fleet.power_event(
                    event,
                    platform.as_ref(),
                    &Ctx {
                        supervisor: &supervisor,
                        renderers: &renderers,
                    },
                );
                sync_tray_rule(tray.as_ref(), &status, fleet.rule(), &mut tray_rule);
            }
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            Flow::Continue
        }
        // explorer.exe started again: the surfaces have to be replaced, so each monitor gets a new renderer.
        LoopEvent::ShellRestarted => {
            // The shell is there (again): an apply of the Windows picture it was not ready for is tried again (DESK-09).
            os_picture.shell_changed();
            if !quitting && fleet.has_jobs() && fleet.library_move.is_none() {
                let acted = fleet.shell_restarted(&Ctx {
                    supervisor: &supervisor,
                    renderers: &renderers,
                });
                if acted && let Some(next) = status.restarting(fleet.any_job().map(Job::current)) {
                    status = next;
                    if let Some(tray) = &tray {
                        show_tray(tray, &status, fleet.rule());
                    }
                }
            }
            announce_runtime(&mut portals, &mut last_runtime, &host, &fleet, &supervisor, tray.is_some());
            Flow::Continue
        }
        })();
        // The menu follows the state after every event, not only when it opens (UI-SPEC "Tray menu"): a wallpaper that
        // started or stopped, a rule, the Portal coming or going, AppExit, the selection, the language.
        if tray.is_some() {
            let menu = tray_state(
                &host,
                &fleet,
                &supervisor,
                portals.main_window_open(),
                &mut tray_memo,
                data_root.as_deref(),
            );
            refresh_tray(tray.as_mut(), &mut tray_memo, &menu);
        }
        sync_graphic_adapter(
            &mut graphic_resolved,
            &mut fleet,
            &mut host,
            platform.as_ref(),
            &data_settings,
            &mut portals,
            quitting,
        );
        sync_network_adapter(
            &mut network_resolved,
            &mut fleet,
            &mut host,
            &data_settings,
            &mut portals,
            quitting,
            RULE_ADAPTERS,
        );
        inputs.sync(&mut fleet, quitting, platform.as_ref(), &timers, &loop_signals);
        // Stay Awake follows the setting, the wallpapers that play and the rules after every event, so a setting change, a
        // first frame, an exit and a rule all reach the one place that holds or releases the request.
        refresh_keep_awake(&mut keep_awake, &host, platform.as_ref(), &fleet, quitting);
        // The master clock of each theme goes through this process, so while a wallpaper plays macOS is asked not to slow
        // it down (D-087). Nothing happens when nothing changed, and on the other systems.
        platform.set_playing_activity(!quitting && fleet.awake_inputs().0 > 0);
        // Cycling follows Active and the interval after every event: the module and its timer exist only while it is on.
        {
            let cycle = &host.settings().cycling;
            let now = Instant::now();
            let commands = cycling.follow(cycle.active && !quitting, cycle.transition_time, now);
            run_timers(&timers, commands.into_iter().collect());
            // The clock stops while a performance rule pauses or closes the wallpaper and continues with the time that was
            // left when it plays again (SVC-01, D-21).
            let held = if fleet.rule_state() == RuleState::None {
                cycling.resume(now)
            } else {
                cycling.pause(now)
            };
            run_timers(&timers, held.into_iter().collect());
        }
        // The Portal is told where cycling is, when it changed (D-008: nothing is looked at while no Portal runs).
        if portals.registered_pid().is_some()
            && let Some(input) = cycle_input(&host, &fleet, data_root.as_deref(), &mut tray_memo.cycle_themes)
        {
            let rule = fleet.rule().map(|(condition, _)| condition);
            publish_cycling(
                &mut portals,
                &mut last_cycling,
                cycling.epoch(),
                cycling::view(&cycling, Instant::now(), rule, &input),
            );
        }
        // The telemetry module follows the consent answer and Share Usage Statistics after every event: it is created or
        // dropped at once, and a post is never sent after the change.
        telemetry.follow(host.settings());
        // Discord follows Hook.DiscordConnect and the refresh keys after every event, so a change, a restore and a reset all
        // reach it; a service that closes clears the presence first.
        discord.follow(&host.settings().hook, quitting);
        crash::follow(host.settings());
        // The Windows picture and the slideshow rule follow the settings and the wallpapers that are placed, after every
        // event (DESK-09). A service that closes puts the saved picture back here, once.
        follow_os_picture(
            &mut os_picture,
            &mut host,
            &fleet,
            data_root.as_deref(),
            &notifier,
            quitting,
            platform.capabilities().os_slideshow,
        );
        let watch = !quitting && os_picture.watches_spaces();
        if watch != watching_spaces {
            // A refused registration is logged by the platform; it is not retried on every event.
            watching_spaces = watch;
            loop_signals.watch_spaces(watch);
        }
        // The shutdown worker is let go as soon as no job of the Windows picture runs and the desktop icons are not being
        // given back: at once when nothing was to put back.
        if !os_picture.busy() && !icons.as_ref().is_some_and(IconsKeeper::putting_back) {
            os_picture_exit = None;
        }
        flow
    });
    drop(tray);
    drop(telemetry);
    drop(discord);
    // Update.State is false when the service ends (legacy).
    update::reset_state(&mut host);
    // What the editor changed last is saved before the service ends.
    log_property_writes(props.close_all());
    // With no renderer and no Portal to close the loop ends within milliseconds of the answer, and the end of the process
    // would take the thread along that still has to write it.
    if !answers_written(&answers_due, ANSWER_EXIT_WAIT) {
        tracing::warn!("the answer to the setup's close request was not written in time");
    }
    // The capture of the computer's sound ends with the hub. On a Mac a thread of its own then takes the tap down, and the
    // end of the process should not meet it inside Core Audio.
    drop(data);
    if !sucrose_sysinfo::audio_capture_left(AUDIO_EXIT_WAIT) {
        tracing::debug!("the capture of the sound still runs while the service ends");
    }
    if loop_end == LoopEnd::Failed {
        // Not a Quit: the renderers die with the job object, and the failure must reach the exit code and the log.
        anyhow::bail!("the message loop failed, the service cannot run without it");
    }
    tracing::info!("the service stopped");
    Ok(())
}

/// What a property request needs from the rest of the service.
struct PropertyEnv<'a> {
    host: &'a SettingsHost,
    /// Delete Copy restarts the theme's renderers, so the fleet is borrowed for change.
    fleet: &'a mut Fleet,
    /// The slots with a running renderer.
    running: &'a [u8],
    renderers: &'a SharedRenderers,
    data_root: Option<&'a Path>,
    /// Where a worker reports a finished file copy.
    notifier: &'a Notifier,
}

/// Starts the worker that copies the C# property caches into the Rust folder (D-20); it reports as
/// [`Event::PropertiesImported`].
fn start_properties_import(notifier: &Notifier) {
    let worker = notifier.clone();
    let started = thread::Builder::new()
        .name("properties-import".to_owned())
        .spawn(move || {
            let result = match properties_dir() {
                Some(to) => {
                    ensure_imported(legacy_properties_cache_dir().as_deref(), &to).map_err(|error| error.to_string())
                }
                None => Ok(0),
            };
            worker.send(Event::PropertiesImported(result));
        });
    if let Err(error) = started {
        tracing::warn!(%error, "cannot start the property import worker");
        notifier.send(Event::PropertiesImported(Err(error.to_string())));
    }
}

/// Logs what the property host wrote; a failed write is a warning and the document stays dirty.
fn log_property_writes(results: Vec<(String, std::io::Result<()>)>) {
    for (folder, result) in results {
        match result {
            Ok(()) => tracing::debug!(%folder, "a working copy was saved"),
            Err(error) => tracing::warn!(%folder, %error, "a working copy could not be saved"),
        }
    }
}

/// Arms the property timer for the earliest write that waits, unless it is armed already (setting it again would move
/// it, and a drag would never reach its write).
fn arm_properties_timer(props: &PropertiesHost, timers: &LoopTimers, armed: &mut bool) {
    if *armed {
        return;
    }
    if let Some(due) = props.next_due() {
        let wait = due.saturating_duration_since(Instant::now()).as_millis();
        timers.set(PROPERTIES_TIMER, u32::try_from(wait).unwrap_or(u32::MAX).max(1));
        *armed = true;
    }
}

/// How a theme's properties could not be opened, as the Portal is told.
fn property_failure_of(rejection: &ThemeRejection) -> PropertiesFailure {
    match rejection {
        ThemeRejection::NothingSelected | ThemeRejection::FolderMissing { .. } => PropertiesFailure::NotFound,
        ThemeRejection::TypeNotPlayable { .. } => PropertiesFailure::NoProperties,
        _ => PropertiesFailure::Unreadable,
    }
}

/// What a property request resolves to: the theme's folder on disk and which working copy it has.
fn resolve_properties(
    folder: &str,
    env: &PropertyEnv<'_>,
) -> Result<(PathBuf, properties::PropertiesKind), PropertiesFailure> {
    let root = env.data_root.ok_or(PropertiesFailure::Unreadable)?;
    let theme = check_selected(
        &env.host.settings().library_location(root),
        folder,
        &app_version(),
        PLAYABLE,
    )
    .map_err(|rejection| property_failure_of(&rejection))?;
    // The engine that plays the theme, else the one its type is set to: it decides which working copy there is.
    let engine = env.fleet.jobs.get(folder).map_or_else(
        || configured_engine(&env.host.settings().engine, theme.info.kind),
        |job| job.engine,
    );
    let kind = properties::kind_for(theme.info.kind, EngineId::from_legacy(engine), &theme.dir)
        .ok_or(PropertiesFailure::NoProperties)?;
    Ok((theme.dir, kind))
}

/// The view of the document of `folder` that was opened as blob `blob_id`.
fn properties_view(
    folder: &str,
    kind: properties::PropertiesKind,
    blob_id: u32,
    env: &PropertyEnv<'_>,
) -> PropertiesView {
    let live_on = env
        .fleet
        .slots_of(folder)
        .into_iter()
        .filter(|slot| env.running.contains(slot))
        .filter_map(|slot| env.fleet.slots.monitor_of(slot).map(str::to_owned))
        .collect();
    PropertiesView {
        folder: folder.to_owned(),
        kind: kind.suffix().to_owned(),
        blob_id,
        culture: env.host.settings().general.culture.clone(),
        live_on,
        engine: env.fleet.jobs.get(folder).map(|job| job.engine),
    }
}

/// Why a property document could not be made, as the Portal is told.
fn failure_of_open(error: OpenError) -> PropertiesFailure {
    match error {
        OpenError::NoProperties => PropertiesFailure::NoProperties,
        OpenError::Unreadable => PropertiesFailure::Unreadable,
    }
}

/// The answer to an OpenProperties request: the view and the document, or why not. It serves the working copies of the web
/// engines (Base, WebView, CefSharp) and of mpv (MpvPlayer); the set of Sucrose itself follows in a later plan. The
/// working copy is read again, so a second request is the editor's Refresh Interface.
fn open_properties(
    folder: &str,
    props: &mut PropertiesHost,
    env: &PropertyEnv<'_>,
) -> Result<(PropertiesView, Vec<u8>), PropertiesFailure> {
    let (theme_dir, kind) = resolve_properties(folder, env)?;
    let opened = props.refresh(folder, kind, &theme_dir).map_err(failure_of_open)?;
    Ok((properties_view(folder, kind, opened.blob_id, env), opened.bytes))
}

/// Sends the editor a document: the view and its blob chunks, or why it could not be made.
fn send_document(
    folder: &str,
    answer: Result<(PropertiesView, Vec<u8>), PropertiesFailure>,
    portals: &mut PortalRegistry,
) {
    match answer {
        Ok((view, bytes)) => {
            tracing::info!(%folder, bytes = bytes.len(), "properties opened");
            let chunks = blob::property_chunks(view.blob_id, &bytes);
            portals.send(PortalEvent::Properties(view));
            for chunk in chunks {
                portals.send(chunk);
            }
        }
        Err(reason) => {
            tracing::info!(%folder, ?reason, "properties could not be opened");
            portals.send(PortalEvent::PropertiesFailed {
                folder: folder.to_owned(),
                reason,
            });
        }
    }
}

/// Tells every running renderer of `folder`'s theme about one control.
fn apply_to_renderers(folder: &str, key: &str, control: &str, env: &PropertyEnv<'_>) {
    let slots: Vec<u8> = env
        .fleet
        .slots_of(folder)
        .into_iter()
        .filter(|slot| env.running.contains(slot))
        .collect();
    let message = ToRenderer::ApplyProperty {
        key: key.to_owned(),
        control: control.to_owned(),
    };
    for slot in slots {
        send_to(env.renderers, slot, &message);
    }
}

/// The document that was made again (Restore Default, Delete Copy) goes to the editor.
fn send_recreated(
    folder: &str,
    kind: properties::PropertiesKind,
    recreated: properties::Recreated,
    env: &PropertyEnv<'_>,
    portals: &mut PortalRegistry,
) {
    let view = properties_view(folder, kind, recreated.opened.blob_id, env);
    send_document(folder, Ok((view, recreated.opened.bytes)), portals);
}

/// Restore Default: the source replaces the working copy at once and a running wallpaper gets every value.
fn restore_properties(folder: &str, props: &mut PropertiesHost, env: &PropertyEnv<'_>, portals: &mut PortalRegistry) {
    let made = resolve_properties(folder, env).and_then(|(theme_dir, kind)| {
        props
            .restore(folder, kind, &theme_dir)
            .map(|recreated| (kind, recreated))
            .map_err(failure_of_open)
    });
    match made {
        Ok((kind, recreated)) => {
            for (key, control) in &recreated.controls {
                apply_to_renderers(folder, key, control, env);
            }
            tracing::info!(%folder, controls = recreated.controls.len(), "the properties were restored to their defaults");
            send_recreated(folder, kind, recreated, env, portals);
        }
        Err(reason) => send_document(folder, Err(reason), portals),
    }
}

/// Delete Copy: the working copy is deleted and made again from its source, and the theme's renderers start again on it.
/// Requests are handled one at a time, so a change that follows lands in the new copy.
fn delete_property_copy(
    folder: &str,
    props: &mut PropertiesHost,
    env: &mut PropertyEnv<'_>,
    portals: &mut PortalRegistry,
) {
    let made = resolve_properties(folder, env).and_then(|(theme_dir, kind)| {
        props
            .delete_copy(folder, kind, &theme_dir)
            .map(|recreated| (kind, recreated))
            .map_err(failure_of_open)
    });
    let (kind, recreated) = match made {
        Ok(made) => made,
        Err(reason) => return send_document(folder, Err(reason), portals),
    };
    // The renderers close and come back on the new copy: the job is built again, which also reads the settings as saved now.
    if env.fleet.jobs.contains_key(folder)
        && let Some(root) = env.data_root
    {
        let settings = env.host.settings();
        let job = plan_for(
            &settings.library_location(root),
            folder,
            &settings.engine,
            settings.backgroundog.pause,
            settings.portal.theme_mode,
            &settings.general.user_agent,
            &env.fleet.engines,
        );
        match job {
            Ok(job) => {
                let closed = env.fleet.restart_with(job, env.renderers).len();
                tracing::info!(%folder, renderers = closed, "the wallpaper restarts on the new working copy");
            }
            Err(reason) => tracing::warn!(%folder, %reason, "the wallpaper could not be restarted after Delete Copy"),
        }
    }
    send_recreated(folder, kind, recreated, env, portals);
}

/// Tells the Portal how a file action ended.
fn send_file_result(folder: &str, key: &str, outcome: PropertyFileOutcome, portals: &mut PortalRegistry) {
    portals.send(PortalEvent::PropertyFileResult {
        folder: folder.to_owned(),
        key: key.to_owned(),
        outcome,
    });
}

/// After a file was added or deleted: the control holds `value`, the renderers get the control (which lists its files
/// again) and the editor gets the document with the new list.
fn files_changed(
    (folder, key): (&str, &str),
    value: &str,
    outcome: PropertyFileOutcome,
    props: &mut PropertiesHost,
    env: &PropertyEnv<'_>,
    portals: &mut PortalRegistry,
    now: Instant,
) {
    if let Some(control) = props.file_chosen(folder, key, value, now) {
        apply_to_renderers(folder, key, &control, env);
    }
    send_file_result(folder, key, outcome, portals);
    send_document(folder, open_properties(folder, props, env), portals);
}

/// The copy of a picked file finished on its worker.
fn finish_file_add(
    (folder, key): (&str, &str),
    result: Result<String, PropertyFileOutcome>,
    props: &mut PropertiesHost,
    env: &PropertyEnv<'_>,
    portals: &mut PortalRegistry,
    now: Instant,
) {
    match result {
        Ok(name) => files_changed(
            (folder, key),
            &name,
            PropertyFileOutcome::Added,
            props,
            env,
            portals,
            now,
        ),
        Err(outcome) => send_file_result(folder, key, outcome, portals),
    }
}

/// Handles one request of the Portal's properties editor (PROP-02). A change is checked against the working copy by the
/// host and then sent to every renderer of that theme; the working copy is written by the host's timer.
fn handle_property_request(
    request: PortalRequest,
    props: &mut PropertiesHost,
    env: &mut PropertyEnv<'_>,
    portals: &mut PortalRegistry,
    now: Instant,
) {
    // A change is written later by the host's timer, which refreshes the assignments itself; every other request can
    // have made, written, restored or deleted a copy now (WR-01).
    let writes_now = !matches!(request, PortalRequest::ChangeProperty { .. });
    match request {
        PortalRequest::OpenProperties { folder } => {
            send_document(&folder, open_properties(&folder, props, env), portals)
        }
        PortalRequest::ChangeProperty { folder, key, control } => match props.change(&folder, &key, &control, now) {
            Ok(applied) => apply_to_renderers(&folder, &key, &applied, env),
            // The control is never logged: it can hold a password.
            Err(refusal) => tracing::info!(%folder, key = %key, ?refusal, "a property change was refused"),
        },
        PortalRequest::CloseProperties { folder } => {
            if let Some(result) = props.close(&folder) {
                log_property_writes(vec![(folder, result)]);
            }
        }
        PortalRequest::RestoreProperties { folder } => restore_properties(&folder, props, env, portals),
        PortalRequest::DeletePropertyCopy { folder } => delete_property_copy(&folder, props, env, portals),
        PortalRequest::AddPropertyFile { folder, key, path } => {
            let target = props.file_target(&folder, &key);
            match target {
                Some(target) if path.len() <= MAX_PATH_TEXT => {
                    // The copy can be big: a worker does it and the loop goes on (T-04-118).
                    let worker = env.notifier.clone();
                    let (worker_folder, worker_key) = (folder.clone(), key.clone());
                    let started = thread::Builder::new().name("property-file".to_owned()).spawn(move || {
                        let result = properties::add_file(&target, Path::new(&path));
                        worker.send(Event::PropertyFile {
                            folder: worker_folder,
                            key: worker_key,
                            result,
                        });
                    });
                    if let Err(error) = started {
                        tracing::warn!(%error, "the file copy could not be started");
                        send_file_result(&folder, &key, PropertyFileOutcome::AccessDenied, portals);
                    }
                }
                _ => send_file_result(&folder, &key, PropertyFileOutcome::Refused, portals),
            }
        }
        PortalRequest::DeletePropertyFile { folder, key, file } => {
            let Some(target) = props.file_target(&folder, &key) else {
                return send_file_result(&folder, &key, PropertyFileOutcome::Refused, portals);
            };
            let before = target.list();
            match properties::delete_file(&target, &file) {
                Ok(()) => {
                    let current = props.file_value(&folder, &key).unwrap_or_default();
                    let value = properties::value_after_delete(&current, &file, &before, &target.list());
                    files_changed(
                        (&folder, &key),
                        &value,
                        PropertyFileOutcome::Deleted,
                        props,
                        env,
                        portals,
                        now,
                    );
                }
                Err(outcome) => send_file_result(&folder, &key, outcome, portals),
            }
        }
        PortalRequest::EditorClosed => log_property_writes(props.close_all()),
        _ => {}
    }
    if writes_now {
        env.fleet.refresh_working_copies();
    }
}

/// How long the shutdown worker waits, after the renderers are gone, for the worker that puts the Windows picture back
/// (DESK-09). The restore is one read of the shell and one set for each monitor that shows a thumbnail, and it runs
/// while the renderers close (up to [`SHUTDOWN_GRACE`]), so this is what a slow shell gets on top of that; a shell that
/// hangs holds the exit for this long and no longer. Chosen, not measured: no agent may write the real desktop picture.
/// The wait for a startup request is four times as long because that one waits for a person at a prompt. The same bound
/// holds for the desktop icons of macOS (D-23), whose preference is written before Finder is restarted.
const OS_PICTURE_EXIT_WAIT: Duration = Duration::from_secs(5);

/// Waits until the service loop and the desktop icons keeper let go of `done` (no job of the Windows picture runs any more
/// and the icons are given back), for at most `wait`. `false`, with a warning, when that did not happen in time: the exit
/// goes on without it and the worker ends with the process.
fn wait_for_os_picture(done: &Receiver<()>, wait: Duration) -> bool {
    match done.recv_timeout(wait) {
        Err(RecvTimeoutError::Timeout) => {
            tracing::warn!(
                waited_s = wait.as_secs(),
                "the desktop was not put back in time, the service exits without waiting for it"
            );
            false
        }
        // The loop dropped its end, or is gone itself: nothing is left to wait for.
        Ok(()) | Err(RecvTimeoutError::Disconnected) => true,
    }
}

/// Closes every renderer on a worker thread, so the message loop (and with it the tray) stays responsive while a
/// renderer takes its time (T-02-20). `os_picture_done` is let go by the service loop once the Windows picture is put back,
/// and on macOS by the desktop icons keeper once the icons are (or nothing was to put back): the worker waits for it,
/// bounded by [`OS_PICTURE_EXIT_WAIT`], before it repaints the desktop, so the repaint never applies a thumbnail again,
/// and before it reports the end of the shutdown, so the service does not exit in the middle of the restore.
fn start_shutdown(
    renderers: &SharedRenderers,
    supervisor: &Arc<Supervisor>,
    notifier: &Notifier,
    os_picture_done: Receiver<()>,
) {
    let renderers = Arc::clone(renderers);
    let supervisor = Arc::clone(supervisor);
    let notifier = notifier.clone();
    let started = thread::Builder::new().name("shutdown".to_owned()).spawn({
        let notifier = notifier.clone();
        move || {
            let mut control = {
                let mut state = lock(&renderers);
                state.closing = true;
                supervisor.begin_shutdown();
                ProcessRenderers {
                    supervisor,
                    connections: std::mem::take(&mut state.connections),
                }
            };
            let had_renderers = !control.slots().is_empty();
            shutdown(&mut control, SHUTDOWN_GRACE);
            wait_for_os_picture(&os_picture_done, OS_PICTURE_EXIT_WAIT);
            if had_renderers {
                // The renderers' surfaces are gone: make the shell paint the normal wallpaper again.
                sucrose_platform::refresh_desktop();
            }
            notifier.send(Event::ShutdownDone);
        }
    });
    if let Err(error) = started {
        // Without the worker nothing can wait for the children, so leave at once: the OS ends children that hold a
        // connection to a dead service when they notice the close.
        tracing::error!(%error, "cannot start the shutdown thread, exiting without waiting for the renderers");
        notifier.send(Event::ShutdownDone);
    }
}

/// What shutdown needs from the renderers, as a trait so the order of the steps can be tested.
trait RendererControl {
    /// The slots of the renderers that were started.
    fn slots(&self) -> Vec<u8>;
    /// Asks the renderer to stop; best effort.
    fn close(&mut self, slot: u8);
    /// Waits up to `timeout` for the renderer to be gone; `true` if it is.
    fn wait_exit(&mut self, slot: u8, timeout: Duration) -> bool;
    /// Stops the renderer by force.
    fn kill(&mut self, slot: u8);
}

/// Asks every renderer to close, gives them `grace` in total to leave, then kills only the ones still alive.
fn shutdown(control: &mut impl RendererControl, grace: Duration) {
    let slots = control.slots();
    for slot in &slots {
        control.close(*slot);
    }
    let deadline = Instant::now() + grace;
    let mut survivors = Vec::new();
    for slot in slots {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !control.wait_exit(slot, remaining) {
            survivors.push(slot);
        }
    }
    for slot in survivors {
        tracing::warn!(slot, "a renderer did not leave in time, stopping it");
        control.kill(slot);
    }
}

/// The real renderers: only the processes this service spawned are ever touched (D-14).
struct ProcessRenderers {
    supervisor: Arc<Supervisor>,
    connections: HashMap<u8, Link>,
}

impl RendererControl for ProcessRenderers {
    fn slots(&self) -> Vec<u8> {
        self.supervisor.slots()
    }

    fn close(&mut self, slot: u8) {
        match self.connections.get(&slot) {
            Some(link) => {
                if link.offer(ToRenderer::Close) == Offer::Failed {
                    tracing::warn!(slot, "cannot send Close to a renderer");
                }
            }
            None => tracing::debug!(slot, "no connection to send Close to, the renderer is still starting"),
        }
    }

    fn wait_exit(&mut self, slot: u8, timeout: Duration) -> bool {
        self.supervisor.wait_exit(slot, timeout)
    }

    fn kill(&mut self, _slot: u8) {
        // Only the renderers that ignored Close are left when this runs, so ending the job ends exactly those.
        self.supervisor.kill_survivors();
    }
}

/// The timer that looks at the endpoint files first; none where there is nothing to keep.
fn endpoint_first_timer(keeper: Option<&EndpointKeeper>) -> Option<TimerCommand> {
    keeper.map(|_| TimerCommand::Arm {
        id: ENDPOINT_TIMER,
        ms: ENDPOINT_FIRST_MS,
    })
}

/// What a check of the endpoint files leaves to do ([`EndpointKeeper::check`]): a listener that was bound again is handed
/// to `accept`, and a state that cannot be repaired is warned about once, not every hour (`warned`).
fn keep_endpoint(
    checked: Result<Checked, IpcError>,
    accept: impl FnOnce(Listener) -> std::io::Result<()>,
    warned: &mut bool,
) {
    match checked {
        Ok(Checked::Fresh) => tracing::debug!("the service endpoint files are kept"),
        Ok(Checked::Rebound(listener)) => match accept(listener) {
            Ok(()) => tracing::info!("the service endpoint was missing and is bound again"),
            Err(error) => tracing::warn!(%error, "the service endpoint is bound again, but nothing accepts on it"),
        },
        Ok(Checked::LockRenewed) => tracing::info!("the lock of the service endpoint was missing and is taken again"),
        Ok(Checked::AnotherService) => {
            if !std::mem::replace(warned, true) {
                tracing::warn!("another Sucrose holds the service endpoint now, it is left alone");
            }
        }
        Err(error) => {
            if !std::mem::replace(warned, true) {
                tracing::warn!(%error, "the service endpoint cannot be kept");
            }
        }
    }
}

/// Starts a thread that accepts on `listener`: one at the start, and one more for each listener that a lost socket is
/// bound with again. An earlier one waits on its socket, which no client can reach any more.
fn start_accepting(listener: Listener, accept: Accept) -> std::io::Result<()> {
    thread::Builder::new()
        .name("ipc-accept".to_owned())
        .spawn(move || accept_loop(&listener, &accept))
        .map(drop)
}

/// What the accept thread and the reader threads need.
#[derive(Clone)]
struct Accept {
    renderers: SharedRenderers,
    supervisor: Arc<Supervisor>,
    assignments: SharedAssignments,
    notifier: Notifier,
}

/// Accepts connections and gives each one a reader thread.
fn accept_loop(listener: &Listener, accept: &Accept) {
    const MAX_FAILURES: u32 = 10;
    let mut failures = 0;
    while failures < MAX_FAILURES {
        match listener.accept() {
            Ok(connection) => {
                failures = 0;
                let renderers = Arc::clone(&accept.renderers);
                let supervisor = Arc::clone(&accept.supervisor);
                let assignments = Arc::clone(&accept.assignments);
                let notifier = accept.notifier.clone();
                let started = thread::Builder::new()
                    .name("ipc-reader".to_owned())
                    .spawn(move || read_connection(connection, &renderers, &supervisor, &assignments, &notifier));
                if let Err(error) = started {
                    tracing::warn!(%error, "cannot start a reader thread, dropping the connection");
                }
            }
            Err(error) => {
                failures += 1;
                tracing::warn!(%error, failures, "accepting a connection failed");
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
    tracing::error!("accepting connections keeps failing, the service accepts no more renderers");
}

/// The message that puts a renderer's surface where its assignment says now. `before` is the picture the renderer was
/// told last. While it had none and has none this is `SetRect`, all that a Windows renderer is ever sent; a picture that
/// comes, moves or goes needs `SetPicture` (D-075).
fn place_message(before: Option<[i32; 4]>, rect: [i32; 4], picture: Option<[i32; 4]>) -> ToRenderer {
    match (before, picture) {
        (None, None) => ToRenderer::SetRect(rect),
        _ => ToRenderer::SetPicture { rect, picture },
    }
}

/// What the service sends a renderer that connected between its Hello reply and the registration of its writer, when its
/// stored assignment moved in that gap.
#[derive(Debug, PartialEq, Eq)]
struct HelloCatchUp {
    /// A `SetRect` or `SetPicture` ([`place_message`]) with the stored rectangle and picture.
    set_rect: bool,
    /// A `LoadSource` with the stored source, settings, working copy and theme folder.
    load_source: bool,
}

/// Decides the catch-up for a renderer that was answered with `sent` while the stored assignment is now `current`.
///
/// A Use (D-26) that came in the gap changes the source or the settings, and the renderer must play the new theme. A
/// working copy that appeared or vanished (the editor's first flush) or a changed theme folder changes only the
/// property set, and only an engine that loads in place has anything to apply for it (`apply_theme_set`): a CEF or
/// WebView2 renderer answers `LoadSource` with Unsupported and would exit as a failed start (WR-27), and it reads its
/// property calls from the copy on its own. The renderer keeps a video that plays the same file and settings running
/// when only the set differs.
fn hello_catch_up(sent: &Assignment, current: &Assignment) -> HelloCatchUp {
    let used = current.source != sent.source || current.settings != sent.settings;
    let set_changed = current.properties != sent.properties || current.theme_dir != sent.theme_dir;
    HelloCatchUp {
        set_rect: current.rect != sent.rect || current.picture != sent.picture,
        load_source: used || (set_changed && loads_in_place(sent.engine, current.engine)),
    }
}

/// The first message of a connection, which says who the peer is (D-033). A peer that closes without one is not worth a
/// warning: a login start (06-23) only looks whether the service answers.
fn first_message(connection: &mut Connection) -> Option<ToService> {
    match connection.recv() {
        Ok(message) => Some(message),
        Err(IpcError::Closed) => {
            tracing::debug!("a connection closed without a message");
            None
        }
        Err(error) => {
            tracing::warn!(%error, "dropping a connection whose first message is not valid");
            None
        }
    }
}

/// Reads one connection until it ends. Whatever goes wrong here ends this connection only.
fn read_connection(
    mut connection: Connection,
    renderers: &Mutex<Renderers>,
    supervisor: &Supervisor,
    assignments: &Mutex<HashMap<u8, Assignment>>,
    notifier: &Notifier,
) {
    let Some(first) = first_message(&mut connection) else {
        return;
    };
    // The first message says which kind of peer this is (D-033); a renderer's Hello continues below.
    match &first {
        ToService::PortalHello {
            portal_protocol_version,
            pid,
            ..
        } => {
            serve_portal(connection, notifier, *portal_protocol_version, *pid);
            return;
        }
        ToService::Launch(launch) => {
            serve_launcher(connection, notifier, *launch);
            return;
        }
        _ => {}
    }
    let (accepted, closing) = {
        let state = lock(renderers);
        let connected: HashSet<u8> = state.connections.keys().copied().collect();
        (accept_hello(&supervisor.pids(), &connected, &first), state.closing)
    };
    let slot = match accepted {
        Ok(slot) => slot,
        Err(refusal) => {
            tracing::warn!(%refusal, "refusing a connection");
            return;
        }
    };
    let ToService::Hello { pid, .. } = &first else {
        return;
    };
    let pid = *pid;
    // The renderer waits for this message; without a job for its slot, or once shutdown has begun, it has nothing
    // to do, so it is told to stop.
    let assignment = lock_assignments(assignments).get(&slot).cloned();
    let reply = match assignment {
        Some(assignment) if !closing => ToRenderer::Assign(assignment),
        _ => ToRenderer::Close,
    };
    if let Err(error) = connection.send(&reply) {
        tracing::warn!(%error, slot, "cannot answer the Hello");
        return;
    }
    match &reply {
        ToRenderer::Assign(assignment) => tracing::info!(
            slot,
            monitor = %assignment.monitor,
            rect = ?assignment.rect,
            "Hello answered with an Assign"
        ),
        ToRenderer::Close => tracing::warn!(slot, "no assignment for this slot, the renderer was told to close"),
        // The reply to a Hello is only ever an Assign or a Close.
        _ => {}
    }
    if !register_writer(renderers, slot, pid, &mut connection) {
        return;
    }
    if matches!(reply, ToRenderer::Assign(_)) {
        send_role(renderers, slot);
    }
    // A change that came between the reply and the registration found no connection to send to: catch up.
    if let ToRenderer::Assign(sent) = &reply {
        // The assignments lock is released before the send takes the renderers lock.
        let current = lock_assignments(assignments).get(&slot).cloned();
        match current {
            // Through the registered writer, under the lock every other sender takes (WR-12).
            Some(current) => {
                let catch_up = hello_catch_up(sent, &current);
                if catch_up.set_rect {
                    let message = place_message(sent.picture, current.rect, current.picture);
                    send_to(renderers, slot, &message);
                }
                if catch_up.load_source {
                    send_to(
                        renderers,
                        slot,
                        &ToRenderer::LoadSource {
                            source: current.source,
                            settings: current.settings,
                            properties: current.properties,
                            theme_dir: current.theme_dir,
                        },
                    );
                }
            }
            None => {
                send_to(renderers, slot, &ToRenderer::Close);
            }
        }
    }
    if !notifier.send(Event::Renderer {
        slot,
        pid,
        message: first,
    }) {
        return;
    }
    loop {
        match connection.recv::<ToService>() {
            // The clock goes straight from this thread to the followers: it is frequent and changes no status.
            Ok(ToService::Clock(tick)) => relay_clock(renderers, slot, tick),
            Ok(message) => {
                if !notifier.send(Event::Renderer { slot, pid, message }) {
                    return;
                }
            }
            Err(IpcError::Closed) => {
                tracing::info!("a renderer disconnected");
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "dropping a connection after an invalid message");
                return;
            }
        }
    }
}

/// What a launcher's first message asks the main thread to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaunchRoute {
    /// Open the Portal (or bring it to the front), on a page when given.
    OpenPortal {
        /// The page to show.
        page: Option<PortalPage>,
    },
    /// Close every Sucrose application for the setup's install (05-103).
    CloseForUpdate,
    /// A login start found this service: the start entry ran (D-079). No answer.
    LoginStart,
    /// A message that is not a request: the connection is dropped.
    Unexpected,
}

/// Maps a launcher's first message to what the main thread does with it; sends and writes nothing.
fn launch_route(launch: Launch) -> LaunchRoute {
    match launch {
        Launch::OpenPortal { page } => LaunchRoute::OpenPortal { page },
        Launch::CloseForUpdate => LaunchRoute::CloseForUpdate,
        Launch::LoginStart => LaunchRoute::LoginStart,
        Launch::ForegroundGranted { .. } => LaunchRoute::Unexpected,
    }
}

/// The answer to the setup's close request: `Closing` (also when the service is already quitting), or `Refused` while a library
/// move runs, which keeps the service open as the tray's exit item does.
fn setup_close_reply(quitting: bool, library_moving: bool) -> LaunchReply {
    match (quitting, library_moving) {
        (_, true) => LaunchReply::Refused {
            reason: "a library move is under way".to_owned(),
        },
        // Already quitting: the close is under way, which is what the setup waits for.
        (_, false) => LaunchReply::Closing,
    }
}

/// How long a launcher waits for the service's answer; the main thread answers at once, so a longer wait means it is
/// busy shutting down.
const LAUNCH_REPLY_WAIT: Duration = Duration::from_secs(5);

/// Serves one launcher's connection: hands its request to the main thread and writes the answer back. The connection
/// ends with the launcher.
fn serve_launcher(mut connection: Connection, notifier: &Notifier, launch: Launch) {
    let (reply, answer) = crossbeam_channel::bounded(1);
    let (writing, written) = crossbeam_channel::bounded(0);
    let sent = match launch_route(launch) {
        LaunchRoute::OpenPortal { page } => notifier.send(Event::Launch { page, reply }),
        LaunchRoute::CloseForUpdate => notifier.send(Event::SetupClose { reply, written }),
        // The login start does not wait for an answer.
        LaunchRoute::LoginStart => {
            notifier.send(Event::LoginStart);
            return;
        }
        LaunchRoute::Unexpected => {
            tracing::warn!("a launcher started with a foreground grant instead of a request, dropping the connection");
            return;
        }
    };
    if !sent {
        return;
    }
    let reply = write_answer(&mut connection, &answer, writing);
    // A launcher that found the Portal open passes the foreground right on and expects it to come to the front.
    if matches!(reply, Some(LaunchReply::PortalRunning { .. })) {
        read_foreground_grant(&mut connection, notifier);
    }
}

/// Waits for the main thread's `answer` and writes it to the launcher; `None` when it cannot be written. `writing` is let
/// go once that is over, either way.
fn write_answer(
    connection: &mut Connection,
    answer: &Receiver<LaunchReply>,
    writing: Sender<()>,
) -> Option<LaunchReply> {
    let reply = answer
        .recv_timeout(LAUNCH_REPLY_WAIT)
        .unwrap_or_else(|_| LaunchReply::Refused {
            reason: "the service did not answer in time".to_owned(),
        });
    let sent = connection.send(&reply);
    drop(writing);
    if let Err(error) = sent {
        tracing::warn!(%error, "cannot answer a launcher");
        return None;
    }
    Some(reply)
}

/// How long the end of the service waits for the answers it still owes ([`answers_written`]). Writing one takes no time once
/// its thread runs; a launcher that reads nothing holds the exit no longer than this.
const ANSWER_EXIT_WAIT: Duration = Duration::from_secs(2);

/// How long the end of the service waits for the thread that takes the tap of a Mac's sound down: the calls of a teardown
/// took 4 to 8 ms together on the hosted Macs, 220 ms at most (06-54), and one that hangs is not waited for.
const AUDIO_EXIT_WAIT: Duration = Duration::from_millis(300);

/// Waits until every answer in `due` is written ([`write_answer`]), at most `limit` for all of them; whether they are.
fn answers_written(due: &[Receiver<()>], limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    // Nothing is ever sent: the other end is only let go.
    due.iter()
        .all(|written| written.recv_deadline(deadline) == Err(RecvTimeoutError::Disconnected))
}

/// Reads the one message that follows a refusal or a `PortalRunning` answer: the foreground grant. The Portal that is
/// open is told to come to the front. Anything else, or a peer that leaves without it, changes nothing.
fn read_foreground_grant(connection: &mut Connection, notifier: &Notifier) {
    match connection.recv::<ToService>() {
        Ok(ToService::Launch(Launch::ForegroundGranted { page })) => {
            notifier.send(Event::PortalFocus { page });
        }
        Ok(_) => tracing::debug!("a peer sent something else instead of the foreground grant, ignored"),
        Err(IpcError::Closed) => tracing::debug!("a peer left without passing on the foreground"),
        Err(error) => tracing::debug!(%error, "cannot read the foreground grant"),
    }
}

/// Numbers the Portal connections, so an event is never attributed to another connection that claims the same pid.
static NEXT_PORTAL_CONNECTION: AtomicU64 = AtomicU64::new(1);

/// Serves one Portal's connection: hands its writer to the main thread, which decides whether it is the one Portal,
/// then forwards its requests until it goes. Whatever goes wrong here ends this connection only (T-03-14).
fn serve_portal(mut connection: Connection, notifier: &Notifier, version: u16, pid: u32) {
    let id = NEXT_PORTAL_CONNECTION.fetch_add(1, Ordering::Relaxed);
    let link = match connection
        .try_clone()
        .map_err(|error| error.to_string())
        .and_then(|clone| PortalLink::for_connection(id, pid, clone).map_err(|error| error.to_string()))
    {
        Ok(link) => link,
        Err(error) => {
            tracing::warn!(%error, "cannot keep a write handle for a portal");
            return;
        }
    };
    let (turned_away, verdict) = crossbeam_channel::bounded(1);
    if !notifier.send(Event::PortalConnected {
        link,
        version,
        turned_away,
    }) {
        return;
    }
    // A Portal that is not the one open passes the foreground right on before it exits; the one open focuses then.
    if verdict.recv_timeout(LAUNCH_REPLY_WAIT).unwrap_or(false) {
        read_foreground_grant(&mut connection, notifier);
        notifier.send(Event::PortalGone { connection: id });
        return;
    }
    loop {
        match connection.recv::<PortalRequest>() {
            Ok(request) => {
                if !notifier.send(Event::Portal {
                    connection: id,
                    request,
                }) {
                    return;
                }
            }
            Err(IpcError::Closed) => break,
            Err(error) => {
                tracing::warn!(%error, "dropping a portal connection after an invalid message");
                break;
            }
        }
    }
    notifier.send(Event::PortalGone { connection: id });
}

/// Remembers the write side of a renderer's connection so shutdown can send Close while this thread is blocked
/// reading. When shutdown began in the meantime, the Close goes out right here instead. `false` when the connection
/// must not be served: its write handle cannot be kept, or another renderer got the slot first (a slot's connection is
/// never replaced).
fn register_writer(renderers: &Mutex<Renderers>, slot: u8, pid: u32, connection: &mut Connection) -> bool {
    let writer = match connection
        .try_clone()
        .map_err(|error| error.to_string())
        .and_then(|clone| Link::for_connection(slot, pid, clone).map_err(|error| error.to_string()))
    {
        Ok(writer) => writer,
        Err(error) => {
            tracing::warn!(%error, slot, "cannot keep a write handle for a renderer");
            return false;
        }
    };
    let mut state = lock(renderers);
    if state.closing {
        drop(state);
        if let Err(error) = connection.send(&ToRenderer::Close) {
            tracing::warn!(%error, slot, "cannot send Close to a renderer");
        }
        true
    } else if let Entry::Vacant(vacant) = state.connections.entry(slot) {
        vacant.insert(writer);
        true
    } else {
        drop(state);
        tracing::warn!(
            slot,
            "refusing a second connection for a slot that already has a renderer"
        );
        false
    }
}

/// Tells the renderer of `slot` whether it is the master clock or a follower, through the connection kept for the
/// service's own sends so that it cannot interleave with another message.
fn send_role(renderers: &Mutex<Renderers>, slot: u8) {
    let state = lock(renderers);
    let role = if state.master_of(slot) == Some(slot) {
        Role::Master
    } else {
        Role::Follower
    };
    if let Some(link) = state.connections.get(&slot) {
        match link.offer(ToRenderer::SetRole(role)) {
            Offer::Failed => tracing::warn!(slot, "cannot send the role to a renderer"),
            Offer::Queued | Offer::Dropped => tracing::info!(slot, ?role, "role sent to a renderer"),
        }
    }
}

/// Which slots get a clock reading that the renderer of `from` published: every other connected renderer when
/// `from` is the master, nobody otherwise (T-02-30).
fn clock_targets(master: Option<u8>, from: u8, connected: impl IntoIterator<Item = u8>) -> Vec<u8> {
    if master != Some(from) {
        return Vec::new();
    }
    let mut targets: Vec<u8> = connected.into_iter().filter(|slot| *slot != from).collect();
    targets.sort_unstable();
    targets
}

/// Hands the master's clock reading to the followers; a reading from any other renderer is ignored.
fn relay_clock(renderers: &Mutex<Renderers>, from: u8, tick: ClockTick) {
    let state = lock(renderers);
    let master = state.master_of(from);
    if master != Some(from) {
        tracing::debug!(
            slot = from,
            "ignoring a clock reading from a renderer that is not the master"
        );
        return;
    }
    // Only the renderers that play the same theme follow this clock (T-04-92).
    let targets = clock_targets(master, from, state.group_mates(from));
    for slot in targets {
        if let Some(link) = state.connections.get(&slot) {
            match link.offer(ToRenderer::Clock(tick)) {
                Offer::Queued => {}
                Offer::Dropped => tracing::debug!(slot, "a renderer is behind, a clock reading was skipped"),
                Offer::Failed => tracing::warn!(slot, "cannot send the clock to a renderer"),
            }
        }
    }
}

/// The monitor whose renderer is the master clock (D-030). `current` is the monitor of the present master and
/// `playing` the monitors whose renderer shows its first frame. The master is sticky: the present one keeps the role
/// while its monitor is still among `playing`, so plugging a monitor, even one that becomes the primary, never moves
/// the clock or the audio. With no master, or when the master's monitor is gone or its renderer stopped, the primary
/// monitor among `playing` takes over, else the lowest device name.
fn choose_master(current: Option<&str>, playing: &[MonitorInfo]) -> Option<String> {
    if let Some(current) = current
        && playing.iter().any(|monitor| monitor.id == current)
    {
        return Some(current.to_owned());
    }
    playing
        .iter()
        .find(|monitor| monitor.primary)
        .or_else(|| playing.iter().min_by(|a, b| a.id.cmp(&b.id)))
        .map(|monitor| monitor.id.clone())
}

/// What changes for the renderers when the master moves from `old` to `new`: the new master is told to take the audio
/// at `volume`, and the old one, if it still has a monitor (`active`), goes back to following.
fn role_changes(old: Option<u8>, new: Option<u8>, active: &[u8], volume: u8) -> Vec<(u8, ToRenderer)> {
    let Some(new) = new else {
        return Vec::new();
    };
    if old == Some(new) {
        return Vec::new();
    }
    let mut changes = vec![
        (new, ToRenderer::SetRole(Role::Master)),
        (new, ToRenderer::SetVolume(volume)),
    ];
    if let Some(old) = old.filter(|slot| active.contains(slot)) {
        changes.push((old, ToRenderer::SetRole(Role::Follower)));
    }
    changes
}

/// What the main thread does about a report that still counts.
#[derive(Debug, PartialEq, Eq)]
struct ReportEffect {
    /// The report says the renderer shows its first frame: it may become the master clock.
    first_frame: bool,
    /// The new status, `None` when the report changes nothing.
    status: Option<Status>,
}

/// Who holds a report's slot when the report is handled.
struct SlotState<'a> {
    /// The process whose connection the slot holds.
    link_pid: Option<u32>,
    /// The processes the supervisor runs (pid to slot).
    running: &'a HashMap<u32, u8>,
    /// The slot belongs to a connected monitor and the service has not closed its renderer.
    assigned: bool,
}

/// Decides what a report of process `pid` on `slot` does, or `None` when it is dropped. `holder` says who holds the
/// slot (see [`SlotState`]). A renderer registers its connection before its first report is queued and the
/// connection goes when the renderer ended, so:
/// - a report of a renderer that was replaced (another connection, or another process runs for the slot) is dropped;
/// - a report for a slot whose monitor was removed, or whose renderer the service closed, is dropped, whether
///   or not the renderer is still connected: the single tray status must not say "no wallpaper" while the other
///   monitors play (WR-19);
/// - a report of a renderer that is gone and has no replacement can still be its last word: `Failed` is the one
///   report a renderer sends right before it ends, and its exit may be handled first (two threads feed the channel),
///   so it is kept (WR-18). A late `Playing` would claim a wallpaper nobody shows and is dropped (WR-15).
fn handle_report(
    status: &Status,
    holder: &SlotState<'_>,
    slot: u8,
    pid: u32,
    message: &ToService,
    current: Option<Current<'_>>,
) -> Option<ReportEffect> {
    let replaced = holder.link_pid.is_some_and(|current| current != pid)
        || exit_is_stale(holder.running, slot, pid)
        || !holder.assigned;
    let late = holder.link_pid != Some(pid);
    if replaced || (late && matches!(message, ToService::Playing)) {
        return None;
    }
    // The restart budget's verdict stays when the last words of the renderer that spent it arrive after its exit:
    // the status already says the monitor gets no more renderers.
    let kept = late && matches!(message, ToService::Failed { .. }) && matches!(status, Status::RendererStopped { .. });
    Some(ReportEffect {
        first_frame: matches!(message, ToService::Playing),
        status: if kept { None } else { status.after(message, current) },
    })
}

/// The status after a renderer ended and `decision` was taken: a restart keeps a failed start's reason, a spent budget
/// names the monitor and why (WR-17). `None` when nothing changes.
fn status_after_exit(
    status: &Status,
    decision: Decision,
    class: ExitClass,
    current: Option<Current<'_>>,
    monitor: String,
) -> Option<Status> {
    match decision {
        Decision::Leave => None,
        Decision::Restart(_) => status.restarting_after(class, current),
        Decision::GiveUp(exhausted) => Some(Status::RendererStopped {
            monitor,
            reason: status.stopped_reason(exhausted),
        }),
    }
}

/// Removes the `playing` entry of `slot` when the renderer that ended was the one whose connection the slot held
/// (`old_link_removed`) and a replacement already runs: the entry is the old renderer's. `true` when an entry was
/// removed, so that the master has to be elected again.
fn forget_replaced_playing(playing: &mut HashSet<u8>, slot: u8, old_link_removed: bool) -> bool {
    old_link_removed && playing.remove(&slot)
}

/// Whether the end of process `pid` is that of a renderer that was replaced: another process (`running`, pid to slot)
/// already runs for `slot`.
fn exit_is_stale(running: &HashMap<u32, u8>, slot: u8, pid: u32) -> bool {
    running
        .iter()
        .any(|(other, other_slot)| *other_slot == slot && *other != pid)
}

/// Why the service refuses a renderer's Hello.
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The renderer speaks another protocol version.
    ProtocolVersion { got: u16, expected: u16 },
    /// The pid is not a process this service started.
    UnknownPid(u32),
    /// The pid was started for another slot than the one the Hello claims.
    WrongSlot { pid: u32, claimed: u8, started_for: u8 },
    /// A renderer is already connected for the claimed slot.
    AlreadyConnected(u8),
    /// The first message of a connection is not a Hello.
    NotHello,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ProtocolVersion { got, expected } => {
                write!(f, "the renderer speaks protocol {got}, this service speaks {expected}")
            }
            Self::UnknownPid(pid) => write!(f, "pid {pid} is not a renderer this service started"),
            Self::WrongSlot {
                pid,
                claimed,
                started_for,
            } => write!(
                f,
                "pid {pid} claims slot {claimed} but was started for slot {started_for}"
            ),
            Self::AlreadyConnected(slot) => write!(f, "slot {slot} already has a connected renderer"),
            Self::NotHello => write!(f, "the first message is not a Hello"),
        }
    }
}

/// Decides whether a connection's first message is acceptable and returns the renderer's slot. The slot is the one the
/// pid was started for, so a peer cannot claim another monitor's slot, and a slot that already has a connected renderer
/// is never taken over by a second Hello.
fn accept_hello(spawned: &HashMap<u32, u8>, connected: &HashSet<u8>, message: &ToService) -> Result<u8, Refusal> {
    let ToService::Hello {
        protocol_version,
        pid,
        slot,
    } = message
    else {
        return Err(Refusal::NotHello);
    };
    if *protocol_version != PROTOCOL_VERSION {
        return Err(Refusal::ProtocolVersion {
            got: *protocol_version,
            expected: PROTOCOL_VERSION,
        });
    }
    let Some(started_for) = spawned.get(pid).copied() else {
        return Err(Refusal::UnknownPid(*pid));
    };
    if started_for != *slot {
        return Err(Refusal::WrongSlot {
            pid: *pid,
            claimed: *slot,
            started_for,
        });
    }
    if connected.contains(slot) {
        return Err(Refusal::AlreadyConnected(*slot));
    }
    Ok(started_for)
}

/// What the settings and the selected theme lead to.
struct Plan {
    /// What the selected theme plays and how, when it is a wallpaper this build can play.
    job: Option<Job>,
    /// The jobs of the other themes the display assignments name, by folder name; a theme the gate refuses has none.
    others: BTreeMap<String, Job>,
    /// What the tray says before any renderer has reported.
    status: Status,
    /// General.json AppVisible: whether the tray exists at all (D-15).
    app_visible: bool,
    /// Whether the selected theme has a folder in the library. A theme the gate rejects still counts, like in the
    /// legacy Launcher (D-12).
    selected_exists: bool,
    /// The performance rules of Backgroundog.json: what each condition does to the wallpaper.
    rules: RuleSet,
    /// Backgroundog.json PausePerformanceType.
    pause: PauseKind,
    /// Engine.json GraphicPreference: the GPU Windows is asked to give the renderers (DESK-12).
    gpu: GpuPreference,
}

/// The wallpaper types the service plays in this build (D-31 slices 1 to 8). Gif plays on the built-in renderer or, as the
/// migrated settings say, on mpv; Url and YouTube play on the web engines; an Application theme starts its exe and embeds
/// the program's window (D-28), where the embedder is built (Windows).
const PLAYABLE: &[WallpaperType] = &[
    WallpaperType::Video,
    WallpaperType::Web,
    WallpaperType::Gif,
    WallpaperType::Url,
    WallpaperType::YouTube,
    WallpaperType::Application,
];

/// Whether a running renderer can load another wallpaper in place: only the video players (mpv, libVLC and the built-in
/// video player on Media Foundation) can, and only from one to the same one. A renderer is one process with one engine, so
/// a Use that changes the engine (mpv, libVLC, the built-in video player, the built-in GIF renderer, a web engine) needs a
/// new renderer; and neither a web engine nor the built-in GIF renderer switches to another file in place yet (their
/// `load_source` is a restart until later plans), so a Use while one of them runs starts a new renderer too.
fn loads_in_place(running: EngineType, next: EngineType) -> bool {
    let running = EngineId::from_legacy(running);
    matches!(running, EngineId::Mpv | EngineId::Vlc | EngineId::BuiltInVideo) && running == EngineId::from_legacy(next)
}

/// What every renderer plays: the same video or web page with the same settings on each monitor (D-01).
#[derive(Debug, Clone)]
struct Job {
    /// The theme's title, for the tooltip.
    title: String,
    /// The absolute path of the video, or of the page of a Web theme.
    source: String,
    /// How it is played.
    settings: PlaybackSettings,
    /// Whether a surface covers its whole monitor or only the work area (Engine.json ScreenType).
    screen: ScreenArea,
    /// The theme's wallpaper type.
    kind: WallpaperType,
    /// The canonical legacy name of the engine that plays it, chosen by `choose_engine` (D-11).
    engine: EngineType,
    /// Set when another engine than the configured one plays it, for this run only (D-11).
    fallback: Option<FallbackNote>,
    /// The absolute path of the theme folder.
    theme_dir: String,
    /// How the web engines behave for this job (D-12).
    web: WebOptions,
    /// Which input a web wallpaper gets (WAPI-07).
    input: InputSettings,
    /// Where this theme's working copy of its properties is or will be (`<data_dir>/Properties/<Theme><Type>`, D-20), for
    /// a theme that has one on the engine that plays it. The file may not exist yet: it is made by the first change in
    /// the editor. A stored assignment carries the path only while the file exists, so the service refreshes every stored
    /// assignment ([`Fleet::refresh_working_copies`]) after the property host wrote, restored or deleted a copy and right
    /// before every respawn: a renderer started later (another monitor, a restart) reads the copy as it is then, at its Hello.
    properties: Option<PathBuf>,
    /// Which property set the working copy is (its legacy name ends the file name), when the theme has one on this engine.
    /// The renderer is told, so it can tell the Sucrose set (applied to its audio sessions) from a page's own properties.
    properties_kind: Option<properties::PropertiesKind>,
    /// The theme's `Arguments`, kept only for an Application theme (the program gets it as one quoted argument, D-30).
    arguments: Option<String>,
}

impl Job {
    /// The folder name of the theme in the library: what assignments and groups call the theme.
    fn folder(&self) -> String {
        Path::new(&self.theme_dir)
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    }

    /// The title and fallback the status transitions need.
    fn current(&self) -> Current<'_> {
        Current {
            title: &self.title,
            fallback: self.fallback.as_ref(),
        }
    }

    /// The assignment of the renderer `slot` for `monitor`, whose rectangle is already the area to cover. `picture` is
    /// the larger picture that rectangle shows a part of, for a split Span ([`Fleet::picture`]).
    fn assignment(
        &self,
        slot: u8,
        monitor: &MonitorInfo,
        web_profile: ProfileKind,
        time_base: Option<u64>,
        picture: Option<[i32; 4]>,
    ) -> Assignment {
        let area = monitor.rect;
        self.assignment_at(
            slot,
            monitor.id.clone(),
            [area.left, area.top, area.right, area.bottom],
            picture,
            web_profile,
            time_base,
        )
    }

    /// `kept`, the stored assignment of a renderer that already has a slot, made to play this job from its next start:
    /// what follows the monitor and the group (slot, monitor, rectangle, picture, web profile, time base) stays, and everything the
    /// theme and the settings decide is this job's, exactly as a fresh start of the job reads it.
    fn reassigned(&self, kept: &Assignment) -> Assignment {
        self.assignment_at(
            kept.slot,
            kept.monitor.clone(),
            kept.rect,
            kept.picture,
            kept.web_profile,
            kept.time_base,
        )
    }

    /// Every field of an assignment, written out with no `..`: a field added to [`Assignment`] has to be decided here,
    /// once for a start and a restart alike (debug app-arguments-dropped-on-use: the restart path once copied the fields
    /// one by one and left the theme's Arguments behind).
    fn assignment_at(
        &self,
        slot: u8,
        monitor: String,
        rect: [i32; 4],
        picture: Option<[i32; 4]>,
        web_profile: ProfileKind,
        time_base: Option<u64>,
    ) -> Assignment {
        Assignment {
            slot,
            monitor,
            rect,
            source: self.source.clone(),
            settings: self.settings,
            kind: self.kind,
            engine: self.engine,
            theme_dir: self.theme_dir.clone(),
            web: self.web.clone(),
            input: self.input,
            web_profile,
            time_base,
            properties: self.working_copy(),
            properties_kind: self.properties_kind.map(|kind| kind.suffix().to_owned()),
            arguments: self.arguments.clone(),
            picture,
        }
    }

    /// The working copy of this theme's properties as an assignment carries it: its path when the file exists now, else
    /// none (a theme that was never customized plays from its source).
    fn working_copy(&self) -> Option<String> {
        self.properties
            .as_deref()
            .filter(|copy| copy.is_file())
            .and_then(Path::to_str)
            .map(str::to_owned)
    }
}

/// The current time as Unix milliseconds: what the shared time base of a group is counted in (D-043).
fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

/// Whether the renderer link takes `message` as one frame.
fn fits_a_frame(message: &ToRenderer) -> bool {
    encoded_len(message).is_ok_and(|length| length <= MAX_FRAME as usize)
}

/// The messages that carry `batch` to a renderer: one message when the whole batch fits a frame, else one message per
/// group in group order. A single group that does not fit a frame is left out and logged once per group: a frame above
/// [`MAX_FRAME`] makes the writer stop and so ends the connection (T-04-141).
fn split_data(batch: Vec<(DataGroup, String)>) -> Vec<ToRenderer> {
    static LOGGED: OnceLock<Mutex<HashSet<DataGroup>>> = OnceLock::new();
    let whole = ToRenderer::Data(batch);
    if fits_a_frame(&whole) {
        return vec![whole];
    }
    let ToRenderer::Data(batch) = whole else {
        return Vec::new();
    };
    batch
        .into_iter()
        .filter_map(|(group, text)| {
            let length = text.len();
            let one = ToRenderer::Data(vec![(group, text)]);
            if fits_a_frame(&one) {
                return Some(one);
            }
            let first = LOGGED
                .get_or_init(Mutex::default)
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(group);
            if first {
                tracing::warn!(
                    ?group,
                    length,
                    "a data group is larger than one IPC frame and is not sent"
                );
            }
            None
        })
        .collect()
}

/// Offers a data snapshot to the renderer of `slot` through its writer queue, never waiting for it (T-04-24). A batch
/// larger than one frame goes as one message per group; the answer is the worst of the offers (gone, then dropped).
fn deliver_data(renderers: &Mutex<Renderers>, slot: u8, batch: Vec<(DataGroup, String)>) -> Delivery {
    let messages = split_data(batch);
    let renderers = lock(renderers);
    let Some(link) = renderers.connections.get(&slot) else {
        return Delivery::Gone;
    };
    let mut delivery = Delivery::Sent;
    for message in messages {
        match link.offer(message) {
            Offer::Queued => {}
            Offer::Dropped => delivery = Delivery::Dropped,
            Offer::Failed => return Delivery::Gone,
        }
    }
    delivery
}

/// Offers the album art `bytes` (blob `id`) to the renderer of `slot` as chunks through its writer queue, never waiting
/// for it. The chunks are not droppable like a snapshot; if the queue cannot take all of them the delivery is
/// [`Delivery::Dropped`] and the hub offers the art again as a new blob (the renderer drops the partial one).
fn deliver_blob(renderers: &Mutex<Renderers>, slot: u8, id: u32, bytes: &[u8]) -> Delivery {
    let messages = blob::chunks(id, bytes);
    if messages.is_empty() {
        // Over the cap: the hub never offers it, but a chunkless blob must not be reported as sent.
        return Delivery::Dropped;
    }
    let renderers = lock(renderers);
    let Some(link) = renderers.connections.get(&slot) else {
        return Delivery::Gone;
    };
    for message in messages {
        if link.offer(message) != Offer::Queued {
            return Delivery::Dropped;
        }
    }
    Delivery::Sent
}

/// Sends `message` to the renderer of `slot`. `false` when it has no connection (it is still starting) or the send
/// failed.
fn send_to(renderers: &Mutex<Renderers>, slot: u8, message: &ToRenderer) -> bool {
    match lock(renderers).connections.get(&slot) {
        Some(link) => match link.offer(message.clone()) {
            Offer::Queued | Offer::Dropped => true,
            Offer::Failed => {
                tracing::warn!(slot, "cannot send a message to a renderer");
                false
            }
        },
        None => false,
    }
}

/// Starts and stops loop timers as the debounce asks.
fn run_timers(timers: &LoopTimers, commands: Vec<TimerCommand>) {
    for command in commands {
        match command {
            TimerCommand::Arm { id, ms } => timers.set(id, ms),
            TimerCommand::Kill(id) => timers.kill(id),
        }
    }
}

/// What the fleet needs from the rest of the service to act on a change.
struct Ctx<'a> {
    supervisor: &'a Arc<Supervisor>,
    renderers: &'a SharedRenderers,
}

/// How many renderers an application of monitor changes started and could not start.
#[derive(Debug, Default, PartialEq, Eq)]
struct Applied {
    started: usize,
    failed: usize,
}

/// The renderers of the monitors: one slot per monitor, keyed by the monitor's device name so that the same monitors
/// in another enumeration order change nothing, and nothing can start twice for one monitor.
struct Fleet {
    /// What each theme that has a renderer, or may get one, plays: the job of every theme the placement names, by the
    /// theme's folder name. A theme the gate rejected has none and its monitors get no renderer.
    jobs: BTreeMap<String, Job>,
    /// What decides which monitor plays which theme (D-01), as the settings say now.
    placement: Placement,
    /// The theme each monitor with a renderer plays, by device name, as placed by the last snapshot.
    targets: BTreeMap<String, String>,
    /// What the machine can play with, as detected at the start or when a Portal last asked (ENG-06).
    engines: EngineReport,
    /// The fallbacks that run now (D-11); nothing is stored.
    fallbacks: Fallbacks,
    slots: SlotMap,
    /// The monitors that have a renderer, as last applied, with the rectangle of the area they cover.
    monitors: Vec<MonitorInfo>,
    /// Whether one window can show a picture over several monitors (`Platform::one_window_spans_monitors`): false only
    /// on macOS with separate Spaces, where Span has one renderer per monitor (D-075).
    one_window: bool,
    /// The picture the renderers show their own parts of: the union of the monitors while a split Span covers at least
    /// two of them, else `None`. Set by every applied snapshot before its actions run.
    picture: Option<[i32; 4]>,
    /// Every connected monitor of the last snapshot that was applied, whether it has a renderer or not: what the Portal
    /// is told about the displays (D-02, D-07, D-08). A snapshot with no monitor is the OS in the middle of a hot-plug
    /// and leaves it as it was.
    connected: Vec<MonitorInfo>,
    /// The monitor whose renderer asks for the persistent web profile (D-040): the primary of the snapshot being
    /// applied, set before its spawns because the monitor list above is updated after them.
    web_owner: Option<String>,
    assignments: SharedAssignments,
    debounce: Debounce,
    /// One restart budget per monitor slot (D-22).
    budgets: HashMap<u8, RestartBudget>,
    /// Slots whose renderer ended for good (nothing to restart): no exit event will ever come for them again.
    stopped: HashSet<u8>,
    /// The recovery after explorer.exe restarted (D-11).
    shell: ShellRestart,
    /// The performance governor; `None` when PerformanceCounter is off, every rule is Resume or nothing plays.
    governor: Option<Governor>,
    /// What the OS events (session, power) and the last tick said, kept between evaluations: an event evaluation and a
    /// tick both start from it, so a locked session stays locked on the next tick.
    event_signals: Signals,
    /// The worker of the slow signals (the process list for the Remote and Virtual rules): it exists only while one of
    /// those rules is armed (D-008, D-36).
    signal_worker: Option<SignalWorker>,
    /// The graphics adapter the Graphic rule measures while that rule is armed, resolved from the stored `GraphicAdapter`
    /// by [`sync_graphic_adapter`].
    graphic_target: Option<GraphicTarget>,
    /// The network adapter and ping host the Network rule measures while that rule is armed, resolved from the stored
    /// `NetworkAdapter`, `PingType` and `PingValue` by [`sync_network_adapter`].
    network_target: Option<NetworkTarget>,
    /// The renderers the service closed on purpose and has not started again.
    rule_closed: RuleClosed,
    /// The slots whose renderer showed its first frame and is still running: only these can be the master clock.
    playing: HashSet<u8>,
    /// The library move that is going on, if any (`RuntimeState.library_moving`).
    library_move: Option<LibraryMove>,
    /// A monitor change that settled while the library moved, applied when the move ends; the latest one wins (WR-03).
    pending_snapshot: Option<Vec<MonitorInfo>>,
    /// The shared time base of each theme that has a renderer, as Unix milliseconds: set when the group's first renderer
    /// is placed, kept while the group has a renderer, moved forward by the time a rule kept the whole group paused
    /// (D-043). Only a group of more than one monitor hands it to its renderers.
    time_bases: HashMap<String, u64>,
    /// When the fullscreen rule paused the renderer of a slot, until it resumes: the time that was paused.
    paused_since: HashMap<u8, Instant>,
    /// A display mode change was saved while a fullscreen rule had the wallpaper paused or closed: the fleet places the
    /// renderers again when the rule lets go (D-02). A snapshot applied while the user has the wallpaper closed from the
    /// tray drops it: opening the wallpaper places every monitor by the mode as saved.
    replan_pending: bool,
    /// The Engine Volume as saved, 0..=100: what the wallpapers play at while no sound rule silences them (PLAY-02).
    volume: u8,
    /// What the sound rules silence the wallpapers for now, if anything (PLAY-03, PLAY-04): every volume that reaches a
    /// renderer is 0 while this is set.
    silence: Option<Silence>,
    /// The user closed the wallpaper from the tray (TRAY-02; the legacy Launcher stops the engine): no renderer is placed
    /// until Open Wallpaper or a Use brings the wallpaper back. Never stored: `Library.Selected` and
    /// `Engine.DisplayAssignments` stay as they are, so the next start of Sucrose plays them again.
    closed_by_user: bool,
}

/// The renderers the service closed on purpose: by the fullscreen rule (FullScreenPerformance = Close, D-06), a restart
/// transition (D-26) or a library move. A slot is only started again once it is wanted back and the exit event of its
/// old renderer has been seen, so the old and the new renderer can never be confused.
#[derive(Debug, Default)]
struct RuleClosed {
    /// Slots whose renderer the service closed.
    closed: HashSet<u8>,
    /// The closed slots whose renderer has ended.
    ended: HashSet<u8>,
    /// The closed slots that are wanted back.
    back: HashSet<u8>,
}

impl RuleClosed {
    fn close(&mut self, slot: u8, already_ended: bool) {
        self.closed.insert(slot);
        self.back.remove(&slot);
        if already_ended {
            self.ended.insert(slot);
        } else {
            self.ended.remove(&slot);
        }
    }

    fn is_closed(&self, slot: u8) -> bool {
        self.closed.contains(&slot)
    }

    /// The renderer of `slot` ended; `true` when that is an exit the service asked for.
    fn note_exit(&mut self, slot: u8) -> bool {
        if self.closed.contains(&slot) {
            self.ended.insert(slot);
            true
        } else {
            false
        }
    }

    /// Whether the renderer of `slot` still has to say it ended, so a Close has to reach it.
    fn awaiting_exit(&self, slot: u8) -> bool {
        self.closed.contains(&slot) && !self.ended.contains(&slot)
    }

    /// Whether any closed slot's renderer has still to say it ended.
    fn any_awaiting(&self) -> bool {
        self.closed.iter().any(|slot| !self.ended.contains(slot))
    }

    fn want_back(&mut self, slot: u8) {
        if self.closed.contains(&slot) {
            self.back.insert(slot);
        }
    }

    /// Whether `slot` is closed only to come back: a restart, or a close that is over while the old renderer still ends.
    fn coming_back(&self, slot: u8) -> bool {
        self.back.contains(&slot)
    }

    /// The slots that are wanted back and whose old renderer is gone.
    fn ready(&self) -> Vec<u8> {
        let mut ready: Vec<u8> = self.back.intersection(&self.ended).copied().collect();
        ready.sort_unstable();
        ready
    }

    fn forget(&mut self, slot: u8) {
        self.closed.remove(&slot);
        self.ended.remove(&slot);
        self.back.remove(&slot);
    }
}

impl Fleet {
    /// Whether `slot` belongs to a connected monitor and the service has not closed its renderer: only then
    /// do the reports of its renderer count for the tray status (WR-19).
    fn slot_assigned(&self, slot: u8) -> bool {
        self.slots.monitor_of(slot).is_some() && !self.rule_closed.is_closed(slot)
    }

    /// A fleet whose one job plays on every monitor, until [`Fleet::configure`] gives it the placement of the settings.
    /// `volume` is the saved Engine Volume. It is not taken from the job: with nothing to play at the start there is
    /// none, and the themes used later still play at the saved volume (PLAY-02).
    fn new(job: Option<Job>, volume: u8, assignments: SharedAssignments, engines: EngineReport) -> Self {
        let mut fallbacks = Fallbacks::default();
        let mut jobs = BTreeMap::new();
        let mut selected = String::new();
        if let Some(job) = job {
            fallbacks.set(job.kind, job.fallback.clone());
            selected = job.folder();
            jobs.insert(selected.clone(), job);
        }
        Self {
            jobs,
            placement: Placement::everywhere(selected),
            targets: BTreeMap::new(),
            engines,
            fallbacks,
            slots: SlotMap::default(),
            monitors: Vec::new(),
            one_window: true,
            picture: None,
            connected: Vec::new(),
            web_owner: None,
            assignments,
            debounce: Debounce::default(),
            budgets: HashMap::new(),
            stopped: HashSet::new(),
            shell: ShellRestart::default(),
            governor: None,
            event_signals: Signals::default(),
            signal_worker: None,
            graphic_target: None,
            network_target: None,
            rule_closed: RuleClosed::default(),
            playing: HashSet::new(),
            library_move: None,
            pending_snapshot: None,
            time_bases: HashMap::new(),
            paused_since: HashMap::new(),
            replan_pending: false,
            volume,
            silence: None,
            closed_by_user: false,
        }
    }

    /// The volume a renderer gets: the saved Engine Volume, or exactly 0 while a sound rule silences the wallpapers.
    fn heard(&self) -> u8 {
        heard_volume(self.volume, self.silence)
    }

    /// The playback settings a renderer of `job` gets, in its assignment or a LoadSource: the job's, at the volume the
    /// sound rules allow now ([`Fleet::heard`]). The job itself keeps the saved Engine Volume for when they let go.
    fn playback_for(&self, job: &Job) -> PlaybackSettings {
        PlaybackSettings {
            volume: self.heard(),
            ..job.settings
        }
    }

    /// Puts a new Engine Volume (`volume`) and what the sound rules say now (`silence`) into the jobs, the assignments of the
    /// renderers that are running or starting and the renderers themselves, which all follow at once. Returns the slots
    /// that were told.
    fn set_sound(&mut self, volume: Option<u8>, silence: Option<Silence>, renderers: &SharedRenderers) -> Vec<u8> {
        if let Some(volume) = volume {
            self.volume = volume.min(100);
            for job in self.jobs.values_mut() {
                job.settings.volume = self.volume;
            }
        }
        self.silence = silence;
        let heard = self.heard();
        for assignment in lock_assignments(&self.assignments).values_mut() {
            assignment.settings.volume = heard;
        }
        let message = ToRenderer::SetVolume(heard);
        self.slots
            .active_slots()
            .into_iter()
            .filter(|slot| send_to(renderers, *slot, &message))
            .collect()
    }

    /// Takes the placement of the settings and the jobs of the themes it names besides the selected one.
    fn configure(&mut self, placement: Placement, others: BTreeMap<String, Job>) {
        self.placement = placement;
        self.jobs.extend(others);
        self.refresh_fallbacks();
    }

    /// Takes the note of every wallpaper type from the jobs as they are now: the first one any job of the type has, the
    /// selected theme's first, and none when no job has one. Per display one monitor's file can need a stand-in while
    /// another's of the same type does not (06-CONTEXT D-57 (2)), whichever job came last.
    fn refresh_fallbacks(&mut self) {
        for &kind in PLAYABLE {
            let note = self
                .job()
                .into_iter()
                .chain(self.jobs.values())
                .filter(|job| job.kind == kind)
                .find_map(|job| job.fallback.clone());
            self.fallbacks.set(kind, note);
        }
    }

    /// The job of the selected theme (`Library.Selected`): what the tray names and what Span and Duplicate play.
    fn job(&self) -> Option<&Job> {
        self.jobs.get(&self.placement.selected)
    }

    /// The selected theme's job, else any job: what the settings of the whole wallpaper (the area it covers) come from.
    fn any_job(&self) -> Option<&Job> {
        self.job().or_else(|| self.jobs.values().next())
    }

    /// Whether any theme has a job: without one nothing is wanted.
    fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }

    /// The area the wallpapers cover (Engine.json ScreenType); every job carries the same one.
    fn screen(&self) -> Option<ScreenArea> {
        self.any_job().map(|job| job.screen)
    }

    /// The theme the monitor `id` plays: the one placed for it, else the selected one.
    fn theme_of_monitor(&self, id: &str) -> String {
        self.targets
            .get(id)
            .cloned()
            .unwrap_or_else(|| self.placement.selected.clone())
    }

    /// The theme the renderer of `slot` plays, `None` for a slot without a monitor.
    fn theme_of_slot(&self, slot: u8) -> Option<String> {
        self.slots
            .monitor_of(slot)
            .map(|monitor| self.theme_of_monitor(monitor))
    }

    /// The job of the renderer of `slot`.
    fn job_of_slot(&self, slot: u8) -> Option<&Job> {
        self.theme_of_slot(slot).and_then(|theme| self.jobs.get(&theme))
    }

    /// The job of the renderer on the monitor `id`.
    fn job_of_monitor(&self, id: &str) -> Option<&Job> {
        self.jobs.get(&self.theme_of_monitor(id))
    }

    /// The title and fallback the tray status of `slot` needs: its own theme's, else the selected one's.
    fn current_of(&self, slot: u8) -> Option<Current<'_>> {
        self.job_of_slot(slot).or_else(|| self.job()).map(Job::current)
    }

    /// The active slots whose renderer plays `theme`.
    fn slots_of(&self, theme: &str) -> Vec<u8> {
        self.slots
            .active_slots()
            .into_iter()
            .filter(|slot| self.theme_of_slot(*slot).as_deref() == Some(theme))
            .collect()
    }

    /// The targets for `monitors` that have a job; a target whose theme was refused is logged and left out.
    fn placed(&self, monitors: &[MonitorInfo]) -> Vec<Target> {
        self.placement
            .targets(monitors, self.one_window)
            .into_iter()
            .filter(|target| {
                let playable = self.jobs.contains_key(&target.theme);
                if !playable {
                    tracing::warn!(monitor = %target.monitor.id, theme = ?target.theme, "no wallpaper is placed, the theme was refused");
                }
                playable
            })
            .collect()
    }

    /// How many monitors play `theme` now.
    fn group_size(&self, theme: &str) -> usize {
        self.targets.values().filter(|placed| placed.as_str() == theme).count()
    }

    /// The time base an assignment of `theme` carries (D-043): the group's epoch, set now when the group has none yet,
    /// for a theme on more than one monitor; `None` for a wallpaper on one monitor.
    fn time_base_for(&mut self, theme: &str) -> Option<u64> {
        let epoch = *self.time_bases.entry(theme.to_owned()).or_insert_with(unix_now_ms);
        (self.group_size(theme) > 1).then_some(epoch)
    }

    /// Forgets the epoch of a theme no monitor plays any more: a group that comes back starts a new one.
    fn prune_time_bases(&mut self) {
        let placed: BTreeSet<&str> = self.targets.values().map(String::as_str).collect();
        self.time_bases.retain(|theme, _| placed.contains(theme.as_str()));
    }

    /// A group that shrank to one monitor: its renderer's stored assignment carries no time base any more.
    fn trim_time_base(&mut self, theme: &str) {
        if self.group_size(theme) > 1 {
            return;
        }
        let slots = self.slots_of(theme);
        let mut assignments = lock_assignments(&self.assignments);
        for slot in slots {
            if let Some(assignment) = assignments.get_mut(&slot) {
                assignment.time_base = None;
            }
        }
    }

    /// The group of `theme` has more than one monitor: every renderer of it but `except` (the one that just joined, whose
    /// assignment already carries it) reads the epoch from its stored assignment when it starts and is sent
    /// [`ToRenderer::TimeBase`] when it runs. A group of one monitor gets nothing.
    fn share_time_base(&mut self, theme: &str, except: Option<u8>, renderers: &SharedRenderers) {
        if self.group_size(theme) < 2 {
            return;
        }
        let Some(epoch) = self.time_bases.get(theme).copied() else {
            return;
        };
        let slots: Vec<u8> = self
            .slots_of(theme)
            .into_iter()
            .filter(|slot| Some(*slot) != except)
            .collect();
        {
            let mut assignments = lock_assignments(&self.assignments);
            for slot in &slots {
                if let Some(assignment) = assignments.get_mut(slot) {
                    assignment.time_base = Some(epoch);
                }
            }
        }
        for slot in slots {
            send_to(renderers, slot, &ToRenderer::TimeBase { epoch_unix_ms: epoch });
        }
    }

    /// The renderers of the group of `theme` were paused by the rule and the ones in `resumed` play again: when the
    /// whole group was paused the epoch moves forward by the time it was, so the content position goes on where it
    /// stopped (D-043), and the group is told. A group of which only some renderers paused keeps its epoch: the ones
    /// that were paused join the grid at their next wrap.
    fn shift_time_base(&mut self, theme: &str, resumed: &[(u8, Duration)], renderers: &SharedRenderers) {
        let group = self.slots_of(theme);
        if group.len() < 2 || !group.iter().all(|slot| resumed.iter().any(|(done, _)| done == slot)) {
            return;
        }
        let Some(paused) = resumed
            .iter()
            .filter(|(slot, _)| group.contains(slot))
            .map(|(_, paused)| *paused)
            .min()
        else {
            return;
        };
        let Some(epoch) = self.time_bases.get_mut(theme) else {
            return;
        };
        *epoch = epoch.saturating_add(u64::try_from(paused.as_millis()).unwrap_or(u64::MAX));
        tracing::info!(
            theme,
            paused_ms = paused.as_millis() as u64,
            "the time base moves forward by the pause"
        );
        self.share_time_base(theme, None, renderers);
    }

    /// Switches the performance governor on for `rules` unless none is armed (PerformanceCounter off or every action
    /// Resume): then no timer and no state exist at all (D-008). `true` when the governor is on and its timer has to
    /// run.
    fn enable_governor(&mut self, rules: RuleSet, pause: PauseKind) -> bool {
        if !rules.armed() || !self.has_jobs() {
            return false;
        }
        tracing::info!(pause_level = ?pause, "performance governor on");
        tracing::info!(conditions = ?rules.armed_conditions(), "performance rules armed");
        self.governor = Some(Governor::new(rules));
        true
    }

    /// One 1 s evaluation: the signals of the armed conditions are read, and after enough equal samples the renderers
    /// are paused, resumed, closed or started again (D-24 reads nothing for a condition that is not armed).
    fn governor_tick(&mut self, platform: &dyn sucrose_platform::Platform, ctx: &Ctx<'_>) {
        let all = self.monitor_ids();
        if self.governor.is_none() {
            return;
        }
        self.sync_signal_worker(false);
        let Some(governor) = self.governor.as_ref() else {
            return;
        };
        let mut signals = self.event_signals.clone();
        if governor.reads(RuleCondition::Memory) {
            signals.memory_load = memory_load();
        }
        let reads_fullscreen = governor.reads(RuleCondition::FullScreen);
        let reads_focus = governor.reads(RuleCondition::Focus);
        if reads_fullscreen || reads_focus {
            let foreground = platform.foreground_window();
            if reads_focus {
                // The desktop has the focus when it is in front or nothing is (PERF-04).
                signals.desktop_focused =
                    desktop_has_focus(foreground.as_ref().map(|window| window.class_name.as_str()));
            }
            if reads_fullscreen {
                let mut own_pids: Vec<u32> = ctx.supervisor.pids().into_keys().collect();
                own_pids.push(std::process::id());
                // The whole monitor rectangles, not the work areas the surfaces may cover: a maximized window must not
                // count. A Span of one window has one surface over every monitor: a fullscreen window on any of them
                // covers it.
                signals.fullscreen = covered_surfaces(
                    covered_monitors(foreground.as_ref(), &platform.monitors(), &own_pids),
                    &all,
                    SPAN_TARGET,
                );
            }
        }
        if governor.reads(RuleCondition::ScreenSaver) {
            // An unanswered query keeps the last answer: neither a trigger nor a recovery.
            if let Some(running) = platform.screen_saver_running() {
                signals.screen_saver = running;
            }
            self.event_signals.screen_saver = signals.screen_saver;
        }
        // The worker's latest answers: read without waiting, kept for the evaluations on events too.
        if let Some(worker) = self.signal_worker.as_ref() {
            let slow = worker.latest();
            signals.remote_tool = slow.remote_tool;
            signals.virtual_app = slow.virtual_app;
            signals.cpu_load = slow.cpu_load;
            signals.gpu_load = slow.gpu_load;
            signals.power = slow.power;
            signals.network = slow.network;
            self.event_signals.remote_tool = slow.remote_tool;
            self.event_signals.virtual_app = slow.virtual_app;
            self.event_signals.cpu_load = slow.cpu_load;
            self.event_signals.gpu_load = slow.gpu_load;
            self.event_signals.power = slow.power;
            self.event_signals.network = slow.network;
        }
        self.governor_evaluate(&signals, true, platform, ctx);
    }

    /// Puts the worker of the slow signals in step with the armed rules: it runs while the Remote, Virtual, Processor,
    /// Graphic, Battery or Battery saver rule is armed (D-008, D-36), looks only at the list, the counters or the power
    /// state of each armed rule, and is gone with the governor or while the service quits. A worker that runs for other
    /// rules is replaced.
    fn sync_signal_worker(&mut self, quitting: bool) {
        let wants = self
            .governor
            .as_ref()
            .filter(|_| !quitting)
            .map(|governor| Wants {
                remote_tool: governor.reads(RuleCondition::Remote),
                virtual_app: governor.reads(RuleCondition::Virtual),
                processor: governor.reads(RuleCondition::Processor),
                graphic: governor
                    .reads(RuleCondition::Graphic)
                    .then(|| self.graphic_target.clone())
                    .flatten(),
                power: governor.reads(RuleCondition::Battery) || governor.reads(RuleCondition::BatterySaver),
                network: governor
                    .reads(RuleCondition::Network)
                    .then(|| self.network_target.clone())
                    .flatten(),
            })
            .unwrap_or_default();
        if self.signal_worker.as_ref().map(SignalWorker::wants) == wants.any().then(|| wants.clone()) {
            return;
        }
        // The old worker is joined before a new one starts, so two never read the list at once.
        self.signal_worker = None;
        self.event_signals.remote_tool = false;
        self.event_signals.virtual_app = false;
        self.event_signals.cpu_load = None;
        self.event_signals.gpu_load = None;
        self.event_signals.power = None;
        self.event_signals.network = None;
        if wants.any() {
            self.signal_worker = Some(SignalWorker::start(wants));
        }
    }

    /// One evaluation on an OS event (session or power) with what is known now: only the conditions the OS announces act
    /// on it, at once, and the polled ones are left to the tick.
    fn governor_event(&mut self, platform: &dyn sucrose_platform::Platform, ctx: &Ctx<'_>) {
        let signals = self.event_signals.clone();
        self.governor_evaluate(&signals, false, platform, ctx);
    }

    /// Records a change of the user's session. With a governor and no library move running it is evaluated at once.
    fn session_event(&mut self, event: SessionEvent, platform: &dyn sucrose_platform::Platform, ctx: &Ctx<'_>) {
        let signals = &mut self.event_signals;
        match event {
            SessionEvent::Locked => signals.locked = true,
            SessionEvent::Unlocked => signals.locked = false,
            SessionEvent::ConsoleConnected => signals.console_connected = true,
            SessionEvent::ConsoleDisconnected => signals.console_connected = false,
            SessionEvent::RemoteConnected => signals.remote_session = true,
            SessionEvent::RemoteDisconnected => signals.remote_session = false,
            SessionEvent::LoggedOn => signals.logged_on = true,
            SessionEvent::LoggedOff => signals.logged_on = false,
        }
        tracing::debug!(?event, "session change");
        if self.library_move.is_none() {
            self.governor_event(platform, ctx);
        }
    }

    /// Records that the PC is going to sleep or woke up. The renderers are told without waiting for them, so the suspend
    /// is not delayed (T-04-130).
    fn power_event(&mut self, event: PowerEvent, platform: &dyn sucrose_platform::Platform, ctx: &Ctx<'_>) {
        self.event_signals.asleep = event == PowerEvent::Suspend;
        tracing::debug!(?event, "power change");
        if self.library_move.is_none() {
            self.governor_event(platform, ctx);
        }
    }

    /// Reads the state of the session once, when its notifications are switched on (the lock screen in front, the
    /// console session, a remote session): what the events that come later change from.
    fn read_session(&mut self, platform: &dyn sucrose_platform::Platform) {
        let signals = &mut self.event_signals;
        signals.logged_on = true;
        signals.asleep = false;
        if let Some(snapshot) = platform.session_snapshot() {
            signals.locked = snapshot.locked;
            signals.console_connected = snapshot.console_connected;
            signals.remote_session = snapshot.remote;
        }
    }

    /// Hands `signals` to the governor and performs what comes out; the rest of what a tick or an event does.
    fn governor_evaluate(
        &mut self,
        signals: &Signals,
        poll: bool,
        platform: &dyn sucrose_platform::Platform,
        ctx: &Ctx<'_>,
    ) {
        let all = self.monitor_ids();
        let Some(governor) = self.governor.as_mut() else {
            return;
        };
        let before = governor.state();
        let actions = governor.evaluate(signals, &all, poll);
        match (before, governor.state()) {
            (None, Some((condition, action))) => {
                let monitors = actions.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>();
                if condition == RuleCondition::Network {
                    // The sub-check that acted is the one that decides the recovery.
                    let kind = governor.network_kind().unwrap_or("none");
                    tracing::info!(?condition, ?action, kind, monitors = ?monitors, "rule active");
                } else {
                    tracing::info!(?condition, ?action, monitors = ?monitors, "rule active");
                }
            }
            (Some((condition, _)), None) => tracing::info!(?condition, "rule recovered"),
            _ => {}
        }
        self.perform_rule_actions(actions, ctx);
        // A rule that was set to Resume has recovered and nothing else is armed: the governor and its timer go (D-008).
        if self
            .governor
            .as_ref()
            .is_some_and(|governor| !governor.armed() && governor.state().is_none())
        {
            self.governor = None;
            module_off("performance");
        }
        // A display mode change saved while the rule held the wallpaper is applied once the rule lets go (D-02).
        if self.replan_pending && self.rule_state() == RuleState::None {
            self.replan(platform, false, ctx);
        }
    }

    /// The ids of the monitors that have a renderer slot.
    fn monitor_ids(&self) -> Vec<String> {
        self.monitors.iter().map(|monitor| monitor.id.clone()).collect()
    }

    /// Applies what the governor decided to the renderers: pause or resume (and move the time base on by the time a
    /// renderer stood still, D-043), close, or start again.
    fn perform_rule_actions(&mut self, actions: Vec<(String, RuleAction)>, ctx: &Ctx<'_>) {
        let mut resumed: Vec<(u8, Duration)> = Vec::new();
        for (monitor, action) in actions {
            let Some(slot) = self.slots.slot_of(&monitor) else {
                continue;
            };
            match action {
                RuleAction::Pause | RuleAction::Resume => {
                    send_to(ctx.renderers, slot, &ToRenderer::Pause(action == RuleAction::Pause));
                    // How long a renderer stood still moves the group's time base on (D-043).
                    if action == RuleAction::Pause {
                        self.paused_since.insert(slot, Instant::now());
                    } else if let Some(since) = self.paused_since.remove(&slot) {
                        resumed.push((slot, since.elapsed()));
                    }
                }
                RuleAction::Close => {
                    // A slot with nothing running has nothing to close and nothing to bring back.
                    if ctx.supervisor.slots().contains(&slot) {
                        self.rule_closed.close(slot, false);
                        send_to(ctx.renderers, slot, &ToRenderer::Close);
                    }
                }
                RuleAction::Respawn => self.rule_closed.want_back(slot),
            }
        }
        let themes: BTreeSet<String> = resumed
            .iter()
            .filter_map(|(slot, _)| self.theme_of_slot(*slot))
            .collect();
        for theme in themes {
            self.shift_time_base(&theme, &resumed, ctx.renderers);
        }
        self.respawn_closed(ctx);
    }

    /// Puts the governor in step with a performance setting that was just saved (PERF-01, D-24): the counter off
    /// releases at once whatever a rule did and removes the governor; an armed rule set is handed to the running
    /// governor, or starts one; with every action Resume a rule that still holds recovers after its debounce and then
    /// the governor goes. Says what the timer has to do.
    fn performance_changed(
        &mut self,
        rules: RuleSet,
        pause: PauseKind,
        platform: &dyn sucrose_platform::Platform,
        ctx: &Ctx<'_>,
    ) -> GovernorTimer {
        if !rules.counter() {
            let Some(mut governor) = self.governor.take() else {
                return GovernorTimer::Stop;
            };
            let before = governor.state();
            let actions = governor.release(&self.monitor_ids());
            if let Some((condition, _)) = before {
                tracing::info!(?condition, "rule released, the performance counter is off");
            }
            self.perform_rule_actions(actions, ctx);
            module_off("performance");
            if self.replan_pending && self.rule_state() == RuleState::None {
                self.replan(platform, false, ctx);
            }
            return GovernorTimer::Stop;
        }
        if let Some(governor) = self.governor.as_mut() {
            if rules.armed() || governor.state().is_some() {
                tracing::info!(conditions = ?rules.armed_conditions(), "performance rules armed");
                governor.reconfigure(rules);
                return GovernorTimer::Keep;
            }
            self.governor = None;
            module_off("performance");
            return GovernorTimer::Stop;
        }
        if self.enable_governor(rules, pause) {
            GovernorTimer::Start
        } else {
            GovernorTimer::Keep
        }
    }

    /// Places the renderers again for the monitors as they are now, after a display mode change: the renderers whose
    /// target or theme changes are closed or restarted, the others play on. While a fullscreen rule has the wallpaper paused
    /// or closed nothing moves yet: the change is kept and applied when the rule lets go (legacy: placement changes
    /// restart the affected renderers unless the wallpaper is closed or paused, D-02). `Applied` is returned for
    /// the log only.
    fn replan(&mut self, platform: &dyn sucrose_platform::Platform, quitting: bool, ctx: &Ctx<'_>) -> Applied {
        let Some(screen) = self.screen() else {
            return Applied::default();
        };
        if self.rule_state() != RuleState::None {
            tracing::info!(mode = ?self.placement.mode, "the display mode is saved, a fullscreen rule holds the wallpaper: it is applied when the rule lets go");
            self.replan_pending = true;
            return Applied::default();
        }
        let applied = self.apply_or_defer(with_area(platform.monitors(), screen), quitting, ctx);
        tracing::info!(mode = ?self.placement.mode, started = applied.started, failed = applied.failed, "the display mode was applied");
        applied
    }

    /// The Screen Layout changed to `screen` (DESK-04): every job covers the new area, and every surface moves onto its
    /// monitor's work area or display bounds (the Span surface onto the union of them) with `SetRect`, no renderer
    /// restarts. `monitors` are the monitors the OS reports now. A slot whose renderer is closed has no
    /// connection to tell: its stored rectangle is updated, which its restart uses. While the library moves the
    /// snapshot is kept for the end of the move.
    fn change_screen(
        &mut self,
        screen: ScreenArea,
        monitors: Vec<MonitorInfo>,
        quitting: bool,
        ctx: &Ctx<'_>,
    ) -> Applied {
        for job in self.jobs.values_mut() {
            job.screen = screen;
        }
        if self.jobs.is_empty() {
            return Applied::default();
        }
        let applied = self.apply_or_defer(with_area(monitors, screen), quitting, ctx);
        tracing::info!(
            ?screen,
            started = applied.started,
            failed = applied.failed,
            "the screen layout was applied"
        );
        applied
    }

    /// Starts the closed renderers that are wanted back, once their old renderer has ended. Retried on every tick
    /// until it works.
    fn respawn_closed(&mut self, ctx: &Ctx<'_>) {
        // While the library moves nothing starts: it would open files of the old folder (WR-03). The move's end calls
        // this again, and the slots stay wanted until then.
        if self.library_move.is_some() {
            return;
        }
        for slot in self.rule_closed.ready() {
            if self.job_of_slot(slot).is_none() {
                self.rule_closed.forget(slot);
                continue;
            }
            self.budgets.remove(&slot);
            self.stopped.remove(&slot);
            // The copy as it is now, not as it was when the assignment was stored (WR-01).
            self.refresh_working_copies();
            match ctx.supervisor.spawn(slot) {
                Ok(()) => {
                    tracing::info!(slot, "starting a renderer the service had closed");
                    self.rule_closed.forget(slot);
                }
                Err(error) => {
                    tracing::warn!(%error, slot, "cannot start a renderer the service had closed, will retry")
                }
            }
        }
    }

    /// A renderer ended while the service quits. A library move that closed it still has to see the exit: without it
    /// the move never leaves `Closing`, and the exit waits for the move forever (WR-10). Nothing else is bookkept
    /// while quitting.
    fn note_exit_while_quitting(&mut self, slot: u8) {
        if self.library_move.is_some() {
            self.rule_closed.note_exit(slot);
        }
    }

    /// A renderer said Hello: it is told what was decided before it connected, a Close or the fullscreen rule's Pause.
    fn catch_up_renderer(&self, slot: u8, renderers: &SharedRenderers) {
        if self.rule_closed.awaiting_exit(slot) {
            send_to(renderers, slot, &ToRenderer::Close);
        } else if let (Some(governor), Some(monitor)) = (&self.governor, self.slots.monitor_of(slot))
            && governor.pauses(monitor)
        {
            send_to(renderers, slot, &ToRenderer::Pause(true));
        }
    }

    /// The slot of the master clock of the group `group` (the renderers that play one theme): the renderer of the
    /// monitor `choose_master` picks among those of the group whose renderer plays, `current` being the slot of the
    /// present master. A renderer that has not shown its first frame has no clock yet, so it is never elected, and
    /// a renderer never becomes the master of another theme's group.
    fn master_slot(&self, group: &str, current: Option<u8>) -> Option<u8> {
        let candidates: Vec<MonitorInfo> = self
            .monitors
            .iter()
            .filter(|monitor| {
                self.theme_of_monitor(&monitor.id) == group
                    && self
                        .slots
                        .slot_of(&monitor.id)
                        .is_some_and(|slot| self.playing.contains(&slot))
            })
            .cloned()
            .collect();
        let current = current.and_then(|slot| self.slots.monitor_of(slot));
        choose_master(current, &candidates).and_then(|id| self.slots.slot_of(&id))
    }

    /// Elects the master of every group again for the monitors as they are now (one group per theme, D-04). When a
    /// group's master changed, the new master is told to take the audio at the configured volume and the old one, if
    /// it still has a monitor, to follow (D-02, D-05). A renderer that is still starting has no connection yet and
    /// gets its role when it says Hello.
    fn elect(&self, ctx: &Ctx<'_>) {
        let mut state = lock(ctx.renderers);
        let mut groups: BTreeSet<String> = self
            .monitors
            .iter()
            .map(|monitor| self.theme_of_monitor(&monitor.id))
            .collect();
        groups.extend(state.masters.keys().cloned());
        for group in groups {
            let old = state.masters.get(&group).copied();
            let wanted = self.master_slot(&group, old);
            if old == wanted {
                continue;
            }
            match wanted {
                Some(slot) => {
                    state.masters.insert(group.clone(), slot);
                }
                None => {
                    state.masters.remove(&group);
                }
            }
            tracing::info!(?old, new = ?wanted, "master clock elected");
            let volume = self.heard();
            for (slot, message) in role_changes(old, wanted, &self.slots.active_slots(), volume) {
                if let Some(link) = state.connections.get(&slot)
                    && link.offer(message) == Offer::Failed
                {
                    tracing::warn!(slot, "cannot send a role change to a renderer");
                }
            }
        }
    }

    /// Handles a monitor snapshot that settled: while the service quits it is dropped, while the library moves it is
    /// kept for the end of the move (the latest wins, WR-03: no renderer may start on the old folder), otherwise it is
    /// applied.
    fn apply_or_defer(&mut self, monitors: Vec<MonitorInfo>, quitting: bool, ctx: &Ctx<'_>) -> Applied {
        if quitting {
            return Applied::default();
        }
        if self.library_move.is_some() {
            tracing::debug!("a monitor change settled while the library moves, applying it when the move ends");
            self.pending_snapshot = Some(monitors);
            return Applied::default();
        }
        self.apply_snapshot(monitors, ctx)
    }

    /// The fleet catches up after a library move: the monitor change that settled meanwhile is applied (the job is
    /// the new library's by now) and the closed renderers that still have a monitor start again.
    fn finish_move(&mut self, ctx: &Ctx<'_>) -> Applied {
        let mut applied = Applied::default();
        if let Some(monitors) = self.pending_snapshot.take() {
            // With no job (the theme is gone) the topology is ignored, as it is outside a move.
            if self.has_jobs() {
                applied = self.apply_snapshot(monitors, ctx);
            }
        }
        self.respawn_closed(ctx);
        applied
    }

    /// Takes note of the connected monitors without placing anything on them: their ids go to the log and the list is
    /// kept. The Portal is told about these monitors, and the OS picture finds the monitor a theme plays on in them. Every
    /// applied snapshot does it; a start with nothing to play and a Use that starts a renderer do it too, because neither
    /// applies one there.
    fn note_connected(&mut self, monitors: &[MonitorInfo]) {
        if monitors.is_empty() {
            return;
        }
        log_monitors_identified(monitors);
        self.connected = monitors.to_vec();
    }

    /// Applies the monitors of a snapshot that two looks agreed on and re-places every renderer's surface, changed or
    /// not (legacy parity); the master is elected again only when monitors changed. An empty snapshot is the OS in the
    /// middle of a hot-plug and changes nothing: the renderers stay until a snapshot with monitors arrives. While the
    /// user has the wallpaper closed from the tray the monitors are only taken note of: nothing is placed on them.
    fn apply_snapshot(&mut self, monitors: Vec<MonitorInfo>, ctx: &Ctx<'_>) -> Applied {
        if monitors.is_empty() {
            tracing::info!("the OS reports no monitor, the renderers stay as they are");
            return Applied::default();
        }
        self.note_connected(&monitors);
        if self.closed_by_user {
            // No display mode change waits for a rule to let go either: Open Wallpaper or a Use places every monitor by
            // the mode as saved, and a change that stayed kept here would be tried again on every evaluation.
            self.replan_pending = false;
            tracing::info!("the wallpaper is closed from the tray, no renderer is placed");
            return Applied::default();
        }
        // Which of the connected monitors play, and what: the renderers follow the targets, not every monitor (D-01).
        let targets = self.placed(&monitors);
        let target_monitors: Vec<MonitorInfo> = targets.iter().map(|target| target.monitor.clone()).collect();
        let before = self.running_targets();
        let changed = placement::placement_actions(&before, &targets, false);
        let actions = placement::placement_actions(&before, &targets, true);
        let surfaces = actions
            .iter()
            .filter(|action| matches!(action, PlacementAction::SetRect(..)))
            .count();
        for target in &targets {
            let rect = target.monitor.rect;
            tracing::info!(
                monitor = %target.monitor.id,
                stable_id = %target.monitor.stable_id(),
                theme = ?target.theme,
                rect = ?[rect.left, rect.top, rect.right, rect.bottom],
                "wallpaper placed"
            );
        }
        self.targets = targets
            .iter()
            .map(|target| (target.monitor.id.clone(), target.theme.clone()))
            .collect();
        if !changed.is_empty() {
            tracing::info!(actions = changed.len(), "applying a monitor change");
        }
        // Every surface is put back after a display change, whether its monitor changed or not: explorer may have
        // moved the parent window the surface's position depends on (legacy parity).
        tracing::info!(changed = changed.len(), surfaces, "re-placing every surface");
        tracing::info!(
            monitors = target_monitors.len(),
            groups = placement::groups(&targets).len(),
            "placement applied"
        );
        self.web_owner = web_profile_owner(&target_monitors).map(|monitor| monitor.id.clone());
        // Before the actions: what they spawn and move carries it. The monitors' rectangles are the areas to cover.
        let split = self.placement.mode == DisplayScreenType::SpanAcross && !self.one_window;
        self.picture = split
            .then(|| placement::span_parts(&target_monitors, ScreenArea::DisplayBound))
            .flatten()
            .map(|union| [union.left, union.top, union.right, union.bottom]);
        let applied = self.apply(actions, ctx);
        self.monitors = target_monitors;
        self.replan_pending = false;
        self.refresh_web_profiles();
        if !changed.is_empty() {
            // Unchanged monitors cannot change the master.
            self.elect(ctx);
        }
        applied
    }

    /// The profile the renderer of `monitor` asks for: the persistent one when it is the web profile owner.
    fn web_profile_for(&self, monitor: &str) -> ProfileKind {
        if self.web_owner.as_deref() == Some(monitor) {
            ProfileKind::Persistent
        } else {
            ProfileKind::Ephemeral
        }
    }

    /// Sets the working copy of every stored assignment from its slot's job: the path when the file exists now, else none
    /// (WR-01, D-050). The assignment of a renderer that is already running was made before the editor wrote, restored
    /// or deleted a copy, and the renderer reads it again at its next Hello; this runs on the service's main thread before
    /// a respawn, so a copy written before the respawn is in what the new renderer reads and a deleted one is gone. A slot
    /// without a job and an assignment of a theme whose engine has no set keep what they have.
    fn refresh_working_copies(&self) {
        let mut assignments = lock_assignments(&self.assignments);
        for (slot, assignment) in assignments.iter_mut() {
            if let Some(job) = self.job_of_slot(*slot) {
                assignment.properties = job.working_copy();
            }
        }
    }

    /// Makes every stored assignment ask for the kind the current web profile owner implies, so the next start of each
    /// slot follows the primary monitor; a running renderer keeps its lease until it ends.
    fn refresh_web_profiles(&mut self) {
        let owner = self.web_owner.clone();
        let mut assignments = lock_assignments(&self.assignments);
        for assignment in assignments.values_mut() {
            assignment.web_profile = if owner.as_deref() == Some(assignment.monitor.as_str()) {
                ProfileKind::Persistent
            } else {
                ProfileKind::Ephemeral
            };
        }
    }

    /// The renderers that run now as targets: each monitor with a renderer and the theme it plays.
    fn running_targets(&self) -> Vec<Target> {
        self.monitors
            .iter()
            .map(|monitor| Target {
                monitor: monitor.clone(),
                theme: self.theme_of_monitor(&monitor.id),
            })
            .collect()
    }

    /// Carries out `actions` (see [`placement::placement_actions`]).
    fn apply(&mut self, actions: Vec<PlacementAction>, ctx: &Ctx<'_>) -> Applied {
        let mut applied = Applied::default();
        for action in actions {
            match action {
                PlacementAction::Spawn(target) => {
                    if self.spawn(&target.monitor, ctx) {
                        applied.started += 1;
                    } else {
                        applied.failed += 1;
                    }
                }
                // A placement that no longer names the monitor: it left, or a mode change dropped its surface.
                PlacementAction::Close(id) => self.close(&id, CloseCause::MonitorGone, ctx),
                PlacementAction::SetRect(id, rect) => self.move_to(&id, rect, ctx),
                PlacementAction::Replace { target, from } => self.replace_theme(&target, &from, ctx),
            }
        }
        applied
    }

    /// The target keeps its surface and plays another theme now (a display mode change moved a theme onto it): its
    /// surface goes onto the new rectangle, its renderer joins the group of the new theme and loads the new source in
    /// place when both engines can (mpv), else it is closed and comes back with the new assignment. The renderers of
    /// other targets are not touched.
    fn replace_theme(&mut self, target: &Target, from: &str, ctx: &Ctx<'_>) {
        let id = target.monitor.id.as_str();
        self.move_to(id, target.monitor.rect, ctx);
        let Some(job) = self.jobs.get(&target.theme).cloned() else {
            tracing::warn!(monitor = %id, theme = ?target.theme, "no theme change, the theme has no job");
            return;
        };
        let running_engine = self.jobs.get(from).map(|old| old.engine);
        let in_place = running_engine.is_some_and(|running| loads_in_place(running, job.engine));
        let theme = job.folder();
        let slot = self.retarget(id, job, ctx.renderers);
        self.trim_time_base(from);
        if let Some(slot) = slot {
            self.share_time_base(&theme, Some(slot), ctx.renderers);
            let reached = match USE_TRANSITION {
                UseTransition::LoadSource if in_place => self.load_slot(slot, ctx.renderers),
                _ => self.restart_slot(slot, ctx.renderers),
            };
            tracing::info!(slot, monitor = %id, theme = ?target.theme, from = ?from, in_place, reached, "the theme of a surface changed");
        }
        self.revive_stopped(ctx.supervisor);
    }

    /// Starts the renderer for `monitor`; `false` when it could not be started.
    fn spawn(&mut self, monitor: &MonitorInfo, ctx: &Ctx<'_>) -> bool {
        let theme = self.theme_of_monitor(&monitor.id);
        if !self.jobs.contains_key(&theme) {
            tracing::warn!(monitor = %monitor.id, theme = ?theme, "no renderer starts, the theme has no job");
            return false;
        }
        let Some(slot) = self.slots.assign(&monitor.id) else {
            tracing::error!(monitor = %monitor.id, "no free renderer slot");
            return false;
        };
        let web_profile = self.web_profile_for(&monitor.id);
        let time_base = self.time_base_for(&theme);
        if let Some(job) = self.jobs.get(&theme) {
            let mut assignment = job.assignment(slot, monitor, web_profile, time_base, self.picture);
            // A renderer starts with the volume the sound rules allow now.
            assignment.settings = self.playback_for(job);
            lock_assignments(&self.assignments).insert(slot, assignment);
        }
        // The renderer joins the group of its theme: one master clock and one sound per theme (D-04, D-05). A theme that
        // now plays on more than one monitor tells the renderers that were there first (D-043).
        lock(ctx.renderers).groups.insert(slot, theme.clone());
        self.share_time_base(&theme, Some(slot), ctx.renderers);
        self.budgets.remove(&slot);
        self.stopped.remove(&slot);
        if self
            .governor
            .as_ref()
            .is_some_and(|governor| governor.closes(&monitor.id))
        {
            // A monitor that appears while a rule has the renderers closed gets its renderer with the others.
            self.rule_closed.close(slot, true);
            tracing::info!(slot, monitor = %monitor.id, "a rule holds the wallpaper closed, the renderer of the new monitor waits");
            return true;
        }
        match ctx.supervisor.spawn(slot) {
            Ok(()) => true,
            Err(error) => {
                tracing::error!(%error, slot, monitor = %monitor.id, "cannot start the renderer");
                // The slot is wanted but has no renderer: `revive_stopped` retries it on the next Use or reload, and the
                // next snapshot does not take the monitor for a running one by mistake (WR-01).
                self.stopped.insert(slot);
                false
            }
        }
    }

    /// explorer.exe started again. Renderers that still run are closed (their surfaces have to be replaced) and each
    /// monitor's renderer is started once more when its predecessor has ended; a monitor without a running renderer
    /// gets a fresh one at once. `false` when restarts come too fast and this one was ignored.
    fn shell_restarted(&mut self, ctx: &Ctx<'_>) -> bool {
        // Every renderer started below reads its assignment at its Hello: it holds the copy as it is now (WR-01).
        self.refresh_working_copies();
        let now = Instant::now();
        let running = ctx.supervisor.slots();
        let mut to_close = Vec::new();
        let mut to_start = Vec::new();
        for slot in self.slots.active_slots() {
            // A closed renderer comes back through whoever closed it, not with the shell.
            if self.rule_closed.is_closed(slot) {
                continue;
            }
            if !running.contains(&slot) {
                to_start.push(slot);
            // Without a connection the renderer is still starting: it attaches to the new shell by itself, or ends
            // with the surface-lost code inside the restart window and is replaced for free.
            } else if lock(ctx.renderers).connections.contains_key(&slot) {
                to_close.push(slot);
            }
        }
        if !self.shell.begin(now, to_close.iter().copied()) {
            tracing::warn!("the shell restarted again right away, not acting on it");
            return false;
        }
        tracing::info!(closing = ?to_close, starting = ?to_start, "the shell restarted, replacing the renderers");
        for slot in to_close {
            send_to(ctx.renderers, slot, &ToRenderer::Close);
        }
        for slot in to_start {
            self.budgets.remove(&slot);
            self.stopped.remove(&slot);
            if let Err(error) = ctx.supervisor.spawn(slot) {
                tracing::warn!(%error, slot, "cannot start a renderer after the shell restarted");
            }
        }
        true
    }

    /// The renderer of monitor `id` is closed, and only it, for `cause`. The slot stays reserved until that renderer has
    /// ended, so a monitor plugged in right now cannot get a slot that is still in use.
    fn close(&mut self, id: &str, cause: CloseCause, ctx: &Ctx<'_>) {
        let Some(slot) = self.slots.retire(id) else {
            return;
        };
        lock_assignments(&self.assignments).remove(&slot);
        let theme = self.targets.remove(id);
        lock(ctx.renderers).groups.remove(&slot);
        self.rule_closed.forget(slot);
        self.paused_since.remove(&slot);
        self.prune_time_bases();
        if let Some(theme) = theme {
            self.trim_time_base(&theme);
        }
        // A renderer that has not said Hello yet has no connection: it is told to close when it does, because its
        // assignment is gone.
        let told = send_to(ctx.renderers, slot, &ToRenderer::Close);
        cause.log(slot, id, told);
        if self.stopped.remove(&slot) && !ctx.supervisor.slots().contains(&slot) {
            // Nothing runs and nothing will restart, so no exit event will come to free the slot.
            self.slots.release(slot);
            self.budgets.remove(&slot);
        }
    }

    /// The surface of monitor `id` is put on `rect`, its monitor's rectangle after a display change (it may be the
    /// same one as before), with the picture the fleet's placement has now: its renderer keeps playing and re-places its
    /// surface.
    fn move_to(&mut self, id: &str, rect: RectPx, ctx: &Ctx<'_>) {
        let Some(slot) = self.slots.slot_of(id) else {
            return;
        };
        let moved = self
            .monitors
            .iter()
            .find(|monitor| monitor.id == id)
            .is_none_or(|monitor| monitor.rect != rect);
        let rect = [rect.left, rect.top, rect.right, rect.bottom];
        let picture = self.picture;
        // A renderer started later, or restarted, uses the new rectangle and picture. What the renderer had of a picture
        // until now decides the message.
        let before = lock_assignments(&self.assignments)
            .get_mut(&slot)
            .and_then(|assignment| {
                assignment.rect = rect;
                std::mem::replace(&mut assignment.picture, picture)
            });
        let changed = moved || before != picture;
        let told = send_to(ctx.renderers, slot, &place_message(before, rect, picture));
        tracing::info!(slot, monitor = %id, ?rect, told, changed, "re-placing its surface");
    }
}

/// How an accepted Use reaches the renderers that run (D-26).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "Restart is the fallback USE_TRANSITION is switched to if the maintainer sees a black frame on a switch"
)]
enum UseTransition {
    /// The running renderers load the new video in place; nothing restarts.
    LoadSource,
    /// The renderers are closed and new ones start with the new job.
    Restart,
}

/// The transition a Use takes: the renderers keep running and load the new video (D-26, RESEARCH assumption A5).
const USE_TRANSITION: UseTransition = UseTransition::LoadSource;

/// What decide_use needs to know about a Use request.
#[derive(Debug)]
struct UseInput<'a> {
    /// The folder the Portal named.
    folder: &'a str,
    /// What the theme gate made of the folder: the job to play, or why the theme is refused.
    gate: Result<Job, ThemeRejection>,
    /// The folder selected now.
    selected: &'a str,
    /// Whether renderers run.
    running: bool,
    /// The engine of the job the renderers play now, when the fleet has a job.
    running_engine: Option<EngineType>,
    /// What the fullscreen rule does to the wallpaper now.
    rule: RuleState,
    /// Whether the library is being moved.
    moving: bool,
}

/// What a Use request leads to.
#[derive(Debug)]
enum UseDecision {
    /// Nothing changes; the Portal is told why.
    Refuse(UseRefusal),
    /// The theme is the selected one and plays: nothing is reloaded.
    AlreadyApplied,
    /// Renderers run: they switch to this job.
    Load(Job),
    /// Renderers run on another engine than this job needs: they are closed and new ones start for it.
    Restart(Job),
    /// No renderer runs: the fleet starts for this job.
    Start(Job),
}

/// The refusal the Portal is told for a theme the gate rejected.
fn refusal_of(rejection: &ThemeRejection) -> UseRefusal {
    match rejection {
        ThemeRejection::NothingSelected | ThemeRejection::FolderMissing { .. } => UseRefusal::NotFound,
        ThemeRejection::TypeNotPlayable { .. } => UseRefusal::TypeNotPlayable,
        ThemeRejection::NeedsNewerApp { .. } => UseRefusal::NewerVersion,
        // No available engine for the type is not a damaged theme (UI-SPEC, Use-disabled reason 4).
        ThemeRejection::SourceInvalid { reason, .. } if reason.starts_with(engines::NO_ENGINE) => UseRefusal::NoEngine,
        ThemeRejection::InfoUnreadable { .. } | ThemeRejection::SourceInvalid { .. } => UseRefusal::Corrupt,
    }
}

/// Decides a Use request without touching anything (D-17, D-23, LIB-08): a refusal changes neither the selection nor
/// the wallpaper. The library move comes first, then the fullscreen rule, then the gate's verdict on the theme.
fn decide_use(input: &UseInput<'_>) -> UseDecision {
    if input.moving {
        return UseDecision::Refuse(UseRefusal::Moving);
    }
    match input.rule {
        RuleState::Paused => return UseDecision::Refuse(UseRefusal::RulePaused),
        RuleState::Closed => return UseDecision::Refuse(UseRefusal::RuleClosed),
        RuleState::None => {}
    }
    let job = match &input.gate {
        Ok(job) => job,
        Err(rejection) => return UseDecision::Refuse(refusal_of(rejection)),
    };
    if input.running && input.folder == input.selected {
        return UseDecision::AlreadyApplied;
    }
    if input.running {
        // A new renderer when the engine changes, and whenever either engine cannot load another file in place.
        if input
            .running_engine
            .is_some_and(|running| loads_in_place(running, job.engine))
        {
            UseDecision::Load(job.clone())
        } else {
            UseDecision::Restart(job.clone())
        }
    } else {
        UseDecision::Start(job.clone())
    }
}

/// What a Use did, for the main loop to fold into the tray and the timers.
struct UseDone {
    /// The answer for the Portal.
    outcome: UseOutcome,
    /// The new tray status, when it changed.
    status: Option<Status>,
}

impl UseDone {
    fn refused(reason: UseRefusal) -> Self {
        Self {
            outcome: UseOutcome::Refused(reason),
            status: None,
        }
    }

    fn applied(status: Option<Status>) -> Self {
        Self {
            outcome: UseOutcome::Applied,
            status,
        }
    }

    fn failed(reason: String) -> Self {
        Self {
            outcome: UseOutcome::Failed { reason },
            status: None,
        }
    }
}

/// Handles the Portal's Use: the theme gate decides (T-03-22), the selection is stored, and the renderers switch to
/// the new wallpaper (D-26) or, when none runs, start for it like a service start does. A refused Use changes nothing.
///
/// In Per display the Use acts on the target monitor only (`Engine.ScreenDevice`, the first monitor when it names none):
/// its entry of `Engine.DisplayAssignments` is replaced and only its renderer loads, restarts or starts (D-02); Span and
/// Duplicate put the theme on every monitor.
///
/// A Use while the user has the wallpaper closed from the tray opens the wallpaper again as a whole, as the legacy Use
/// starts the engine: the stored placement is applied, the Use in it, so every other monitor gets its own theme back.
fn handle_use(
    folder: &str,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&std::path::Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> UseDone {
    handle_use_on(folder, None, host, fleet, data_root, platform, ctx)
}

/// [`handle_use`] for a named monitor: in Per display `monitor` (a monitor id) replaces the Display Preferences target, so
/// cycling can change each monitor in turn (SVC-01, D-20). A monitor the OS does not report refuses the Use; Span and
/// Duplicate ignore it.
fn handle_use_on(
    folder: &str,
    monitor: Option<&str>,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&std::path::Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> UseDone {
    let Some(root) = data_root else {
        return UseDone::refused(UseRefusal::Unavailable);
    };
    let per_display = host.settings().engine.display_screen_type == DisplayScreenType::PerDisplay;
    // The monitor a Per display Use acts on, looked at before anything changes: a Use with no monitor to show it on is
    // refused, not half applied.
    let connected = platform.monitors();
    let target = if per_display {
        let found = match monitor {
            Some(id) => connected
                .iter()
                .find(|known| known.id.eq_ignore_ascii_case(id))
                .cloned(),
            None => placement::target_monitor(&connected, &host.settings().engine.screen_device).cloned(),
        };
        if found.is_none() {
            tracing::info!("use refused: the OS reports no monitor");
            return UseDone::refused(UseRefusal::Unavailable);
        }
        found
    } else {
        None
    };
    let (decision, kind) = {
        let settings = host.settings();
        let theme = check_selected(&settings.library_location(root), folder, &app_version(), PLAYABLE);
        let kind = theme.as_ref().ok().map(|theme| theme.info.kind);
        let gate = theme.and_then(|theme| {
            job_for(
                &theme,
                &settings.engine,
                settings.backgroundog.pause,
                settings.portal.theme_mode,
                &settings.general.user_agent,
                &fleet.engines,
            )
            .map_err(|reason| ThemeRejection::SourceInvalid {
                folder: folder.to_owned(),
                reason,
            })
        });
        // What plays where the Use lands: the target monitor in Per display, every monitor otherwise.
        let (selected, running, running_engine) = match &target {
            Some(monitor) => {
                let slot = fleet.slots.slot_of(&monitor.id);
                let theme = fleet.targets.get(&monitor.id).map(String::as_str);
                (
                    theme.unwrap_or(""),
                    slot.is_some_and(|slot| ctx.supervisor.slots().contains(&slot)),
                    theme.and_then(|theme| fleet.jobs.get(theme)).map(|job| job.engine),
                )
            }
            None => (
                settings.library.selected.as_str(),
                // After a tray Close nothing of the fleet runs: a renderer that is still ending does not count.
                fleet.has_jobs() && !fleet.closed_by_user && !ctx.supervisor.pids().is_empty(),
                fleet.job().map(|job| job.engine),
            ),
        };
        let input = UseInput {
            folder,
            gate,
            selected,
            running,
            running_engine,
            rule: fleet.rule_state(),
            moving: fleet.library_move.is_some(),
        };
        (decide_use(&input), kind)
    };
    let (job, starting, transition) = match decision {
        UseDecision::Refuse(reason) => {
            tracing::info!(?reason, "use refused");
            return UseDone::refused(reason);
        }
        UseDecision::AlreadyApplied => {
            tracing::debug!("the theme is already in use, nothing is reloaded");
            if host.settings().library.selected != folder
                && let Ok(()) = host.update(|settings| settings.library.selected = folder.to_owned())
            {
                fleet.placement.selected = folder.to_owned();
            }
            return UseDone::applied(None);
        }
        UseDecision::Load(job) => (job, false, USE_TRANSITION),
        UseDecision::Restart(job) => (job, false, UseTransition::Restart),
        UseDecision::Start(job) => (job, true, USE_TRANSITION),
    };
    // The monitors the new wallpaper covers: the whole monitor or its work area, chosen by the job.
    let covered = with_area(connected, job.screen);
    let target = target.and_then(|monitor| covered.iter().find(|known| known.id == monitor.id).cloned());
    if starting && covered.is_empty() {
        tracing::info!("use refused: the OS reports no monitor");
        return UseDone::refused(UseRefusal::Unavailable);
    }
    // The assignments to store: the target monitor's entry replaced, the others as they were.
    let assignments = match &target {
        Some(monitor) => {
            let entry = placement::assignment_for(monitor, &job.folder());
            let Some(list) = placement::with_assignment(fleet.placement.assignments.as_deref(), entry) else {
                tracing::warn!("the display assignments are full, nothing was changed");
                return UseDone::failed("too many monitors have a wallpaper assigned".to_owned());
            };
            Some(list)
        }
        None => None,
    };
    if let Err(reason) = host.update(|settings| {
        settings.library.selected = folder.to_owned();
        if let Some(list) = &assignments {
            settings.engine.display_assignments = Some(list.clone());
        }
    }) {
        tracing::warn!(%reason, "the selection cannot be saved, nothing was changed");
        return UseDone::failed(reason);
    }
    fleet.placement.selected = job.folder();
    if let Some(list) = assignments {
        fleet.placement.assignments = Some(list);
    }
    let title = job.title.clone();
    let fallback = job.fallback.clone();
    if !starting {
        let reached = match &target {
            Some(monitor) => {
                let slot = fleet.retarget(&monitor.id, job, ctx.renderers);
                let reached = slot.filter(|slot| match transition {
                    UseTransition::LoadSource => fleet.load_slot(*slot, ctx.renderers),
                    UseTransition::Restart => fleet.restart_slot(*slot, ctx.renderers),
                });
                fleet.elect(ctx);
                usize::from(reached.is_some())
            }
            None => {
                fleet.put_everywhere(&job.folder(), ctx.renderers);
                let reached = match transition {
                    UseTransition::LoadSource => fleet.load_source(job, ctx.renderers),
                    UseTransition::Restart => fleet.restart_with(job, ctx.renderers),
                };
                reached.len()
            }
        };
        fleet.revive_stopped(ctx.supervisor);
        tracing::info!(?kind, ?transition, renderers = reached, "theme used");
        return UseDone::applied(Some(Status::Starting { title, fallback }));
    }
    apply_gpu_preference(platform, host.settings().engine.gpu_preference);
    let applied = if fleet.closed_by_user {
        // The wallpaper was closed from the tray: the Use opens all of it again, like a start of Sucrose.
        rebuild_jobs(host.settings(), fleet, root);
        fleet.adopt_job(job);
        fleet.open_by_user(covered, ctx)
    } else {
        match &target {
            // One monitor is placed and no snapshot applied, so the monitors are taken note of here: a service that
            // started with nothing to play has none from before.
            Some(monitor) => {
                fleet.note_connected(&covered);
                fleet.start_target(monitor, job, ctx)
            }
            None => {
                fleet.adopt_job(job);
                fleet.apply_snapshot(covered, ctx)
            }
        }
    };
    // Its timer and notifications follow after the event (see `GovernorInputs`).
    if fleet.governor.is_none() {
        let settings = host.settings();
        start_governor(
            fleet,
            &RuleSet::from_settings(&settings.backgroundog),
            settings.backgroundog.pause,
        );
    }
    tracing::info!(?kind, started = applied.started, failed = applied.failed, "theme used");
    if applied.started == 0 {
        let reason = NO_RENDERER_STARTED.to_owned();
        return UseDone {
            outcome: UseOutcome::Failed { reason: reason.clone() },
            status: Some(Status::Failed {
                reason,
                hint: CHECK_THE_LOG.to_owned(),
            }),
        };
    }
    UseDone {
        ..UseDone::applied(Some(Status::Starting { title, fallback }))
    }
}

/// The folders cycling may pick from, in the order the Portal lists the library. A library folder that does not exist yet
/// (a fresh install, before the library maintenance the Portal asks for creates it) gives no themes with a debug line, as
/// the legacy `Cycyling.Check` and `Change` returned quietly when `Directory.Exists` was false; an error is a location
/// that exists but cannot be listed.
fn scan_cycle_themes(settings: &Settings, root: &Path) -> std::io::Result<Vec<String>> {
    let location = settings.library_location(root);
    let scan = match library::scan(&location, &app_version()) {
        Ok(scan) => scan,
        Err(error) if library::folder_missing(&location, &error) => {
            tracing::debug!(%error, "cycling finds no library folder yet");
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    Ok(cycling::library_order(
        scan.themes,
        PLAYABLE,
        settings.portal.library_sort_mode,
        settings.portal.library_sort_kind,
        i18n::locale(),
    ))
}

/// What a cycling step is made from: `themes` and the settings and monitors the service holds now.
fn cycle_input_from(settings: &Settings, fleet: &Fleet, themes: Vec<String>) -> cycling::CycleInput {
    cycling::CycleInput {
        themes,
        exclusion: settings.cycling.exclusion.clone(),
        mode: settings.cycling.transition_type,
        scope: settings.cycling.monitor_type,
        display_type: settings.engine.display_screen_type,
        selected: settings.library.selected.clone(),
        monitors: fleet
            .targets
            .iter()
            .map(|(id, folder)| (id.clone(), folder.clone()))
            .collect(),
        target: placement::target_monitor(&fleet.connected, &settings.engine.screen_device)
            .map(|monitor| monitor.id.clone())
            .unwrap_or_default(),
    }
}

/// [`cycle_input_from`] with the themes kept in `cache` while the library and the sort are as they were (the tray and the
/// Portal ask after every loop event); `None` without a library root. A library that cannot be read has no themes.
fn cycle_input(
    host: &SettingsHost,
    fleet: &Fleet,
    data_root: Option<&Path>,
    cache: &mut cycling::ThemeCache,
) -> Option<cycling::CycleInput> {
    let root = data_root?;
    let settings = host.settings();
    let themes = cache
        .themes(
            &settings.library_location(root),
            settings.portal.library_sort_mode,
            settings.portal.library_sort_kind,
            i18n::locale(),
            || {
                scan_cycle_themes(settings, root).unwrap_or_else(|error| {
                    tracing::warn!(%error, "cycling cannot read the library");
                    Vec::new()
                })
            },
        )
        .to_vec();
    Some(cycle_input_from(settings, fleet, themes))
}

/// Runs one cycling step now and puts the tray in step with what it changed: the timer's, and the tray's Change Wallpaper. The
/// interval starts again in full; a step that arrives while the interval was only just restarted (the other of the two ran
/// first) or while a rule holds the clock does nothing, so a tray click and a timer that meet change the wallpaper once.
#[allow(clippy::too_many_arguments)]
fn change_wallpaper_now(
    cycling: &mut CyclingModule,
    timers: &LoopTimers,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
    status: &mut Status,
    tray: Option<&Tray>,
) {
    let now = Instant::now();
    if cycling.fresh(now) || cycling.paused() {
        tracing::debug!("cycling changes once: the interval was just restarted or a rule holds the clock");
        return;
    }
    run_timers(timers, cycling.restart(now).into_iter().collect());
    if let Some(next) = cycle_wallpaper(host, fleet, data_root, platform, ctx) {
        *status = next;
        tracing::info!(status = %status.text(), "wallpaper status");
        if let Some(tray) = tray {
            show_tray(tray, status, fleet.rule());
        }
    }
}

/// One cycling step (SVC-01, D-20): the library is scanned and sorted as the Portal lists it, the next themes are picked
/// by the legacy rules and each change goes through the Use path of its monitor, so the settings the service writes, the
/// stored placement and the renderers stay consistent. Nothing changes while the wallpaper is closed, a rule holds it or
/// the library moves. Returns the tray status the last change set, if any.
fn cycle_wallpaper(
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&std::path::Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> Option<Status> {
    let root = data_root?;
    if fleet.closed_by_user
        || !fleet.has_jobs()
        || fleet.library_move.is_some()
        || !matches!(fleet.rule_state(), RuleState::None)
    {
        tracing::debug!("cycling waits: the wallpaper is closed, held by a rule or the library moves");
        return None;
    }
    let input = {
        let settings = host.settings();
        let themes = match scan_cycle_themes(settings, root) {
            Ok(themes) => themes,
            Err(error) => {
                tracing::warn!(%error, "cycling cannot read the library");
                return None;
            }
        };
        cycle_input_from(settings, fleet, themes)
    };
    if !cycling::can_cycle(&input) {
        tracing::info!("cycling has nothing to change");
        return None;
    }
    let mut status = None;
    for change in cycling::next_assignments(&input, &mut cycling::random_below).changes {
        let monitor = change.monitor.as_deref().unwrap_or("all");
        let done = handle_use_on(
            &change.folder,
            change.monitor.as_deref(),
            host,
            fleet,
            data_root,
            platform,
            ctx,
        );
        if matches!(done.outcome, UseOutcome::Applied) {
            tracing::info!(monitor, theme = %change.folder, "cycling changed");
            if done.status.is_some() {
                status = done.status;
            }
        } else {
            tracing::info!(monitor, theme = %change.folder, outcome = ?done.outcome, "cycling could not change");
        }
    }
    status
}

/// The folder a finished store install asks Auto Start (`Engine.StoreStart`) to apply: the new folder of a
/// [`StoreInstallView::Done`] while the setting is on, whatever the theme's type (D-38, as the legacy store card).
fn store_start_folder(event: &PortalEvent, store_start: bool) -> Option<&str> {
    match event {
        PortalEvent::StoreInstall {
            stage: StoreInstallView::Done { folder },
            ..
        } if store_start => Some(folder),
        _ => None,
    }
}

/// What the Portal is told after Auto Start tried the Use path for the installed `folder`: [`StoreInstallView::Started`] when
/// the theme was applied, else [`StoreInstallView::Done`] (the theme is installed only; legacy: not while the wallpaper is
/// paused or closed) with the reason logged.
fn store_start_answer(card: StoreCardRef, folder: String, outcome: &UseOutcome) -> PortalEvent {
    let stage = if matches!(outcome, UseOutcome::Applied) {
        StoreInstallView::Started { folder }
    } else {
        tracing::info!(reason = ?outcome, "store auto start skipped");
        StoreInstallView::Done { folder }
    };
    PortalEvent::StoreInstall { card, stage }
}

/// Folds the store worker's answer into the service: a finished install with Auto Start on runs the Use path for the new
/// folder here, on the service loop (placement and renderers belong to it), and the Portal is told whether it was applied.
/// Every other answer goes to the Portal as it is. Returns the answer and the tray status the Use changed, if any.
fn store_auto_start(
    event: PortalEvent,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&std::path::Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> (PortalEvent, Option<Status>) {
    let Some(folder) = store_start_folder(&event, host.settings().engine.store_start).map(str::to_owned) else {
        return (event, None);
    };
    let PortalEvent::StoreInstall { card, .. } = event else {
        return (event, None);
    };
    let done = handle_use(&folder, host, fleet, data_root, platform, ctx);
    (store_start_answer(card, folder, &done.outcome), done.status)
}

/// The folder a finished create asks Auto Start (`Engine.LibraryStart`) to apply: the new folder of a
/// [`CreateStageView::Done`] while the setting is on, whatever the theme's type (D-38, the path of the store's Auto Start).
fn create_start_folder(event: &PortalEvent, library_start: bool) -> Option<&str> {
    match event {
        PortalEvent::CreateProgress(CreateStageView::Done { folder }) if library_start => Some(folder),
        _ => None,
    }
}

/// What the Portal is told after Auto Start tried the Use path for the created `folder`: [`CreateStageView::Started`] when the
/// theme was applied, else [`CreateStageView::Done`] (the theme is created only; legacy: not while the wallpaper is paused or
/// closed) with the reason logged.
fn create_start_answer(folder: String, outcome: &UseOutcome) -> PortalEvent {
    let stage = if matches!(outcome, UseOutcome::Applied) {
        CreateStageView::Started { folder }
    } else {
        tracing::info!(reason = ?outcome, "create auto start skipped");
        CreateStageView::Done { folder }
    };
    PortalEvent::CreateProgress(stage)
}

/// Folds the theme worker's answer into the service: a created theme with Auto Start on runs the Use path for the new folder
/// here, on the service loop (placement and renderers belong to it), and the Portal is told whether it was applied. Every other
/// answer goes to the Portal as it is. Returns the answer and the tray status the Use changed, if any.
fn create_auto_start(
    event: PortalEvent,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&std::path::Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> (PortalEvent, Option<Status>) {
    let Some(folder) = create_start_folder(&event, host.settings().engine.library_start).map(str::to_owned) else {
        return (event, None);
    };
    let done = handle_use(&folder, host, fleet, data_root, platform, ctx);
    (create_start_answer(folder, &done.outcome), done.status)
}

/// What the Portal is told the service is doing now.
fn current_runtime(host: &SettingsHost, fleet: &Fleet, supervisor: &Supervisor, tray_visible: bool) -> RuntimeState {
    let running = fleet.has_jobs() && !supervisor.pids().is_empty();
    let slots = supervisor.slots();
    let mut runtime = runtime_state(
        host.settings(),
        running,
        fleet.rule_state(),
        fleet.library_move.is_some(),
        tray_visible,
        fleet.engines_running(&slots),
        fleet.displays(&slots),
    );
    // The theme on the target monitor in Per display, the single theme otherwise.
    runtime.selected = fleet
        .shown_theme(&host.settings().library.selected)
        .map(|theme| clip(&theme));
    // Every surface names the same first match (D-25, D-27).
    runtime.rule_condition = fleet.rule().map(|(condition, _)| condition);
    runtime
}

impl Fleet {
    /// What every monitor shows (D-02, D-07, D-08): the connected monitors of the last snapshot and the stored
    /// assignments of monitors that are not connected, with what plays on each now.
    fn displays(&self, running: &[u8]) -> Vec<DisplayView> {
        let targets = self.placement.targets(&self.connected, self.one_window);
        let playing: BTreeMap<String, EngineType> = self.engines_running(running).into_iter().collect();
        // A Span of one window is one renderer over every monitor: the Portal sees each monitor playing its theme.
        let (targets, playing) = placement::spread_span(targets, playing, &self.connected);
        placement::display_views(
            &self.connected,
            &targets,
            self.placement.assignments.as_deref().unwrap_or_default(),
            &playing,
        )
    }

    /// The theme the Portal calls selected: in Per display the one placed on the target monitor (none when that monitor
    /// has no wallpaper), otherwise the single `stored` theme (`Library.Selected`), none while it is empty. Before the
    /// first snapshot no monitor is known and the stored theme stands in.
    fn shown_theme(&self, stored: &str) -> Option<String> {
        let single = Some(stored).filter(|theme| !theme.is_empty()).map(str::to_owned);
        if self.placement.mode != DisplayScreenType::PerDisplay || self.connected.is_empty() {
            return single;
        }
        let target = placement::target_monitor(&self.connected, &self.placement.screen_device)?;
        self.placement
            .targets(&self.connected, self.one_window)
            .into_iter()
            .find(|placed| placed.monitor.id == target.id)
            .map(|placed| placed.theme)
    }

    /// The renderer of the monitor `id` closes for `cause` and the monitor leaves the fleet's placement: what Remove
    /// Wallpaper and a tray Close do to one monitor. The Windows wallpaper is left as it is; the other monitors play on.
    fn drop_monitor(&mut self, id: &str, cause: CloseCause, ctx: &Ctx<'_>) {
        self.close(id, cause, ctx);
        self.monitors.retain(|monitor| monitor.id != id);
        self.elect(ctx);
    }

    /// Close Wallpaper from the tray (TRAY-02, D-33; the legacy Launcher stops the engine): the renderer of every
    /// monitor closes, also one a rule holds closed or that waits for a restart, and nothing is placed again until
    /// [`Fleet::open_by_user`] or a Use. No setting is touched: the placement stays what the settings say, so Open
    /// Wallpaper and the next start of Sucrose play it again. Returns how many monitors lost their renderer.
    fn close_by_user(&mut self, ctx: &Ctx<'_>) -> usize {
        let ids = self.monitor_ids();
        for id in &ids {
            self.drop_monitor(id, CloseCause::TrayClose, ctx);
        }
        self.closed_by_user = true;
        ids.len()
    }

    /// Open Wallpaper after a tray Close: the placement is applied to `monitors` as a start of Sucrose applies it, so
    /// every monitor that has a wallpaper assigned gets its own theme back.
    fn open_by_user(&mut self, monitors: Vec<MonitorInfo>, ctx: &Ctx<'_>) -> Applied {
        self.closed_by_user = false;
        self.apply_snapshot(monitors, ctx)
    }
}

/// Why the renderer of one monitor is closed; the log line of each cause names it, so the log of a tray Close does not
/// read like a monitor that was unplugged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseCause {
    /// The placement no longer names the monitor: it was removed (or a mode change dropped its surface).
    MonitorGone,
    /// The user chose Close Wallpaper in the tray.
    TrayClose,
    /// The user removed the wallpaper of the monitor (Remove Wallpaper in the Portal).
    Removed,
}

impl CloseCause {
    /// Logs the close of the renderer in `slot` of monitor `monitor`; `told` says whether it was told to close at once.
    /// The monitor-removal text is quoted by earlier verification records and stays as it was.
    fn log(self, slot: u8, monitor: &str, told: bool) {
        match self {
            Self::MonitorGone => {
                tracing::info!(slot, monitor = %monitor, told, "the monitor is gone, closing its renderer")
            }
            Self::TrayClose => tracing::info!(
                slot,
                monitor = %monitor,
                told,
                "the wallpaper was closed from the tray, closing its renderer"
            ),
            Self::Removed => tracing::info!(
                slot,
                monitor = %monitor,
                told,
                "the wallpaper of the monitor was removed, closing its renderer"
            ),
        }
    }
}

/// What the tray says when the last wallpaper was removed.
const WALLPAPER_REMOVED: &str = "the wallpaper was removed";

/// What the tray says while the user has the wallpaper closed from the tray.
const WALLPAPER_CLOSED: &str = "the wallpaper was closed";

/// Handles the Portal's Remove Wallpaper (D-07). Never deletes a theme or a file: it only changes what the settings
/// assign.
///
/// `Some(id)`: the entry of that monitor leaves `Engine.DisplayAssignments`; in Per display its renderer closes too (an
/// entry of a monitor that is not connected has none, and nothing restarts). `None` stops the single wallpaper of Span
/// and Duplicate: every renderer closes and `Library.Selected` is empty until the next Use. Returns the tray status
/// when no renderer is left.
fn handle_remove(
    monitor_id: Option<&str>,
    host: &mut SettingsHost,
    fleet: &mut Fleet,
    ctx: &Ctx<'_>,
) -> Option<Status> {
    if fleet.library_move.is_some() {
        tracing::info!("remove wallpaper ignored: the library is being moved");
        return None;
    }
    let per_display = fleet.placement.mode == DisplayScreenType::PerDisplay;
    match monitor_id {
        Some(id) => {
            let Some(list) = placement::remove_entry(fleet.placement.assignments.as_deref(), id) else {
                tracing::info!("remove wallpaper ignored: no such monitor has a wallpaper assigned");
                return None;
            };
            if let Err(reason) = host.update(|settings| settings.engine.display_assignments = Some(list.clone())) {
                tracing::warn!(%reason, "the assignments cannot be saved, nothing was removed");
                return None;
            }
            fleet.placement.assignments = Some(list);
            if per_display {
                let playing: Vec<String> = fleet
                    .monitors
                    .iter()
                    .filter(|monitor| placement::id_matches(monitor.stable_id(), id))
                    .map(|monitor| monitor.id.clone())
                    .collect();
                for device in playing {
                    fleet.drop_monitor(&device, CloseCause::Removed, ctx);
                }
            }
            tracing::info!("the wallpaper of a monitor was removed");
        }
        None => {
            if per_display {
                tracing::info!("remove wallpaper ignored: Per display removes one monitor's wallpaper at a time");
                return None;
            }
            if let Err(reason) = host.update(|settings| settings.library.selected.clear()) {
                tracing::warn!(%reason, "the selection cannot be saved, nothing was removed");
                return None;
            }
            fleet.placement.selected.clear();
            let playing: Vec<String> = fleet.monitors.iter().map(|monitor| monitor.id.clone()).collect();
            for device in playing {
                fleet.drop_monitor(&device, CloseCause::Removed, ctx);
            }
            tracing::info!("the single wallpaper was removed");
        }
    }
    fleet.prune_jobs();
    fleet.monitors.is_empty().then(|| Status::NoWallpaper {
        reason: WALLPAPER_REMOVED.to_owned(),
    })
}

impl Fleet {
    /// The monitor and the engine of each wallpaper that runs: the slots with a running renderer, by monitor, on the
    /// engine of the job of the theme that monitor plays (D-01). The Portal reads it to know whether a saved setting
    /// needs the restart prompt.
    fn engines_running(&self, running: &[u8]) -> Vec<(String, EngineType)> {
        running
            .iter()
            .filter_map(|slot| {
                let monitor = self.slots.monitor_of(*slot)?;
                let job = self.job_of_monitor(monitor)?;
                Some((monitor.to_owned(), job.engine))
            })
            .collect()
    }
}

/// Whether a wallpaper of `kind` on `engine` has developer tools to open: a Web, Url or YouTube wallpaper on a web engine.
fn has_developer_tools(kind: WallpaperType, engine: EngineType) -> bool {
    matches!(kind, WallpaperType::Web | WallpaperType::Url | WallpaperType::YouTube)
        && matches!(engine, EngineType::WebViewLive | EngineType::CefSharpLive)
}

/// The slot whose renderer Open DevTools goes to: the renderer that runs on `monitor` while the job is a wallpaper with
/// developer tools (see [`has_developer_tools`]). `None` for a monitor without a running renderer, another kind of
/// wallpaper or no wallpaper at all.
fn devtools_slot(
    job: Option<(WallpaperType, EngineType)>,
    slots: &SlotMap,
    running: &[u8],
    monitor: &str,
) -> Option<u8> {
    let (kind, engine) = job?;
    if !has_developer_tools(kind, engine) {
        return None;
    }
    slots.slot_of(monitor).filter(|slot| running.contains(slot))
}

/// Whether a restart asked for the engines `listed` touches the wallpaper that plays on `running`: only a wallpaper on
/// a listed engine restarts.
fn restart_affects(running: Option<EngineType>, listed: &[EngineType]) -> bool {
    running.is_some_and(|engine| listed.contains(&engine))
}

/// What the Portal is told when a restart is asked for while the library moves.
const RESTART_BUSY: &str = "Another change is still running. Try again in a moment.";

/// The restart of the Portal's prompt and of a permission: when a wallpaper is `wanted` by its type and engine its job is
/// built again from the settings as saved now (so the new certificate switch, arguments or hardware acceleration are
/// read) and the renderers restart on it, through the path of the engine change. Other wallpapers and no wallpaper at all
/// restart nothing. Returns how many renderers were closed to come back.
fn restart_wallpapers(
    wanted: impl Fn(WallpaperType, EngineType) -> bool,
    host: &SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    renderers: &SharedRenderers,
) -> Result<usize, String> {
    let affected: Vec<String> = fleet
        .jobs
        .iter()
        .filter(|(_, job)| wanted(job.kind, job.engine))
        .map(|(folder, _)| folder.clone())
        .collect();
    if affected.is_empty() {
        return Ok(0);
    }
    if fleet.library_move.is_some() {
        return Err(RESTART_BUSY.to_owned());
    }
    let Some(root) = data_root else {
        return Err("the library folder cannot be found".to_owned());
    };
    let settings = host.settings();
    let mut closed = 0;
    for folder in affected {
        let job = plan_for(
            &settings.library_location(root),
            &folder,
            &settings.engine,
            settings.backgroundog.pause,
            settings.portal.theme_mode,
            &settings.general.user_agent,
            &fleet.engines,
        )?;
        closed += fleet.restart_with(job, renderers).len();
    }
    Ok(closed)
}

/// Sends the Portal `runtime` when it differs from the last one sent (and remembers it either way, so a Portal that
/// connects later is told the current state by its Welcome). `true` when a Runtime event was offered. The runtime
/// state is never written to Sucrose.json (D-23, ARCH-04).
fn publish_runtime(portals: &mut PortalRegistry, last: &mut Option<RuntimeState>, runtime: RuntimeState) -> bool {
    if last.as_ref() == Some(&runtime) {
        return false;
    }
    portals.send(PortalEvent::Runtime(runtime.clone()));
    *last = Some(runtime);
    true
}

/// Sends the Portal the engine report when it differs from the last one sent (D-11, ENG-06). `true` when it was offered.
fn publish_engines(portals: &mut PortalRegistry, last: &mut Option<EngineReportView>, view: EngineReportView) -> bool {
    if last.as_ref() == Some(&view) {
        return false;
    }
    portals.send(PortalEvent::Engines(view.clone()));
    *last = Some(view);
    true
}

/// Tells the Portal what the OS has not allowed (06-61) when it differs from what it was told last; `true` when it was
/// sent. `None` is a service with nothing to tell, which sends nothing. A Portal that registers starts from `None`.
fn publish_permissions(
    portals: &mut PortalRegistry,
    last: &mut Option<PermissionsView>,
    view: Option<PermissionsView>,
) -> bool {
    let Some(view) = view else {
        return false;
    };
    if last.as_ref() == Some(&view) {
        return false;
    }
    portals.send(PortalEvent::Permissions(view.clone()));
    *last = Some(view);
    true
}

/// The wallpapers of a home network address that were looked at for a block of macOS (06-71, D-65 (8)): one look for a
/// start, told once, and told again to a Portal that connects while the same wallpaper runs. It is empty while no such
/// wallpaper runs, and it names no address in a log.
#[derive(Debug, Default)]
struct LocalNetworkLooks {
    /// The number of the last look.
    last: u64,
    /// The start that was looked at, by slot.
    starts: BTreeMap<u8, LocalNetworkStart>,
}

/// One started wallpaper with a home network address.
#[derive(Debug)]
struct LocalNetworkStart {
    /// The renderer that started it.
    pid: u32,
    /// The host and port of its address.
    target: (String, u16),
    /// The look that answers for it.
    look: u64,
    /// What macOS said; `None` while the look is out.
    blocked: Option<bool>,
}

impl LocalNetworkLooks {
    /// Renderer `pid` of `slot` shows, or failed to show, the wallpaper at `source`. Returns the number of a look and
    /// the host and port to look at, when `source` is in the home network and this start was not looked at. Renderers
    /// that start the same address together share one look.
    fn started(&mut self, slot: u8, pid: u32, source: &str) -> Option<(u64, String, u16)> {
        let target = sucrose_platform::local_net::lan_target(source)?;
        if self
            .starts
            .get(&slot)
            .is_some_and(|start| start.pid == pid && start.target == target)
        {
            return None;
        }
        self.starts.remove(&slot);
        let shared = self
            .starts
            .values()
            .find(|start| start.target == target && start.blocked.is_none())
            .map(|start| start.look);
        let look = shared.unwrap_or_else(|| {
            self.last += 1;
            self.last
        });
        let start = LocalNetworkStart {
            pid,
            target: target.clone(),
            look,
            blocked: None,
        };
        self.starts.insert(slot, start);
        shared.is_none().then_some((look, target.0, target.1))
    }

    /// The look `look` ended. A block is told to the Portal when a wallpaper it was for still runs.
    fn answered(&mut self, look: u64, blocked: bool, portals: &mut PortalRegistry) {
        let mut runs = false;
        for start in self.starts.values_mut() {
            if start.look == look && start.blocked.is_none() {
                start.blocked = Some(blocked);
                runs = true;
            }
        }
        if blocked && runs {
            portals.send(PortalEvent::LocalNetworkBlocked);
        }
    }

    /// Tells a Portal that has just registered what holds.
    fn greet(&self, portals: &mut PortalRegistry) {
        if self.starts.values().any(|start| start.blocked == Some(true)) {
            portals.send(PortalEvent::LocalNetworkBlocked);
        }
    }

    /// Forgets what no longer runs: `source_of` names what renderer `pid` of `slot` plays now, if it plays.
    fn retain<'a>(&mut self, source_of: impl Fn(u8, u32) -> Option<&'a str>) {
        self.starts.retain(|slot, start| {
            source_of(*slot, start.pid)
                .and_then(sucrose_platform::local_net::lan_target)
                .is_some_and(|target| target == start.target)
        });
    }

    fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
}

/// Tells the Portal the notices when they differ from what it was told last (SVC-05, D-31); `true` when they were sent. A Portal that
/// registers starts from no notices, so the ones that wait reach it right after its Welcome.
fn publish_notices(portals: &mut PortalRegistry, last: &mut NoticesView, view: NoticesView) -> bool {
    if *last == view {
        return false;
    }
    portals.send(PortalEvent::Notices(view.clone()));
    *last = view;
    true
}

/// Tells the Portal where cycling is (SVC-01, D-21) when the clock or what the view shows changed since the last time; `true` when
/// it was sent. The countdown alone does not count: the Portal counts down from the `next_in_ms` it was given.
fn publish_cycling(
    portals: &mut PortalRegistry,
    last: &mut Option<cycling::ViewKey>,
    epoch: u64,
    view: cycling::CyclingView,
) -> bool {
    let key = cycling::view_key(epoch, &view);
    if *last == Some(key) {
        return false;
    }
    portals.send(PortalEvent::Cycling(view));
    *last = Some(key);
    true
}

/// Offers the Portal the current runtime state when it changed since the last offer.
fn announce_runtime(
    portals: &mut PortalRegistry,
    last: &mut Option<RuntimeState>,
    host: &SettingsHost,
    fleet: &Fleet,
    supervisor: &Supervisor,
    tray_visible: bool,
) {
    publish_runtime(portals, last, current_runtime(host, fleet, supervisor, tray_visible));
}

impl Fleet {
    /// What the Portal is told about the engines: their states, the types that can play and the fallbacks that run.
    fn engine_view(&self, warehouse: &Warehouse) -> EngineReportView {
        self.engines
            .view(PLAYABLE, &self.fallbacks, warehouse, engines::unix_now())
    }

    /// Whether a wallpaper is still wanted: a theme is selected and at least one monitor's renderer runs, is about to
    /// start, or waits for the fullscreen rule to bring it back. A renderer that ended for good does not count, and
    /// nothing is wanted while the user has the wallpaper closed from the tray.
    fn wallpaper_wanted(&self) -> bool {
        if !self.has_jobs() || self.closed_by_user {
            return false;
        }
        let slots = self.slots.active_slots();
        slots.is_empty()
            || slots
                .iter()
                .any(|slot| !self.stopped.contains(slot) || self.rule_closed.is_closed(*slot))
    }

    /// The rule that holds the wallpaper now, with what it does.
    fn rule(&self) -> ActiveRule {
        self.governor.as_ref().and_then(Governor::state)
    }

    /// What a performance rule does to the wallpaper now, read from the governor itself: no second record to keep in
    /// step.
    fn rule_state(&self) -> RuleState {
        match self.governor.as_ref().and_then(Governor::state) {
            Some((_, PerformanceType::Close)) => RuleState::Closed,
            Some((_, PerformanceType::Pause)) => RuleState::Paused,
            _ => RuleState::None,
        }
    }

    /// What Stay Awake is told (DESK-11): how many wallpapers play with no rule pausing or closing them, and what a
    /// rule does to the wallpaper when there is none. A rule can act on some monitors only (the fullscreen rule with
    /// the scope "Only that screen"), so the rule that is active says nothing about a wallpaper on another monitor:
    /// each playing renderer is asked about by its own monitor, and while one of them plays freely the rule state is
    /// `None`. A renderer whose monitor lost its wallpaper (removed, unplugged, closed from the tray) was told to close
    /// and no longer counts, also before its exit is seen.
    fn awake_inputs(&self) -> (usize, RuleState) {
        let held = |monitor: &str| {
            self.governor
                .as_ref()
                .is_some_and(|governor| governor.pauses(monitor) || governor.closes(monitor))
        };
        let free = self
            .playing
            .iter()
            .filter(|slot| self.slots.monitor_of(**slot).is_some_and(|monitor| !held(monitor)))
            .count();
        if free > 0 {
            (free, RuleState::None)
        } else {
            (0, self.rule_state())
        }
    }

    /// Makes `job` what the renderers of its theme play from now on: the shared assignments (so a renderer started or
    /// restarted later plays it) and the restart budgets of those renderers. An explicit Use resets the budgets: a user
    /// who replaced a bad theme is not locked out by its old crashes (a renderer that keeps crashing is still stopped
    /// after 3 crashes in 60 s). The renderers of other themes are not touched.
    fn adopt_job(&mut self, job: Job) {
        let folder = job.folder();
        let slots = self.slots_of(&folder);
        let settings = self.playback_for(&job);
        {
            let mut assignments = lock_assignments(&self.assignments);
            for assignment in assignments
                .values_mut()
                .filter(|assignment| slots.contains(&assignment.slot))
            {
                // The renderer comes back reading what a fresh start of the job reads: the theme's source, type and
                // Arguments (D-30), the engine, the web options and the input settings as saved now (the certificate
                // switch, the switches and hardware acceleration apply when the renderer starts again, D-17, WAPI-10)
                // and the copy a change in the editor made since the renderer first started (D-20).
                let mut next = job.reassigned(assignment);
                next.settings = settings;
                *assignment = next;
            }
        }
        for slot in &slots {
            self.budgets.remove(slot);
        }
        // A renderer restarted for this job joins the group's time base (D-043).
        if !slots.is_empty() {
            let time_base = self.time_base_for(&folder);
            let mut assignments = lock_assignments(&self.assignments);
            for slot in &slots {
                if let Some(assignment) = assignments.get_mut(slot) {
                    assignment.time_base = time_base;
                }
            }
        }
        self.jobs.insert(folder, job);
        self.refresh_fallbacks();
    }

    /// Applies a live setting `message` (loop, shuffle or stretch) to what plays: the job and the shared assignments, so a
    /// renderer started or restarted later gets it too, and every connected renderer. It is no Use: nothing restarts and
    /// the restart budgets stay. Returns the slots that were told. A stretch every job already has is not sent again.
    fn apply_live(&mut self, message: &ToRenderer, renderers: &SharedRenderers) -> Vec<u8> {
        if let ToRenderer::SetStretch(stretch) = message
            && self.jobs.values().all(|job| job.settings.stretch == *stretch)
        {
            return Vec::new();
        }
        {
            let mut assignments = lock_assignments(&self.assignments);
            for assignment in assignments.values_mut() {
                put_live(&mut assignment.settings, &mut assignment.web, message);
            }
        }
        for job in self.jobs.values_mut() {
            put_live(&mut job.settings, &mut job.web, message);
        }
        self.slots
            .active_slots()
            .into_iter()
            .filter(|slot| send_to(renderers, *slot, message))
            .collect()
    }

    /// The used theme plays on every monitor that has a renderer (Span and Duplicate, and a legacy single wallpaper):
    /// `theme` becomes the selected one, every renderer joins its group and the master clock of the old group moves to it.
    fn put_everywhere(&mut self, theme: &str, renderers: &SharedRenderers) {
        self.placement.selected = theme.to_owned();
        for placed in self.targets.values_mut() {
            theme.clone_into(placed);
        }
        let mut state = lock(renderers);
        let moved: Vec<String> = state.masters.keys().filter(|group| *group != theme).cloned().collect();
        for group in moved {
            if let Some(master) = state.masters.remove(&group) {
                state.masters.entry(theme.to_owned()).or_insert(master);
            }
        }
        for slot in self.slots.active_slots() {
            state.groups.insert(slot, theme.to_owned());
        }
        drop(state);
        self.prune_jobs();
    }

    /// Drops the jobs no monitor, assignment or selection needs any more.
    fn prune_jobs(&mut self) {
        let mut keep: BTreeSet<String> = self.targets.values().cloned().collect();
        keep.insert(self.placement.selected.clone());
        keep.extend(
            self.placement
                .assignments
                .iter()
                .flatten()
                .map(|entry| entry.theme.clone()),
        );
        self.jobs.retain(|folder, _| keep.contains(folder));
        self.refresh_fallbacks();
        self.prune_time_bases();
    }

    /// Per display: the monitor `monitor` plays `job`'s theme from now on and no other monitor changes. Its renderer (if
    /// it has one) joins the group of the new theme, takes the master clock of no group (the election gives it one),
    /// and its assignment reads the new job. Returns the renderer's slot.
    fn retarget(&mut self, monitor: &str, job: Job, renderers: &SharedRenderers) -> Option<u8> {
        let folder = job.folder();
        self.targets.insert(monitor.to_owned(), folder.clone());
        let slot = self.slots.slot_of(monitor);
        if let Some(slot) = slot {
            let mut state = lock(renderers);
            state.groups.insert(slot, folder);
            // A renderer that led its old theme's clock follows until the election gives it the lead of the new one.
            if state.masters.values().any(|master| *master == slot) {
                state.masters.retain(|_, master| *master != slot);
                if let Some(link) = state.connections.get(&slot)
                    && link.offer(ToRenderer::SetRole(Role::Follower)) == Offer::Failed
                {
                    tracing::warn!(slot, "cannot send the role to a renderer that changed its theme");
                }
            }
        }
        self.adopt_job(job);
        self.prune_jobs();
        slot
    }

    /// Sends the renderer of `slot` the source its theme's job plays, without restarting it (D-26). `true` when it
    /// was told.
    fn load_slot(&self, slot: u8, renderers: &SharedRenderers) -> bool {
        let Some(job) = self.job_of_slot(slot) else {
            return false;
        };
        let message = ToRenderer::LoadSource {
            source: job.source.clone(),
            settings: self.playback_for(job),
            properties: job.working_copy(),
            theme_dir: job.theme_dir.clone(),
        };
        send_to(renderers, slot, &message)
    }

    /// The Restart transition for one renderer: it is closed and comes back once it has ended, reading its assignment
    /// again. `true` when it was closed.
    fn restart_slot(&mut self, slot: u8, renderers: &SharedRenderers) -> bool {
        if !lock(renderers).connections.contains_key(&slot) {
            return false;
        }
        self.rule_closed.close(slot, false);
        self.rule_closed.want_back(slot);
        send_to(renderers, slot, &ToRenderer::Close)
    }

    /// Per display: starts (or starts again) the renderer of `monitor` for `job`; no other renderer is touched.
    fn start_target(&mut self, monitor: &MonitorInfo, job: Job, ctx: &Ctx<'_>) -> Applied {
        // One monitor's wallpaper is never a part of a picture. A split Span can leave its union behind: once its jobs
        // are gone (Remove wallpaper), the mode change that follows applies no snapshot that would clear it.
        self.picture = None;
        self.targets.insert(monitor.id.clone(), job.folder());
        self.adopt_job(job);
        self.prune_jobs();
        if self.web_owner.is_none() {
            self.web_owner = Some(monitor.id.clone());
        }
        let mut applied = Applied::default();
        if self.spawn(monitor, ctx) {
            applied.started = 1;
        } else {
            applied.failed = 1;
        }
        match self.monitors.iter_mut().find(|known| known.id == monitor.id) {
            Some(known) => *known = monitor.clone(),
            None => self.monitors.push(monitor.clone()),
        }
        self.elect(ctx);
        applied
    }

    /// Switches the running renderers of `job`'s theme to it without restarting them (D-26): the assignments are
    /// updated first, then every connected renderer of the theme is sent LoadSource. A renderer that has not
    /// connected yet reads the new assignment at its Hello. Returns the slots that were told.
    fn load_source(&mut self, job: Job, renderers: &SharedRenderers) -> Vec<u8> {
        let message = ToRenderer::LoadSource {
            source: job.source.clone(),
            settings: self.playback_for(&job),
            properties: job.working_copy(),
            theme_dir: job.theme_dir.clone(),
        };
        let folder = job.folder();
        self.adopt_job(job);
        self.slots_of(&folder)
            .into_iter()
            .filter(|slot| send_to(renderers, *slot, &message))
            .collect()
    }

    /// The Restart transition: every connected renderer of `job`'s theme is closed and comes back once its old one
    /// has ended (the path of the fullscreen rule's Close), playing `job`. Returns the slots that were closed.
    fn restart_with(&mut self, job: Job, renderers: &SharedRenderers) -> Vec<u8> {
        let folder = job.folder();
        self.adopt_job(job);
        let mut closed = Vec::new();
        for slot in self.slots_of(&folder) {
            if !lock(renderers).connections.contains_key(&slot) {
                continue;
            }
            self.rule_closed.close(slot, false);
            self.rule_closed.want_back(slot);
            if send_to(renderers, slot, &ToRenderer::Close) {
                closed.push(slot);
            }
        }
        closed
    }

    /// Starts the renderers that had given up (budget spent, or ended for good) for the theme just selected: an
    /// explicit Use is a new start for them too.
    /// Start Wallpaper Again (SVC-05, D-31): the renderers of `slots` that gave up are started with a fresh restart budget. Returns how
    /// many were started; a slot whose monitor is gone, whose renderer runs, or that a rule holds closed is left as it is.
    fn restart_stopped(&mut self, slots: &[u8], supervisor: &Arc<Supervisor>) -> usize {
        if self.library_move.is_some() {
            return 0;
        }
        let running = supervisor.slots();
        let mut started = 0;
        for &slot in slots {
            if running.contains(&slot) || self.slots.monitor_of(slot).is_none() || self.rule_closed.is_closed(slot) {
                continue;
            }
            self.budgets.remove(&slot);
            self.stopped.remove(&slot);
            self.refresh_working_copies();
            match supervisor.spawn(slot) {
                Ok(()) => {
                    started += 1;
                    tracing::info!(slot, "a renderer that had given up starts again");
                }
                Err(error) => {
                    tracing::warn!(%error, slot, "cannot start a renderer that had given up");
                    self.stopped.insert(slot);
                }
            }
        }
        started
    }

    fn revive_stopped(&mut self, supervisor: &Arc<Supervisor>) {
        let running = supervisor.slots();
        let mut slots: Vec<u8> = self.stopped.iter().copied().collect();
        slots.sort_unstable();
        for slot in slots {
            if running.contains(&slot) || self.slots.monitor_of(slot).is_none() || self.rule_closed.is_closed(slot) {
                continue;
            }
            self.stopped.remove(&slot);
            self.refresh_working_copies();
            match supervisor.spawn(slot) {
                Ok(()) => tracing::info!(slot, "a renderer that had stopped starts again for the new theme"),
                Err(error) => {
                    tracing::warn!(%error, slot, "cannot start a stopped renderer for the new theme");
                    self.stopped.insert(slot);
                }
            }
        }
    }
}

/// Opens the settings file (migrating the legacy files read-only the first time, D-03), logs what the service will
/// use and returns what they lead to and the settings host that owns the file.
fn plan_wallpapers(engines: &EngineReport) -> (Plan, SettingsHost) {
    let (Some(legacy_root), Some(legacy_setting), Some(data_root)) =
        (legacy_data_dir(), legacy_setting_dir(), data_dir())
    else {
        tracing::warn!("the OS reports no config folder, so the settings cannot be found");
        let plan = Plan {
            job: None,
            others: BTreeMap::new(),
            status: Status::NoWallpaper {
                reason: "the OS reports no config folder, so the settings cannot be read".to_owned(),
            },
            app_visible: true,
            selected_exists: false,
            rules: RuleSet::from_settings(&Settings::default().backgroundog),
            pause: PauseKind::default(),
            gpu: GpuPreference::default(),
        };
        return (plan, SettingsHost::unsaved(Settings::default()));
    };
    let host = load_settings(&legacy_root, &legacy_setting, &data_root);
    (plan_from(host.settings(), &data_root, engines), host)
}

/// Opens the settings host. When the folder cannot be opened or written the legacy files are still migrated, in
/// memory only, so the wallpaper plays. The migration reads the C# folder `legacy_root`; the settings belong to the data folder
/// `data_root`.
fn load_settings(legacy_root: &Path, legacy_setting: &Path, data_root: &Path) -> SettingsHost {
    let Some(dir) = setting_dir() else {
        tracing::error!("the OS reports no config folder; using the legacy settings without saving");
        let mut settings = migrate(legacy_setting, legacy_root);
        keep_legacy_library(&mut settings, legacy_root, data_root);
        // Nothing is saved here, so the ID lasts for this run only.
        let fix = privacy::settle_at_start(&mut settings, LoadOutcome::Migrated);
        log_privacy_fix(fix);
        let host = SettingsHost::unsaved(settings);
        log_settings(host.settings(), &"Unsaved");
        return host;
    };
    let (mut host, outcome) = SettingsHost::open(&dir, Some((legacy_setting, legacy_root)));
    settle_library(&mut host, outcome, legacy_root, data_root);
    settle_privacy(&mut host, outcome);
    if host.persists() {
        log_settings(host.settings(), &outcome);
    } else {
        log_settings(host.settings(), &"Unsaved");
    }
    host
}

/// After a migration from the C# data folder into another data folder (`SUCROSE_DATA_DIR`), stores the C# default library by its
/// path ([`keep_legacy_library`]): an empty location means the library of the data folder the service runs on.
fn settle_library(host: &mut SettingsHost, outcome: LoadOutcome, legacy_root: &Path, data_root: &Path) {
    if outcome != LoadOutcome::Migrated {
        return;
    }
    let mut probe = host.settings().clone();
    if !keep_legacy_library(&mut probe, legacy_root, data_root) {
        return;
    }
    if host.update(|settings| *settings = probe).is_err() {
        tracing::warn!("the C# library location could not be saved; the library of the data folder is used");
    } else {
        tracing::info!("the C# library is kept by its path, the data folder is another folder");
    }
}

/// Creates the installation ID and decides whether a migrated C# file answered the consent question (D-42, D-43). It runs once,
/// on the service's main thread, right after the settings are opened and before any worker or module starts, so a worker never
/// sees an empty ID. When the settings cannot be saved the ID lasts for this run only.
fn settle_privacy(host: &mut SettingsHost, outcome: LoadOutcome) {
    let mut probe = host.settings().clone();
    let fix = privacy::settle_at_start(&mut probe, outcome);
    if !fix.changed() {
        return;
    }
    log_privacy_fix(fix);
    if host.update(|settings| *settings = probe).is_err() {
        tracing::warn!("the installation ID could not be saved; it lasts for this run only");
    }
}

/// Logs what [`privacy::settle_at_start`] changed; never the ID.
fn log_privacy_fix(fix: privacy::StartFix) {
    if fix.id_created {
        tracing::info!("installation id created");
    }
    if fix.answered_from_classic {
        tracing::info!("consent answered from the classic settings");
    }
}

/// Values only: no paths and no theme names (D-08, D-09). The legacy DisplayScreenType and ScreenDevice are not read:
/// every monitor plays the same video (D-01).
fn log_settings(settings: &Settings, outcome: &dyn std::fmt::Debug) {
    tracing::info!(
        outcome = ?outcome,
        volume = settings.engine.volume,
        looping = settings.engine.looping,
        stretch = ?settings.engine.stretch,
        hardware_acceleration = settings.engine.hardware_acceleration,
        screen = ?settings.engine.screen,
        gpu_preference = ?settings.engine.gpu_preference,
        fullscreen = ?settings.backgroundog.fullscreen,
        pause = ?settings.backgroundog.pause,
        app_visible = settings.general.app_visible,
        "settings loaded"
    );
}

/// What the settings and the selected theme lead to; `data_root` is the data folder, whose `Library` folder an empty location
/// means.
fn plan_from(settings: &Settings, data_root: &std::path::Path, engines: &EngineReport) -> Plan {
    let location = settings.library_location(data_root);
    let (job, status) = match plan_for(
        &location,
        &settings.library.selected,
        &settings.engine,
        settings.backgroundog.pause,
        settings.portal.theme_mode,
        &settings.general.user_agent,
        engines,
    ) {
        Ok(job) => {
            let status = Status::Starting {
                title: job.title.clone(),
                fallback: job.fallback.clone(),
            };
            (Some(job), status)
        }
        Err(reason) => (None, Status::NoWallpaper { reason }),
    };
    Plan {
        job,
        others: other_jobs(settings, data_root, engines),
        status,
        app_visible: settings.general.app_visible,
        selected_exists: !settings.library.selected.is_empty() && location.join(&settings.library.selected).is_dir(),
        rules: RuleSet::from_settings(&settings.backgroundog),
        pause: settings.backgroundog.pause,
        gpu: settings.engine.gpu_preference,
    }
}

/// The jobs of the themes the display assignments name besides the selected one, by folder name. A theme the gate
/// refuses is logged and has no job: its monitors get no renderer.
fn other_jobs(settings: &Settings, data_root: &Path, engines: &EngineReport) -> BTreeMap<String, Job> {
    let location = settings.library_location(data_root);
    let mut jobs = BTreeMap::new();
    for theme in placement::themes(&Placement::from_settings(settings)) {
        if theme == settings.library.selected {
            continue;
        }
        match plan_for(
            &location,
            &theme,
            &settings.engine,
            settings.backgroundog.pause,
            settings.portal.theme_mode,
            &settings.general.user_agent,
            engines,
        ) {
            Ok(job) => {
                jobs.insert(theme, job);
            }
            Err(reason) => tracing::warn!(theme = ?theme, %reason, "an assigned theme cannot be played"),
        }
    }
    jobs
}

/// Writes the GPU preference for this executable, which the renderers are spawned from (legacy
/// `GraphicPreference.EnsureHighPerformance`). A failure only costs the default GPU: it is logged and never stops the
/// service. The executable's path is not logged (T-02-40).
fn apply_gpu_preference(platform: &dyn sucrose_platform::Platform, preference: GpuPreference) {
    if !platform.capabilities().gpu_preference {
        // Said once: the preference is applied at the start and again after the settings change.
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::info!(
                reason = platform.gpu_preference_reason(),
                "the GPU preference is not applicable on this Mac or OS"
            );
        });
        return;
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            tracing::warn!(%error, "cannot set the GPU preference, the renderers use the default GPU");
            return;
        }
    };
    match platform.set_gpu_preference(&exe, preference) {
        Ok(GpuPreferenceChange::Written) => tracing::info!(?preference, "GPU preference written for the renderers"),
        Ok(GpuPreferenceChange::Unchanged) => {
            tracing::info!(?preference, "GPU preference already set for the renderers");
        }
        Err(error) => {
            tracing::warn!(%error, ?preference, "cannot set the GPU preference, the renderers use the default GPU");
        }
    }
}

/// Runs the gate (D-13) on the selected theme and, when it passes, builds what every renderer plays: the engine
/// settings, the pause rule, the theme mode and `General.UserAgent` (`user_agent`) are read here. The error is one
/// English sentence for the log and the tooltip: the gate's own reason.
fn plan_for(
    location: &std::path::Path,
    selected: &str,
    engine: &Engine,
    pause: PauseKind,
    theme_mode: ThemeMode,
    user_agent: &str,
    engines: &EngineReport,
) -> Result<Job, String> {
    let theme = check_selected(location, selected, &app_version(), PLAYABLE)
        .map_err(|rejection| printable(&rejection.to_string()))?;
    // Debug formatting for the text a theme or the settings supply: control characters show as escapes.
    tracing::info!(theme = ?selected, kind = ?theme.info.kind, source = ?theme.info.source, "selected theme");
    job_for(&theme, engine, pause, theme_mode, user_agent, engines)
}

/// Close Wallpaper from the tray (D-33; legacy: "stop the engine"): a stop for this run. `monitors` are the monitors
/// that run a wallpaper; when there is one, the renderer of every monitor closes through the close path of a monitor
/// that lost its wallpaper (T-05-13; each logs the tray as the cause) and the fleet places nothing until Open Wallpaper or a Use. Nothing is written:
/// `Library.Selected` and `Engine.DisplayAssignments` stay, so Open Wallpaper brings every monitor back with its own
/// theme and the next start of Sucrose plays the wallpaper again. No theme or file is deleted and no C# process is
/// touched. Returns the new tray status, `None` when nothing ran.
fn close_wallpapers(monitors: &[String], fleet: &mut Fleet, ctx: &Ctx<'_>) -> Option<Status> {
    if monitors.is_empty() {
        tracing::debug!("Close Wallpaper ignored: no wallpaper runs");
        return None;
    }
    let closed = fleet.close_by_user(ctx);
    tracing::info!(
        monitors = closed,
        "the wallpaper was closed from the tray, the settings stay as they are"
    );
    Some(Status::NoWallpaper {
        reason: WALLPAPER_CLOSED.to_owned(),
    })
}

/// Builds the fleet's jobs again from the settings as saved now, through the gate, as a start of Sucrose builds them:
/// the job of the selected theme and those of the other themes the placement names. Only for a fleet without a
/// renderer. Returns the status a start shows.
fn rebuild_jobs(settings: &Settings, fleet: &mut Fleet, data_root: &Path) -> Status {
    let plan = plan_from(settings, data_root, &fleet.engines);
    fleet.jobs.clear();
    fleet.fallbacks.clear();
    for job in plan.job.into_iter().chain(plan.others.into_values()) {
        fleet.adopt_job(job);
    }
    plan.status
}

/// Open Wallpaper from the tray after a tray Close (legacy: the Launcher starts the engine for the stored selection): the
/// wallpaper comes back the way a start of Sucrose brings it. The jobs are built again from the settings as saved now
/// and the stored placement is applied to the monitors the OS reports, so every monitor gets its own theme back.
/// Ignored while the library moves or a rule holds the wallpaper, as a Use is refused then. Returns the new tray status,
/// `None` when nothing was done.
fn open_wallpapers(
    host: &SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    platform: &dyn sucrose_platform::Platform,
    ctx: &Ctx<'_>,
) -> Option<Status> {
    let root = data_root?;
    if fleet.library_move.is_some() {
        tracing::info!("Open Wallpaper ignored: the library is being moved");
        return None;
    }
    if fleet.rule_state() != RuleState::None {
        tracing::info!("Open Wallpaper ignored: a rule holds the wallpaper");
        return None;
    }
    let mut status = rebuild_jobs(host.settings(), fleet, root);
    let Some(screen) = fleet.screen() else {
        // No theme passed the gate: nothing can be placed, and the status says why.
        return Some(status);
    };
    apply_gpu_preference(platform, host.settings().engine.gpu_preference);
    let monitors = with_area(platform.monitors(), screen);
    let connected = monitors.len();
    let applied = fleet.open_by_user(monitors, ctx);
    // Its timer and notifications follow after the event (see `GovernorInputs`).
    if fleet.governor.is_none() {
        let settings = host.settings();
        start_governor(
            fleet,
            &RuleSet::from_settings(&settings.backgroundog),
            settings.backgroundog.pause,
        );
    }
    tracing::info!(
        started = applied.started,
        failed = applied.failed,
        connected,
        "Open Wallpaper chosen from the tray, the stored placement was applied"
    );
    if connected == 0 {
        status = Status::NoWallpaper {
            reason: NO_MONITOR.to_owned(),
        };
    } else if applied.started == 0 && applied.failed > 0 {
        status = Status::Failed {
            reason: NO_RENDERER_STARTED.to_owned(),
            hint: CHECK_THE_LOG.to_owned(),
        };
    } else if applied.started == 0 {
        status = Status::NoWallpaper {
            reason: NOTHING_PLACED.to_owned(),
        };
    }
    Some(status)
}

/// Reload Wallpaper from the tray (D-33): the wallpapers of every theme that has a job restart, built again from the
/// settings as saved now, through the restart of the Portal's prompt. Returns how many renderers were closed to come back.
fn reload_wallpapers(
    host: &SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    renderers: &SharedRenderers,
) -> Result<usize, String> {
    let engines: Vec<EngineType> = fleet.jobs.values().map(|job| job.engine).collect();
    let wanted = |_, engine| restart_affects(Some(engine), &engines);
    restart_wallpapers(wanted, host, fleet, data_root, renderers)
}

/// The wallpaper type whose engine `change` sets, `None` for every other setting.
fn engine_change_kind(change: &SettingChange) -> Option<WallpaperType> {
    match change {
        SettingChange::GifEngine(_) => Some(WallpaperType::Gif),
        SettingChange::UrlEngine(_) => Some(WallpaperType::Url),
        SettingChange::WebEngine(_) => Some(WallpaperType::Web),
        SettingChange::VideoEngine(_) => Some(WallpaperType::Video),
        SettingChange::YouTubeEngine(_) => Some(WallpaperType::YouTube),
        SettingChange::ApplicationEngine(_) => Some(WallpaperType::Application),
        _ => None,
    }
}

/// The message a saved setting sends to the running renderers at once, `None` for a setting that is read when the next
/// wallpaper starts (PLAY-01): Loop Mode, Shuffle Mode, Stretch Mode and the Pause Rule reach what plays, while Hardware Acceleration and
/// the interaction settings are read by the next renderer that starts. Screen Layout is no renderer message: it moves
/// the surfaces (`Fleet::change_screen`).
fn live_message(change: &SettingChange) -> Option<ToRenderer> {
    match change {
        SettingChange::WallpaperLoop(looping) => Some(ToRenderer::SetLoop(*looping)),
        SettingChange::WallpaperShuffle(shuffle) => Some(ToRenderer::SetShuffle(*shuffle)),
        SettingChange::StretchType(stretch) => Some(ToRenderer::SetStretch(*stretch)),
        SettingChange::PausePerformanceType(pause) => Some(ToRenderer::SetPauseLevel(*pause)),
        _ => None,
    }
}

/// Puts the value of a live setting `message` (loop, shuffle, stretch or pause level) into the playback settings and web options a
/// job or an assignment carries; every other message changes nothing.
fn put_live(settings: &mut PlaybackSettings, web: &mut WebOptions, message: &ToRenderer) {
    match message {
        ToRenderer::SetLoop(looping) => settings.looping = *looping,
        ToRenderer::SetShuffle(shuffle) => web.shuffle = *shuffle,
        ToRenderer::SetStretch(stretch) => settings.stretch = *stretch,
        ToRenderer::SetPauseLevel(pause) => settings.pause = *pause,
        _ => {}
    }
}

/// Whether a changed engine of type `changed` restarts the wallpaper that plays now (of type `running`, if any): only a
/// wallpaper of the changed type does (T-04-32).
fn engine_restart_wanted(running: Option<WallpaperType>, changed: WallpaperType) -> bool {
    running == Some(changed)
}

/// An engine of type `kind` was just saved: when a wallpaper of that type plays, its renderers restart on the engine now
/// chosen, with no prompt (UI-SPEC Engine select). The job is built again from the selected theme, so the engine and
/// its fallback follow the new setting. A wallpaper of another type is left alone. `true` when the job was replaced.
fn restart_for_engine(
    kind: WallpaperType,
    host: &SettingsHost,
    fleet: &mut Fleet,
    data_root: Option<&Path>,
    renderers: &SharedRenderers,
) -> bool {
    let affected: Vec<String> = fleet
        .jobs
        .iter()
        .filter(|(_, job)| engine_restart_wanted(Some(job.kind), kind))
        .map(|(folder, _)| folder.clone())
        .collect();
    if affected.is_empty() {
        return false;
    }
    let Some(root) = data_root else {
        return false;
    };
    let settings = host.settings();
    let mut restarted = false;
    for folder in affected {
        let job = match plan_for(
            &settings.library_location(root),
            &folder,
            &settings.engine,
            settings.backgroundog.pause,
            settings.portal.theme_mode,
            &settings.general.user_agent,
            &fleet.engines,
        ) {
            Ok(job) => job,
            Err(reason) => {
                // The setting is saved; what plays keeps playing until a start can use the new choice.
                tracing::warn!(?kind, %reason, "the wallpaper keeps its engine, the new choice cannot be used now");
                continue;
            }
        };
        let engine = job.engine;
        let closed = fleet.restart_with(job, renderers);
        tracing::info!(
            ?kind,
            ?engine,
            renderers = closed.len(),
            "engine changed, the wallpaper restarts"
        );
        restarted = true;
    }
    restarted
}

/// The engine the Engine section configures for a wallpaper type.
fn configured_engine(engine: &Engine, kind: WallpaperType) -> EngineType {
    match kind {
        WallpaperType::Gif => engine.gif,
        WallpaperType::Url => engine.url,
        WallpaperType::Web => engine.web,
        WallpaperType::Video => engine.video,
        WallpaperType::YouTube => engine.youtube,
        WallpaperType::Application => engine.application,
    }
}

/// What every renderer plays for a theme that passed the gate, with the playback settings of Engine.json. The engine
/// is chosen here from the detected engines, with its fallback (D-11, ENG-07): the configured one when it is available,
/// else the first that is. The setting itself is never changed. `user_agent` is `General.UserAgent`; only a web engine
/// gets it (see [`web_user_agent`]).
fn job_for(
    theme: &SelectedTheme,
    engine: &Engine,
    pause: PauseKind,
    theme_mode: ThemeMode,
    user_agent: &str,
    engines: &EngineReport,
) -> Result<Job, String> {
    let source = match &theme.source {
        ThemeSource::File(path) => path
            .to_str()
            .ok_or_else(|| "the Source path is not valid UTF-8".to_owned())?
            .to_owned(),
        ThemeSource::Address(address) => address.clone(),
    };
    let theme_dir = std::path::absolute(&theme.dir)
        .map_err(|_| "the theme folder path cannot be made absolute".to_owned())?
        .to_str()
        .ok_or_else(|| "the theme folder path is not valid UTF-8".to_owned())?
        .to_owned();
    let kind = theme.info.kind;
    let configured = configured_engine(engine, kind);
    // The built-in player of macOS cannot decode every video: the file's own bytes say so before it is chosen.
    let picked = engines::pick(engines, kind, configured, &|_| {
        engines::built_in_refusal(
            sucrose_engine_avf::BUILT,
            Path::new(&source),
            sucrose_engine_avf::refusal::av1_decoder,
        )
    })?;
    let chosen = picked.engine;
    let properties_kind = properties::kind_for(kind, chosen, &theme.dir);
    let properties = properties_kind.and_then(|properties_kind| working_copy_path(&theme.dir, properties_kind));
    tracing::info!(
        kind = ?kind,
        configured = ?configured,
        engine = ?chosen,
        fell_back = picked.fallback.is_some(),
        "engine chosen"
    );
    Ok(Job {
        title: printable(&theme.info.title),
        source,
        settings: playback_settings(engine, pause),
        screen: engine.screen,
        kind,
        engine: chosen.to_legacy(),
        fallback: picked.fallback,
        theme_dir,
        web: WebOptions {
            theme_type: legacy_theme_type(theme_mode).to_owned(),
            user_agent: web_user_agent(chosen, user_agent),
            ..web_options(engine, chosen)
        },
        input: input_settings(engine),
        properties,
        properties_kind,
        arguments: (kind == WallpaperType::Application)
            .then(|| theme.info.arguments.clone())
            .flatten(),
    })
}

/// Where the working copy of the properties of the theme in `theme_dir` is, when its type on `engine` has one (D-20,
/// engines.md §7): the file may not exist yet. It reads the folders and never writes: the C# caches were imported
/// before the first wallpaper started (see [`run`]) and the copy is made by the first change in the editor.
fn working_copy_path(theme_dir: &Path, properties_kind: properties::PropertiesKind) -> Option<PathBuf> {
    let folder = theme_dir.file_name()?.to_str()?;
    let dir = std::path::absolute(properties_dir()?).ok()?;
    properties::copy_path(&dir, folder, properties_kind)
}

/// The legacy `ThemeType` name the compatible calls `ThemeType` and `SystemTheme` carry for the migrated theme mode.
/// The legacy app stored Dark or Light and, with nothing stored, asked the OS for the app theme through a package that
/// is not part of this repository; reading the OS theme is not done yet, so `System` is the legacy default name
/// `Dark` until it is (docs/FEATURES.md).
fn legacy_theme_type(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Light => "Light",
        ThemeMode::Dark | ThemeMode::System => "Dark",
    }
}

/// The web engine options the Engine section leads to: certificates are validated unless the user allowed invalid ones,
/// the switches are the user's for the chosen web engine (an empty list means the legacy defaults, as in the legacy
/// app; D-17), and the developer settings follow `DeveloperMode` and `DeveloperPort` (D-13). Read when the job is
/// made, so a change saved while a renderer runs applies at its next start (WAPI-10). `Engine.WebViewSmartScreen` goes to
/// every engine's options and only the WebView2 renderer reads it (D-041), as with the certificate setting.
fn web_options(engine: &Engine, chosen: EngineId) -> WebOptions {
    let arguments = match chosen {
        EngineId::Cef if engine.cef_arguments.is_empty() => args::from_cef_map(&args::legacy_defaults_cef()),
        EngineId::Cef => args::from_cef_map(&engine.cef_arguments),
        EngineId::OsWebView if engine.web_arguments.is_empty() => args::from_web_list(&args::legacy_defaults_web()),
        EngineId::OsWebView => args::from_web_list(&engine.web_arguments),
        _ => Vec::new(),
    };
    WebOptions {
        allow_invalid_certificates: engine.allow_invalid_certificates,
        arguments,
        hardware_acceleration: engine.hardware_acceleration,
        developer_mode: engine.developer_mode,
        developer_port: engine.developer_port,
        shuffle: engine.wallpaper_shuffle,
        theme_type: WebOptions::default().theme_type,
        // `job_for` fills it from General.UserAgent, as it does `theme_type`.
        user_agent: String::new(),
        webview_smartscreen: engine.webview_smartscreen,
    }
}

/// The user agent a job hands to its engine, from `General.UserAgent` (legacy: `CefSettings.UserAgent` and
/// `CoreWebView2.Settings.UserAgent`). Only the two web engines get one: the value as stored, never trimmed. An empty
/// or blank value, or one with a control character (CR, LF, NUL, tab), gives an empty string, which both engines read
/// as their own user agent; the control-character case warns with the length only, never the text (T-uov-01, T-uov-02).
fn web_user_agent(chosen: EngineId, configured: &str) -> String {
    if !matches!(chosen, EngineId::Cef | EngineId::OsWebView) || configured.trim().is_empty() {
        return String::new();
    }
    if configured.chars().any(char::is_control) {
        tracing::warn!(
            len = configured.len(),
            "the user agent has a control character, the web engines keep their own"
        );
        return String::new();
    }
    configured.to_owned()
}

/// The input forwarding settings the Engine section leads to (WAPI-07): read when the job is made, so a change saved
/// while a renderer runs applies at its next start.
fn input_settings(engine: &Engine) -> InputSettings {
    InputSettings {
        input_type: engine.input_type,
        desktop_only: engine.input_desktop,
    }
}

/// The player settings the Engine section leads to.
fn playback_settings(engine: &Engine, pause: PauseKind) -> PlaybackSettings {
    PlaybackSettings {
        volume: engine.volume,
        looping: engine.looping,
        stretch: engine.stretch,
        hardware_decoding: engine.hardware_acceleration,
        pause,
    }
}

#[cfg(test)]
mod tests {
    use sucrose_config::model::{Backgroundog, DisplayAssignment};
    use sucrose_core::{
        settings::{FullScreenScope, InputModuleType, InputType, Stretch},
        theme::ThemeRejection,
    };

    use super::*;
    use crate::supervisor::ENGINE_MISSING;
    use sucrose_engine::Availability;
    use sucrose_ipc::portal::PermissionCause;

    #[test]
    fn a_setup_close_request_routes_to_close_applications() {
        assert_eq!(
            launch_route(Launch::OpenPortal { page: None }),
            LaunchRoute::OpenPortal { page: None }
        );
        assert_eq!(
            launch_route(Launch::OpenPortal {
                page: Some(PortalPage::Update)
            }),
            LaunchRoute::OpenPortal {
                page: Some(PortalPage::Update)
            }
        );
        assert_eq!(launch_route(Launch::CloseForUpdate), LaunchRoute::CloseForUpdate);
        assert_eq!(launch_route(Launch::LoginStart), LaunchRoute::LoginStart);
        assert_eq!(
            launch_route(Launch::ForegroundGranted { page: None }),
            LaunchRoute::Unexpected
        );
    }

    #[test]
    fn a_reset_keeps_the_system_worker_busy_until_the_main_loop_has_handled_it() {
        let system = SystemWorker::new(Arc::new(|_: SystemReport, _: Option<BusyHold>| {}));
        assert!(!system.busy(), "nothing was asked yet");
        // The loop sent itself the reset: while the event waits in its channel, a restore, a reset or a clear the loop takes
        // first is Busy (the gates read busy()), as while a restore job is read.
        let reset = reset_event(&system);
        assert!(matches!(reset, Event::System(SystemReport::Reset, _)), "{reset:?}");
        assert!(
            system.busy(),
            "a reset the loop has not applied yet holds the system worker"
        );
        // The loop applied it and dropped the event at the end of its arm: nothing holds the worker any more.
        drop(reset);
        assert!(!system.busy(), "a reset the loop has handled holds nothing");
    }

    #[test]
    fn a_setup_close_request_is_answered_closing_or_refused_during_a_library_move() {
        assert_eq!(setup_close_reply(false, false), LaunchReply::Closing);
        assert_eq!(setup_close_reply(true, false), LaunchReply::Closing);
        let refused = LaunchReply::Refused {
            reason: "a library move is under way".to_owned(),
        };
        assert_eq!(setup_close_reply(false, true), refused);
        assert_eq!(setup_close_reply(true, true), refused);
    }

    /// A report in which every engine is installed, so a test is not at the mercy of the machine it runs on.
    fn installed_engines() -> EngineReport {
        EngineReport::from_fn(|_| Availability::Installed { version: None })
    }

    fn fallback_note() -> FallbackNote {
        FallbackNote {
            kind: WallpaperType::Web,
            configured: EngineId::OsWebView,
            playing: EngineId::Cef,
            reason: "this build of Sucrose does not play this wallpaper with WebView2".to_owned(),
            cause: FallbackCause::Unavailable,
        }
    }

    /// Marks the child run of [`a_first_start_into_another_data_folder_keeps_the_csharp_library`]; its value is the fake C#
    /// data folder.
    const FIRST_START_CHILD: &str = "SUCROSE_FIRST_START_LIBRARY_TEST_CHILD";

    /// The child half of [`a_first_start_into_another_data_folder_keeps_the_csharp_library`]: started with `SUCROSE_DATA_DIR` set,
    /// it opens the settings as the service's start does, migrating a fake C# folder whose `Library.json` names no location;
    /// without the marker (every normal run) it does nothing.
    #[test]
    fn child_entry_of_the_first_start_library_test() {
        let Ok(legacy) = std::env::var(FIRST_START_CHILD) else {
            return;
        };
        let legacy_root = std::path::PathBuf::from(legacy);
        let data_root = data_dir().expect("SUCROSE_DATA_DIR is set");
        assert_ne!(legacy_root, data_root);

        let host = load_settings(&legacy_root, &legacy_root.join("Setting"), &data_root);

        let kept = legacy_root.join("Library");
        assert_eq!(
            host.settings().library_location(&data_root),
            kept,
            "the C# library is kept"
        );
        assert_eq!(host.settings().library.selected, "Some Theme");
        let file = std::fs::read(data_root.join("Setting").join("Sucrose.json")).expect("the migrated file is saved");
        let stored: serde_json::Value = serde_json::from_slice(&file).expect("the file parses");
        assert_eq!(
            stored["Library"]["Location"],
            kept.to_string_lossy().as_ref(),
            "stored by its path"
        );
    }

    /// Debug classic-restore-library-empty: an empty location means the library of the data folder, so a first start under
    /// `SUCROSE_DATA_DIR` that migrates the C# settings stores the C# default library by its path and keeps using it, as before
    /// the fix. `SUCROSE_DATA_DIR` is process-wide, so a child run of this binary has it.
    #[test]
    fn a_first_start_into_another_data_folder_keeps_the_csharp_library() {
        let base = std::env::temp_dir().join(format!("sucrose-first-start-library-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let legacy = base.join("legacy");
        std::fs::create_dir_all(legacy.join("Setting")).expect("a fake C# setting folder");
        std::fs::write(
            legacy.join("Setting").join("Library.json"),
            "{\"Properties\": {\"Selected\": \"Some Theme\"}}",
        )
        .expect("a fake C# file");
        let exe = std::env::current_exe().expect("the test binary");

        let output = std::process::Command::new(&exe)
            .args([
                "--exact",
                "service::tests::child_entry_of_the_first_start_library_test",
                "--test-threads=1",
            ])
            .env(FIRST_START_CHILD, &legacy)
            .env(sucrose_core::paths::DATA_DIR_ENV, base.join("data"))
            .output()
            .expect("the child runs");

        let _ = std::fs::remove_dir_all(&base);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{stdout}");
        assert!(stdout.contains("1 passed"), "the child test ran: {stdout}");
    }

    #[test]
    fn the_tooltip_of_a_fallback_names_the_engine_that_plays_and_the_one_that_is_missing() {
        let playing = Status::Playing {
            title: "Cyber Samurai".to_owned(),
            fallback: Some(fallback_note()),
        };

        // The macOS legs run this test too, where the OS web view has another name.
        assert_eq!(
            playing.tooltip(),
            format!(
                "Playing with CEF ({} isn't available)",
                sucrose_engine::os_web_view_name()
            )
        );
        assert!(playing.tooltip().chars().count() <= 127);
        assert_eq!(playing.text(), "Sucrose — playing Cyber Samurai");
    }

    #[test]
    fn the_tooltip_of_a_fallback_names_a_built_in_engine_in_the_language_applied() {
        struct English;
        impl Drop for English {
            fn drop(&mut self) {
                i18n::apply(sucrose_core::language::ENGLISH, sucrose_core::language::Source::Default);
            }
        }
        let _english = English;
        let tooltip = |playing: EngineId, configured: EngineId| {
            Status::Playing {
                title: "Cyber Samurai".to_owned(),
                fallback: Some(FallbackNote {
                    kind: WallpaperType::Gif,
                    configured,
                    playing,
                    reason: "x".to_owned(),
                    cause: FallbackCause::Unavailable,
                }),
            }
            .tooltip()
        };
        assert_eq!(
            tooltip(EngineId::BuiltInGif, EngineId::Mpv),
            "Playing with the built-in GIF renderer (mpv isn't available)"
        );
        // The built-in engines are words, which a language with service texts of its own translates; the product names
        // stay as they are.
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let english = ["built-in", "the application embedder"];
        for language in sucrose_core::language::ALL {
            let locale = language.locale();
            if locale == "en" || !folder.join(format!("service.{locale}.yml")).is_file() {
                continue;
            }
            i18n::apply(language, sucrose_core::language::Source::Settings);
            for (playing, configured) in [
                (EngineId::BuiltInGif, EngineId::Mpv),
                (EngineId::Mpv, EngineId::BuiltInVideo),
                (EngineId::Cef, EngineId::AppEmbedder),
            ] {
                let text = tooltip(playing, configured);
                assert!(!english.iter().any(|phrase| text.contains(phrase)), "{locale}: {text}");
                for engine in [playing, configured] {
                    assert!(text.contains(&engines::tray_label(engine)), "{locale}: {text}");
                }
            }
        }
    }

    #[test]
    fn a_status_without_a_fallback_keeps_its_own_tooltip() {
        assert_eq!(starting().tooltip(), APP_LONG_NAME);
    }

    #[test]
    fn the_fallback_survives_the_start_the_first_frame_and_a_restart() {
        let starting = Status::Starting {
            title: "Cyber Samurai".to_owned(),
            fallback: Some(fallback_note()),
        };

        let playing = starting.after(&ToService::Playing, None).expect("a status change");
        let restarting = playing.restarting(None).expect("a status change");

        assert_eq!(playing.tooltip(), restarting.tooltip());
        assert!(restarting.tooltip().starts_with("Playing with CEF"));
    }

    #[test]
    fn a_fleet_remembers_the_fallback_of_its_job_for_this_run_only() {
        let mut fleet = fleet_with_a_job();
        assert!(fleet.fallbacks.notes().is_empty());
        let job = Job {
            kind: WallpaperType::Web,
            fallback: Some(fallback_note()),
            ..use_job("C:/themes/page/index.html")
        };

        fleet.adopt_job(job);
        assert_eq!(fleet.fallbacks.notes(), [fallback_note()]);
        fleet.adopt_job(Job {
            kind: WallpaperType::Web,
            ..use_job("C:/themes/page/index.html")
        });

        assert!(fleet.fallbacks.notes().is_empty());
    }

    fn codec_note() -> FallbackNote {
        FallbackNote {
            kind: WallpaperType::Video,
            configured: EngineId::BuiltInVideo,
            playing: EngineId::Mpv,
            reason: "the file is WebM and macOS's own player does not decode it".to_owned(),
            cause: FallbackCause::Codec,
        }
    }

    #[test]
    fn a_codec_fallback_leaves_the_tooltip_of_the_playing_theme() {
        let playing = |fallback| Status::Playing {
            title: "Cyber Samurai".to_owned(),
            fallback,
        };
        let plain = playing(None).tooltip();

        assert_eq!(playing(Some(codec_note())).tooltip(), plain);
        // The player is there: only an engine that is not says so.
        let unavailable = FallbackNote {
            cause: FallbackCause::Unavailable,
            ..codec_note()
        };
        assert_eq!(
            playing(Some(unavailable)).tooltip(),
            "Playing with mpv (the built-in video player isn't available)"
        );
    }

    #[test]
    fn the_note_of_a_type_stays_while_any_of_its_wallpapers_has_one() {
        // Per display: a WebM on one monitor, an H.264 file on the other, both set to the built-in player.
        let webm = Job {
            fallback: Some(codec_note()),
            theme_dir: "C:/themes/webm".to_owned(),
            ..use_job("C:/themes/webm/video.webm")
        };
        let h264 = Job {
            engine: EngineType::NebulaLive,
            theme_dir: "C:/themes/h264".to_owned(),
            ..use_job("C:/themes/h264/video.mp4")
        };
        let per_display = || Placement {
            mode: DisplayScreenType::PerDisplay,
            ..Placement::everywhere("h264".to_owned())
        };
        let targets = || BTreeMap::from([("a".to_owned(), "webm".to_owned()), ("b".to_owned(), "h264".to_owned())]);
        for order in [[&webm, &h264], [&h264, &webm]] {
            let mut fleet = Fleet::new(None, 100, SharedAssignments::default(), installed_engines());
            fleet.placement = per_display();
            fleet.targets = targets();
            for job in order {
                fleet.adopt_job(job.clone());
            }
            assert_eq!(fleet.fallbacks.notes(), [codec_note()]);
        }
        // The same at the start of Sucrose, where the selected theme's job comes first.
        let mut fleet = Fleet::new(
            Some(webm.clone()),
            100,
            SharedAssignments::default(),
            installed_engines(),
        );
        fleet.configure(
            Placement {
                selected: "webm".to_owned(),
                ..per_display()
            },
            BTreeMap::from([("h264".to_owned(), h264.clone())]),
        );
        assert_eq!(fleet.fallbacks.notes(), [codec_note()]);

        // The WebM's job replaced by a playable one ends the note.
        fleet.targets = targets();
        fleet.adopt_job(Job {
            engine: EngineType::NebulaLive,
            fallback: None,
            ..webm.clone()
        });
        assert!(fleet.fallbacks.notes().is_empty());
        // So does dropping it: monitor a now plays the other theme.
        fleet.placement = per_display();
        fleet.adopt_job(webm);
        assert_eq!(fleet.fallbacks.notes(), [codec_note()]);
        fleet.targets.insert("a".to_owned(), "h264".to_owned());
        fleet.prune_jobs();
        assert!(fleet.fallbacks.notes().is_empty());
    }

    #[test]
    fn an_engine_setting_names_the_wallpaper_type_it_is_for() {
        let cases = [
            (SettingChange::GifEngine(EngineType::MpvPlayerLive), WallpaperType::Gif),
            (SettingChange::UrlEngine(EngineType::CefSharpLive), WallpaperType::Url),
            (SettingChange::WebEngine(EngineType::CefSharpLive), WallpaperType::Web),
            (
                SettingChange::VideoEngine(EngineType::MpvPlayerLive),
                WallpaperType::Video,
            ),
            (
                SettingChange::YouTubeEngine(EngineType::CefSharpLive),
                WallpaperType::YouTube,
            ),
            (
                SettingChange::ApplicationEngine(EngineType::AuroraLive),
                WallpaperType::Application,
            ),
        ];
        for (change, kind) in cases {
            assert_eq!(engine_change_kind(&change), Some(kind), "{change:?}");
        }
        assert_eq!(engine_change_kind(&SettingChange::AppVisible(true)), None);
        assert_eq!(engine_change_kind(&SettingChange::LibraryPagination(5)), None);
    }

    #[test]
    fn only_a_wallpaper_of_the_changed_type_restarts_on_an_engine_change() {
        assert!(engine_restart_wanted(Some(WallpaperType::Web), WallpaperType::Web));
        assert!(!engine_restart_wanted(Some(WallpaperType::Video), WallpaperType::Web));
        assert!(!engine_restart_wanted(None, WallpaperType::Web));
    }

    #[test]
    fn a_use_without_an_engine_is_refused_for_that_reason_and_not_as_a_damaged_theme() {
        let rejection = ThemeRejection::SourceInvalid {
            folder: "new".to_owned(),
            reason: format!("{} {}", engines::NO_ENGINE, "The files of mpv are missing."),
        };

        assert_eq!(refusal_of(&rejection), UseRefusal::NoEngine);
        let damaged = ThemeRejection::SourceInvalid {
            folder: "new".to_owned(),
            reason: "the Source path is not valid UTF-8".to_owned(),
        };
        assert_eq!(refusal_of(&damaged), UseRefusal::Corrupt);
    }

    #[test]
    fn the_compatible_calls_get_the_shuffle_setting_and_the_legacy_theme_name() {
        let mut engine = Engine::default();
        assert!(
            web_options(&engine, EngineId::Cef).shuffle,
            "WallpaperShuffle defaults to on"
        );

        engine.wallpaper_shuffle = false;

        assert!(!web_options(&engine, EngineId::Cef).shuffle);
        assert_eq!(legacy_theme_type(ThemeMode::Light), "Light");
        assert_eq!(legacy_theme_type(ThemeMode::Dark), "Dark");
        assert_eq!(
            legacy_theme_type(ThemeMode::System),
            "Dark",
            "the OS theme is not read yet, so System is the legacy default name"
        );
    }

    #[test]
    fn web_jobs_validate_certificates_unless_the_engine_section_allows_invalid_ones() {
        let mut engine = Engine::default();
        assert!(
            !web_options(&engine, EngineId::Cef).allow_invalid_certificates,
            "D-12: validation is the default"
        );

        engine.allow_invalid_certificates = true;

        assert!(web_options(&engine, EngineId::Cef).allow_invalid_certificates);
    }

    #[test]
    fn web_jobs_carry_the_webview2_smartscreen_setting() {
        let mut engine = Engine::default();
        assert!(
            !web_options(&engine, EngineId::OsWebView).webview_smartscreen,
            "D-041: SmartScreen is off by default"
        );

        engine.webview_smartscreen = true;

        assert!(web_options(&engine, EngineId::OsWebView).webview_smartscreen);
    }

    #[test]
    fn web_jobs_carry_the_users_cef_switches_or_the_legacy_defaults_when_there_are_none() {
        let defaults = web_options(&Engine::default(), EngineId::Cef);
        let engine = Engine {
            cef_arguments: std::collections::BTreeMap::from([("no-sandbox".to_owned(), String::new())]),
            ..Engine::default()
        };
        let custom = web_options(&engine, EngineId::Cef);

        assert_eq!(
            args::to_cef_map(&defaults.arguments),
            args::legacy_defaults_cef(),
            "an empty dictionary means the legacy defaults"
        );
        assert_eq!(custom.arguments, [args::Switch::flag("no-sandbox")]);
    }

    #[test]
    fn web_jobs_carry_the_web_list_for_webview_and_nothing_for_a_player() {
        let engine = Engine {
            web_arguments: vec!["--no-sandbox".to_owned()],
            ..Engine::default()
        };

        assert_eq!(
            web_options(&engine, EngineId::OsWebView).arguments,
            [args::Switch::flag("no-sandbox")]
        );
        assert!(web_options(&engine, EngineId::Mpv).arguments.is_empty());
        assert_eq!(
            args::to_web_list(&web_options(&Engine::default(), EngineId::OsWebView).arguments),
            args::legacy_defaults_web()
        );
    }

    #[test]
    fn web_jobs_carry_the_developer_settings_and_hardware_acceleration() {
        let engine = Engine {
            developer_mode: true,
            developer_port: 9222,
            hardware_acceleration: false,
            ..Engine::default()
        };

        let options = web_options(&engine, EngineId::Cef);

        assert!(options.developer_mode);
        assert_eq!(options.developer_port, 9222);
        assert!(!options.hardware_acceleration);
        assert!(
            !web_options(&Engine::default(), EngineId::Cef).developer_mode,
            "off by default"
        );
    }

    #[test]
    fn web_jobs_carry_the_general_user_agent_and_player_jobs_none() {
        use sucrose_config::model::DEFAULT_USER_AGENT;

        assert_eq!(web_user_agent(EngineId::Cef, DEFAULT_USER_AGENT), DEFAULT_USER_AGENT);
        assert_eq!(
            web_user_agent(EngineId::OsWebView, "My Agent 1.0"),
            "My Agent 1.0",
            "exactly as stored, not trimmed"
        );
        assert_eq!(web_user_agent(EngineId::OsWebView, " padded "), " padded ");
        for player in [
            EngineId::Mpv,
            EngineId::Vlc,
            EngineId::BuiltInGif,
            EngineId::BuiltInVideo,
            EngineId::AppEmbedder,
        ] {
            assert_eq!(
                web_user_agent(player, DEFAULT_USER_AGENT),
                "",
                "{player:?} has no user agent"
            );
        }
        assert_eq!(
            web_options(&Engine::default(), EngineId::Cef).user_agent,
            "",
            "job_for fills it"
        );
    }

    #[test]
    fn a_blank_user_agent_or_one_with_a_control_character_leaves_the_engines_own() {
        for blank in ["", "   ", " \t "] {
            assert_eq!(web_user_agent(EngineId::Cef, blank), "", "{blank:?}");
            assert_eq!(web_user_agent(EngineId::OsWebView, blank), "", "{blank:?}");
        }
        for bad in ["Bad\r\nX-Injected: 1", "A\u{0}B", "tab\tin"] {
            assert_eq!(web_user_agent(EngineId::Cef, bad), "", "{bad:?}");
            assert_eq!(web_user_agent(EngineId::OsWebView, bad), "", "{bad:?}");
        }
    }

    /// The input settings of a job whose Engine section is a new installation's.
    fn new_installation_input() -> InputSettings {
        InputSettings {
            input_type: sucrose_config::model::default_input_type(std::env::consts::OS),
            ..InputSettings::default()
        }
    }

    #[test]
    fn the_input_settings_of_a_job_follow_the_engine_section() {
        let engine = Engine {
            input_type: sucrose_core::settings::InputType::OnlyMouse,
            input_desktop: true,
            ..Engine::default()
        };

        assert_eq!(
            input_settings(&engine),
            InputSettings {
                input_type: sucrose_core::settings::InputType::OnlyMouse,
                desktop_only: true
            }
        );
        assert_eq!(
            input_settings(&Engine::default()),
            new_installation_input(),
            "the legacy defaults, without the keys on macOS: desktop or not"
        );
    }

    fn hello(protocol_version: u16, pid: u32, slot: u8) -> ToService {
        ToService::Hello {
            protocol_version,
            pid,
            slot,
        }
    }

    #[test]
    fn accept_hello_takes_a_renderer_the_service_started() {
        let spawned = HashMap::from([(100, 0), (200, 7)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::new(), &hello(PROTOCOL_VERSION, 200, 7)),
            Ok(7)
        );
    }

    /// The holder of a slot that belongs to a connected monitor.
    fn holder(link_pid: Option<u32>, running: &HashMap<u32, u8>) -> SlotState<'_> {
        SlotState {
            link_pid,
            running,
            assigned: true,
        }
    }

    fn failed_report() -> ToService {
        ToService::Failed {
            reason: "mpv could not open the file".to_owned(),
            hint: "Check the file.".to_owned(),
        }
    }

    fn failed_reported() -> Status {
        Status::Failed {
            reason: "mpv could not open the file".to_owned(),
            hint: "Check the file.".to_owned(),
        }
    }

    /// The main thread's handling of a renderer that sent `Failed` and ended with `code`, the exit handled first: the
    /// exit takes its decision and removes the connection, then the report finds no link and no replacement.
    fn exit_then_failed(status: Status, budget: &mut RestartBudget, code: u8) -> Status {
        let class = classify_exit(Some(i32::from(code)));
        let decision = decide_exit(budget, &mut ShellRestart::default(), class, 0, Instant::now());
        let mut status = status_after_exit(&status, decision, class, TITLE, "Monitor 1".to_owned()).unwrap_or(status);
        let effect = handle_report(&status, &holder(None, &HashMap::new()), 0, 10, &failed_report(), TITLE)
            .expect("the last words of a renderer that ended with nobody to replace it count");
        assert!(!effect.first_frame);
        if let Some(next) = effect.status {
            status = next;
        }
        status
    }

    #[test]
    fn a_report_counts_only_while_its_renderer_holds_the_slot() {
        let none = HashMap::new();
        let counts = |link_pid, running: &HashMap<u32, u8>, message: &ToService| {
            handle_report(&starting(), &holder(link_pid, running), 0, 7, message, TITLE)
        };

        let playing = counts(Some(7), &none, &ToService::Playing).expect("the current renderer");
        assert!(playing.first_frame);
        assert_eq!(
            playing.status,
            Some(Status::Playing {
                title: "Cyber Samurai".to_owned(),
                fallback: None,
            })
        );
        assert!(
            counts(Some(8), &none, &ToService::Playing).is_none(),
            "a replacement is connected"
        );
        assert!(
            counts(Some(8), &none, &failed_report()).is_none(),
            "a replacement is connected"
        );
    }

    #[test]
    fn a_late_playing_of_an_ended_renderer_is_dropped() {
        // The renderer played, died and was restarted: the status is Starting. Its Playing report, handled after the
        // Exited, finds no connection for its pid and must not claim the wallpaper (WR-15).
        assert_eq!(
            handle_report(
                &starting(),
                &holder(None, &HashMap::new()),
                0,
                7,
                &ToService::Playing,
                TITLE
            ),
            None
        );
    }

    #[test]
    fn a_failed_of_a_replaced_renderer_is_dropped_whether_or_not_the_replacement_connected() {
        let running = HashMap::from([(20, 0)]);

        assert_eq!(
            handle_report(&starting(), &holder(None, &running), 0, 10, &failed_report(), TITLE),
            None,
            "pid 20 runs for the slot but has not connected yet"
        );
        assert_eq!(
            handle_report(&starting(), &holder(Some(20), &running), 0, 10, &failed_report(), TITLE),
            None,
            "pid 20 is connected"
        );
        assert!(
            handle_report(&starting(), &holder(None, &running), 1, 10, &failed_report(), TITLE).is_some(),
            "the replacement runs for another slot"
        );
    }

    #[test]
    fn a_late_failed_of_a_removed_monitor_is_dropped() {
        // The monitor was unplugged: its slot is retired, then the renderer's exit and a queued Failed arrive. The
        // tooltip of the monitors that still play must not switch to "no wallpaper" (WR-19).
        let none = HashMap::new();
        let removed = SlotState {
            link_pid: None,
            running: &none,
            assigned: false,
        };

        assert_eq!(
            handle_report(&starting(), &removed, 0, 10, &failed_report(), TITLE),
            None
        );
    }

    #[test]
    fn a_report_of_a_renderer_whose_slot_is_not_assigned_is_dropped_even_while_connected() {
        // The monitor is retired, or the fullscreen rule closed the renderer, and the renderer is still connected: it
        // changes neither the status nor the master (WR-19).
        let none = HashMap::new();
        let connected = SlotState {
            link_pid: Some(10),
            running: &none,
            assigned: false,
        };

        assert_eq!(
            handle_report(&starting(), &connected, 0, 10, &failed_report(), TITLE),
            None
        );
        assert_eq!(
            handle_report(&starting(), &connected, 0, 10, &ToService::Playing, TITLE),
            None
        );
    }

    #[test]
    fn a_late_failed_of_an_assigned_slot_still_counts() {
        // A renderer of a connected monitor ended with nobody replacing it: its last words still set the reason, so the
        // WR-19 drop cannot hide a real failure (WR-18).
        let none = HashMap::new();
        let ended = SlotState {
            link_pid: None,
            running: &none,
            assigned: true,
        };

        let effect = handle_report(&starting(), &ended, 0, 10, &failed_report(), TITLE).expect("it counts");

        assert_eq!(effect.status, Some(failed_reported()));
    }

    #[test]
    fn slot_assigned_follows_the_monitor_and_the_fullscreen_rule() {
        let mut fleet = fleet_with_a_job();
        let slot = fleet.slots.assign("DISPLAY1").expect("a free slot");
        assert!(fleet.slot_assigned(slot), "a connected monitor's slot");

        fleet.rule_closed.close(slot, false);
        assert!(!fleet.slot_assigned(slot), "the fullscreen rule closed its renderer");

        fleet.rule_closed.forget(slot);
        assert!(fleet.slot_assigned(slot), "the renderer is back");

        assert_eq!(fleet.slots.retire("DISPLAY1"), Some(slot));
        assert!(!fleet.slot_assigned(slot), "the monitor was removed");

        assert!(fleet.slots.release(slot));
        assert!(!fleet.slot_assigned(slot), "the slot is free");
    }

    #[test]
    fn an_engine_failure_whose_exit_is_handled_first_still_names_its_reason() {
        // Exit code 2: Decision::Leave leaves the status Starting, the late Failed sets the reason (WR-18).
        let mut budget = RestartBudget::default();

        assert_eq!(
            exit_then_failed(starting(), &mut budget, ENGINE_MISSING),
            failed_reported()
        );
    }

    #[test]
    fn a_failed_start_whose_exit_is_handled_first_keeps_its_reason_through_the_restart() {
        // Exit code 4: the restart is scheduled and the status is still Starting when the late Failed arrives (WR-18).
        let mut budget = RestartBudget::default();
        let status = exit_then_failed(starting(), &mut budget, START_FAILED);
        assert_eq!(status, failed_reported());

        // The restarted renderer fails the same way until the budget is spent: the reason leads the final status.
        let mut status = status;
        let mut spent = None;
        for _ in 0..10 {
            let class = ExitClass::StartFailed;
            let decision = decide_exit(&mut budget, &mut ShellRestart::default(), class, 0, Instant::now());
            if let Some(next) = status_after_exit(&status, decision, class, TITLE, "Monitor 1".to_owned()) {
                status = next;
            }
            if matches!(decision, Decision::GiveUp(_)) {
                spent = Some(status.clone());
                break;
            }
        }
        let spent = spent.expect("the budget runs out");
        assert!(
            matches!(&spent, Status::RendererStopped { reason, .. } if reason.starts_with("mpv could not open the file ("))
        );
    }

    #[test]
    fn a_late_failed_does_not_replace_the_verdict_of_the_spent_budget() {
        let mut budget = RestartBudget::default();
        let mut status = starting();
        for _ in 0..10 {
            let class = ExitClass::StartFailed;
            let decision = decide_exit(&mut budget, &mut ShellRestart::default(), class, 0, Instant::now());
            if let Some(next) = status_after_exit(&status, decision, class, TITLE, "Monitor 1".to_owned()) {
                status = next;
            }
            if matches!(decision, Decision::GiveUp(_)) {
                break;
            }
        }
        assert!(matches!(status, Status::RendererStopped { .. }));

        let effect =
            handle_report(&status, &holder(None, &HashMap::new()), 0, 10, &failed_report(), TITLE).expect("it counts");

        assert_eq!(
            effect.status, None,
            "the status keeps saying that the monitor gets no more renderers"
        );
        let live = handle_report(
            &status,
            &holder(Some(10), &HashMap::new()),
            0,
            10,
            &failed_report(),
            TITLE,
        )
        .expect("it counts");
        assert_eq!(
            live.status,
            Some(failed_reported()),
            "a connected renderer's failure still reports"
        );
    }

    #[test]
    fn a_replaced_renderer_that_played_leaves_no_playing_entry_for_its_replacement() {
        let mut playing = HashSet::from([0, 1]);

        assert!(
            !forget_replaced_playing(&mut playing, 0, false),
            "its connection was not the registered one: the entry is not its to remove"
        );
        assert!(playing.contains(&0));
        assert!(forget_replaced_playing(&mut playing, 0, true));
        assert_eq!(playing, HashSet::from([1]));
        assert!(
            !forget_replaced_playing(&mut playing, 0, true),
            "nothing left, no new election"
        );
    }

    #[test]
    fn an_exit_is_stale_only_when_a_replacement_runs_for_the_slot() {
        let running = HashMap::from([(20, 0), (30, 1)]);

        assert!(exit_is_stale(&running, 0, 10), "pid 20 replaced pid 10 on slot 0");
        assert!(
            !exit_is_stale(&running, 0, 20),
            "the renderer that runs ended: not stale"
        );
        assert!(!exit_is_stale(&running, 2, 40), "nothing runs for slot 2");
        assert!(!exit_is_stale(&HashMap::new(), 0, 10), "the ordinary exit");
    }

    #[test]
    fn accept_hello_refuses_a_slot_the_pid_was_not_started_for() {
        let spawned = HashMap::from([(100, 0), (200, 7)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::new(), &hello(PROTOCOL_VERSION, 200, 0)),
            Err(Refusal::WrongSlot {
                pid: 200,
                claimed: 0,
                started_for: 7
            })
        );
    }

    #[test]
    fn accept_hello_never_takes_over_a_slot_that_has_a_renderer() {
        let spawned = HashMap::from([(100, 0)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::from([0]), &hello(PROTOCOL_VERSION, 100, 0)),
            Err(Refusal::AlreadyConnected(0))
        );
    }

    #[test]
    fn accept_hello_refuses_a_pid_the_service_did_not_start() {
        let spawned = HashMap::from([(100, 0)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::new(), &hello(PROTOCOL_VERSION, 999, 0)),
            Err(Refusal::UnknownPid(999))
        );
    }

    #[test]
    fn accept_hello_refuses_another_protocol_version() {
        let spawned = HashMap::from([(100, 0)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::new(), &hello(PROTOCOL_VERSION + 1, 100, 0)),
            Err(Refusal::ProtocolVersion {
                got: PROTOCOL_VERSION + 1,
                expected: PROTOCOL_VERSION
            })
        );
    }

    #[test]
    fn accept_hello_refuses_with_an_empty_set() {
        assert_eq!(
            accept_hello(&HashMap::new(), &HashSet::new(), &hello(PROTOCOL_VERSION, 100, 0)),
            Err(Refusal::UnknownPid(100))
        );
    }

    fn monitor(id: &str, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: id.to_owned(),
            device_path: None,
            edid: None,
            friendly: None,
            rect: RectPx::default(),
            work: RectPx::default(),
            dpi: 96,
            primary,
        }
    }

    #[test]
    fn master_starts_on_the_primary_monitor_once_it_plays() {
        let playing = [monitor("\\\\.\\DISPLAY2", false), monitor("\\\\.\\DISPLAY1", true)];

        assert_eq!(choose_master(None, &playing).as_deref(), Some("\\\\.\\DISPLAY1"));
    }

    #[test]
    fn the_master_moves_when_its_monitor_goes_away() {
        let playing = [monitor("\\\\.\\DISPLAY18", true), monitor("\\\\.\\DISPLAY2", false)];

        assert_eq!(
            choose_master(Some("\\\\.\\DISPLAY1"), &playing).as_deref(),
            Some("\\\\.\\DISPLAY18")
        );
    }

    #[test]
    fn the_master_moves_when_its_renderer_stops_playing() {
        let playing = [monitor("\\\\.\\DISPLAY3", false), monitor("\\\\.\\DISPLAY2", false)];

        assert_eq!(
            choose_master(Some("\\\\.\\DISPLAY1"), &playing).as_deref(),
            Some("\\\\.\\DISPLAY2")
        );
    }

    #[test]
    fn with_nobody_playing_there_is_no_master() {
        assert_eq!(choose_master(Some("\\\\.\\DISPLAY1"), &[]), None);
        assert_eq!(choose_master(None, &[]), None);
    }

    #[test]
    fn plugging_a_monitor_keeps_the_playing_master() {
        let playing = [monitor("\\\\.\\DISPLAY1", false), monitor("\\\\.\\DISPLAY18", true)];

        assert_eq!(
            choose_master(Some("\\\\.\\DISPLAY1"), &playing).as_deref(),
            Some("\\\\.\\DISPLAY1")
        );
    }

    #[test]
    fn a_sticky_master_survives_a_new_primary_through_the_fleet() {
        let mut fleet = fleet_of(
            &[("\\\\.\\DISPLAY1", true), ("\\\\.\\DISPLAY18", false)],
            &["\\\\.\\DISPLAY1", "\\\\.\\DISPLAY18"],
        );
        let master = fleet.slots.slot_of("\\\\.\\DISPLAY1");
        for monitor in &mut fleet.monitors {
            monitor.primary = monitor.id.ends_with("DISPLAY18");
        }

        assert_eq!(fleet.master_slot("main", master), master);
    }

    #[test]
    fn a_promoted_renderer_takes_the_audio_at_the_configured_volume() {
        let changes = role_changes(Some(0), Some(1), &[1], 40);

        assert_eq!(
            changes,
            vec![(1, ToRenderer::SetRole(Role::Master)), (1, ToRenderer::SetVolume(40))]
        );
    }

    #[test]
    fn a_demoted_master_that_still_has_a_monitor_goes_back_to_following() {
        let changes = role_changes(Some(0), Some(1), &[0, 1], 100);

        assert_eq!(
            changes,
            vec![
                (1, ToRenderer::SetRole(Role::Master)),
                (1, ToRenderer::SetVolume(100)),
                (0, ToRenderer::SetRole(Role::Follower)),
            ]
        );
    }

    #[test]
    fn an_unchanged_master_or_no_master_changes_nothing() {
        assert!(role_changes(Some(1), Some(1), &[0, 1], 100).is_empty());
        assert!(role_changes(Some(1), None, &[0], 100).is_empty());
    }

    #[test]
    fn only_the_masters_clock_reaches_the_other_renderers() {
        assert_eq!(clock_targets(Some(1), 1, [0, 1, 2]), vec![0, 2]);
        assert!(clock_targets(Some(1), 2, [0, 1, 2]).is_empty());
        assert!(clock_targets(None, 0, [0, 1]).is_empty());
    }

    const TITLE: Option<Current<'static>> = Some(Current {
        title: "Cyber Samurai",
        fallback: None,
    });

    fn starting() -> Status {
        Status::Starting {
            title: "Cyber Samurai".to_owned(),
            fallback: None,
        }
    }

    #[test]
    fn a_starting_service_shows_the_app_name() {
        assert_eq!(starting().tooltip(), APP_LONG_NAME);
    }

    #[test]
    fn a_playing_report_names_the_theme_in_the_tooltip() {
        let playing = starting().after(&ToService::Playing, TITLE).expect("a status change");

        assert_eq!(playing.tooltip(), "Sucrose — playing Cyber Samurai");
    }

    #[test]
    fn a_playing_report_changes_nothing_when_no_renderer_was_expected() {
        let rejected = Status::NoWallpaper { reason: "x".to_owned() };

        assert_eq!(rejected.after(&ToService::Playing, TITLE), None);
        assert_eq!(starting().after(&hello(PROTOCOL_VERSION, 1, 0), TITLE), None);
    }

    #[test]
    fn a_rejected_theme_shows_the_gate_reason_in_the_tooltip() {
        let reason = ThemeRejection::NothingSelected.to_string();
        let status = Status::NoWallpaper { reason: reason.clone() };

        assert_eq!(status.tooltip(), format!("Sucrose — no wallpaper: {reason}"));
        assert!(status.is_failure());
    }

    #[test]
    fn a_failed_renderer_shows_its_reason_and_hint_in_the_tooltip() {
        let failed = starting()
            .after(
                &ToService::Failed {
                    reason: "libmpv could not be found.".to_owned(),
                    hint: "Reinstall Sucrose.".to_owned(),
                },
                TITLE,
            )
            .expect("a status change");

        assert_eq!(
            failed.tooltip(),
            "Sucrose — no wallpaper: libmpv could not be found. Reinstall Sucrose."
        );
        assert!(failed.is_failure());
    }

    #[test]
    fn a_spent_restart_budget_names_the_monitor_in_the_tooltip() {
        let stopped = Status::RendererStopped {
            monitor: "DISPLAY1".to_owned(),
            reason: Exhausted::Crashes.reason(),
        };

        assert_eq!(
            stopped.tooltip(),
            "Sucrose — no wallpaper on DISPLAY1: the renderer stopped after 3 crashes in 60 s"
        );
        assert!(stopped.is_failure());
    }

    #[test]
    fn a_restarting_renderer_shows_the_app_name_until_it_plays_again() {
        let playing = starting().after(&ToService::Playing, TITLE).expect("a status change");

        let restarting = playing.restarting(TITLE).expect("a status change");

        assert_eq!(restarting, starting());
        assert_eq!(restarting.restarting(TITLE), None);
    }

    fn failed() -> Status {
        Status::Failed {
            reason: "the surface could not be attached".to_owned(),
            hint: "Check the log for details.".to_owned(),
        }
    }

    #[test]
    fn a_failed_renderer_that_is_restarted_and_then_plays_leaves_no_failure_behind() {
        let restarting = failed().restarting(TITLE).expect("a failed renderer is started again");
        assert_eq!(restarting, starting());

        let playing = restarting.after(&ToService::Playing, TITLE).expect("a status change");

        assert_eq!(playing.tooltip(), "Sucrose — playing Cyber Samurai");
        assert!(!playing.is_failure());
    }

    #[test]
    fn a_failed_start_keeps_its_reason_while_the_renderer_is_started_again() {
        assert_eq!(
            failed().restarting_after(ExitClass::StartFailed, TITLE),
            None,
            "the failure stays in the tooltip"
        );
        assert_eq!(
            failed().restarting_after(ExitClass::Crashed(1), TITLE),
            Some(starting()),
            "a crash after the failure is a new attempt"
        );
        let playing = starting().after(&ToService::Playing, TITLE).expect("a status change");
        assert_eq!(
            playing.restarting_after(ExitClass::StartFailed, TITLE),
            Some(starting()),
            "nothing failed on screen yet"
        );
    }

    #[test]
    fn a_spent_budget_after_failed_starts_names_the_failure() {
        let reason = failed().stopped_reason(Exhausted::Crashes);

        assert_eq!(
            reason,
            "the surface could not be attached (the renderer stopped after 3 crashes in 60 s)"
        );
        assert_eq!(
            starting().stopped_reason(Exhausted::Crashes),
            Exhausted::Crashes.reason()
        );
    }

    #[test]
    fn a_renderer_that_plays_replaces_a_failure_of_another_monitor_or_a_stopped_one() {
        let stopped = Status::RendererStopped {
            monitor: "DISPLAY2".to_owned(),
            reason: Exhausted::Crashes.reason(),
        };

        for status in [failed(), stopped] {
            let playing = status.after(&ToService::Playing, TITLE).expect("a status change");
            assert_eq!(playing.tooltip(), "Sucrose — playing Cyber Samurai");
        }
        assert_eq!(
            failed().after(&ToService::Playing, None),
            None,
            "no theme, no wallpaper"
        );
    }

    #[test]
    fn control_characters_of_a_theme_or_renderer_text_are_made_visible() {
        assert_eq!(
            printable("a\nb\r\u{1b}[31mc\t"),
            "a\u{fffd}b\u{fffd}\u{fffd}[31mc\u{fffd}"
        );
        assert_eq!(printable("Cyber Samurai — 夜"), "Cyber Samurai — 夜");
        assert_eq!(limit("reason\nforged line"), "reason\u{fffd}forged line");
        let rejection = ThemeRejection::FolderMissing {
            folder: "x\ninjected".to_owned(),
        };
        assert!(!printable(&rejection.to_string()).contains('\n'));
    }

    #[test]
    fn a_no_wallpaper_reason_with_control_characters_is_printable() {
        let forged = "Rain\n2026 ERROR forged\u{1b}[31m";
        let status = Status::NoWallpaper {
            reason: forged.to_owned(),
        };

        for sentence in [status.text(), status.tooltip()] {
            assert!(!sentence.chars().any(char::is_control), "{sentence:?}");
        }
        assert_eq!(
            status.text(),
            "Sucrose — no wallpaper: Rain\u{fffd}2026 ERROR forged\u{fffd}[31m"
        );
    }

    #[test]
    fn every_free_text_field_of_a_status_is_printable() {
        let dirty = "x\ny\u{1b}z";
        let statuses = [
            Status::Playing {
                title: dirty.to_owned(),
                fallback: None,
            },
            Status::Starting {
                title: dirty.to_owned(),
                fallback: None,
            },
            Status::Failed {
                reason: dirty.to_owned(),
                hint: dirty.to_owned(),
            },
            Status::RendererStopped {
                monitor: dirty.to_owned(),
                reason: dirty.to_owned(),
            },
        ];

        for status in statuses {
            for sentence in [status.text(), status.tooltip()] {
                assert!(!sentence.chars().any(char::is_control), "{status:?}: {sentence:?}");
            }
        }
        let failed = Status::Failed {
            reason: dirty.to_owned(),
            hint: dirty.to_owned(),
        };
        assert_eq!(
            failed.text(),
            "Sucrose — no wallpaper: x\u{fffd}y\u{fffd}z x\u{fffd}y\u{fffd}z"
        );
    }

    #[test]
    fn the_monitor_wait_is_still_recognized_after_printable_text() {
        let waiting = Status::NoWallpaper {
            reason: NO_MONITOR.to_owned(),
        };

        assert!(waiting.is_waiting_for_a_monitor());
        assert_eq!(
            printable(NO_MONITOR),
            NO_MONITOR,
            "the reason has no control character to lose"
        );
    }

    #[test]
    fn a_long_reason_is_cut_to_127_utf16_units_in_the_tooltip() {
        let failed = starting()
            .after(
                &ToService::Failed {
                    reason: "r".repeat(300),
                    hint: "h".repeat(300),
                },
                TITLE,
            )
            .expect("a status change");

        let shown = failed.tooltip().encode_utf16().count();
        match sucrose_platform::icon::tooltip_limit() {
            Some(limit) => assert_eq!(shown, limit),
            // macOS keeps a tooltip whole: what bounds it there is the limit on what a renderer sends, below.
            None => assert!(shown > 2 * MAX_REPORT_CHARS, "{shown}"),
        }
        // What a renderer sends is also limited before it reaches the log.
        let Status::Failed { reason, hint } = failed else {
            panic!("expected Failed");
        };
        assert_eq!(reason.chars().count(), MAX_REPORT_CHARS);
        assert_eq!(hint.chars().count(), MAX_REPORT_CHARS);
    }

    /// A link whose writer first announces it holds a message, then waits until `release` is dropped or fed, and records
    /// what it was asked to write.
    fn gated_link() -> Gated {
        let (holding_tx, holding_rx) = crossbeam_channel::unbounded();
        let (release_tx, release_rx) = crossbeam_channel::unbounded::<()>();
        let written = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&written);
        let link = Link::start("test-writer".to_owned(), 0, move |message| {
            let _ = holding_tx.send(());
            // Blocks like a pipe write to a renderer that does not read; ends when the test lets go.
            let _ = release_rx.recv();
            record.lock().unwrap_or_else(PoisonError::into_inner).push(message);
            true
        })
        .expect("the writer thread starts");
        Gated {
            link,
            holding: holding_rx,
            release: release_tx,
            written,
        }
    }

    /// What `gated_link` returns.
    struct Gated {
        link: Link,
        /// Receives a unit each time the writer takes a message.
        holding: crossbeam_channel::Receiver<()>,
        /// Dropping it lets the writer through.
        release: Sender<()>,
        written: Arc<Mutex<Vec<ToRenderer>>>,
    }

    fn tick() -> ClockTick {
        ClockTick {
            position_s: 1.0,
            stamp_ns: 0,
            speed: 1.0,
            paused: false,
            loop_gen: 0,
        }
    }

    #[test]
    fn a_renderer_that_does_not_read_never_blocks_the_sender_and_loses_only_clock_readings() {
        let Gated {
            link,
            holding,
            release,
            written,
        } = gated_link();
        // The writer takes the first message and is stuck writing it.
        assert_eq!(link.offer(ToRenderer::Pause(true)), Offer::Queued);
        holding
            .recv_timeout(Duration::from_secs(5))
            .expect("the writer holds a message");

        // The queue fills with readings; the sender is never made to wait.
        for _ in 0..OUTGOING_CAPACITY {
            assert_eq!(link.offer(ToRenderer::Clock(tick())), Offer::Queued);
        }
        assert_eq!(
            link.offer(ToRenderer::Clock(tick())),
            Offer::Dropped,
            "a reading is skipped"
        );
        assert_eq!(
            link.offer(ToRenderer::Close),
            Offer::Failed,
            "a control message is never skipped silently"
        );

        // Letting the renderer read again delivers what was queued, in order.
        drop(release);
        let deadline = Instant::now() + Duration::from_secs(5);
        while written.lock().unwrap_or_else(PoisonError::into_inner).len() < 1 + OUTGOING_CAPACITY {
            assert!(Instant::now() < deadline, "the queued messages were not written");
            thread::sleep(Duration::from_millis(10));
        }
        let written = written.lock().unwrap_or_else(PoisonError::into_inner);
        assert_eq!(written.first(), Some(&ToRenderer::Pause(true)));
        assert!(
            written[1..]
                .iter()
                .all(|message| matches!(message, ToRenderer::Clock(_)))
        );
    }

    #[test]
    fn messages_are_written_in_the_order_they_were_offered() {
        let written = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&written);
        let link = Link::start("test-writer".to_owned(), 0, move |message| {
            record.lock().unwrap_or_else(PoisonError::into_inner).push(message);
            true
        })
        .expect("the writer thread starts");

        let sent = [
            ToRenderer::SetVolume(10),
            ToRenderer::Pause(true),
            ToRenderer::Pause(false),
            ToRenderer::Close,
        ];
        for message in sent.clone() {
            assert_eq!(link.offer(message), Offer::Queued);
        }

        let deadline = Instant::now() + Duration::from_secs(5);
        while written.lock().unwrap_or_else(PoisonError::into_inner).len() < sent.len() {
            assert!(Instant::now() < deadline, "the messages were not written");
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(*written.lock().unwrap_or_else(PoisonError::into_inner), sent);
    }

    #[test]
    fn a_broken_connection_fails_every_later_offer() {
        let link = Link::start("test-writer".to_owned(), 0, |_| false).expect("the writer thread starts");
        assert_eq!(link.offer(ToRenderer::Close), Offer::Queued);

        let deadline = Instant::now() + Duration::from_secs(5);
        while link.offer(ToRenderer::Pause(true)) != Offer::Failed {
            assert!(Instant::now() < deadline, "the broken link kept accepting messages");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn accept_hello_refuses_a_first_message_that_is_not_a_hello() {
        let spawned = HashMap::from([(100, 0)]);

        assert_eq!(
            accept_hello(&spawned, &HashSet::new(), &ToService::Playing),
            Err(Refusal::NotHello)
        );
    }

    /// Records every call and says which slots are still alive after Close.
    struct Fake {
        slots: Vec<u8>,
        stubborn: Vec<u8>,
        calls: Vec<String>,
    }

    impl RendererControl for Fake {
        fn slots(&self) -> Vec<u8> {
            self.slots.clone()
        }

        fn close(&mut self, slot: u8) {
            self.calls.push(format!("close {slot}"));
        }

        fn wait_exit(&mut self, slot: u8, _timeout: Duration) -> bool {
            self.calls.push(format!("wait {slot}"));
            !self.stubborn.contains(&slot)
        }

        fn kill(&mut self, slot: u8) {
            self.calls.push(format!("kill {slot}"));
        }
    }

    #[test]
    fn shutdown_closes_all_then_waits_then_kills_only_the_survivors() {
        let mut fake = Fake {
            slots: vec![0, 1, 2],
            stubborn: vec![1],
            calls: Vec::new(),
        };

        shutdown(&mut fake, Duration::from_secs(2));

        assert_eq!(
            fake.calls,
            ["close 0", "close 1", "close 2", "wait 0", "wait 1", "wait 2", "kill 1"]
        );
    }

    #[test]
    fn shutdown_with_no_renderer_does_nothing() {
        let mut fake = Fake {
            slots: Vec::new(),
            stubborn: Vec::new(),
            calls: Vec::new(),
        };

        shutdown(&mut fake, Duration::from_secs(2));

        assert!(fake.calls.is_empty());
    }

    #[test]
    fn a_closed_slot_comes_back_only_after_its_old_renderer_ended() {
        let mut closed = RuleClosed::default();
        closed.close(0, false);
        closed.want_back(0);

        assert!(closed.ready().is_empty());
        assert!(closed.awaiting_exit(0));
        assert!(closed.note_exit(0));
        assert_eq!(closed.ready(), [0]);
        closed.forget(0);
        assert!(closed.ready().is_empty());
        assert!(!closed.is_closed(0));
    }

    #[test]
    fn an_exit_the_rule_did_not_ask_for_is_not_its_business() {
        let mut closed = RuleClosed::default();

        assert!(!closed.note_exit(3));
        closed.want_back(3);
        assert!(closed.ready().is_empty());
    }

    #[test]
    fn a_slot_for_a_monitor_that_appeared_while_closed_is_ready_when_wanted_back() {
        let mut closed = RuleClosed::default();
        closed.close(2, true);

        assert!(!closed.awaiting_exit(2));
        assert!(closed.ready().is_empty());
        closed.want_back(2);
        assert_eq!(closed.ready(), [2]);
    }

    /// The maintainer's real C# install, read-only: the selected theme must pass the gate.
    #[test]
    #[ignore = "reads the real C# install read-only"]
    fn real_install_selected_theme_passes_the_gate() {
        let (Some(root), Some(setting_dir)) = (legacy_data_dir(), legacy_setting_dir()) else {
            panic!("the OS reports no config folder");
        };
        let settings = migrate(&setting_dir, &root);

        let selected = check_selected(
            &settings.library_location(&root),
            &settings.library.selected,
            &app_version(),
            PLAYABLE,
        );

        let theme = selected.unwrap_or_else(|rejection| panic!("the real selected theme is refused: {rejection}"));
        assert!(matches!(&theme.source, ThemeSource::File(path) if path.is_file()));
    }

    fn fleet_with_a_job() -> Fleet {
        let job = Job {
            title: "test".to_owned(),
            source: "C:/wallpaper.mp4".to_owned(),
            settings: PlaybackSettings::default(),
            screen: ScreenArea::default(),
            kind: WallpaperType::Video,
            engine: EngineType::MpvPlayerLive,
            fallback: None,
            theme_dir: "C:/themes/main".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            properties: None,
            properties_kind: None,
            arguments: None,
        };
        Fleet::new(Some(job), 100, SharedAssignments::default(), installed_engines())
    }

    /// A fleet whose monitors each have a slot; `playing` names the monitors whose renderer shows its first frame.
    fn fleet_of(monitors: &[(&str, bool)], playing: &[&str]) -> Fleet {
        let mut fleet = fleet_with_a_job();
        for (id, primary) in monitors {
            fleet.monitors.push(monitor(id, *primary));
            fleet.slots.assign(id).expect("a free slot");
        }
        for id in playing {
            fleet
                .playing
                .insert(fleet.slots.slot_of(id).expect("a slot for a playing monitor"));
        }
        fleet
    }

    #[test]
    fn no_job_means_no_wallpaper_is_wanted() {
        let mut fleet = fleet_of(&[("a", true)], &[]);
        fleet.jobs.clear();
        assert!(!fleet.wallpaper_wanted());
    }

    #[test]
    fn a_job_with_a_renderer_that_runs_or_will_start_is_wanted() {
        assert!(fleet_with_a_job().wallpaper_wanted(), "no monitor yet, one may come");
        assert!(fleet_of(&[("a", true)], &[]).wallpaper_wanted());
    }

    #[test]
    fn a_job_whose_renderers_all_gave_up_is_not_wanted_but_one_alive_keeps_it() {
        let mut fleet = fleet_of(&[("a", true), ("b", false)], &[]);
        let a = fleet.slots.slot_of("a").expect("a slot");
        let b = fleet.slots.slot_of("b").expect("a slot");
        fleet.stopped.insert(a);
        assert!(fleet.wallpaper_wanted(), "the other monitor still plays");
        fleet.stopped.insert(b);
        assert!(!fleet.wallpaper_wanted(), "every renderer ended for good");
    }

    #[test]
    fn a_renderer_closed_by_the_fullscreen_rule_is_still_wanted() {
        let mut fleet = fleet_of(&[("a", true)], &[]);
        let a = fleet.slots.slot_of("a").expect("a slot");
        fleet.stopped.insert(a);
        fleet.rule_closed.close(a, true);
        assert!(fleet.wallpaper_wanted());
    }

    /// A monitor with an explicit rectangle (its work area is the same).
    fn monitor_at(id: &str, primary: bool, area: [i32; 4]) -> MonitorInfo {
        let rect = RectPx {
            left: area[0],
            top: area[1],
            right: area[2],
            bottom: area[3],
        };
        MonitorInfo {
            rect,
            work: rect,
            ..monitor(id, primary)
        }
    }

    /// What each renderer connection of a test fleet was sent, by slot.
    type SentLogs = HashMap<u8, Arc<Mutex<Vec<ToRenderer>>>>;

    /// A fleet whose monitors each have a slot, an assignment and a renderer connection that records what it is sent,
    /// without any renderer process: applying snapshots of these monitors never spawns.
    fn recording_fleet(monitors: &[MonitorInfo]) -> (Fleet, SharedRenderers, SentLogs) {
        let mut fleet = fleet_with_a_job();
        fleet.web_owner = web_profile_owner(monitors).map(|monitor| monitor.id.clone());
        let renderers = SharedRenderers::default();
        let mut logs = HashMap::new();
        for monitor in monitors {
            fleet.monitors.push(monitor.clone());
            let slot = fleet.slots.assign(&monitor.id).expect("a free slot");
            let web_profile = fleet.web_profile_for(&monitor.id);
            let assignment = fleet
                .job()
                .expect("a job")
                .assignment(slot, monitor, web_profile, None, None);
            lock_assignments(&fleet.assignments).insert(slot, assignment);
            let log = Arc::new(Mutex::new(Vec::new()));
            let record = Arc::clone(&log);
            let link = Link::start(format!("test-writer-{slot}"), 0, move |message| {
                record.lock().unwrap_or_else(PoisonError::into_inner).push(message);
                true
            })
            .expect("the writer thread starts");
            lock(&renderers).connections.insert(slot, link);
            logs.insert(slot, log);
        }
        (fleet, renderers, logs)
    }

    /// Everything the service sent to the renderer of `slot` so far: a Close goes through the same queue behind it and
    /// is waited for, so nothing queued earlier can still be on its way; the Close itself is left out, and taken out of
    /// the log, so a later call for the same slot waits for its own Close instead of stopping at this one.
    fn sent_to(renderers: &SharedRenderers, logs: &SentLogs, slot: u8) -> Vec<ToRenderer> {
        assert!(send_to(renderers, slot, &ToRenderer::Close), "the sentinel is queued");
        let log = &logs[&slot];
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            {
                let mut written = log.lock().unwrap_or_else(PoisonError::into_inner);
                if written.last() == Some(&ToRenderer::Close) {
                    written.pop();
                    return written.clone();
                }
            }
            assert!(Instant::now() < deadline, "the messages were not written");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn sent_to_leaves_no_sentinel_behind_so_a_second_check_of_a_slot_sees_only_what_was_sent() {
        let (fleet, renderers, logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 100, 100])]);
        let slot = fleet.slots.slot_of("D1").expect("a slot");

        assert_eq!(sent_to(&renderers, &logs, slot), [], "nothing was sent yet");
        assert!(
            logs[&slot].lock().unwrap_or_else(PoisonError::into_inner).is_empty(),
            "the sentinel was taken out of the log"
        );
        assert!(send_to(&renderers, slot, &ToRenderer::SetLoop(true)));
        assert_eq!(
            sent_to(&renderers, &logs, slot),
            [ToRenderer::SetLoop(true)],
            "the second check waits for its own sentinel and finds no earlier one"
        );
    }

    fn text_of(length: usize) -> String {
        "x".repeat(length)
    }

    fn data_groups(message: &ToRenderer) -> Vec<DataGroup> {
        match message {
            ToRenderer::Data(batch) => batch.iter().map(|(group, _)| *group).collect(),
            other => panic!("expected Data, got {other:?}"),
        }
    }

    #[test]
    fn deliver_data_splitting_keeps_a_batch_that_fits_one_frame_whole() {
        let batch = vec![(DataGroup::Date, text_of(100)), (DataGroup::Memory, text_of(2_000))];

        let messages = split_data(batch.clone());

        assert_eq!(messages, [ToRenderer::Data(batch)]);
    }

    #[test]
    fn deliver_data_splitting_sends_a_batch_above_one_frame_as_one_message_per_group_in_order() {
        let batch = vec![
            (DataGroup::Date, text_of(30_000)),
            (DataGroup::Memory, text_of(30_000)),
            (DataGroup::Storage, text_of(30_000)),
        ];

        let messages = split_data(batch.clone());

        assert_eq!(messages.len(), 3, "one message per group");
        assert_eq!(
            messages.iter().flat_map(data_groups).collect::<Vec<_>>(),
            [DataGroup::Date, DataGroup::Memory, DataGroup::Storage]
        );
        assert!(messages.iter().all(fits_a_frame), "each message fits a frame");
        assert_eq!(messages[1], ToRenderer::Data(vec![batch[1].clone()]));
    }

    #[test]
    fn deliver_data_splitting_drops_a_single_group_above_one_frame_and_keeps_the_others() {
        let batch = vec![
            (DataGroup::Date, text_of(100)),
            (DataGroup::Storage, text_of(MAX_FRAME as usize + 1)),
            (DataGroup::Memory, text_of(100)),
        ];

        let messages = split_data(batch);

        assert_eq!(
            messages.iter().flat_map(data_groups).collect::<Vec<_>>(),
            [DataGroup::Date, DataGroup::Memory]
        );
    }

    #[test]
    fn deliver_data_with_an_oversized_group_leaves_the_connection_working() {
        let renderers = SharedRenderers::default();
        let log = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&log);
        let link = Link::start("test-writer".to_owned(), 0, move |message| {
            // The real writer ends the connection on a frame the IPC limit refuses; the test writer does the same.
            let sendable = fits_a_frame(&message);
            record.lock().unwrap_or_else(PoisonError::into_inner).push(message);
            sendable
        })
        .expect("the writer thread starts");
        lock(&renderers).connections.insert(0, link);

        let delivery = deliver_data(
            &renderers,
            0,
            vec![
                (DataGroup::Date, text_of(40_000)),
                (DataGroup::Storage, text_of(MAX_FRAME as usize + 10)),
                (DataGroup::Memory, text_of(40_000)),
            ],
        );
        assert_eq!(delivery, Delivery::Sent);
        let after = deliver_data(&renderers, 0, vec![(DataGroup::Date, text_of(10))]);
        assert_eq!(after, Delivery::Sent, "the link still takes messages");
        assert_eq!(
            deliver_data(&renderers, 9, vec![(DataGroup::Date, text_of(10))]),
            Delivery::Gone
        );

        let deadline = Instant::now() + Duration::from_secs(5);
        while log.lock().unwrap_or_else(PoisonError::into_inner).len() < 3 {
            assert!(Instant::now() < deadline, "the messages were not written");
            thread::sleep(Duration::from_millis(10));
        }
        let written = log.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(
            written.iter().flat_map(data_groups).collect::<Vec<_>>(),
            [DataGroup::Date, DataGroup::Memory, DataGroup::Date]
        );
    }

    #[test]
    fn a_renderer_that_could_not_start_is_marked_stopped_so_the_next_use_retries_it() {
        let first = "\\\\.\\DISPLAY1";
        let (mut fleet, renderers, _logs) = recording_fleet(&[]);
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let applied = fleet.apply_snapshot(vec![monitor_at(first, true, [0, 0, 1920, 1080])], &ctx);

        assert_eq!(applied, Applied { started: 0, failed: 1 });
        let slot = fleet.slots.slot_of(first).expect("the monitor got a slot");
        assert!(
            fleet.stopped.contains(&slot),
            "a failed spawn leaves the slot to the retry path"
        );
        // The retry path now sees the slot (the supervisor still refuses, so it stays marked).
        fleet.revive_stopped(&supervisor);
        assert!(fleet.stopped.contains(&slot));
    }

    #[test]
    fn replace_all_an_origin_shift_reaches_the_unchanged_monitors_renderer() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (mut fleet, renderers, logs) = recording_fleet(&[
            monitor_at(first, true, [0, 0, 1920, 1080]),
            monitor_at(second, false, [1920, 0, 3840, 1080]),
        ]);
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let applied = fleet.apply_snapshot(
            vec![
                monitor_at(first, true, [0, 0, 1920, 1080]),
                monitor_at(second, false, [-1920, 0, 0, 1080]),
            ],
            &ctx,
        );

        assert_eq!(applied, Applied::default());
        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");
        let unchanged = sent_to(&renderers, &logs, slot_first);
        let moved = sent_to(&renderers, &logs, slot_second);
        assert!(
            unchanged.contains(&ToRenderer::SetRect([0, 0, 1920, 1080])),
            "the unchanged monitor was not re-placed: {unchanged:?}"
        );
        assert!(moved.contains(&ToRenderer::SetRect([-1920, 0, 0, 1080])), "{moved:?}");
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(assignments[&slot_first].rect, [0, 0, 1920, 1080]);
        assert_eq!(assignments[&slot_second].rect, [-1920, 0, 0, 1080]);
    }

    #[test]
    fn a_volume_change_reaches_the_jobs_the_assignments_and_every_renderer_and_a_rule_silences_them_to_exactly_zero() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (mut fleet, renderers, logs) = recording_fleet(&[
            monitor_at(first, true, [0, 0, 1920, 1080]),
            monitor_at(second, false, [1920, 0, 3840, 1080]),
        ]);
        let slots = [
            fleet.slots.slot_of(first).expect("a slot"),
            fleet.slots.slot_of(second).expect("a slot"),
        ];
        let volumes = |fleet: &Fleet| {
            let assignments = lock_assignments(&fleet.assignments);
            (
                fleet.job().expect("a job").settings.volume,
                slots.map(|slot| assignments[&slot].settings.volume),
            )
        };

        assert_eq!(fleet.set_sound(Some(40), None, &renderers), slots.to_vec());
        assert_eq!(volumes(&fleet), (40, [40, 40]));

        // A rule silences: the renderers get 0, the job keeps the saved volume for when the rule lets go.
        assert_eq!(fleet.set_sound(None, Some(Silence::Desktop), &renderers).len(), 2);
        assert_eq!(volumes(&fleet), (40, [0, 0]));
        // A volume saved while silenced stays silent and is remembered.
        fleet.set_sound(Some(70), Some(Silence::Others), &renderers);
        assert_eq!(volumes(&fleet), (70, [0, 0]));
        assert_eq!(fleet.heard(), 0);
        // The rule lets go: the saved volume returns.
        fleet.set_sound(None, None, &renderers);
        assert_eq!(volumes(&fleet), (70, [70, 70]));
        assert_eq!(fleet.heard(), 70);
        // A value above 100 is held to 100.
        fleet.set_sound(Some(250), None, &renderers);
        assert_eq!(fleet.heard(), 100);

        for slot in slots {
            assert_eq!(
                sent_to(&renderers, &logs, slot),
                [40, 0, 0, 70, 100].map(ToRenderer::SetVolume),
                "slot {slot}"
            );
        }
    }

    #[test]
    fn a_fleet_started_without_a_job_gives_the_theme_used_later_the_saved_volume() {
        // Nothing is selected at the start (or the selected theme is refused), so no job carries the volume. 0 is the
        // worst case: a wallpaper the user silenced must not play.
        for saved in [0, 50] {
            let mut fleet = Fleet::new(None, saved, SharedAssignments::default(), installed_engines());
            let renderers = SharedRenderers::default();
            let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
            let ctx = Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            };
            // A rule holds the monitor closed: the first Use makes its slot and assignment and starts no process.
            fleet.governor = Some(triggered(PerformanceType::Close, &[D1]));
            let mut job = use_job("C:/themes/new/video.mp4");
            job.settings.volume = saved;

            fleet.placement.selected = job.folder();
            fleet.adopt_job(job);
            fleet.apply_snapshot(vec![monitor_at(D1, true, [0, 0, 1920, 1080])], &ctx);

            let slot = fleet.slots.slot_of(D1).expect("a slot");
            assert_eq!(lock_assignments(&fleet.assignments)[&slot].settings.volume, saved);
            assert_eq!(fleet.heard(), saved, "what a promoted master is told");
        }
    }

    #[test]
    fn a_use_while_a_sound_rule_silences_hands_the_renderers_and_their_assignments_zero() {
        let (mut fleet, renderers, logs) = recording_fleet(&[
            monitor_at(D1, true, [0, 0, 1920, 1080]),
            monitor_at(D9, false, [1920, 0, 3840, 1080]),
        ]);
        let [one, nine] = [D1, D9].map(|id| fleet.slots.slot_of(id).expect("a slot"));
        let assigned = |fleet: &Fleet| {
            let assignments = lock_assignments(&fleet.assignments);
            [assignments[&one].settings.volume, assignments[&nine].settings.volume]
        };
        // What a job built from the settings carries: the saved Engine Volume, 50.
        let saved = |theme_dir: &str, source: &str| Job {
            settings: PlaybackSettings {
                volume: 50,
                ..PlaybackSettings::default()
            },
            theme_dir: theme_dir.to_owned(),
            ..use_job(source)
        };
        // The desktop rule silences (the Portal has the focus while the user picks a theme).
        fleet.set_sound(Some(50), Some(Silence::Desktop), &renderers);

        // A Use that loads in place on every monitor (D-26).
        let used = saved("C:/themes/new", "C:/themes/new/video.mp4");
        fleet.put_everywhere(&used.folder(), &renderers);
        fleet.load_source(used, &renderers);
        assert_eq!(assigned(&fleet), [0, 0]);
        // A Per display Use that loads only the target monitor's renderer.
        let other = saved("C:/themes/other", "C:/themes/other/video.mp4");
        let moved = fleet.retarget(D9, other, &renderers).expect("D9 has a renderer");
        assert!(fleet.load_slot(moved, &renderers));
        assert_eq!(assigned(&fleet), [0, 0]);
        // The jobs keep the saved volume for when the rule lets go.
        assert!(fleet.jobs.values().all(|job| job.settings.volume == 50));
        // The rule lets go: the next Use loads at the saved volume.
        fleet.set_sound(None, None, &renderers);
        fleet.load_source(saved("C:/themes/new", "C:/themes/new/again.mp4"), &renderers);
        assert_eq!(assigned(&fleet), [50, 50]);

        let loaded = |slot: u8| -> Vec<u8> {
            sent_to(&renderers, &logs, slot)
                .into_iter()
                .filter_map(|message| match message {
                    ToRenderer::LoadSource { settings, .. } => Some(settings.volume),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(loaded(one), [0, 50], "silenced, then after the rule let go");
        assert_eq!(loaded(nine), [0, 0], "the Use everywhere and its own Use");

        // The Restart transition while the other rule silences: the renderers come back reading their assignments.
        fleet.set_sound(None, Some(Silence::Others), &renderers);
        fleet.restart_with(saved("C:/themes/new", "C:/themes/new/video.mp4"), &renderers);
        assert_eq!(assigned(&fleet), [0, 0]);
    }

    #[test]
    fn the_primary_monitor_gets_the_persistent_web_profile_in_any_list_order() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (fleet, _renderers, _logs) = recording_fleet(&[
            monitor_at(second, false, [1920, 0, 3840, 1080]),
            monitor_at(first, true, [0, 0, 1920, 1080]),
        ]);

        let assignments = lock_assignments(&fleet.assignments);

        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");
        assert_eq!(assignments[&slot_first].web_profile, ProfileKind::Persistent);
        assert_eq!(assignments[&slot_second].web_profile, ProfileKind::Ephemeral);
    }

    #[test]
    fn a_snapshot_that_moves_the_primary_flag_flips_the_stored_web_profiles() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (mut fleet, renderers, _logs) = recording_fleet(&[
            monitor_at(first, true, [0, 0, 1920, 1080]),
            monitor_at(second, false, [1920, 0, 3840, 1080]),
        ]);
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.apply_snapshot(
            vec![
                monitor_at(first, false, [0, 0, 1920, 1080]),
                monitor_at(second, true, [1920, 0, 3840, 1080]),
            ],
            &ctx,
        );

        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(assignments[&slot_first].web_profile, ProfileKind::Ephemeral);
        assert_eq!(assignments[&slot_second].web_profile, ProfileKind::Persistent);
    }

    #[test]
    fn a_use_restart_keeps_the_web_profile_of_each_slot() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (mut fleet, _renderers, _logs) = recording_fleet(&[
            monitor_at(second, false, [1920, 0, 3840, 1080]),
            monitor_at(first, true, [0, 0, 1920, 1080]),
        ]);
        let job = fleet.job().cloned().expect("a job");

        fleet.adopt_job(job);

        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(assignments[&slot_first].web_profile, ProfileKind::Persistent);
        assert_eq!(assignments[&slot_second].web_profile, ProfileKind::Ephemeral);
    }

    #[test]
    fn replace_all_an_unchanged_snapshot_re_places_every_renderer() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY2";
        let layout = || {
            vec![
                monitor_at(first, true, [0, 0, 1920, 1080]),
                monitor_at(second, false, [1920, 0, 3840, 1080]),
            ]
        };
        let (mut fleet, renderers, logs) = recording_fleet(&layout());
        // A playing monitor gives an election something to do, so a wrongly run one would send a role.
        fleet
            .playing
            .insert(fleet.slots.slot_of(first).expect("a slot for the first monitor"));
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let applied = fleet.apply_snapshot(layout(), &ctx);

        assert_eq!(applied, Applied { started: 0, failed: 0 });
        for (id, rect) in [(first, [0, 0, 1920, 1080]), (second, [1920, 0, 3840, 1080])] {
            let slot = fleet.slots.slot_of(id).expect("a slot");
            assert_eq!(sent_to(&renderers, &logs, slot), [ToRenderer::SetRect(rect)]);
        }
        assert!(lock(&renderers).masters.is_empty(), "no election ran");
    }

    #[test]
    fn a_renderer_that_does_not_play_yet_is_never_the_master() {
        let fleet = fleet_of(
            &[("\\\\.\\DISPLAY1", false), ("\\\\.\\DISPLAY18", true)],
            &["\\\\.\\DISPLAY1"],
        );

        assert_eq!(fleet.master_slot("main", None), fleet.slots.slot_of("\\\\.\\DISPLAY1"));
    }

    #[test]
    fn with_no_renderer_playing_there_is_no_master() {
        let fleet = fleet_of(&[("\\\\.\\DISPLAY1", true), ("\\\\.\\DISPLAY2", false)], &[]);

        assert_eq!(fleet.master_slot("main", None), None);
    }

    #[test]
    fn the_primary_renderer_is_master_once_it_plays() {
        let fleet = fleet_of(
            &[("\\\\.\\DISPLAY1", false), ("\\\\.\\DISPLAY18", true)],
            &["\\\\.\\DISPLAY1", "\\\\.\\DISPLAY18"],
        );

        assert_eq!(fleet.master_slot("main", None), fleet.slots.slot_of("\\\\.\\DISPLAY18"));
    }

    /// A fleet of four monitors that play two themes: D1 and D2 play the selected one, D3 and D4 another; every renderer
    /// is connected and shows its first frame.
    fn two_theme_fleet() -> (Fleet, SharedRenderers, SentLogs) {
        let monitors = [
            monitor_at("D1", true, [0, 0, 100, 100]),
            monitor_at("D2", false, [100, 0, 200, 100]),
            monitor_at("D3", false, [200, 0, 300, 100]),
            monitor_at("D4", false, [300, 0, 400, 100]),
        ];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        let mut other = use_job("C:/themes/other/video.mp4");
        "C:/themes/other".clone_into(&mut other.theme_dir);
        fleet.jobs.insert("other".to_owned(), other);
        for (id, theme) in [("D1", "main"), ("D2", "main"), ("D3", "other"), ("D4", "other")] {
            fleet.targets.insert(id.to_owned(), theme.to_owned());
            let slot = fleet.slots.slot_of(id).expect("a slot");
            lock(&renderers).groups.insert(slot, theme.to_owned());
            fleet.playing.insert(slot);
        }
        (fleet, renderers, logs)
    }

    #[test]
    fn a_theme_on_several_monitors_shares_one_epoch_and_a_theme_on_one_monitor_gets_none() {
        let (mut fleet, _renderers, _logs) = two_theme_fleet();

        let first = fleet.time_base_for("main").expect("two monitors play main");
        assert_eq!(
            fleet.time_base_for("main"),
            Some(first),
            "the epoch is kept while the group has a renderer"
        );
        assert!(first > 1_600_000_000_000, "Unix milliseconds: {first}");
        let other = fleet.time_base_for("other").expect("two monitors play other");
        assert!(other >= first, "each group takes its own epoch");

        fleet.targets.remove("D4");
        assert_eq!(fleet.time_base_for("other"), None, "a group of one gets no time base");
        assert!(
            fleet.time_bases.contains_key("other"),
            "its epoch waits for the group to grow again"
        );
    }

    #[test]
    fn the_epoch_of_a_group_that_has_no_monitor_left_is_forgotten() {
        let (mut fleet, _renderers, _logs) = two_theme_fleet();
        fleet.time_base_for("main");
        fleet.time_base_for("other");
        fleet.targets.retain(|_, theme| theme != "other");

        fleet.prune_time_bases();

        assert!(fleet.time_bases.contains_key("main"));
        assert!(
            !fleet.time_bases.contains_key("other"),
            "a new group starts a new epoch"
        );
    }

    #[test]
    fn a_group_that_grows_hands_its_epoch_to_the_renderers_that_were_there_first() {
        let (mut fleet, renderers, logs) = two_theme_fleet();
        fleet.time_bases.insert("main".to_owned(), 4242);
        fleet.targets.remove("D4");
        let joined = fleet.slots.slot_of("D2").expect("a slot");
        let first = fleet.slots.slot_of("D1").expect("a slot");

        fleet.share_time_base("main", Some(joined), &renderers);
        fleet.share_time_base("other", None, &renderers);

        assert_eq!(
            sent_to(&renderers, &logs, first),
            [ToRenderer::TimeBase { epoch_unix_ms: 4242 }],
            "the renderer that was there first gets the epoch"
        );
        assert!(
            sent_to(&renderers, &logs, joined).is_empty(),
            "the one that joined reads it from its assignment"
        );
        let alone = fleet.slots.slot_of("D3").expect("a slot");
        assert!(
            sent_to(&renderers, &logs, alone).is_empty(),
            "a group of one monitor is told nothing"
        );
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(assignments[&first].time_base, Some(4242));
        assert_eq!(assignments[&alone].time_base, None);
    }

    #[test]
    fn a_pause_of_the_whole_group_moves_the_epoch_forward_and_a_pause_of_part_of_it_does_not() {
        let (mut fleet, renderers, logs) = two_theme_fleet();
        fleet.time_bases.insert("main".to_owned(), 10_000);
        let one = fleet.slots.slot_of("D1").expect("a slot");
        let two = fleet.slots.slot_of("D2").expect("a slot");

        fleet.shift_time_base("main", &[(one, Duration::from_millis(900))], &renderers);
        assert_eq!(
            fleet.time_bases["main"], 10_000,
            "one renderer of two paused: the grid ran on"
        );

        fleet.shift_time_base(
            "main",
            &[(one, Duration::from_millis(5_000)), (two, Duration::from_millis(4_900))],
            &renderers,
        );
        assert_eq!(
            fleet.time_bases["main"], 14_900,
            "the shorter of the two pauses is taken"
        );
        for slot in [one, two] {
            assert_eq!(
                sent_to(&renderers, &logs, slot),
                [ToRenderer::TimeBase { epoch_unix_ms: 14_900 }],
                "only the whole-group shift was announced"
            );
        }
        assert_eq!(lock_assignments(&fleet.assignments)[&one].time_base, Some(14_900));
    }

    #[test]
    fn closing_a_monitor_trims_the_group_it_leaves() {
        let (mut fleet, renderers, _logs) = two_theme_fleet();
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.time_base_for("other");
        let survivor = fleet.slots.slot_of("D3").expect("a slot");
        lock_assignments(&fleet.assignments)
            .get_mut(&survivor)
            .expect("an assignment")
            .time_base = Some(7);

        fleet.close("D4", CloseCause::MonitorGone, &ctx);
        assert_eq!(
            lock_assignments(&fleet.assignments)[&survivor].time_base,
            None,
            "a group of one monitor plays without a time base"
        );
        assert!(fleet.time_bases.contains_key("other"));

        fleet.close("D3", CloseCause::MonitorGone, &ctx);
        assert!(
            !fleet.time_bases.contains_key("other"),
            "the last renderer of the group is gone"
        );
    }

    #[test]
    fn an_assignment_carries_the_time_base_it_is_given() {
        let job = use_job("C:/themes/x/video.mp4");
        let monitor = monitor_at("D1", true, [0, 0, 100, 100]);

        assert_eq!(
            job.assignment(0, &monitor, ProfileKind::Persistent, None, None)
                .time_base,
            None
        );
        assert_eq!(
            job.assignment(0, &monitor, ProfileKind::Persistent, Some(99), None)
                .time_base,
            Some(99)
        );
    }

    #[test]
    fn a_monitor_without_an_assignment_loses_its_renderer_and_the_others_play_on() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY2";
        let layout = || {
            vec![
                monitor_at(first, true, [0, 0, 1920, 1080]),
                monitor_at(second, false, [1920, 0, 3840, 1080]),
            ]
        };
        let (mut fleet, renderers, logs) = recording_fleet(&layout());
        fleet.placement = Placement {
            mode: DisplayScreenType::PerDisplay,
            assignments: Some(vec![DisplayAssignment {
                monitor_id: first.to_owned(),
                device_name: first.to_owned(),
                theme: "main".to_owned(),
            }]),
            selected: "main".to_owned(),
            screen_device: String::new(),
        };
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");

        let applied = fleet.apply_snapshot(layout(), &ctx);

        assert_eq!(applied, Applied { started: 0, failed: 0 });
        assert_eq!(
            fleet.slots.slot_of(second),
            None,
            "the unassigned monitor has no renderer"
        );
        assert_eq!(fleet.slots.slot_of(first), Some(slot_first));
        assert_eq!(
            fleet.monitors.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            [first]
        );
        assert_eq!(fleet.targets.get(first).map(String::as_str), Some("main"));
        assert_eq!(
            sent_to(&renderers, &logs, slot_first),
            [ToRenderer::SetRect([0, 0, 1920, 1080])]
        );
        let deadline = Instant::now() + Duration::from_secs(5);
        while logs[&slot_second]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
        {
            assert!(
                Instant::now() < deadline,
                "the Close of the unassigned monitor was not written"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            *logs[&slot_second].lock().unwrap_or_else(PoisonError::into_inner),
            [ToRenderer::Close]
        );

        // An empty placement closes the last renderer too: the monitors are there, nothing is assigned to them.
        fleet.placement.assignments = Some(Vec::new());
        fleet.apply_snapshot(layout(), &ctx);
        assert_eq!(fleet.slots.slot_of(first), None);
        assert!(fleet.monitors.is_empty());
    }

    /// A fleet in Per display whose monitors play the themes of `plays` (device name, theme), with a job for each theme,
    /// the placement, the connected monitors and the settings file that go with it.
    fn per_display_fleet(
        plays: &[(&str, &str)],
        connected: &[MonitorInfo],
        name: &str,
    ) -> (Fleet, SharedRenderers, SentLogs, SettingsHost, std::path::PathBuf) {
        let playing: Vec<MonitorInfo> = connected
            .iter()
            .filter(|monitor| plays.iter().any(|(id, _)| *id == monitor.id))
            .cloned()
            .collect();
        let (mut fleet, renderers, logs) = recording_fleet(&playing);
        let list: Vec<DisplayAssignment> = plays
            .iter()
            .map(|(id, theme)| DisplayAssignment {
                monitor_id: (*id).to_owned(),
                device_name: (*id).to_owned(),
                theme: (*theme).to_owned(),
            })
            .collect();
        for (_, theme) in plays {
            let mut job = use_job(&format!("C:/themes/{theme}/video.mp4"));
            format!("C:/themes/{theme}").clone_into(&mut job.theme_dir);
            fleet.jobs.insert((*theme).to_owned(), job);
        }
        fleet.placement = Placement {
            mode: DisplayScreenType::PerDisplay,
            assignments: Some(list.clone()),
            selected: "main".to_owned(),
            screen_device: String::new(),
        };
        fleet.connected = connected.to_vec();
        for monitor in &playing {
            let theme = plays.iter().find(|(id, _)| *id == monitor.id).map(|(_, theme)| *theme);
            fleet
                .targets
                .insert(monitor.id.clone(), theme.unwrap_or("main").to_owned());
            let slot = fleet.slots.slot_of(&monitor.id).expect("a slot");
            lock(&renderers).groups.insert(slot, theme.unwrap_or("main").to_owned());
        }
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);
        host.update(|settings| {
            settings.engine.display_screen_type = DisplayScreenType::PerDisplay;
            settings.engine.display_assignments = Some(list);
            settings.library.selected = "main".to_owned();
        })
        .expect("the settings are saved");
        (fleet, renderers, logs, host, dir)
    }

    const D1: &str = "\\\\.\\DISPLAY1";
    const D9: &str = "\\\\.\\DISPLAY9";

    fn both_monitors() -> Vec<MonitorInfo> {
        vec![
            monitor_at(D1, true, [0, 0, 1920, 1080]),
            monitor_at(D9, false, [1920, 0, 3840, 1080]),
        ]
    }

    /// Waits until the renderer of `slot` was sent its Close: the log is read as it is written, because `sent_to` would
    /// take that Close for its own sentinel.
    fn was_told_to_close(logs: &SentLogs, slot: u8) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if logs[&slot]
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&ToRenderer::Close)
            {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn stored_ids(host: &SettingsHost) -> Vec<String> {
        host.settings()
            .engine
            .display_assignments
            .iter()
            .flatten()
            .map(|entry| entry.monitor_id.clone())
            .collect()
    }

    #[test]
    fn removing_one_monitors_wallpaper_closes_its_renderer_stores_the_rest_and_the_other_monitor_plays_on() {
        let (mut fleet, renderers, logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "remove-one");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot_d1 = fleet.slots.slot_of(D1).expect("a slot");
        let slot_d9 = fleet.slots.slot_of(D9).expect("a slot");

        let status = handle_remove(Some(D9), &mut host, &mut fleet, &ctx);

        assert!(status.is_none(), "DISPLAY1 still plays");
        assert_eq!(stored_ids(&host), [D1], "only the entry of DISPLAY9 left the file");
        assert_eq!(fleet.slots.slot_of(D9), None, "its renderer is told to close");
        assert!(was_told_to_close(&logs, slot_d9));
        assert!(!sent_to(&renderers, &logs, slot_d1).contains(&ToRenderer::Close));
        assert_eq!(fleet.slots.slot_of(D1), Some(slot_d1));
        assert_eq!(fleet.monitors.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [D1]);
        let views = fleet.displays(&[]);
        assert_eq!(views.len(), 2, "the monitor is still listed, with no theme");
        assert_eq!(views[1].device_name, D9);
        assert!(views[1].connected && views[1].theme.is_none());
        assert_eq!(views[0].theme.as_deref(), Some("main"));

        // An id that has no entry changes nothing; the last monitor's wallpaper leaves the tray with no wallpaper.
        assert!(handle_remove(Some(D9), &mut host, &mut fleet, &ctx).is_none());
        assert_eq!(stored_ids(&host), [D1]);
        let status = handle_remove(Some(D1), &mut host, &mut fleet, &ctx);
        assert!(matches!(status, Some(Status::NoWallpaper { .. })), "{status:?}");
        assert!(stored_ids(&host).is_empty());
        assert_eq!(
            host.settings().engine.display_assignments,
            Some(Vec::new()),
            "the list stays, empty: nothing plays on restart"
        );
        assert!(fleet.monitors.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn removing_the_entry_of_a_monitor_that_is_not_connected_restarts_nothing() {
        let connected = [monitor_at(D1, true, [0, 0, 1920, 1080])];
        let (mut fleet, renderers, logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &connected, "remove-away");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot_d1 = fleet.slots.slot_of(D1).expect("a slot");
        let views = fleet.displays(&[]);
        assert_eq!(views.len(), 2);
        assert!(!views[1].connected && views[1].theme.as_deref() == Some("other"));

        let status = handle_remove(Some(D9), &mut host, &mut fleet, &ctx);

        assert!(status.is_none());
        assert_eq!(stored_ids(&host), [D1]);
        assert_eq!(fleet.slots.slot_of(D1), Some(slot_d1), "DISPLAY1 keeps its renderer");
        assert_eq!(sent_to(&renderers, &logs, slot_d1), [], "nothing was sent to it");
        assert_eq!(fleet.displays(&[]).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remove_all_stops_the_single_wallpaper_of_span_and_duplicate_and_is_ignored_in_per_display() {
        let (mut fleet, renderers, logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "main")], &both_monitors(), "remove-all");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];

        assert!(
            handle_remove(None, &mut host, &mut fleet, &ctx).is_none(),
            "Per display ignores it"
        );
        assert_eq!(fleet.monitors.len(), 2);
        assert_eq!(host.settings().library.selected, "main");

        fleet.placement.mode = DisplayScreenType::SameDuplicate;
        let status = handle_remove(None, &mut host, &mut fleet, &ctx);

        assert!(matches!(status, Some(Status::NoWallpaper { .. })), "{status:?}");
        for slot in slots {
            assert!(was_told_to_close(&logs, slot), "slot {slot}");
        }
        assert!(fleet.monitors.is_empty());
        assert_eq!(
            host.settings().library.selected,
            "",
            "no theme plays until the next Use"
        );
        assert_eq!(fleet.shown_theme(""), None);
        assert!(fleet.displays(&[]).iter().all(|view| view.theme.is_none()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A Platform that reports the given monitors and nothing else.
    struct MonitorsFake(Vec<MonitorInfo>);

    impl sucrose_platform::Platform for MonitorsFake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities::default()
        }

        fn monitors(&self) -> Vec<MonitorInfo> {
            self.0.clone()
        }
    }

    /// Writes a Video theme the gate accepts into the library below `root` (`<root>/Library/<folder>`).
    fn write_video_theme(root: &Path, folder: &str) {
        let dir = root.join("Library").join(folder);
        std::fs::create_dir_all(&dir).expect("the theme folder is made");
        let info = format!(
            r#"{{"AppVersion":"1.0.0.0","Title":"Title of {folder}","Type":3,"Source":"video.mp4","License":null}}"#
        );
        std::fs::write(dir.join("SucroseInfo.json"), info).expect("the info file is written");
        std::fs::write(dir.join("video.mp4"), b"no real video").expect("the source file is written");
    }

    /// A supervisor whose spawn fails instead of starting a process: what counts is that a start is tried.
    fn no_spawn_supervisor() -> Arc<Supervisor> {
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        supervisor.begin_shutdown();
        supervisor
    }

    /// The monitor and theme of each target, in order.
    fn target_pairs(targets: &[Target]) -> Vec<(&str, &str)> {
        targets
            .iter()
            .map(|target| (target.monitor.id.as_str(), target.theme.as_str()))
            .collect()
    }

    /// The theme each monitor of the fleet is placed with, by device name.
    fn placed_themes(fleet: &Fleet) -> Vec<(&str, &str)> {
        fleet
            .targets
            .iter()
            .map(|(id, theme)| (id.as_str(), theme.as_str()))
            .collect()
    }

    /// The theme folder the renderer on `monitor` reads from its assignment when it starts.
    fn assigned_dir(fleet: &Fleet, monitor: &str) -> String {
        let slot = fleet.slots.slot_of(monitor).expect("a slot");
        lock_assignments(&fleet.assignments)[&slot].theme_dir.clone()
    }

    /// Collects the info events logged on the thread that runs [`info_lines_during`], one `name=value` line each.
    #[derive(Default)]
    struct InfoCollector(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl tracing::Subscriber for InfoCollector {
        fn enabled(&self, metadata: &tracing::Metadata<'_>) -> bool {
            *metadata.level() <= tracing::Level::INFO
        }

        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }

        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

        fn event(&self, event: &tracing::Event<'_>) {
            use std::fmt::Write as _;
            let mut line = String::new();
            event.record(&mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                let _ = write!(line, "{}={value:?} ", field.name());
            });
            self.0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(line.trim_end().to_owned());
        }

        fn enter(&self, _: &tracing::span::Id) {}

        fn exit(&self, _: &tracing::span::Id) {}
    }

    /// Runs `run` and returns its value with the info events it logged on this thread.
    fn info_lines_during<T>(run: impl FnOnce() -> T) -> (T, Vec<String>) {
        let collector = InfoCollector::default();
        let lines = std::sync::Arc::clone(&collector.0);
        let value = crate::test_log::with_subscriber(collector, run);
        let lines = lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        (value, lines)
    }

    /// A log writer that appends to a shared buffer.
    #[derive(Clone, Default)]
    struct LogBuffer(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for LogBuffer {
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

    /// Runs `run` and returns its value with every event it logged on this thread, one line per event that names its
    /// level, without colors or time stamps.
    fn log_during<T>(run: impl FnOnce() -> T) -> (T, String) {
        let buffer = LogBuffer::default();
        let writer = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .without_time()
            .with_max_level(tracing::Level::TRACE)
            .finish();
        let value = crate::test_log::with_subscriber(subscriber, run);
        let bytes = buffer
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        (value, String::from_utf8_lossy(&bytes).into_owned())
    }

    #[test]
    fn the_endpoint_timer_exists_only_where_the_endpoint_has_files() {
        let name = format!("Sucrose.Test.Keeper.{}", std::process::id());
        let listener = Listener::bind(&name, None).expect("the test endpoint");

        let keeper = listener.keeper();

        assert_eq!(keeper.is_some(), cfg!(unix), "a named pipe is no file");
        assert_eq!(
            endpoint_first_timer(keeper.as_ref()),
            cfg!(unix).then_some(TimerCommand::Arm {
                id: ENDPOINT_TIMER,
                ms: 5_000,
            })
        );
        // The id is nobody else's.
        for other in [
            TOPOLOGY_DEBOUNCE,
            TOPOLOGY_SETTLE,
            GOVERNOR_TIMER,
            MEMORY_TIMER,
            CLOSE_TIMER,
            MOVE_TIMER,
            DEVTOOLS_TIMER,
            PROPERTIES_TIMER,
            SOUND_TIMER,
            STARTUP_EXIT_TIMER,
            CYCLING_TIMER,
            SPACE_TIMER,
            LOGIN_TIMER,
        ] {
            assert_ne!(ENDPOINT_TIMER, other);
        }
    }

    #[test]
    fn a_rebound_endpoint_gets_an_accept_thread_of_its_own() {
        let name = format!("Sucrose.Test.Rebound.{}", std::process::id());
        let listener = Listener::bind(&name, None).expect("the test endpoint");
        let (accepted, on_accept) = crossbeam_channel::bounded(1);
        let mut warned = false;

        keep_endpoint(
            Ok(Checked::Rebound(listener)),
            |listener| {
                thread::Builder::new()
                    .spawn(move || accepted.send(listener.accept().map(drop)))
                    .map(drop)
            },
            &mut warned,
        );

        let _client = sucrose_ipc::connect(&name).expect("the client connects");
        on_accept
            .recv_timeout(Duration::from_secs(10))
            .expect("a thread accepts on the new listener")
            .expect("the connection is taken");

        // Every other answer starts no thread, and what cannot be repaired is warned about once.
        let ((), log) = log_during(|| {
            for checked in [
                Ok(Checked::Fresh),
                Ok(Checked::LockRenewed),
                Ok(Checked::AnotherService),
                Ok(Checked::AnotherService),
                Err(IpcError::Closed),
            ] {
                keep_endpoint(checked, |_| panic!("no new listener"), &mut warned);
            }
        });
        assert!(warned);
        assert_eq!(log.matches("WARN").count(), 1, "{log}");
        assert!(log.contains("another Sucrose holds the service endpoint now"), "{log}");
    }

    #[test]
    fn the_exit_waits_until_the_answer_to_the_setup_is_written() {
        assert!(answers_written(&[], Duration::ZERO), "nobody asked");
        let name = format!("Sucrose.Test.CloseAnswer.{}", std::process::id());
        let listener = Listener::bind(&name, None).expect("the test endpoint");
        let mut setup = sucrose_ipc::connect(&name).expect("the setup connects");
        let mut connection = listener.accept().expect("the connection is taken");

        let (reply, answer) = crossbeam_channel::bounded(1);
        let (writing, written) = crossbeam_channel::bounded(0);
        let launcher = thread::spawn(move || write_answer(&mut connection, &answer, writing));
        let due = [written];
        assert!(
            !answers_written(&due, Duration::from_millis(50)),
            "it is not written yet"
        );
        reply.send(LaunchReply::Closing).expect("the thread waits for it");
        assert!(answers_written(&due, Duration::from_secs(30)));
        // What was written stays readable after the service's end of the connection is gone.
        let sent = launcher.join().expect("the thread ends");
        assert_eq!(sent, Some(LaunchReply::Closing));
        assert_eq!(setup.recv::<LaunchReply>().expect("the answer"), LaunchReply::Closing);

        // One that cannot be written does not hold the exit for longer than the bound.
        let (writing, stuck) = crossbeam_channel::bounded(0);
        let due = [due[0].clone(), stuck];
        assert!(!answers_written(&due, Duration::from_millis(50)));
        drop(writing);
        assert!(answers_written(&due, Duration::ZERO));
    }

    #[test]
    fn a_login_probe_that_says_nothing_is_not_a_warning() {
        let name = format!("Sucrose.Test.LoginProbe.{}", std::process::id());
        let listener = Listener::bind(&name, None).expect("the test endpoint");
        let client = sucrose_ipc::connect(&name).expect("the client connects");
        let mut server = listener.accept().expect("the connection is taken");
        drop(client);

        let (message, log) = log_during(|| first_message(&mut server));

        assert!(message.is_none());
        assert!(
            log.contains("DEBUG") && log.contains("a connection closed without a message"),
            "{log}"
        );
        assert!(!log.contains("WARN"), "{log}");
    }

    #[test]
    fn missing_library_folder_gives_cycling_no_themes_and_no_warning() {
        let (fleet, _renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "cycling-library-missing");
        assert!(!dir.join("Library").exists());
        let ((input, scanned), log) = log_during(|| {
            let input = cycle_input(&host, &fleet, Some(&dir), &mut cycling::ThemeCache::default());
            (input, scan_cycle_themes(host.settings(), &dir))
        });
        let input = input.expect("a library root gives an input");
        assert!(input.themes.is_empty());
        assert!(scanned.expect("a missing folder is no error").is_empty());
        assert!(!log.contains("WARN") && !log.contains("ERROR"), "{log}");
        assert!(log.contains("cycling finds no library folder yet"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_library_folder_rule_keeps_the_cycling_warning_for_a_location_that_is_a_file() {
        let (fleet, _renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "cycling-library-file");
        std::fs::write(dir.join("Library"), b"").expect("a file where the library folder belongs");
        let location = host.settings().library_location(&dir);
        let ((input, scanned), log) = log_during(|| {
            let scanned = scan_cycle_themes(host.settings(), &dir);
            let input = cycle_input(&host, &fleet, Some(&dir), &mut cycling::ThemeCache::default());
            (input, scanned)
        });
        let error = scanned.expect_err("a file is no library");
        assert!(!library::folder_missing(&location, &error));
        assert!(input.expect("a library root gives an input").themes.is_empty());
        let warnings: Vec<&str> = log.lines().filter(|line| line.contains("WARN")).collect();
        assert_eq!(warnings.len(), 1, "{log}");
        assert!(warnings[0].contains("cycling cannot read the library"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lines of `lines` that carry `text`.
    fn lines_with<'a>(lines: &'a [String], text: &str) -> Vec<&'a String> {
        lines.iter().filter(|line| line.contains(text)).collect()
    }

    #[test]
    fn close_line_of_a_tray_close_names_the_tray_for_each_slot_and_never_a_gone_monitor() {
        let (mut fleet, renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "close-line-tray");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let (status, lines) = info_lines_during(|| close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx));

        assert!(status.is_some());
        let closes = lines_with(&lines, "the wallpaper was closed from the tray, closing its renderer");
        assert_eq!(closes.len(), 2, "one line per slot: {lines:?}");
        for (line, monitor) in closes.iter().zip([D1, D9]) {
            assert!(
                line.contains("slot=") && line.contains(&format!("monitor={monitor}")),
                "{line}"
            );
        }
        assert!(lines_with(&lines, "the monitor is gone").is_empty(), "{lines:?}");
        assert_eq!(
            lines_with(
                &lines,
                "the wallpaper was closed from the tray, the settings stay as they are"
            )
            .len(),
            1
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn close_line_of_remove_wallpaper_names_the_removal_and_never_a_gone_monitor() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "close-line-remove");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let (_, lines) = info_lines_during(|| handle_remove(Some(D9), &mut host, &mut fleet, &ctx));

        let closes = lines_with(&lines, "the wallpaper of the monitor was removed, closing its renderer");
        assert_eq!(closes.len(), 1, "{lines:?}");
        assert!(
            closes[0].contains("slot=") && closes[0].contains(&format!("monitor={D9}")),
            "{}",
            closes[0]
        );
        assert!(lines_with(&lines, "the monitor is gone").is_empty(), "{lines:?}");
        assert!(lines_with(&lines, "closed from the tray").is_empty(), "{lines:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn close_line_of_a_monitor_that_goes_keeps_its_text_byte_for_byte() {
        let (mut fleet, renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "close-line-gone");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let one = [monitor_at(D1, true, [0, 0, 1920, 1080])];

        let (_, lines) = info_lines_during(|| fleet.apply_snapshot(one.to_vec(), &ctx));

        let gone = lines_with(&lines, "the monitor is gone, closing its renderer");
        assert_eq!(gone.len(), 1, "{lines:?}");
        assert!(gone[0].contains(&format!("monitor={D9}")), "{}", gone[0]);
        assert!(lines_with(&lines, "closed from the tray").is_empty(), "{lines:?}");
        assert!(lines_with(&lines, "was removed, closing").is_empty(), "{lines:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_close_in_per_display_writes_no_setting_and_open_wallpaper_gives_each_monitor_its_own_theme_back() {
        let (mut fleet, renderers, logs, host, dir) = per_display_fleet(
            &[(D1, "main"), (D9, "other")],
            &both_monitors(),
            "tray-close-per-display",
        );
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];
        let stored = (
            host.settings().engine.display_assignments.clone(),
            host.settings().library.selected.clone(),
        );
        assert_eq!(
            open_candidates(&host, &fleet),
            ["main"],
            "before a Close it is the selected theme"
        );
        assert_eq!(
            close_wallpapers(&[], &mut fleet, &ctx),
            None,
            "with nothing running there is nothing to close"
        );
        assert!(!fleet.closed_by_user);

        let status = close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx);

        assert_eq!(
            status,
            Some(Status::NoWallpaper {
                reason: WALLPAPER_CLOSED.to_owned()
            })
        );
        for slot in slots {
            assert!(was_told_to_close(&logs, slot), "slot {slot}");
        }
        assert!(fleet.monitors.is_empty() && fleet.closed_by_user);
        assert!(
            !fleet.wallpaper_wanted(),
            "nothing is wanted while the user has it closed"
        );
        // No setting changed: not in memory, not in the fleet and not in the file a restart reads.
        assert_eq!(
            (
                host.settings().engine.display_assignments.clone(),
                host.settings().library.selected.clone()
            ),
            stored
        );
        assert_eq!(fleet.placement.assignments, stored.0);
        drop(host);
        let (host, _) = SettingsHost::open(&dir, None);
        assert_eq!(
            target_pairs(&Placement::from_settings(host.settings()).targets(&both_monitors(), true)),
            [(D1, "main"), (D9, "other")],
            "a restart plays both monitors again"
        );

        // A monitor change while the wallpaper is closed is taken note of and places nothing.
        assert_eq!(
            fleet.apply_snapshot(both_monitors()[..1].to_vec(), &ctx),
            Applied::default()
        );
        assert_eq!(open_candidates(&host, &fleet), ["main"], "only DISPLAY1 is connected");
        assert_eq!(fleet.apply_snapshot(both_monitors(), &ctx), Applied::default());
        assert!(fleet.monitors.is_empty() && fleet.targets.is_empty());
        assert!(
            lock_assignments(&fleet.assignments).is_empty(),
            "no renderer has an assignment to start with"
        );
        assert_eq!(
            open_candidates(&host, &fleet),
            ["main", "other"],
            "Open Wallpaper starts both themes"
        );

        let applied = fleet.open_by_user(both_monitors(), &ctx);

        assert_eq!(
            applied,
            Applied { started: 0, failed: 2 },
            "a start was tried for both monitors (this supervisor starts no process)"
        );
        assert!(!fleet.closed_by_user);
        assert_eq!(placed_themes(&fleet), [(D1, "main"), (D9, "other")]);
        assert_eq!(assigned_dir(&fleet, D1), "C:/themes/main");
        assert_eq!(assigned_dir(&fleet, D9), "C:/themes/other");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_close_in_duplicate_keeps_the_selection_so_open_wallpaper_and_a_restart_play_it_again() {
        let (mut fleet, renderers, logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "main")], &both_monitors(), "tray-close-duplicate");
        duplicate_of_main(&mut fleet);
        host.update(|settings| settings.engine.display_screen_type = DisplayScreenType::SameDuplicate)
            .expect("the settings are saved");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];

        let status = close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx);

        assert!(matches!(status, Some(Status::NoWallpaper { .. })), "{status:?}");
        for slot in slots {
            assert!(was_told_to_close(&logs, slot), "slot {slot}");
        }
        assert_eq!(
            host.settings().library.selected,
            "main",
            "the selection survives the Close"
        );
        assert_eq!(fleet.placement.selected, "main");
        assert_eq!(open_candidates(&host, &fleet), ["main"]);
        drop(host);
        let (restarted, _) = SettingsHost::open(&dir, None);
        assert_eq!(
            target_pairs(&Placement::from_settings(restarted.settings()).targets(&both_monitors(), true)),
            [(D1, "main"), (D9, "main")],
            "a restart plays it on both monitors again"
        );

        let applied = fleet.open_by_user(both_monitors(), &ctx);

        assert_eq!(applied, Applied { started: 0, failed: 2 });
        assert_eq!(placed_themes(&fleet), [(D1, "main"), (D9, "main")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_close_in_span_closes_the_one_renderer_and_open_wallpaper_starts_one_over_every_monitor_again() {
        let (mut fleet, renderers, logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "tray-close-span");
        host.update(|settings| settings.engine.display_screen_type = DisplayScreenType::SpanAcross)
            .expect("the settings are saved");
        let slot = span_of_main(&mut fleet);
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        let status = close_wallpapers(&[SPAN_TARGET.to_owned()], &mut fleet, &ctx);

        assert!(matches!(status, Some(Status::NoWallpaper { .. })), "{status:?}");
        assert!(was_told_to_close(&logs, slot));
        assert!(fleet.monitors.is_empty() && fleet.closed_by_user);
        assert_eq!(
            host.settings().library.selected,
            "main",
            "the selection survives the Close"
        );
        assert_eq!(open_candidates(&host, &fleet), ["main"]);
        drop(host);
        let (restarted, _) = SettingsHost::open(&dir, None);
        assert_eq!(
            target_pairs(&Placement::from_settings(restarted.settings()).targets(&both_monitors(), true)),
            [(SPAN_TARGET, "main")],
            "a restart plays the span again"
        );

        let applied = fleet.open_by_user(both_monitors(), &ctx);

        assert_eq!(
            applied,
            Applied { started: 0, failed: 1 },
            "one renderer over both monitors"
        );
        assert_eq!(placed_themes(&fleet), [(SPAN_TARGET, "main")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn open_wallpaper_after_a_tray_close_builds_the_jobs_again_and_waits_while_a_rule_holds_the_wallpaper() {
        let (mut fleet, renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "tray-open");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "other");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());
        close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx).expect("the wallpaper was closed");

        // A click that was on its way while a rule holds the wallpaper does nothing, as a Use is refused then.
        fleet.governor = Some(triggered(PerformanceType::Close, &[D1]));
        assert_eq!(open_wallpapers(&host, &mut fleet, Some(&dir), &platform, &ctx), None);
        assert!(fleet.closed_by_user && fleet.monitors.is_empty());
        fleet.governor = None;

        let status = open_wallpapers(&host, &mut fleet, Some(&dir), &platform, &ctx);

        // This supervisor starts no process, so the start that was tried for both monitors reads as a failure.
        assert!(matches!(status, Some(Status::Failed { .. })), "{status:?}");
        assert!(!fleet.closed_by_user);
        assert_eq!(placed_themes(&fleet), [(D1, "main"), (D9, "other")]);
        assert_eq!(
            fleet.jobs["main"].title, "Title of main",
            "the job was built again from the library"
        );
        assert_eq!(fleet.jobs["other"].title, "Title of other");
        assert!(assigned_dir(&fleet, D9).replace('\\', "/").ends_with("Library/other"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_first_use_in_a_service_that_started_without_a_theme_names_the_monitor_to_the_os_picture() {
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-first-use", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_video_theme(&dir, "main");
        let (mut host, _) = SettingsHost::open(&dir, None);
        host.update(|settings| settings.engine.display_screen_type = DisplayScreenType::PerDisplay)
            .expect("the settings are saved");
        // As the service starts with nothing selected: no job, so no snapshot is applied and no monitor is placed.
        let mut fleet = Fleet::new(None, 100, SharedAssignments::default(), installed_engines());
        fleet.configure(Placement::from_settings(host.settings()), BTreeMap::new());
        let renderers = SharedRenderers::default();
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let shown = MonitorInfo {
            device_path: Some("path-of-the-first".to_owned()),
            ..monitor_at(D1, true, [0, 0, 1920, 1080])
        };
        let platform = MonitorsFake(vec![shown.clone()]);

        handle_use("main", &mut host, &mut fleet, Some(&dir), &platform, &ctx);

        let wanted = os_picture_wanted(
            host.settings(),
            &fleet,
            dir.join("Library"),
            dir.join("Cache"),
            false,
            false,
        );
        assert_eq!(
            wanted.targets,
            [PlanTarget {
                device_path: Some("path-of-the-first".to_owned()),
                theme: "main".to_owned(),
            }],
            "without the monitor's path the OS picture is skipped"
        );
        assert_eq!(fleet.connected, [shown], "the Portal is told about the monitor too");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_use_after_a_tray_close_opens_the_whole_wallpaper_again() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "tray-close-use");
        for theme in ["main", "other", "third"] {
            write_video_theme(&dir, theme);
        }
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());
        close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx).expect("the wallpaper was closed");

        let done = handle_use("third", &mut host, &mut fleet, Some(&dir), &platform, &ctx);

        // This supervisor starts no process, so the start that was tried for both monitors reads as a failure.
        assert!(matches!(done.outcome, UseOutcome::Failed { .. }), "{:?}", done.outcome);
        assert!(!fleet.closed_by_user, "the Use opened the wallpaper again");
        assert_eq!(
            placed_themes(&fleet),
            [(D1, "third"), (D9, "other")],
            "the target monitor plays the used theme and the other monitor its own"
        );
        assert_eq!(host.settings().library.selected, "third");
        let stored: Vec<(String, String)> = host
            .settings()
            .engine
            .display_assignments
            .iter()
            .flatten()
            .map(|entry| (entry.monitor_id.clone(), entry.theme.clone()))
            .collect();
        assert_eq!(
            stored,
            [(D1.to_owned(), "third".to_owned()), (D9.to_owned(), "other".to_owned())],
            "only the entry of the target monitor changed"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn store_done(folder: &str) -> PortalEvent {
        PortalEvent::StoreInstall {
            card: StoreCardRef {
                category: "Workshop".to_owned(),
                key: "Some Theme-1".to_owned(),
            },
            stage: StoreInstallView::Done {
                folder: folder.to_owned(),
            },
        }
    }

    /// Writes an Application theme the gate accepts (the Source is an .exe file inside the folder).
    fn write_application_theme(root: &Path, folder: &str) {
        let dir = root.join("Library").join(folder);
        std::fs::create_dir_all(&dir).expect("the theme folder is made");
        let info = format!(
            r#"{{"AppVersion":"1.0.0.0","Title":"Title of {folder}","Type":5,"Source":"app.exe","License":null}}"#
        );
        std::fs::write(dir.join("SucroseInfo.json"), info).expect("the info file is written");
        std::fs::write(dir.join("app.exe"), b"no real program").expect("the source file is written");
    }

    #[test]
    fn store_ops_a_finished_install_runs_use_only_with_store_start() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "store-start");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "installed");
        write_application_theme(&dir, "program");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());

        // Auto Start off: the answer is the install's own and no Use runs.
        host.update(|settings| settings.engine.store_start = false)
            .expect("the setting is saved");
        let (answer, status) = store_auto_start(
            store_done("installed"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );
        assert_eq!(answer, store_done("installed"));
        assert!(status.is_none());
        assert_eq!(host.settings().library.selected, "main", "no Use ran");

        // Auto Start on: the Use path ran for the new folder (this supervisor starts no process, so the Use ends Failed and
        // the answer stays Done), whatever the theme's type.
        host.update(|settings| settings.engine.store_start = true)
            .expect("the setting is saved");
        let (answer, status) = store_auto_start(
            store_done("installed"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );
        assert_eq!(answer, store_done("installed"));
        assert!(status.is_some(), "the Use path ran and set a status");
        assert_eq!(host.settings().library.selected, "installed");
        let (_, status) = store_auto_start(
            store_done("program"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );
        assert!(status.is_some(), "an Application theme goes through the Use path too");
        assert_eq!(host.settings().library.selected, "program");

        // Anything but a finished install is passed on untouched.
        let progress = PortalEvent::StoreInstall {
            card: StoreCardRef {
                category: "Workshop".to_owned(),
                key: "Some Theme-1".to_owned(),
            },
            stage: StoreInstallView::Downloading { percent: 5 },
        };
        let (answer, status) = store_auto_start(progress.clone(), &mut host, &mut fleet, Some(&dir), &platform, &ctx);
        assert_eq!(answer, progress);
        assert!(status.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn store_ops_auto_start_tells_started_only_when_the_use_was_applied() {
        let card = || StoreCardRef {
            category: "Workshop".to_owned(),
            key: "Some Theme-1".to_owned(),
        };
        let answer = |outcome: &UseOutcome| store_start_answer(card(), "folder".to_owned(), outcome);
        let started = |folder: &str| PortalEvent::StoreInstall {
            card: card(),
            stage: StoreInstallView::Started {
                folder: folder.to_owned(),
            },
        };
        assert_eq!(answer(&UseOutcome::Applied), started("folder"));
        for outcome in [
            UseOutcome::Refused(UseRefusal::RulePaused),
            UseOutcome::Refused(UseRefusal::RuleClosed),
            UseOutcome::Refused(UseRefusal::NewerVersion),
            UseOutcome::Failed {
                reason: "no renderer".to_owned(),
            },
        ] {
            assert_eq!(answer(&outcome), store_done("folder"), "{outcome:?}");
        }
    }

    #[test]
    fn store_ops_auto_start_is_refused_while_a_rule_pauses_the_wallpaper() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "store-start-rule");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "installed");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());
        fleet.governor = Some(triggered(PerformanceType::Pause, &[D1]));

        let (answer, status) = store_auto_start(
            store_done("installed"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );

        assert_eq!(answer, store_done("installed"), "installed, not started");
        assert!(status.is_none(), "a refused Use changes nothing");
        assert_eq!(host.settings().library.selected, "main");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn create_done(folder: &str) -> PortalEvent {
        PortalEvent::CreateProgress(CreateStageView::Done {
            folder: folder.to_owned(),
        })
    }

    #[test]
    fn create_with_library_start_runs_use_and_reports_started() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "create-start");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "created");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());
        host.update(|settings| settings.engine.library_start = true)
            .expect("the setting is saved");

        // Auto Start on: the Use path ran for the new folder (this supervisor starts no process, so the Use ends Failed and
        // the answer stays Done).
        let (answer, status) = create_auto_start(
            create_done("created"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );
        assert_eq!(answer, create_done("created"));
        assert!(status.is_some(), "the Use path ran and set a status");
        assert_eq!(host.settings().library.selected, "created");

        // The Portal is told Started only when the Use was applied; every other end leaves the theme created only.
        let started = PortalEvent::CreateProgress(CreateStageView::Started {
            folder: "folder".to_owned(),
        });
        assert_eq!(create_start_answer("folder".to_owned(), &UseOutcome::Applied), started);
        for outcome in [
            UseOutcome::Refused(UseRefusal::RulePaused),
            UseOutcome::Refused(UseRefusal::RuleClosed),
            UseOutcome::Refused(UseRefusal::NewerVersion),
            UseOutcome::Failed {
                reason: "no renderer".to_owned(),
            },
        ] {
            assert_eq!(
                create_start_answer("folder".to_owned(), &outcome),
                create_done("folder"),
                "{outcome:?}"
            );
        }

        // Anything but a finished create is passed on untouched, and no Use runs for it.
        host.update(|settings| settings.engine.library_start = true)
            .expect("the setting is saved");
        let before = host.settings().library.selected.clone();
        for event in [
            PortalEvent::CreateProgress(CreateStageView::Preview),
            PortalEvent::CreateProgress(CreateStageView::Failed(CreateFailure::Library)),
        ] {
            let (answer, status) = create_auto_start(event.clone(), &mut host, &mut fleet, Some(&dir), &platform, &ctx);
            assert_eq!(answer, event);
            assert!(status.is_none());
        }
        assert_eq!(host.settings().library.selected, before);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn create_without_library_start_reports_done() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "create-no-start");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "created");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let platform = MonitorsFake(both_monitors());
        host.update(|settings| settings.engine.library_start = false)
            .expect("the setting is saved");

        let (answer, status) = create_auto_start(
            create_done("created"),
            &mut host,
            &mut fleet,
            Some(&dir),
            &platform,
            &ctx,
        );

        assert_eq!(answer, create_done("created"), "created, nothing plays");
        assert!(status.is_none(), "no Use ran");
        assert_eq!(host.settings().library.selected, "main");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The device names `running_wallpapers` lists for the renderer slots `running`.
    fn running_ids(fleet: &Fleet, running: &[u8]) -> Vec<String> {
        running_wallpapers(fleet, running)
            .into_iter()
            .map(|wallpaper| wallpaper.monitor_id)
            .collect()
    }

    /// What the tray's Close item reads while the renderers of the slots `running` run.
    fn close_label(fleet: &Fleet, running: &[u8]) -> String {
        let menu = tray_menu::build(&TrayState {
            running: running_wallpapers(fleet, running),
            rule: RuleState::None,
            portal_running: false,
            startable_selected: false,
            app_exit: true,
            can_change: false,
            update: tray_menu::TrayUpdate::Idle,
        });
        menu.iter()
            .find_map(|entry| match entry {
                TrayEntry::Item {
                    action: TrayAction::CloseWallpapers,
                    text,
                    ..
                } => Some(text.clone()),
                _ => None,
            })
            .expect("the menu has a Close item")
    }

    #[test]
    fn two_monitors_that_play_the_same_theme_count_as_two_in_per_display_and_in_duplicate() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "main")], &both_monitors(), "tray-running-two");
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];

        assert_eq!(
            running_ids(&fleet, &slots),
            [D1, D9],
            "Per display: one entry per monitor, not per theme"
        );
        assert_eq!(close_label(&fleet, &slots), "Close All Wallpapers");
        duplicate_of_main(&mut fleet);
        assert_eq!(
            running_ids(&fleet, &slots),
            [D1, D9],
            "Duplicate: one renderer and one entry per monitor"
        );
        assert_eq!(close_label(&fleet, &slots), "Close All Wallpapers");

        // Only a renderer that runs and that the service has not closed counts.
        assert_eq!(
            running_ids(&fleet, &slots[..1]),
            [D1],
            "the renderer of DISPLAY9 does not run"
        );
        assert_eq!(close_label(&fleet, &slots[..1]), "Close Wallpaper");
        fleet.rule_closed.close(slots[1], false);
        assert_eq!(
            running_ids(&fleet, &slots),
            [D1],
            "a renderer the service closed (a rule, a library move) is left out"
        );
        assert!(running_ids(&fleet, &[]).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_running_wallpaper_carries_what_customize_needs_from_the_job_of_its_theme() {
        let (mut fleet, _renderers, _logs, _host, dir) = per_display_fleet(
            &[(D1, "main"), (D9, "other")],
            &both_monitors(),
            "tray-running-customize",
        );
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];
        let main = fleet.jobs.get_mut("main").expect("the job of main");
        main.title = "Main title".to_owned();
        main.properties_kind = Some(properties::PropertiesKind::MpvPlayer);
        fleet.jobs.get_mut("other").expect("the job of other").title = "Other title".to_owned();

        let running = running_wallpapers(&fleet, &slots);

        assert_eq!(running.len(), 2);
        let first = &running[0];
        assert_eq!(
            (
                first.monitor_id.as_str(),
                first.slot,
                first.number,
                first.theme.as_str()
            ),
            (D1, u32::from(slots[0]), 1, "main")
        );
        assert_eq!(first.title, "Main title");
        assert!(first.customizable, "the job has a property set on its engine");
        let second = &running[1];
        assert_eq!(
            (
                second.monitor_id.as_str(),
                second.slot,
                second.number,
                second.theme.as_str()
            ),
            (D9, u32::from(slots[1]), 9, "other"),
            "the number is the one the monitor shows, DISPLAY9 is 9"
        );
        assert_eq!(second.title, "Other title");
        assert!(!second.customizable, "no property set for that theme");
        // Two themes, one customizable: the submenu lists both monitors and disables the second.
        let menu = tray_menu::build(&TrayState {
            running,
            rule: RuleState::None,
            portal_running: false,
            startable_selected: false,
            app_exit: true,
            can_change: false,
            update: tray_menu::TrayUpdate::Idle,
        });
        assert_eq!(
            tray_menu::actions(&menu)
                .into_iter()
                .filter(|action| matches!(action, TrayAction::Customize(_)))
                .count(),
            2
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_wallpaper_that_restarts_still_counts_as_running_so_the_menu_keeps_its_items() {
        let (mut fleet, renderers, logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "tray-running-restart");
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];
        let state = |fleet: &Fleet, running: &[u8]| TrayState {
            running: running_wallpapers(fleet, running),
            rule: RuleState::None,
            portal_running: false,
            startable_selected: true,
            app_exit: true,
            can_change: false,
            update: tray_menu::TrayUpdate::Idle,
        };
        let before = tray_menu::build(&state(&fleet, &slots));

        assert!(
            fleet.restart_slot(slots[1], &renderers),
            "the renderer was told to close"
        );

        // The old renderer still ends and the new one is not started yet.
        assert!(was_told_to_close(&logs, slots[1]));
        assert!(fleet.rule_closed.is_closed(slots[1]));
        assert_eq!(running_ids(&fleet, &slots), [D1, D9]);
        assert_eq!(
            tray_menu::changes(&before, &tray_menu::build(&state(&fleet, &slots))),
            MenuChange::Same,
            "a restart changes nothing in the menu"
        );
        assert_eq!(
            running_ids(&fleet, &slots[..1]),
            [D1],
            "once its process is gone and no new one could start, it does not run"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_span_over_two_monitors_is_one_wallpaper_and_keeps_the_singular_labels() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "tray-running-span");
        let slot = span_of_main(&mut fleet);

        assert_eq!(
            running_ids(&fleet, &[slot]),
            [SPAN_TARGET],
            "one renderer covers both monitors"
        );
        assert_eq!(close_label(&fleet, &[slot]), "Close Wallpaper");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_customize_in_span_names_a_connected_monitor_on_which_the_portal_shows_the_span_theme() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "tray-customize-span");
        let slot = span_of_main(&mut fleet);
        fleet.jobs.get_mut("main").expect("the job of main").properties_kind =
            Some(properties::PropertiesKind::MpvPlayer);
        let state = TrayState {
            running: running_wallpapers(&fleet, &[slot]),
            rule: RuleState::None,
            portal_running: false,
            startable_selected: false,
            app_exit: true,
            can_change: false,
            update: tray_menu::TrayUpdate::Idle,
        };

        // The item stands for the one renderer of the span, whose surface is no monitor.
        assert_eq!(
            tray_menu::route(TrayAction::Customize(u32::from(slot)), &state),
            TrayCommand::Customize(Some(SPAN_TARGET.to_owned()))
        );

        let named = editor_monitor(&fleet, SPAN_TARGET.to_owned());

        assert_eq!(named, D1, "the primary monitor stands for the span");
        let shown = fleet.displays(&[slot]);
        assert!(
            shown
                .iter()
                .any(|display| display.device_name == named && display.theme.as_deref() == Some("main")),
            "the Portal is told that the named monitor shows the span theme: {shown:?}"
        );
        assert!(
            shown
                .iter()
                .all(|display| display.device_name != SPAN_TARGET && display.monitor_id != SPAN_TARGET),
            "the span surface is no display of the Portal: {shown:?}"
        );
        // A monitor's own device name stays as it is (Per display, Duplicate).
        assert_eq!(editor_monitor(&fleet, D9.to_owned()), D9);
        // With no monitor connected nothing can stand for the span: the id is kept and nothing panics.
        fleet.connected.clear();
        assert_eq!(editor_monitor(&fleet, SPAN_TARGET.to_owned()), SPAN_TARGET);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_cycling_input_comes_from_the_library_and_the_monitors_and_is_kept_until_the_library_changes() {
        let (fleet, _renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "cycle-input");
        // Cycling lists the themes that pass the whole compatibility check, thumbnail and preview included.
        let cyclable = |folder: &str| {
            write_video_theme(&dir, folder);
            let theme = dir.join("Library").join(folder);
            let info = r#"{"AppVersion":"1.0.0.0","Version":"1.0.0.0","Title":"Same","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"video.mp4"}"#;
            std::fs::write(theme.join("SucroseInfo.json"), info).expect("the info file is written");
            for file in ["th.jpg", "pv.gif"] {
                std::fs::write(theme.join(file), b"x").expect("a theme file is written");
            }
        };
        cyclable("main");
        cyclable("other");
        let mut cache = cycling::ThemeCache::default();

        // Without a library folder there is nothing to cycle.
        assert!(cycle_input(&host, &fleet, None, &mut cache).is_none());

        let input = cycle_input(&host, &fleet, Some(&dir), &mut cache).expect("a library folder");
        let sorted = |input: &cycling::CycleInput| {
            let mut themes = input.themes.clone();
            themes.sort();
            themes
        };
        assert_eq!(sorted(&input), ["main", "other"]);
        assert_eq!(
            input.monitors,
            [(D1.to_owned(), "main".to_owned()), (D9.to_owned(), "other".to_owned())]
        );
        assert!(tray_menu::can_change(true, &input));
        assert!(!tray_menu::can_change(false, &input), "cycling off: no item");

        // A theme the library gets later is seen without anything telling the cache, also when it comes within one clock
        // step of the last change and the library folder keeps its modified time.
        let library = dir.join("Library");
        let before = cycling::tests::modified(&library);
        cyclable("third");
        cycling::tests::set_modified(&library, before);
        let input = cycle_input(&host, &fleet, Some(&dir), &mut cache).expect("a library folder");
        assert_eq!(sorted(&input), ["main", "other", "third"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_cycling_input_sees_a_theme_filled_after_its_folder_appeared_and_a_description_edited_in_place() {
        let (fleet, _renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "cycle-input-later");
        let library = dir.join("Library");
        let info = |version: &str| {
            format!(
                r#"{{"AppVersion":"{version}","Version":"1.0.0.0","Title":"Same","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"video.mp4"}}"#
            )
        };
        // The theme's files, then its description (the order an archive or a copy may take).
        let fill = |folder: &str| {
            let theme = library.join(folder);
            for file in ["video.mp4", "th.jpg", "pv.gif"] {
                std::fs::write(theme.join(file), b"x").expect("a theme file is written");
            }
            std::fs::write(theme.join("SucroseInfo.json"), info("1.0.0.0")).expect("the info file is written");
        };
        for folder in ["main", "other"] {
            std::fs::create_dir_all(library.join(folder)).expect("the theme folder is made");
            fill(folder);
        }
        let mut cache = cycling::ThemeCache::default();
        let mut themes = || {
            let mut themes = cycle_input(&host, &fleet, Some(&dir), &mut cache)
                .expect("a library folder")
                .themes;
            themes.sort();
            themes
        };
        assert_eq!(themes(), ["main", "other"]);

        // An import or a copy that makes the folder first and fills it afterwards: nothing written inside the folder moves
        // the library folder's time.
        std::fs::create_dir(library.join("later")).expect("an empty folder is made");
        assert_eq!(themes(), ["main", "other"], "an empty folder is no theme");
        fill("later");
        assert_eq!(themes(), ["later", "main", "other"], "the filled folder is a theme");

        // SucroseInfo.json edited in place: only its own time moves, by one clock step here.
        let other = library.join("other").join("SucroseInfo.json");
        let time = cycling::tests::modified(&other);
        std::fs::write(&other, info("99.0.0.0")).expect("the info file is edited");
        cycling::tests::set_modified(&other, time + Duration::from_secs(1));
        assert_eq!(
            themes(),
            ["later", "main"],
            "a theme that needs a newer app is no candidate"
        );
        std::fs::write(&other, info("1.0.0.0")).expect("the edit is undone");
        cycling::tests::set_modified(&other, time + Duration::from_secs(2));
        assert_eq!(themes(), ["later", "main", "other"], "compatible again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_tray_state_offers_open_wallpaper_after_a_tray_close_while_a_theme_of_the_stored_placement_can_start() {
        let (mut fleet, renderers, _logs, host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "tray-state");
        // Only the theme of DISPLAY9 is in the library: the selected theme ("main") cannot start.
        write_video_theme(&dir, "other");
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let mut memo = TrayMemo::default();

        // This supervisor has no renderer process, so nothing counts as running.
        let idle = tray_state(&host, &fleet, &supervisor, false, &mut memo, Some(&dir));
        assert!(idle.running.is_empty());
        assert!(
            !idle.startable_selected,
            "with nothing closed from the tray it is the selected theme that has to start"
        );

        close_wallpapers(&[D1.to_owned(), D9.to_owned()], &mut fleet, &ctx).expect("the wallpaper was closed");
        let closed = tray_state(&host, &fleet, &supervisor, true, &mut memo, Some(&dir));

        assert!(closed.running.is_empty() && closed.portal_running);
        assert!(
            closed.startable_selected,
            "a theme the stored placement names can start"
        );
        assert_eq!(
            tray_menu::actions(&tray_menu::build(&closed)),
            [
                TrayAction::Open,
                TrayAction::OpenWallpaper,
                TrayAction::Settings,
                TrayAction::CreateLogFile,
                TrayAction::ReportIssue,
                TrayAction::CheckForUpdates,
                TrayAction::Exit
            ]
        );
        assert!(
            !tray_state(&host, &fleet, &supervisor, false, &mut TrayMemo::default(), None).startable_selected,
            "without a library folder nothing can start"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_reload_restarts_the_renderer_of_every_monitor_whatever_its_theme() {
        let (mut fleet, renderers, logs, host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "tray-reload");
        write_video_theme(&dir, "main");
        write_video_theme(&dir, "other");
        let slots = [
            fleet.slots.slot_of(D1).expect("a slot"),
            fleet.slots.slot_of(D9).expect("a slot"),
        ];

        let closed = reload_wallpapers(&host, &mut fleet, Some(&dir), &renderers);

        assert_eq!(closed, Ok(2), "the renderers of both themes restart");
        for slot in slots {
            assert!(was_told_to_close(&logs, slot), "slot {slot}");
            assert!(
                fleet.rule_closed.back.contains(&slot),
                "slot {slot} is wanted back once it has ended"
            );
        }
        assert_eq!(
            fleet.jobs["other"].title, "Title of other",
            "the job is built again from the settings and the library as they are now"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_startable_check_reads_the_theme_once_until_it_is_invalidated_or_another_theme_is_asked_about() {
        let (fleet, _renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "tray-startable");
        let asked = std::cell::RefCell::new(Vec::new());
        let gate = |location: &Path, folder: &str| {
            asked.borrow_mut().push((location.to_path_buf(), folder.to_owned()));
            folder == "main"
        };
        let mut memo = TrayMemo::default();

        // The menu state is built after every loop event (once a second while a rule holds the wallpaper or the Portal
        // is open): however many come and however long it takes, the theme's files are read once. No clock asks again.
        for _ in 0..100 {
            assert!(memo.startable_by(&host, &fleet, Some(&dir), gate));
        }
        assert_eq!(
            *asked.borrow(),
            [(dir.join("Library"), "main".to_owned())],
            "one look at the theme for a hundred events"
        );

        memo.invalidate();
        assert!(memo.startable_by(&host, &fleet, Some(&dir), gate));
        assert!(memo.startable_by(&host, &fleet, Some(&dir), gate));
        assert_eq!(
            asked.borrow().len(),
            2,
            "an event that can change the answer asks once more"
        );

        host.update(|settings| "gone".clone_into(&mut settings.library.selected))
            .expect("the settings are saved");
        assert!(!memo.startable_by(&host, &fleet, Some(&dir), gate));
        assert!(!memo.startable_by(&host, &fleet, Some(&dir), gate));
        assert_eq!(asked.borrow().len(), 3, "another selection is another question");

        // Nothing selected, or no library folder: the gate is not asked at all.
        host.update(|settings| settings.library.selected.clear())
            .expect("the settings are saved");
        assert!(!memo.startable_by(&host, &fleet, Some(&dir), gate));
        assert!(!memo.startable_by(&host, &fleet, None, gate));
        assert_eq!(asked.borrow().len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_selected_theme_is_the_one_on_the_target_monitor_in_per_display_and_the_single_one_otherwise() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "shown");

        assert_eq!(
            fleet.shown_theme("stored").as_deref(),
            Some("main"),
            "the first monitor by default"
        );
        fleet.placement.screen_device = D9.to_owned();
        assert_eq!(fleet.shown_theme("stored").as_deref(), Some("other"));
        fleet.placement.screen_device = "\\\\.\\DISPLAY7".to_owned();
        assert_eq!(
            fleet.shown_theme("stored").as_deref(),
            Some("main"),
            "an unknown device is the first monitor"
        );
        fleet.placement.assignments = Some(Vec::new());
        assert_eq!(fleet.shown_theme("stored"), None, "the target monitor has no wallpaper");
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        assert_eq!(fleet.shown_theme("stored").as_deref(), Some("stored"));
        assert_eq!(fleet.shown_theme(""), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_monitor_that_goes_keeps_its_entry_and_one_that_returns_gets_its_theme_back() {
        let one = [monitor_at(D1, true, [0, 0, 1920, 1080])];
        let (mut fleet, renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &one, "return");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        // DISPLAY9 is not there: DISPLAY1 plays on and the entry of DISPLAY9 is listed as not connected.
        assert_eq!(fleet.apply_snapshot(one.to_vec(), &ctx), Applied::default());
        let away = fleet.displays(&[]);
        assert_eq!(away.len(), 2);
        assert!(away[0].connected && !away[1].connected);
        assert_eq!(away[1].theme.as_deref(), Some("other"));
        assert_eq!(
            fleet.placement.assignments.as_ref().map(Vec::len),
            Some(2),
            "the entry stays"
        );

        // The OS reports no monitor for a moment: nothing starts or stops and the list stays as it was.
        assert_eq!(fleet.apply_snapshot(Vec::new(), &ctx), Applied::default());
        assert_eq!(fleet.displays(&[]), away);

        // The monitor returns: it is placed with its stored theme and a renderer is spawned for it.
        let back = both_monitors();
        let targets = fleet.placed(&back);
        assert_eq!(
            targets
                .iter()
                .map(|t| (t.monitor.id.as_str(), t.theme.as_str()))
                .collect::<Vec<_>>(),
            [(D1, "main"), (D9, "other")]
        );
        assert_eq!(
            placement::placement_actions(&fleet.running_targets(), &targets, false),
            [PlacementAction::Spawn(targets[1].clone())]
        );
        assert!(
            fleet.jobs.contains_key("other"),
            "its theme has a job, so the spawn can read it"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn duplicate_of_main(fleet: &mut Fleet) {
        fleet.placement.mode = DisplayScreenType::SameDuplicate;
        "main".clone_into(&mut fleet.placement.selected);
    }

    /// Turns a fixture whose one renderer is on DISPLAY1 into a Span of "main" over the connected monitors: that
    /// renderer's connection stands in for the one renderer of the span. Returns its slot.
    fn span_of_main(fleet: &mut Fleet) -> u8 {
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        let span = placement::span_target(&fleet.connected, ScreenArea::DisplayBound, "main").expect("a target");
        let slot = fleet.slots.slot_of(D1).expect("a slot");
        fleet.monitors = vec![span.monitor];
        fleet.targets = BTreeMap::from([(SPAN_TARGET.to_owned(), "main".to_owned())]);
        fleet.slots = SlotMap::default();
        assert_eq!(fleet.slots.assign(SPAN_TARGET), Some(slot));
        slot
    }

    #[test]
    fn duplicate_loads_the_selected_theme_into_the_renderer_that_played_another_and_leaves_the_other_alone() {
        let (mut fleet, renderers, logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "dup-load");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let one = fleet.slots.slot_of(D1).expect("a slot");
        let nine = fleet.slots.slot_of(D9).expect("a slot");
        duplicate_of_main(&mut fleet);

        let applied = fleet.apply_snapshot(both_monitors(), &ctx);

        assert_eq!(
            applied,
            Applied::default(),
            "no renderer starts or fails: the mpv renderers load in place"
        );
        assert_eq!(fleet.targets.get(D9).map(String::as_str), Some("main"));
        assert_eq!(lock(&renderers).groups.get(&nine).map(String::as_str), Some("main"));
        let epoch = fleet.time_bases.get("main").copied().expect("the group has an epoch");
        let first = sent_to(&renderers, &logs, one);
        assert!(
            !first
                .iter()
                .any(|message| matches!(message, ToRenderer::LoadSource { .. })),
            "the monitor that already played the theme loads nothing: {first:?}"
        );
        assert!(
            first.contains(&ToRenderer::TimeBase { epoch_unix_ms: epoch }),
            "its group grew to two monitors: {first:?}"
        );
        let second = sent_to(&renderers, &logs, nine);
        assert!(
            second.iter().any(|message| matches!(
                message,
                ToRenderer::LoadSource { source, .. } if source.contains("main")
            )),
            "the other monitor loads the selected theme: {second:?}"
        );
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(
            assignments[&nine].time_base,
            Some(epoch),
            "a restart of it joins the same time base"
        );
        assert!(
            assignments[&nine].source.contains("main"),
            "{}",
            assignments[&nine].source
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn duplicate_restarts_a_renderer_whose_engine_cannot_load_the_theme_in_place() {
        let (mut fleet, renderers, logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "dup-restart");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let nine = fleet.slots.slot_of(D9).expect("a slot");
        fleet.jobs.get_mut("main").expect("a job").engine = EngineType::XavierLive;
        duplicate_of_main(&mut fleet);

        fleet.apply_snapshot(both_monitors(), &ctx);

        assert!(
            was_told_to_close(&logs, nine),
            "the renderer is closed and comes back with its new assignment"
        );
        assert!(fleet.rule_closed.is_closed(nine));
        assert!(
            fleet.rule_closed.back.contains(&nine),
            "and is wanted back once it has ended"
        );
        assert_eq!(
            lock_assignments(&fleet.assignments)[&nine].engine,
            EngineType::XavierLive,
            "the new renderer starts on the engine of the theme it plays now"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_portal_sees_every_monitor_playing_a_span_and_the_engine_of_its_one_renderer() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "span-view");
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        let span = placement::span_target(&fleet.connected, ScreenArea::DisplayBound, "main").expect("a target");
        fleet.monitors = vec![span.monitor.clone()];
        fleet.targets = BTreeMap::from([(SPAN_TARGET.to_owned(), "main".to_owned())]);
        fleet.slots = SlotMap::default();
        let slot = fleet.slots.assign(SPAN_TARGET).expect("a slot");

        let views = fleet.displays(&[slot]);

        assert_eq!(views.len(), 2);
        for view in &views {
            assert_eq!(view.theme.as_deref(), Some("main"), "{view:?}");
            assert!(view.running, "{view:?}");
            assert_eq!(view.engine, Some(EngineType::MpvPlayerLive));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_display_mode_change_while_the_rule_holds_the_wallpaper_waits_for_the_rule() {
        let (mut fleet, renderers, logs, _host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), "dup-rule");
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.governor = Some(triggered(PerformanceType::Pause, &[D1, D9]));
        assert_eq!(fleet.rule_state(), RuleState::Paused);
        duplicate_of_main(&mut fleet);

        let applied = fleet.replan(&GpuFake::new(false, false), false, &ctx);

        assert_eq!(applied, Applied::default());
        assert!(fleet.replan_pending, "the change is kept for the rule to let go");
        assert_eq!(
            fleet.targets.get(D9).map(String::as_str),
            Some("other"),
            "nothing moved"
        );
        let nine = fleet.slots.slot_of(D9).expect("a slot");
        assert!(sent_to(&renderers, &logs, nine).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A Platform that reports the given monitors and counts how often it is asked for them.
    struct CountedMonitors {
        monitors: Vec<MonitorInfo>,
        asked: AtomicU64,
    }

    impl sucrose_platform::Platform for CountedMonitors {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities::default()
        }

        fn monitors(&self) -> Vec<MonitorInfo> {
            self.asked.fetch_add(1, Ordering::Relaxed);
            self.monitors.clone()
        }
    }

    #[test]
    fn a_kept_display_mode_change_is_tried_once_while_the_wallpaper_is_closed_from_the_tray_and_open_applies_it() {
        // The tray Close comes before the rule and the mode change, or after them: both end in the same state.
        for close_first in [true, false] {
            let name = if close_first {
                "closed-then-kept"
            } else {
                "kept-then-closed"
            };
            let (mut fleet, renderers, _logs, _host, dir) =
                per_display_fleet(&[(D1, "main"), (D9, "other")], &both_monitors(), name);
            let supervisor = no_spawn_supervisor();
            let ctx = Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            };
            let platform = CountedMonitors {
                monitors: both_monitors(),
                asked: AtomicU64::new(0),
            };
            if close_first {
                fleet.close_by_user(&ctx);
            }
            fleet.governor = Some(triggered(PerformanceType::Pause, &[D1, D9]));
            duplicate_of_main(&mut fleet);
            assert_eq!(fleet.replan(&platform, false, &ctx), Applied::default());
            assert!(fleet.replan_pending, "the change is kept for the rule to let go");
            if !close_first {
                fleet.close_by_user(&ctx);
            }
            assert!(fleet.closed_by_user && fleet.monitors.is_empty());

            // The fullscreen window is gone. The rule lets go on its third sample and stays armed, so its timer keeps
            // evaluating every second.
            for _ in 0..10 {
                fleet.governor_evaluate(&Signals::default(), true, &platform, &ctx);
            }

            assert_eq!(fleet.rule_state(), RuleState::None, "{name}");
            assert!(fleet.governor.is_some(), "the rule is still armed ({name})");
            assert_eq!(
                platform.asked.load(Ordering::Relaxed),
                1,
                "the monitors are read once when the rule lets go, not on every evaluation ({name})"
            );
            assert!(
                !fleet.replan_pending,
                "nothing is kept: opening the wallpaper places every monitor ({name})"
            );
            assert!(
                fleet.closed_by_user && fleet.monitors.is_empty(),
                "nothing was placed ({name})"
            );

            let applied = fleet.open_by_user(both_monitors(), &ctx);

            // This supervisor starts no process, so the start that was tried for both monitors reads as a failure.
            assert_eq!(applied, Applied { started: 0, failed: 2 }, "{name}");
            assert_eq!(
                placed_themes(&fleet),
                [(D1, "main"), (D9, "main")],
                "Open Wallpaper places by the display mode that was saved meanwhile ({name})"
            );
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_use_on_the_target_monitor_loads_only_its_renderer() {
        let (mut fleet, renderers, logs) = two_theme_fleet();
        let slot = |fleet: &Fleet, id: &str| fleet.slots.slot_of(id).expect("a slot");
        let used = use_job("C:/themes/new/video.mp4");
        let message = ToRenderer::LoadSource {
            source: used.source.clone(),
            settings: used.settings,
            properties: used.working_copy(),
            theme_dir: used.theme_dir.clone(),
        };

        let moved = fleet.retarget("D2", used, &renderers).expect("D2 has a renderer");
        assert!(fleet.load_slot(moved, &renderers));

        assert_eq!(moved, slot(&fleet, "D2"));
        assert_eq!(sent_to(&renderers, &logs, moved), [message]);
        for id in ["D1", "D3", "D4"] {
            assert_eq!(sent_to(&renderers, &logs, slot(&fleet, id)), [], "{id} is not touched");
        }
        let assignments = lock_assignments(&fleet.assignments);
        assert_eq!(assignments[&moved].source, "C:/themes/new/video.mp4");
        assert_eq!(assignments[&slot(&fleet, "D1")].source, "C:/wallpaper.mp4");
        assert_eq!(fleet.targets.get("D2").map(String::as_str), Some("new"));
        assert_eq!(fleet.targets.get("D1").map(String::as_str), Some("main"));
        assert_eq!(lock(&renderers).groups.get(&moved).map(String::as_str), Some("new"));
        assert!(fleet.jobs.contains_key("new") && fleet.jobs.contains_key("main"));
    }

    #[test]
    fn a_restart_on_the_target_monitor_closes_only_its_renderer() {
        let (mut fleet, renderers, logs) = two_theme_fleet();
        let slot = |fleet: &Fleet, id: &str| fleet.slots.slot_of(id).expect("a slot");

        let moved = fleet
            .retarget("D2", use_job("C:/themes/new/video.mp4"), &renderers)
            .expect("D2 has a renderer");
        assert!(fleet.restart_slot(moved, &renderers));

        assert!(
            fleet.rule_closed.awaiting_exit(moved),
            "its old renderer has to end first"
        );
        for id in ["D1", "D3", "D4"] {
            let other = slot(&fleet, id);
            assert!(!fleet.rule_closed.is_closed(other), "{id} keeps playing");
            assert_eq!(sent_to(&renderers, &logs, other), [], "{id} is not touched");
        }
        assert_eq!(
            lock_assignments(&fleet.assignments)[&moved].source,
            "C:/themes/new/video.mp4",
            "the renderer that comes back reads the new job"
        );
    }

    #[test]
    fn the_renderer_that_led_a_theme_and_moves_to_another_gives_the_clock_up() {
        let (mut fleet, renderers, logs) = two_theme_fleet();
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = |fleet: &Fleet, id: &str| fleet.slots.slot_of(id).expect("a slot");
        fleet.elect(&ctx);
        let d1 = slot(&fleet, "D1");
        let d2 = slot(&fleet, "D2");
        let d3 = slot(&fleet, "D3");
        assert_eq!(lock(&renderers).masters.get("main"), Some(&d1));

        // The master of "main" is used for the other theme: it follows there, and D2 takes the lead of "main".
        let other_job = fleet.jobs["other"].clone();
        fleet.retarget("D1", other_job, &renderers);
        fleet.elect(&ctx);

        let state = lock(&renderers);
        assert_eq!(state.masters.get("main"), Some(&d2));
        assert_eq!(
            state.masters.get("other"),
            Some(&d3),
            "the clock that already runs stays"
        );
        drop(state);
        let messages = sent_to(&renderers, &logs, d1);
        assert_eq!(
            messages.last(),
            Some(&ToRenderer::SetRole(Role::Follower)),
            "{messages:?}: the moved renderer follows the other theme's clock"
        );
    }

    #[test]
    fn each_theme_has_its_own_master_and_a_clock_reaches_only_its_own_theme() {
        let (fleet, renderers, logs) = two_theme_fleet();
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = |id: &str| fleet.slots.slot_of(id).expect("a slot");

        fleet.elect(&ctx);

        {
            let state = lock(&renderers);
            assert_eq!(
                state.masters.get("main"),
                Some(&slot("D1")),
                "the primary leads its theme"
            );
            assert_eq!(
                state.masters.get("other"),
                Some(&slot("D3")),
                "the other theme has its own master, the lowest device name"
            );
        }
        relay_clock(&renderers, slot("D1"), tick());
        relay_clock(&renderers, slot("D3"), tick());
        relay_clock(&renderers, slot("D2"), tick());
        assert_eq!(sent_to(&renderers, &logs, slot("D2")), [ToRenderer::Clock(tick())]);
        assert_eq!(sent_to(&renderers, &logs, slot("D4")), [ToRenderer::Clock(tick())]);
        let roles = |id: &str| sent_to(&renderers, &logs, slot(id));
        assert_eq!(
            roles("D1"),
            [ToRenderer::SetRole(Role::Master), ToRenderer::SetVolume(100)],
            "the master of a theme takes its sound and no clock of another theme"
        );
        assert_eq!(
            roles("D3"),
            [ToRenderer::SetRole(Role::Master), ToRenderer::SetVolume(100)],
            "two themes play two sounds (D-05)"
        );
    }

    #[test]
    fn two_monitors_with_one_theme_share_one_master_that_stays_on_the_renderer_that_played_first() {
        let (mut fleet, renderers, _logs) = two_theme_fleet();
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = |fleet: &Fleet, id: &str| fleet.slots.slot_of(id).expect("a slot");
        // Only D2 of the first theme plays at first; D3 of the other one plays too.
        let d1 = slot(&fleet, "D1");
        fleet.playing.remove(&d1);
        fleet.elect(&ctx);
        assert_eq!(lock(&renderers).masters.get("main"), Some(&slot(&fleet, "D2")));

        // The primary joins: the master stays where the clock already runs (D-030).
        fleet.playing.insert(d1);
        fleet.elect(&ctx);
        assert_eq!(lock(&renderers).masters.get("main"), Some(&slot(&fleet, "D2")));
        assert_eq!(
            lock(&renderers).masters.len(),
            2,
            "one master per theme, not one per monitor"
        );
    }

    #[test]
    fn the_master_of_a_duplicate_group_does_not_depend_on_the_order_the_os_lists_the_monitors_in() {
        let masters: Vec<String> = [
            [
                monitor_at("\\\\.\\DISPLAY1", true, [0, 0, 1920, 1080]),
                monitor_at("\\\\.\\DISPLAY9", false, [1920, 0, 3840, 1080]),
            ],
            [
                monitor_at("\\\\.\\DISPLAY9", false, [1920, 0, 3840, 1080]),
                monitor_at("\\\\.\\DISPLAY1", true, [0, 0, 1920, 1080]),
            ],
        ]
        .iter()
        .map(|monitors| {
            let (mut fleet, renderers, _logs) = recording_fleet(monitors);
            let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
            let ctx = Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            };
            for monitor in monitors {
                fleet.targets.insert(monitor.id.clone(), "main".to_owned());
                let slot = fleet.slots.slot_of(&monitor.id).expect("a slot");
                lock(&renderers).groups.insert(slot, "main".to_owned());
                fleet.playing.insert(slot);
            }
            fleet.elect(&ctx);
            let master = *lock(&renderers).masters.get("main").expect("a master");
            fleet.slots.monitor_of(master).expect("a monitor").to_owned()
        })
        .collect();

        assert_eq!(masters[0], masters[1]);
        assert_eq!(
            masters[0], "\\\\.\\DISPLAY1",
            "the primary monitor leads when both play"
        );
    }

    #[test]
    fn a_renderer_never_becomes_the_master_of_another_theme() {
        let (fleet, _renderers, _logs) = two_theme_fleet();
        let d3 = fleet.slots.slot_of("D3").expect("a slot");
        let d4 = fleet.slots.slot_of("D4").expect("a slot");
        assert_eq!(fleet.master_slot("main", Some(d3)), fleet.slots.slot_of("D1"));
        assert_eq!(
            fleet.master_slot("other", Some(d4)),
            Some(d4),
            "a sticky master of its own theme stays"
        );
        assert_eq!(fleet.master_slot("absent", None), None);
    }

    /// The rules of the fullscreen condition alone with `action`, the counter on.
    fn fullscreen_rules(action: PerformanceType) -> RuleSet {
        RuleSet::from_settings(&Backgroundog {
            performance_counter: true,
            fullscreen: action,
            screen_saver_performance: PerformanceType::Resume,
            session_performance: PerformanceType::Resume,
            console_performance: PerformanceType::Resume,
            sleep_performance: PerformanceType::Resume,
            lock_performance: PerformanceType::Resume,
            ..Backgroundog::default()
        })
    }

    /// A governor whose fullscreen condition acted on `monitors` with `action`.
    fn triggered(action: PerformanceType, monitors: &[&str]) -> Governor {
        let mut governor = Governor::new(fullscreen_rules(action));
        let all: Vec<String> = monitors.iter().map(|id| (*id).to_owned()).collect();
        let signals = Signals {
            fullscreen: all.clone(),
            ..Signals::default()
        };
        for _ in 0..50 {
            if !governor.evaluate(&signals, &all, true).is_empty() {
                return governor;
            }
        }
        panic!("the rule never acted");
    }

    #[test]
    fn the_rule_tooltip_names_the_action_and_the_condition_first() {
        assert_eq!(
            rule_tooltip(PerformanceType::Pause, RuleCondition::Memory),
            "Paused: Memory Usage"
        );
        assert_eq!(
            rule_tooltip(PerformanceType::Close, RuleCondition::FullScreen),
            "Closed: Full Screen Mode"
        );
        for condition in RuleCondition::ORDER {
            for action in [PerformanceType::Pause, PerformanceType::Close] {
                let tooltip = rule_tooltip(action, condition);

                assert!(
                    tooltip.ends_with(&i18n::tr(i18n::condition_key(condition))),
                    "{tooltip}"
                );
                assert!(tooltip.encode_utf16().count() <= 127, "{tooltip}");
            }
        }
    }

    #[test]
    fn the_tray_icon_files_are_icons_with_a_small_image() {
        for ico in [TRAY_IMAGES.ico, TRAY_IMAGES.ico_paused] {
            assert!(sucrose_platform::icon::pick_ico_entry(ico, 16).is_some());
        }
        assert_ne!(TRAY_IMAGES.ico, TRAY_IMAGES.ico_paused);
    }

    /// macOS draws a template image from its alpha alone and tints it, so the menu bar icon has to be black wherever it
    /// shows at all (D-32).
    #[test]
    fn the_template_image_is_black_with_alpha_only() {
        let image = image::load_from_memory_with_format(TRAY_IMAGES.template_png, image::ImageFormat::Png)
            .expect("a PNG")
            .into_rgba8();

        assert_eq!(image.dimensions(), (64, 64));
        let visible: Vec<&image::Rgba<u8>> = image.pixels().filter(|pixel| pixel.0[3] != 0).collect();
        assert!(!visible.is_empty(), "nothing is drawn");
        assert!(
            visible.iter().all(|pixel| pixel.0[..3] == [0, 0, 0]),
            "a visible pixel has a colour"
        );
        assert!(
            visible.len() < 64 * 64,
            "a picture with no transparent pixel is a black square"
        );
    }

    #[test]
    fn a_language_change_gives_the_tooltip_new_text() {
        struct English;
        impl Drop for English {
            fn drop(&mut self) {
                i18n::apply(sucrose_core::language::ENGLISH, sucrose_core::language::Source::Default);
            }
        }
        let _english = English;
        let paused = Some((RuleCondition::Lock, PerformanceType::Pause));
        let playing = Status::Playing {
            title: "Cyber Samurai".to_owned(),
            fallback: None,
        };
        let before = (tray_tooltip(&playing, None), tray_tooltip(&playing, paused));
        assert_eq!(before.0, "Sucrose — playing Cyber Samurai");
        assert_eq!(before.1, "Paused: Session Lock");

        let turkish = sucrose_core::language::Language::from_code("TR").expect("Turkish is one of the 25");
        i18n::apply(turkish, sucrose_core::language::Source::Settings);
        let after = (tray_tooltip(&playing, None), tray_tooltip(&playing, paused));

        // Every part of the two lines is read from a key in the language applied now: nothing is put in as English. (A
        // key Turkish has no text for yet reads in English, which is no business of this test.)
        assert_eq!(
            after.0,
            i18n::tr_with("Service.Tooltip.Playing", &[("title", "Cyber Samurai")])
        );
        assert_eq!(
            after.1,
            i18n::tr_with(
                "Service.Tooltip.Rule",
                &[
                    ("action", &i18n::tr("Launcher.PausedText")),
                    ("condition", &i18n::tr("Service.Condition.Lock")),
                ],
            )
        );
        assert_ne!(before.1, after.1, "the rule line follows the language");
    }

    #[test]
    fn the_r9_tooltip_in_turkish_carries_the_service_notice() {
        struct English;
        impl Drop for English {
            fn drop(&mut self) {
                i18n::apply(sucrose_core::language::ENGLISH, sucrose_core::language::Source::Default);
            }
        }
        let _english = English;
        let turkish = sucrose_core::language::Language::from_code("TR").expect("Turkish is one of the 25");
        i18n::apply(turkish, sucrose_core::language::Source::Settings);
        // 05-75 R9: the service was ended by the user, the next start found the marker, and no wallpaper could start
        // because the selected theme's folder was gone (the gate's sentence has no key and stays English).
        let notices = Notices::new(Some(notices::ServiceNotice { report_saved: false }));
        let waiting = Status::NoWallpaper {
            reason: "The folder of the selected theme gif-anim does not exist.".to_owned(),
        };
        let shown = tray_tooltip(&waiting, None);
        let notice = i18n::tr("Portal.TrayIcon.ServiceNotice");
        assert!(
            shown.ends_with(&format!(" · {notice}")),
            "the whole notice line is shown: {shown}"
        );
        assert!(shown.starts_with("Sucrose — duvar kağıdı yok: The folder"), "{shown}");
        if sucrose_platform::icon::tooltip_limit().is_some() {
            assert!(shown.encode_utf16().count() <= sucrose_platform::icon::MAX_TOOLTIP_UNITS);
            assert_eq!(
                sucrose_platform::truncate_tooltip(&shown),
                shown,
                "the notification area keeps all of it"
            );
        } else {
            assert_eq!(
                shown,
                format!("{} · {notice}", waiting.tooltip()),
                "both lines are whole"
            );
        }
        // The maintainer's check of the fix: a fixture theme plays in Turkish while the notice waits.
        let playing = Status::Playing {
            title: "Animation fixture (gif-anim)".to_owned(),
            fallback: None,
        };
        assert_eq!(
            tray_tooltip(&starting(), None),
            "Sucrose Wallpaper Engine · Sucrose bir sorundan sonra yeniden başlatıldı. Bildirimi okumak için Sucrose'yi açın."
        );
        // The status line gives way only where the OS cuts the tooltip; macOS shows it whole.
        let lead = if sucrose_platform::icon::tooltip_limit().is_some() {
            "Sucrose — Animation fixture (gif-anim)…"
        } else {
            "Sucrose — Animation fixture (gif-anim) oynatılıyor"
        };
        assert_eq!(tray_tooltip(&playing, None), format!("{lead} · {notice}"));
        // Dismiss Notice: the line goes and the status line is whole again.
        let mut notices = notices;
        assert!(notices.dismiss(sucrose_ipc::portal::NoticeKindView::Service));
        assert_eq!(tray_tooltip(&waiting, None), waiting.tooltip());
        assert_eq!(
            tray_tooltip(&playing, None),
            "Sucrose — Animation fixture (gif-anim) oynatılıyor"
        );
    }

    #[test]
    fn the_notice_line_reaches_the_tray_tooltip_in_every_language() {
        struct English;
        impl Drop for English {
            fn drop(&mut self) {
                i18n::apply(sucrose_core::language::ENGLISH, sucrose_core::language::Source::Default);
            }
        }
        let _english = English;
        let limit = sucrose_platform::icon::MAX_TOOLTIP_UNITS;
        let units = |text: &str| text.encode_utf16().count();
        // False on macOS, which keeps a tooltip whole: there both lines have to be whole and nothing is cut.
        let cuts = sucrose_platform::icon::tooltip_limit().is_some();
        // The status lines a wallpaper can have: the shortest (starting), a real title, the R9 line with a gate sentence, a
        // failure longer than the limit, and a monitor whose restart budget is spent.
        let statuses = [
            starting(),
            Status::Playing {
                title: "Animation fixture (gif-anim)".to_owned(),
                fallback: None,
            },
            Status::NoWallpaper {
                reason: "The folder of the selected theme gif-anim does not exist.".to_owned(),
            },
            Status::Failed {
                reason: "libmpv could not open the file ".repeat(10),
                hint: CHECK_THE_LOG.to_owned(),
            },
            Status::RendererStopped {
                monitor: "DISPLAY1".to_owned(),
                reason: "the renderer crashed 3 times in 60 s".to_owned(),
            },
        ];
        for language in sucrose_core::language::ALL {
            i18n::apply(language, sucrose_core::language::Source::Settings);
            let code = language.locale();
            for service in [true, false] {
                // The tray reads the line of the notices made last on this thread (`notices::shown_line`).
                let mut pending = Notices::new(service.then_some(notices::ServiceNotice { report_saved: false }));
                if !service {
                    pending.add_renderer(0, "DISPLAY1");
                }
                let notice = notices::shown_line().expect("a pending notice has a line");
                let tail = format!(" · {notice}");
                for status in &statuses {
                    let shown = tray_tooltip(status, None);
                    if !cuts {
                        assert_eq!(
                            shown,
                            format!("{}{tail}", status.tooltip()),
                            "{code}: both lines are whole"
                        );
                        continue;
                    }
                    assert!(units(&shown) <= limit, "{code}: {shown}");
                    assert_eq!(
                        sucrose_platform::truncate_tooltip(&shown),
                        shown,
                        "{code}: the OS keeps all of it"
                    );
                    // The notice line is whole; the status line is whole or its start with an ellipsis.
                    let lead = shown
                        .strip_suffix(&tail)
                        .unwrap_or_else(|| panic!("{code}: the notice line is not whole: {shown}"));
                    let line = status.tooltip();
                    assert!(
                        lead == line || lead.strip_suffix('…').is_some_and(|start| line.starts_with(start)),
                        "{code}: {lead}"
                    );
                    assert!(units(lead) >= 20, "{code}: the status keeps its start: {shown}");
                }
                for condition in RuleCondition::ORDER {
                    for action in [PerformanceType::Pause, PerformanceType::Close] {
                        let line = rule_tooltip(action, condition);
                        let shown = tray_tooltip(&statuses[1], Some((condition, action)));
                        if !cuts {
                            assert_eq!(shown, format!("{line}{tail}"), "{code}: both lines are whole");
                            continue;
                        }
                        assert!(units(&shown) <= limit, "{code}: {shown}");
                        assert_eq!(sucrose_platform::truncate_tooltip(&shown), shown, "{code}");
                        // The rule line is whole; the notice line is whole or, beside a long rule, cut by at most a quarter.
                        let rest = shown
                            .strip_prefix(&format!("{line} · "))
                            .unwrap_or_else(|| panic!("{code}: the rule line is not whole: {shown}"));
                        assert!(
                            rest == notice.as_str()
                                || rest.strip_suffix('…').is_some_and(
                                    |start| notice.starts_with(start) && units(start) * 4 >= units(&notice) * 3
                                ),
                            "{code}: {shown}"
                        );
                        if ["tr", "en"].contains(&code) {
                            assert_eq!(rest, notice.as_str(), "{code}: the notice is whole beside every rule");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_reason_or_hint_the_service_words_itself_reaches_the_tooltip_through_its_key() {
        for (fixed, key) in FIXED_TEXTS {
            assert_eq!(
                i18n::english(key),
                fixed,
                "the English text of {key} is the wording of the log"
            );
            assert_eq!(tooltip_text(fixed), i18n::tr(key));
        }
        let waiting = Status::NoWallpaper {
            reason: NO_MONITOR.to_owned(),
        };
        assert_eq!(
            waiting.tooltip(),
            i18n::tr_with(
                "Service.Tooltip.NoWallpaper",
                &[("reason", &i18n::tr("Service.Reason.NoMonitor"))]
            )
        );
        assert!(
            waiting.is_waiting_for_a_monitor(),
            "the code still compares the English constant"
        );
        assert_eq!(
            waiting.text(),
            "Sucrose — no wallpaper: the OS reports no monitor",
            "the log sentence stays English"
        );
        let failed = Status::Failed {
            reason: NO_RENDERER_STARTED.to_owned(),
            hint: CHECK_THE_LOG.to_owned(),
        };
        assert_eq!(
            failed.tooltip(),
            i18n::tr_with(
                "Service.Tooltip.Failed",
                &[
                    ("reason", &i18n::tr("Service.Reason.NoRendererStarted")),
                    ("hint", &i18n::tr("Service.Hint.CheckTheLog")),
                ]
            )
        );

        // The sentence of the theme gate or of a renderer has no key: it is shown as it came, made printable.
        assert_eq!(
            tooltip_text("libmpv is missing\nsecond line"),
            "libmpv is missing\u{fffd}second line"
        );
        let stopped = Status::RendererStopped {
            monitor: "DISPLAY1".to_owned(),
            reason: "the renderer crashed 3 times in 60 s".to_owned(),
        };
        assert_eq!(
            stopped.tooltip(),
            "Sucrose — no wallpaper on DISPLAY1: the renderer crashed 3 times in 60 s"
        );
    }

    #[test]
    fn the_fleet_decides_the_tray_icon_and_tooltip_from_its_rule() {
        let status = starting();
        let mut fleet = fleet_of(&[("D1", true)], &[]);

        assert_eq!(tray_tooltip(&status, fleet.rule()), status.tooltip());
        assert!(!tray_paused(fleet.rule()));

        fleet.governor = Some(triggered(PerformanceType::Pause, &["D1"]));

        assert_eq!(tray_tooltip(&status, fleet.rule()), "Paused: Full Screen Mode");
        assert!(tray_paused(fleet.rule()));
    }

    #[test]
    fn enable_governor_with_every_rule_resume_keeps_it_and_its_timer_off() {
        let mut fleet = fleet_with_a_job();

        assert!(!fleet.enable_governor(fullscreen_rules(PerformanceType::Resume), PauseKind::Light));
        assert!(fleet.governor.is_none(), "a Resume rule left state behind");
    }

    #[test]
    fn enable_governor_with_the_counter_off_keeps_it_and_its_timer_off() {
        let mut fleet = fleet_with_a_job();
        let rules = RuleSet::from_settings(&Backgroundog {
            performance_counter: false,
            fullscreen: PerformanceType::Pause,
            ..Backgroundog::default()
        });

        assert!(!fleet.enable_governor(rules, PauseKind::Light));
        assert!(fleet.governor.is_none());
    }

    #[test]
    fn enable_governor_pause_turns_it_and_its_timer_on() {
        let mut fleet = fleet_with_a_job();

        assert!(fleet.enable_governor(fullscreen_rules(PerformanceType::Pause), PauseKind::Light));
        assert!(fleet.governor.is_some());
    }

    #[test]
    fn enable_governor_close_turns_it_and_its_timer_on_for_heavy_pause() {
        let mut fleet = fleet_with_a_job();

        assert!(fleet.enable_governor(fullscreen_rules(PerformanceType::Close), PauseKind::Heavy));
        assert!(fleet.governor.is_some());
    }

    /// Runs `Fleet::performance_changed` on a one-monitor recording fleet.
    fn changed(fleet: &mut Fleet, renderers: &SharedRenderers, rules: RuleSet) -> GovernorTimer {
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        // A spawn would fail instead of starting a process: what counts is that a slot is wanted back.
        supervisor.begin_shutdown();
        let platform = sucrose_platform::current();
        fleet.performance_changed(
            rules,
            PauseKind::Light,
            platform.as_ref(),
            &Ctx {
                supervisor: &supervisor,
                renderers,
            },
        )
    }

    #[test]
    fn the_counter_going_off_resumes_a_paused_wallpaper_at_once_and_removes_the_governor() {
        let (mut fleet, renderers, logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.governor = Some(triggered(PerformanceType::Pause, &["D1"]));
        let off = RuleSet::from_settings(&Backgroundog {
            performance_counter: false,
            fullscreen: PerformanceType::Pause,
            ..Backgroundog::default()
        });

        let timer = changed(&mut fleet, &renderers, off);

        assert_eq!(timer, GovernorTimer::Stop);
        assert!(fleet.governor.is_none(), "no governor is left behind");
        assert_eq!(fleet.rule_state(), RuleState::None);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert_eq!(sent_to(&renderers, &logs, slot), [ToRenderer::Pause(false)]);
    }

    #[test]
    fn the_counter_going_off_brings_a_closed_wallpaper_back() {
        let (mut fleet, renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        fleet.governor = Some(triggered(PerformanceType::Close, &["D1"]));
        fleet.rule_closed.close(slot, true);
        let off = RuleSet::from_settings(&Backgroundog {
            performance_counter: false,
            fullscreen: PerformanceType::Close,
            ..Backgroundog::default()
        });

        let timer = changed(&mut fleet, &renderers, off);

        assert_eq!(timer, GovernorTimer::Stop);
        assert!(fleet.governor.is_none());
        assert_eq!(fleet.rule_closed.ready(), [slot], "the closed renderer is wanted back");
    }

    #[test]
    fn a_rule_set_to_resume_while_it_holds_recovers_through_its_debounce_and_keeps_the_timer() {
        let (mut fleet, renderers, logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.governor = Some(triggered(PerformanceType::Pause, &["D1"]));

        let timer = changed(&mut fleet, &renderers, fullscreen_rules(PerformanceType::Resume));

        assert_eq!(timer, GovernorTimer::Keep);
        assert_eq!(
            fleet.rule_state(),
            RuleState::Paused,
            "it recovers after its samples, not at once"
        );
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert!(sent_to(&renderers, &logs, slot).is_empty());
    }

    #[test]
    fn an_idle_governor_with_every_rule_resume_is_removed_and_a_new_action_builds_one() {
        let (mut fleet, renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));

        let timer = changed(&mut fleet, &renderers, fullscreen_rules(PerformanceType::Resume));

        assert_eq!(timer, GovernorTimer::Stop);
        assert!(fleet.governor.is_none());

        let timer = changed(&mut fleet, &renderers, fullscreen_rules(PerformanceType::Close));

        assert_eq!(timer, GovernorTimer::Start);
        assert!(fleet.governor.is_some());
    }

    #[test]
    fn a_new_action_reaches_the_running_governor_without_a_new_timer() {
        let (mut fleet, renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));

        let timer = changed(&mut fleet, &renderers, fullscreen_rules(PerformanceType::Close));

        assert_eq!(timer, GovernorTimer::Keep);
        assert!(fleet.governor.as_ref().is_some_and(Governor::armed));
    }

    #[test]
    fn enable_governor_without_a_job_stays_off() {
        let mut fleet = Fleet::new(None, 100, SharedAssignments::default(), installed_engines());

        assert!(!fleet.enable_governor(fullscreen_rules(PerformanceType::Pause), PauseKind::Light));
        assert!(fleet.governor.is_none());
    }

    #[test]
    fn the_plan_carries_the_rules_of_the_settings() {
        let mut settings = Settings::default();
        let root = std::path::Path::new("no-such-legacy-root");

        let plan = plan_from(&settings, root, &installed_engines());
        assert_eq!(plan.rules, RuleSet::from_settings(&settings.backgroundog));
        assert!(
            plan.rules.armed(),
            "the legacy defaults close on lock, sleep, user switch and log out"
        );

        settings.backgroundog.full_screen_scope = FullScreenScope::AffectedMonitor;
        settings.backgroundog.performance_counter = false;
        let plan = plan_from(&settings, root, &installed_engines());
        assert_eq!(plan.rules, RuleSet::from_settings(&settings.backgroundog));
        assert!(!plan.rules.armed());
    }

    /// A Platform that records every GPU preference write and answers with a configured capability and result.
    struct GpuFake {
        capable: bool,
        fail: bool,
        writes: std::sync::Mutex<Vec<(std::path::PathBuf, GpuPreference)>>,
    }

    impl GpuFake {
        fn new(capable: bool, fail: bool) -> Self {
            Self {
                capable,
                fail,
                writes: std::sync::Mutex::new(Vec::new()),
            }
        }

        fn writes(&self) -> Vec<(std::path::PathBuf, GpuPreference)> {
            self.writes.lock().expect("the fake's lock").clone()
        }
    }

    impl sucrose_platform::Platform for GpuFake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities {
                gpu_preference: self.capable,
                ..sucrose_platform::Capabilities::default()
            }
        }

        fn set_gpu_preference(
            &self,
            exe: &std::path::Path,
            preference: GpuPreference,
        ) -> Result<GpuPreferenceChange, PlatformError> {
            self.writes
                .lock()
                .expect("the fake's lock")
                .push((exe.to_path_buf(), preference));
            if self.fail {
                Err(PlatformError::Os {
                    context: "set the GPU preference",
                    code: 5,
                })
            } else {
                Ok(GpuPreferenceChange::Written)
            }
        }
    }

    #[test]
    fn apply_gpu_preference_writes_nothing_when_the_os_has_no_gpu_preference() {
        let fake = GpuFake::new(false, false);

        apply_gpu_preference(&fake, GpuPreference::HighPerformance);

        assert!(
            fake.writes().is_empty(),
            "a non-capable OS must not write any preference"
        );
    }

    #[test]
    fn apply_gpu_preference_writes_once_for_this_executable_with_the_given_preference() {
        let fake = GpuFake::new(true, false);

        apply_gpu_preference(&fake, GpuPreference::PowerSaving);

        let expected_exe = std::env::current_exe().expect("the test executable path");
        assert_eq!(fake.writes(), vec![(expected_exe, GpuPreference::PowerSaving)]);
    }

    #[test]
    fn a_failed_gpu_preference_write_returns_normally_and_is_attempted_once() {
        let fake = GpuFake::new(true, true);

        apply_gpu_preference(&fake, GpuPreference::HighPerformance);

        assert_eq!(fake.writes().len(), 1, "a failed write must not be retried");
    }

    // --- Use (plan 03-09) ---

    fn use_job(source: &str) -> Job {
        Job {
            title: "Used".to_owned(),
            source: source.to_owned(),
            settings: PlaybackSettings::default(),
            screen: ScreenArea::default(),
            kind: WallpaperType::Video,
            engine: EngineType::MpvPlayerLive,
            fallback: None,
            theme_dir: "C:/themes/new".to_owned(),
            web: WebOptions::default(),
            input: InputSettings::default(),
            properties: None,
            properties_kind: None,
            arguments: None,
        }
    }

    fn web_job() -> Job {
        Job {
            kind: WallpaperType::Web,
            engine: EngineType::CefSharpLive,
            theme_dir: "C:/themes/page".to_owned(),
            ..use_job("C:/themes/page/index.html")
        }
    }

    /// The job `job_for` makes for the Application theme `app-sound` whose SucroseInfo.json has `arguments`, with input
    /// settings other than the defaults the video job of [`fleet_with_a_job`] has.
    fn app_job(arguments: Option<&str>) -> Job {
        Job {
            kind: WallpaperType::Application,
            engine: EngineType::AuroraLive,
            theme_dir: "C:/themes/app-sound".to_owned(),
            input: InputSettings {
                input_type: InputType::OnlyMouse,
                desktop_only: true,
            },
            arguments: arguments.map(str::to_owned),
            ..use_job("C:/themes/app-sound/app_wallpaper.exe")
        }
    }

    /// A Use of "new" while "old" is selected, whose theme passed the gate.
    fn use_input() -> UseInput<'static> {
        UseInput {
            folder: "new",
            gate: Ok(use_job("C:/themes/new/video.mp4")),
            selected: "old",
            running: true,
            running_engine: Some(EngineType::MpvPlayerLive),
            rule: RuleState::None,
            moving: false,
        }
    }

    fn refused(decision: UseDecision) -> UseRefusal {
        match decision {
            UseDecision::Refuse(reason) => reason,
            other => panic!("the Use was not refused: {other:?}"),
        }
    }

    fn rejected(rejection: ThemeRejection) -> UseInput<'static> {
        UseInput {
            gate: Err(rejection),
            ..use_input()
        }
    }

    #[test]
    fn maintenance_is_answered_with_nothing_during_a_library_move() {
        assert_eq!(maintenance_decision(false, true), MaintenanceDecision::AnswerNothing);
    }

    #[test]
    fn maintenance_waits_for_the_run_that_is_going_during_no_library_move() {
        assert_eq!(maintenance_decision(true, false), MaintenanceDecision::Wait);
        assert_eq!(
            maintenance_decision(true, true),
            MaintenanceDecision::Wait,
            "the run that is going answers"
        );
    }

    #[test]
    fn maintenance_starts_when_nothing_else_touches_the_library_move_free() {
        assert_eq!(maintenance_decision(false, false), MaintenanceDecision::Start);
    }

    /// A library move that has not ended.
    fn a_move() -> LibraryMove {
        LibraryMove {
            source: PathBuf::from("source"),
            destination: PathBuf::from("destination"),
            carry: false,
            stage: MoveStage::Closing,
            closed: Vec::new(),
            clear: None,
        }
    }

    #[test]
    fn a_store_install_is_refused_while_the_library_moves() {
        let root = Path::new("root");
        let settings = Settings::default();
        assert_eq!(
            store_install_library(false, Some(root), &settings),
            Some(settings.library_location(root))
        );
        assert_eq!(store_install_library(true, Some(root), &settings), None);
        assert_eq!(store_install_library(false, None, &settings), None);
    }

    #[test]
    fn respawn_closed_waits_while_the_library_move_runs() {
        let id = "\\\\.\\DISPLAY1";
        let (mut fleet, renderers, _logs) = recording_fleet(&[monitor_at(id, true, [0, 0, 1920, 1080])]);
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        // A spawn would fail instead of starting a process: what counts is whether it is tried.
        supervisor.begin_shutdown();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of(id).expect("a slot");
        fleet.rule_closed.close(slot, true);
        fleet.rule_closed.want_back(slot);
        fleet.stopped.insert(slot);
        fleet.library_move = Some(a_move());

        fleet.respawn_closed(&ctx);

        assert!(fleet.stopped.contains(&slot), "a start was tried during the move");
        assert_eq!(fleet.rule_closed.ready(), [slot], "the slot is still wanted back");
        // The monitor going during the move changes nothing either: the slot is dealt with when the move ends.
        fleet.slots.retire(id);
        fleet.respawn_closed(&ctx);
        assert_eq!(fleet.rule_closed.ready(), [slot]);
        fleet.library_move = None;
        fleet.respawn_closed(&ctx);
        assert!(
            fleet.rule_closed.ready().is_empty(),
            "the slot of a gone monitor is forgotten"
        );
    }

    #[test]
    fn a_renderer_exit_while_quitting_still_lets_a_closing_move_go_on() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 100, 100])]);
        fleet.library_move = Some(a_move());
        fleet.rule_closed.close(1, false);
        fleet.rule_closed.close(2, false);
        assert!(fleet.rule_closed.any_awaiting());

        fleet.note_exit_while_quitting(1);
        assert!(fleet.rule_closed.any_awaiting(), "slot 2 has not ended");
        fleet.note_exit_while_quitting(2);

        assert!(
            !fleet.rule_closed.any_awaiting(),
            "every renderer ended, the move can leave Closing and the service can exit"
        );
        assert!(
            !may_exit(true, true, false),
            "the exit still waits until the move itself has ended"
        );
        fleet.library_move = None;
        assert!(may_exit(true, false, false));
    }

    #[test]
    fn a_renderer_exit_while_quitting_without_a_move_changes_nothing() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 100, 100])]);
        fleet.rule_closed.close(1, false);

        fleet.note_exit_while_quitting(1);

        assert!(fleet.rule_closed.awaiting_exit(1), "no move, no bookkeeping");
    }

    #[test]
    fn a_monitor_change_during_a_library_move_is_applied_when_the_move_ends() {
        let first = "\\\\.\\DISPLAY1";
        let second = "\\\\.\\DISPLAY9";
        let (mut fleet, renderers, logs) = recording_fleet(&[
            monitor_at(first, true, [0, 0, 1920, 1080]),
            monitor_at(second, false, [1920, 0, 3840, 1080]),
        ]);
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot_first = fleet.slots.slot_of(first).expect("a slot");
        let slot_second = fleet.slots.slot_of(second).expect("a slot");
        fleet.library_move = Some(a_move());

        // Two snapshots settle during the move: the second one replaces the first.
        let during = [
            vec![monitor_at(first, true, [0, 0, 1280, 720])],
            vec![monitor_at(first, true, [0, 0, 2560, 1440])],
        ];
        for monitors in during {
            assert_eq!(fleet.apply_or_defer(monitors, false, &ctx), Applied::default());
        }

        assert_eq!(
            fleet.slots.slot_of(second),
            Some(slot_second),
            "nothing was applied yet"
        );
        assert!(
            logs[&slot_first]
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty(),
            "a renderer was told during the move"
        );
        fleet.library_move = None;
        fleet.finish_move(&ctx);

        assert_eq!(
            sent_to(&renderers, &logs, slot_first),
            [ToRenderer::SetRect([0, 0, 2560, 1440])],
            "the latest snapshot is the one that counts"
        );
        assert_eq!(fleet.slots.slot_of(second), None, "the unplugged monitor lost its slot");
        assert_eq!(fleet.slots.slot_of(first), Some(slot_first));
        assert!(fleet.pending_snapshot.is_none());
    }

    #[test]
    fn a_monitor_change_that_settles_while_quitting_is_dropped() {
        let id = "\\\\.\\DISPLAY1";
        let (mut fleet, renderers, logs) = recording_fleet(&[monitor_at(id, true, [0, 0, 1920, 1080])]);
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of(id).expect("a slot");
        fleet.library_move = Some(a_move());

        let applied = fleet.apply_or_defer(vec![monitor_at(id, true, [0, 0, 1280, 720])], true, &ctx);

        assert_eq!(applied, Applied::default());
        assert!(fleet.pending_snapshot.is_none(), "nothing is kept while quitting");
        assert!(sent_to(&renderers, &logs, slot).is_empty());
    }

    mod decide_use {
        use super::*;

        #[test]
        fn a_target_monitor_without_a_renderer_starts_while_the_other_monitors_play_on() {
            // Per display: the inputs describe the target monitor only, so a monitor with nothing running starts
            // for the used theme whatever the other monitors do.
            let decision = decide_use(&UseInput {
                selected: "",
                running: false,
                running_engine: None,
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::Start(_)), "{decision:?}");
        }

        #[test]
        fn a_target_that_plays_the_theme_already_changes_nothing() {
            let decision = decide_use(&UseInput {
                selected: "new",
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::AlreadyApplied), "{decision:?}");
        }

        #[test]
        fn a_target_that_does_not_play_it_yet_is_not_already_applied_even_when_another_monitor_does() {
            // The theme of the other monitors is not what the target plays: the target's own theme decides.
            let decision = decide_use(&UseInput {
                selected: "other-monitor-theme",
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::Load(_)), "{decision:?}");
        }

        #[test]
        fn a_target_on_the_built_in_gif_renderer_restarts_that_renderer_for_another_theme() {
            let decision = decide_use(&UseInput {
                running_engine: Some(EngineType::XavierLive),
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::Restart(_)), "{decision:?}");
        }

        #[test]
        fn loads_the_theme_into_the_renderers_that_run() {
            let decision = decide_use(&use_input());

            let UseDecision::Load(job) = decision else {
                panic!("a Use while renderers run is not a Load: {decision:?}");
            };
            assert_eq!(job.source, "C:/themes/new/video.mp4");
        }

        #[test]
        fn decide_use_restarts_when_the_engine_changes() {
            // Video -> Web and Web -> Video switch engines; a renderer is one process with one engine.
            let to_web = decide_use(&UseInput {
                gate: Ok(web_job()),
                ..use_input()
            });
            let UseDecision::Restart(job) = to_web else {
                panic!("Video to Web is not a Restart: {to_web:?}");
            };
            assert_eq!(job.kind, WallpaperType::Web);

            let to_video = decide_use(&UseInput {
                running_engine: Some(EngineType::CefSharpLive),
                ..use_input()
            });
            assert!(matches!(to_video, UseDecision::Restart(_)), "{to_video:?}");
        }

        fn gif_job(engine: EngineType) -> Job {
            Job {
                kind: WallpaperType::Gif,
                engine,
                ..use_job("C:/themes/anim/animation.gif")
            }
        }

        #[test]
        fn decide_use_restarts_whenever_the_built_in_gif_renderer_is_on_either_side() {
            // mpv -> built-in GIF, built-in GIF -> mpv, built-in GIF -> built-in GIF, built-in GIF -> web: a GIF set to
            // the built-in engine never ends up in an mpv renderer, and the built-in renderer is not told to load in place.
            let cases = [
                (EngineType::MpvPlayerLive, gif_job(EngineType::XavierLive)),
                (EngineType::XavierLive, use_job("C:/themes/new/video.mp4")),
                (EngineType::XavierLive, gif_job(EngineType::VexanaLive)),
                (EngineType::VexanaLive, gif_job(EngineType::XavierLive)),
                (EngineType::XavierLive, web_job()),
                (EngineType::WebViewLive, gif_job(EngineType::XavierLive)),
            ];
            for (running, job) in cases {
                let decision = decide_use(&UseInput {
                    gate: Ok(job.clone()),
                    running_engine: Some(running),
                    ..use_input()
                });
                assert!(
                    matches!(decision, UseDecision::Restart(_)),
                    "{running:?} -> {:?}: {decision:?}",
                    job.engine
                );
            }
        }

        #[test]
        fn loads_in_place_is_true_only_from_one_player_to_the_same_player() {
            assert!(loads_in_place(EngineType::MpvPlayerLive, EngineType::MpvPlayerLive));
            assert!(loads_in_place(EngineType::VlcPlayerLive, EngineType::VlcPlayerLive));
            assert!(loads_in_place(EngineType::NebulaLive, EngineType::NebulaLive));
            assert!(!loads_in_place(EngineType::NebulaLive, EngineType::MpvPlayerLive));
            assert!(!loads_in_place(EngineType::NebulaLive, EngineType::VlcPlayerLive));
            assert!(!loads_in_place(EngineType::MpvPlayerLive, EngineType::NebulaLive));
            assert!(!loads_in_place(EngineType::NebulaLive, EngineType::WebViewLive));
            assert!(!loads_in_place(EngineType::VlcPlayerLive, EngineType::MpvPlayerLive));
            assert!(!loads_in_place(EngineType::MpvPlayerLive, EngineType::VlcPlayerLive));
            assert!(!loads_in_place(EngineType::VlcPlayerLive, EngineType::WebViewLive));
            assert!(!loads_in_place(EngineType::VlcPlayerLive, EngineType::CefSharpLive));
            assert!(!loads_in_place(EngineType::WebViewLive, EngineType::VlcPlayerLive));
            assert!(!loads_in_place(EngineType::XavierLive, EngineType::XavierLive));
        }

        fn catch_up_pair(engine: EngineType) -> (Assignment, Assignment) {
            let job = Job {
                engine,
                ..use_job("C:/themes/x/video.mp4")
            };
            let monitor = monitor_at("D1", true, [0, 0, 100, 100]);
            let sent = job.assignment(0, &monitor, ProfileKind::Persistent, None, None);
            (sent.clone(), sent)
        }

        /// WR-27: a working copy that appears or vanishes between the Hello reply and the writer registration changes
        /// only the property set. A CEF or WebView2 renderer cannot load a source in place, so it must not be sent one.
        #[test]
        fn a_properties_only_difference_never_sends_load_source_to_a_web_renderer() {
            for engine in [EngineType::CefSharpLive, EngineType::WebViewLive] {
                let (sent, mut current) = catch_up_pair(engine);
                current.properties = Some("C:/data/Properties/copy.json".to_owned());
                assert!(!hello_catch_up(&sent, &current).load_source, "{engine:?} copy appeared");
                let (mut sent, mut current) = catch_up_pair(engine);
                sent.properties = Some("C:/data/Properties/copy.json".to_owned());
                current.properties = None;
                assert!(!hello_catch_up(&sent, &current).load_source, "{engine:?} copy vanished");
                let (sent, mut current) = catch_up_pair(engine);
                current.theme_dir = "C:/themes/other".to_owned();
                assert!(!hello_catch_up(&sent, &current).load_source, "{engine:?} theme folder");
            }
        }

        /// An mpv or libVLC renderer still gets the message for a set-only difference (the renderer applies the set and
        /// keeps the video running), and a Use between two themes reaches every engine.
        #[test]
        fn a_properties_difference_reaches_a_player_and_a_use_reaches_every_engine() {
            for engine in [EngineType::MpvPlayerLive, EngineType::VlcPlayerLive] {
                let (sent, mut current) = catch_up_pair(engine);
                current.properties = Some("C:/data/Properties/copy.json".to_owned());
                assert!(hello_catch_up(&sent, &current).load_source, "{engine:?} copy appeared");
            }
            for engine in [
                EngineType::MpvPlayerLive,
                EngineType::VlcPlayerLive,
                EngineType::CefSharpLive,
                EngineType::WebViewLive,
            ] {
                let (sent, mut current) = catch_up_pair(engine);
                current.source = "C:/themes/y/video.mp4".to_owned();
                assert!(hello_catch_up(&sent, &current).load_source, "{engine:?} source");
                let (sent, mut current) = catch_up_pair(engine);
                current.settings.looping = !sent.settings.looping;
                assert!(hello_catch_up(&sent, &current).load_source, "{engine:?} settings");
            }
        }

        #[test]
        fn an_unchanged_assignment_and_a_moved_rectangle_send_the_right_catch_up() {
            let (sent, mut current) = catch_up_pair(EngineType::MpvPlayerLive);
            assert_eq!(
                hello_catch_up(&sent, &current),
                HelloCatchUp {
                    set_rect: false,
                    load_source: false
                }
            );
            current.rect = [0, 0, 200, 200];
            assert_eq!(
                hello_catch_up(&sent, &current),
                HelloCatchUp {
                    set_rect: true,
                    load_source: false
                }
            );
        }

        #[test]
        fn decide_use_loads_in_place_only_between_two_mpv_wallpapers() {
            let gif_on_mpv = decide_use(&UseInput {
                gate: Ok(gif_job(EngineType::MpvPlayerLive)),
                ..use_input()
            });
            assert!(matches!(gif_on_mpv, UseDecision::Load(_)), "{gif_on_mpv:?}");
        }

        #[test]
        fn gif_is_playable_so_gif_cards_can_be_used() {
            assert!(PLAYABLE.contains(&WallpaperType::Gif));
            let library = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("crates")
                .join("sucrose-core")
                .join("tests")
                .join("fixtures")
                .join("library");
            let theme = check_selected(&library, "gif", &app_version(), PLAYABLE).expect("a Gif theme passes the gate");
            assert_eq!(theme.info.kind, WallpaperType::Gif);
        }

        fn url_job(address: &str, engine: EngineType) -> Job {
            Job {
                kind: WallpaperType::Url,
                engine,
                theme_dir: "C:/themes/site".to_owned(),
                ..use_job(address)
            }
        }

        #[test]
        fn youtube_is_playable_and_the_gate_gives_its_address_as_the_source() {
            assert!(PLAYABLE.contains(&WallpaperType::YouTube));
            let library = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join("web-themes");
            let theme =
                check_selected(&library, "youtube", &app_version(), PLAYABLE).expect("the YouTube fixture passes");
            assert_eq!(
                theme.source,
                ThemeSource::Address("https://www.youtube.com/watch?v=znNllvBt_Jg".to_owned())
            );
        }

        #[test]
        fn url_is_playable_and_its_job_carries_the_address_as_the_source() {
            assert!(PLAYABLE.contains(&WallpaperType::Url));
            let info = sucrose_core::theme::parse_info(
                r#"{"AppVersion":"26.6.19.0","Title":"Site","Type":1,"Source":"https://example.com/"}"#,
            )
            .expect("a Url SucroseInfo parses");
            let theme = SelectedTheme {
                dir: std::path::PathBuf::from("C:/themes/site"),
                info,
                source: ThemeSource::Address("https://example.com/".to_owned()),
            };

            let job = job_for(
                &theme,
                &Engine::default(),
                PauseKind::default(),
                ThemeMode::Dark,
                "Probe/1",
                &installed_engines(),
            )
            .expect("a Url theme makes a job");

            assert_eq!(job.source, "https://example.com/");
            assert_eq!(
                job.web.user_agent, "Probe/1",
                "a Url job carries the user agent of the General section"
            );
            assert_eq!(job.kind, WallpaperType::Url);
            assert!(matches!(job.engine, EngineType::CefSharpLive | EngineType::WebViewLive));
        }

        #[test]
        fn two_url_themes_with_the_same_address_are_two_themes_and_only_the_same_folder_is_already_applied() {
            // The folder is the identity (TYPE-04): the same address in another folder restarts the renderer like any
            // other web-engine Use, and only the folder that plays is AlreadyApplied.
            let same_address = url_job("https://example.com/", EngineType::CefSharpLive);
            let other = decide_use(&UseInput {
                folder: "site-b",
                gate: Ok(same_address.clone()),
                selected: "site-a",
                running_engine: Some(EngineType::CefSharpLive),
                ..use_input()
            });
            assert!(matches!(other, UseDecision::Restart(_)), "{other:?}");

            let same = decide_use(&UseInput {
                folder: "site-a",
                gate: Ok(same_address),
                selected: "site-a",
                running_engine: Some(EngineType::CefSharpLive),
                ..use_input()
            });
            assert!(matches!(same, UseDecision::AlreadyApplied), "{same:?}");
        }

        #[test]
        fn restarts_between_web_themes_because_cef_cannot_load_another_page_in_place() {
            let web_to_web = decide_use(&UseInput {
                gate: Ok(web_job()),
                running_engine: Some(EngineType::CefSharpLive),
                folder: "other",
                ..use_input()
            });
            assert!(matches!(web_to_web, UseDecision::Restart(_)), "{web_to_web:?}");
        }

        #[test]
        fn keeps_the_load_source_path_between_themes_of_the_same_engine() {
            let video_to_video = decide_use(&use_input());
            assert!(matches!(video_to_video, UseDecision::Load(_)), "{video_to_video:?}");
        }

        #[test]
        fn of_the_playing_web_theme_changes_nothing() {
            let decision = decide_use(&UseInput {
                folder: "old",
                gate: Ok(web_job()),
                running_engine: Some(EngineType::CefSharpLive),
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::AlreadyApplied), "{decision:?}");
        }

        #[test]
        fn starts_the_fleet_when_nothing_runs() {
            let decision = decide_use(&UseInput {
                running: false,
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::Start(_)), "{decision:?}");
        }

        #[test]
        fn of_the_selected_theme_that_plays_reloads_nothing() {
            let decision = decide_use(&UseInput {
                folder: "old",
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::AlreadyApplied), "{decision:?}");
        }

        #[test]
        fn of_the_selected_theme_that_does_not_play_starts_it() {
            let decision = decide_use(&UseInput {
                folder: "old",
                running: false,
                ..use_input()
            });

            assert!(matches!(decision, UseDecision::Start(_)), "{decision:?}");
        }

        #[test]
        fn refuses_while_the_library_moves() {
            let decision = decide_use(&UseInput {
                moving: true,
                ..use_input()
            });

            assert_eq!(refused(decision), UseRefusal::Moving);
        }

        #[test]
        fn refuses_while_the_fullscreen_rule_paused_or_closed_the_wallpaper() {
            for (rule, expected) in [
                (RuleState::Paused, UseRefusal::RulePaused),
                (RuleState::Closed, UseRefusal::RuleClosed),
            ] {
                let decision = decide_use(&UseInput { rule, ..use_input() });

                assert_eq!(refused(decision), expected);
            }
        }

        #[test]
        fn refuses_a_theme_that_is_not_a_video() {
            let decision = decide_use(&rejected(ThemeRejection::TypeNotPlayable {
                folder: "new".to_owned(),
                found: sucrose_core::theme::WallpaperType::Web,
            }));

            assert_eq!(refused(decision), UseRefusal::TypeNotPlayable);
        }

        #[test]
        fn refuses_a_theme_for_a_newer_sucrose() {
            let version = app_version();
            let decision = decide_use(&rejected(ThemeRejection::NeedsNewerApp {
                folder: "new".to_owned(),
                required: version,
                current: version,
            }));

            assert_eq!(refused(decision), UseRefusal::NewerVersion);
        }

        #[test]
        fn refuses_a_folder_that_does_not_exist_as_not_found() {
            for rejection in [
                ThemeRejection::FolderMissing {
                    folder: "new".to_owned(),
                },
                ThemeRejection::NothingSelected,
            ] {
                assert_eq!(refused(decide_use(&rejected(rejection))), UseRefusal::NotFound);
            }
        }

        #[test]
        fn refuses_a_damaged_theme_as_corrupt() {
            for rejection in [
                ThemeRejection::InfoUnreadable {
                    folder: "new".to_owned(),
                    reason: "the file is missing".to_owned(),
                },
                ThemeRejection::SourceInvalid {
                    folder: "new".to_owned(),
                    reason: "the file is missing".to_owned(),
                },
            ] {
                assert_eq!(refused(decide_use(&rejected(rejection))), UseRefusal::Corrupt);
            }
        }

        #[test]
        fn checks_the_theme_even_when_it_is_the_selected_one() {
            let decision = decide_use(&UseInput {
                folder: "old",
                gate: Err(ThemeRejection::FolderMissing {
                    folder: "old".to_owned(),
                }),
                ..use_input()
            });

            assert_eq!(refused(decision), UseRefusal::NotFound);
        }

        #[test]
        fn names_a_library_move_before_anything_else() {
            let decision = decide_use(&UseInput {
                moving: true,
                rule: RuleState::Closed,
                gate: Err(ThemeRejection::NothingSelected),
                ..use_input()
            });

            assert_eq!(refused(decision), UseRefusal::Moving);
        }

        #[test]
        fn maps_the_real_gate_for_names_that_would_leave_the_library() {
            let library = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("crates")
                .join("sucrose-core")
                .join("tests")
                .join("fixtures")
                .join("library");
            // A Url theme plays since 04-34: it passes the gate as an address.
            let url = check_selected(&library, "url-source", &app_version(), PLAYABLE).expect("a Url theme passes");
            assert_eq!(
                url.source,
                ThemeSource::Address("https://www.example.com/page".to_owned())
            );
            for (folder, expected) in [
                ("../x", UseRefusal::NotFound),
                ("a/b", UseRefusal::NotFound),
                ("a\\b", UseRefusal::NotFound),
                ("", UseRefusal::NotFound),
                ("no-such-folder", UseRefusal::NotFound),
                ("newer-version", UseRefusal::NewerVersion),
                ("broken-json", UseRefusal::Corrupt),
            ] {
                let gate = check_selected(&library, folder, &app_version(), PLAYABLE)
                    .map(|_| use_job("C:/themes/new/video.mp4"));
                let decision = decide_use(&UseInput {
                    folder,
                    gate,
                    ..use_input()
                });

                assert_eq!(refused(decision), expected, "folder {folder:?}");
            }
        }
    }

    #[test]
    fn load_source_sends_one_load_source_to_every_connected_renderer_and_updates_what_a_restart_would_play() {
        let monitors = [
            monitor_at("D1", true, [0, 0, 100, 100]),
            monitor_at("D2", false, [100, 0, 200, 100]),
        ];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        for slot in fleet.slots.active_slots() {
            fleet.budgets.insert(slot, RestartBudget::default());
        }
        let job = use_job("C:/themes/new/video.mp4");
        let message = ToRenderer::LoadSource {
            source: job.source.clone(),
            settings: job.settings,
            properties: job.working_copy(),
            theme_dir: job.theme_dir.clone(),
        };

        fleet.put_everywhere(&job.folder(), &renderers);
        let told = fleet.load_source(job, &renderers);

        assert_eq!(told, fleet.slots.active_slots());
        for slot in fleet.slots.active_slots() {
            assert_eq!(sent_to(&renderers, &logs, slot), vec![message.clone()], "slot {slot}");
            let assignments = lock_assignments(&fleet.assignments);
            assert_eq!(assignments[&slot].source, "C:/themes/new/video.mp4", "slot {slot}");
        }
        assert!(fleet.budgets.is_empty(), "an explicit Use resets every restart budget");
        assert_eq!(
            fleet.job().map(|job| job.source.as_str()),
            Some("C:/themes/new/video.mp4")
        );
    }

    /// A Use with the Restart transition (Span, Duplicate, a single wallpaper; also the engine change and the Restart
    /// prompt, which restart through the same call) closes a renderer that comes back reading its stored assignment: it
    /// must be what a fresh start of the new job reads, the theme's Arguments and the input settings included (debug
    /// app-arguments-dropped-on-use: the program of an Application theme started without its Arguments after a Use).
    #[test]
    fn a_restart_onto_an_application_theme_gives_the_next_start_its_arguments() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert_eq!(
            lock_assignments(&fleet.assignments)[&slot].arguments,
            None,
            "the renderer was started for a video theme"
        );
        let job = app_job(Some("sound"));

        fleet.put_everywhere(&job.folder(), &renderers);
        let closed = fleet.restart_with(job.clone(), &renderers);

        assert_eq!(closed, [slot], "the renderer is closed to come back");
        let stored = lock_assignments(&fleet.assignments)[&slot].clone();
        assert_eq!(stored.arguments.as_deref(), Some("sound"));
        let mut fresh = job.assignment(slot, &monitors[0], stored.web_profile, stored.time_base, None);
        fresh.settings = fleet.playback_for(&job);
        assert_eq!(
            stored, fresh,
            "the restarted renderer reads what a fresh start of the job reads"
        );

        // Back to a theme without Arguments: the program's words do not stay behind.
        let video = use_job("C:/themes/new/video.mp4");
        fleet.put_everywhere(&video.folder(), &renderers);
        fleet.restart_with(video, &renderers);
        let stored = lock_assignments(&fleet.assignments)[&slot].clone();
        assert_eq!(stored.arguments, None, "a video theme gets no Arguments");
        assert_eq!(stored.input, InputSettings::default(), "the video job's input settings");
    }

    /// A Per display Use (and a display mode change that moves a theme onto a surface, which retargets the same way)
    /// gives the restarted renderer of the target monitor the new theme's Arguments; the other monitor keeps its own.
    #[test]
    fn a_per_display_use_onto_an_application_theme_gives_the_next_start_its_arguments() {
        let monitors = [
            monitor_at("D1", true, [0, 0, 100, 100]),
            monitor_at("D2", false, [100, 0, 200, 100]),
        ];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let other = fleet.slots.slot_of("D1").expect("a slot");
        let job = app_job(Some("launcher"));

        let slot = fleet
            .retarget("D2", job.clone(), &renderers)
            .expect("D2 has a renderer");
        assert!(
            fleet.restart_slot(slot, &renderers),
            "the renderer is closed to come back"
        );

        let stored = lock_assignments(&fleet.assignments)[&slot].clone();
        assert_eq!(stored.arguments.as_deref(), Some("launcher"));
        let mut fresh = job.assignment(slot, &monitors[1], stored.web_profile, stored.time_base, None);
        fresh.settings = fleet.playback_for(&job);
        assert_eq!(
            stored, fresh,
            "the restarted renderer reads what a fresh start of the job reads"
        );
        let untouched = lock_assignments(&fleet.assignments)[&other].clone();
        assert_eq!(
            untouched.arguments, None,
            "the other monitor still plays the video theme"
        );
        assert_eq!(untouched.source, "C:/wallpaper.mp4");
    }

    #[test]
    fn live_message_maps_loop_shuffle_and_stretch_and_nothing_else() {
        assert_eq!(
            live_message(&SettingChange::WallpaperLoop(false)),
            Some(ToRenderer::SetLoop(false))
        );
        assert_eq!(
            live_message(&SettingChange::WallpaperShuffle(true)),
            Some(ToRenderer::SetShuffle(true))
        );
        assert_eq!(
            live_message(&SettingChange::StretchType(Stretch::Fill)),
            Some(ToRenderer::SetStretch(Stretch::Fill))
        );
        for change in [
            SettingChange::ScreenType(ScreenArea::WorkingArea),
            SettingChange::HardwareAcceleration(false),
            SettingChange::InputType(InputType::Close),
            SettingChange::InputModuleType(InputModuleType::RawInput),
            SettingChange::InputDesktop(true),
            SettingChange::LibraryPagination(5),
            SettingChange::VideoEngine(EngineType::MpvPlayerLive),
        ] {
            assert_eq!(live_message(&change), None, "{change:?}");
        }
    }

    #[test]
    fn a_loop_change_reaches_every_connected_renderer_and_the_assignments_without_a_restart() {
        let monitors = [
            monitor_at("D1", true, [0, 0, 100, 100]),
            monitor_at("D2", false, [100, 0, 200, 100]),
        ];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        for slot in fleet.slots.active_slots() {
            fleet.budgets.insert(slot, RestartBudget::default());
        }

        let told = fleet.apply_live(&ToRenderer::SetLoop(false), &renderers);

        assert_eq!(told, fleet.slots.active_slots());
        for slot in fleet.slots.active_slots() {
            assert_eq!(
                sent_to(&renderers, &logs, slot),
                vec![ToRenderer::SetLoop(false)],
                "slot {slot}"
            );
            assert!(
                !lock_assignments(&fleet.assignments)[&slot].settings.looping,
                "a renderer that restarts later keeps the new value, slot {slot}"
            );
        }
        assert!(!fleet.job().expect("a job").settings.looping);
        assert_eq!(
            fleet.budgets.len(),
            fleet.slots.active_slots().len(),
            "a live setting is no Use: the restart budgets stay"
        );
    }

    #[test]
    fn a_stretch_change_reaches_every_renderer_and_the_assignments_and_the_same_value_twice_sends_nothing() {
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        let slots = fleet.slots.active_slots();
        assert_eq!(fleet.job().expect("a job").settings.stretch, Stretch::UniformToFill);

        let told = fleet.apply_live(&ToRenderer::SetStretch(Stretch::Fill), &renderers);

        assert_eq!(told, slots);
        assert_eq!(fleet.job().expect("a job").settings.stretch, Stretch::Fill);
        let again = fleet.apply_live(&ToRenderer::SetStretch(Stretch::Fill), &renderers);

        assert!(again.is_empty(), "the same value twice tells nobody");
        for slot in &slots {
            assert_eq!(
                sent_to(&renderers, &logs, *slot),
                vec![ToRenderer::SetStretch(Stretch::Fill)],
                "one message only, slot {slot}"
            );
            assert_eq!(
                lock_assignments(&fleet.assignments)[slot].settings.stretch,
                Stretch::Fill,
                "a renderer that restarts later keeps the new value, slot {slot}"
            );
        }
    }

    #[test]
    fn a_stretch_change_while_the_wallpaper_is_paused_is_applied_and_kept_for_the_resume() {
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        fleet.governor = Some(triggered(PerformanceType::Pause, &[D1, D9]));
        assert_eq!(fleet.rule_state(), RuleState::Paused);

        let told = fleet.apply_live(&ToRenderer::SetStretch(Stretch::None), &renderers);

        assert_eq!(told, fleet.slots.active_slots(), "a paused renderer is told as well");
        for slot in fleet.slots.active_slots() {
            assert_eq!(
                sent_to(&renderers, &logs, slot),
                vec![ToRenderer::SetStretch(Stretch::None)]
            );
            assert_eq!(
                lock_assignments(&fleet.assignments)[&slot].settings.stretch,
                Stretch::None
            );
        }
        assert_eq!(fleet.rule_state(), RuleState::Paused, "no resume was sent");
    }

    /// The two test monitors as the OS reports them: the work area leaves 40 pixels for the taskbar.
    fn both_monitors_with_a_taskbar() -> Vec<MonitorInfo> {
        both_monitors()
            .into_iter()
            .map(|monitor| MonitorInfo {
                work: RectPx {
                    bottom: monitor.rect.bottom - 40,
                    ..monitor.rect
                },
                ..monitor
            })
            .collect()
    }

    #[test]
    fn a_screen_layout_change_only_moves_the_surfaces_without_a_restart() {
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        for slot in fleet.slots.active_slots() {
            fleet.budgets.insert(slot, RestartBudget::default());
        }

        let applied = fleet.change_screen(ScreenArea::WorkingArea, both_monitors_with_a_taskbar(), false, &ctx);

        assert_eq!(applied, Applied::default(), "nothing started and nothing failed");
        assert_eq!(fleet.job().expect("a job").screen, ScreenArea::WorkingArea);
        let first = fleet.slots.slot_of(D1).expect("a slot");
        let second = fleet.slots.slot_of(D9).expect("a slot");
        assert_eq!(
            lock_assignments(&fleet.assignments)[&second].rect,
            [1920, 0, 3840, 1040]
        );
        assert_eq!(fleet.slots.active_slots().len(), 2, "no slot was closed or added");
        assert_eq!(fleet.budgets.len(), 2, "no Use: the restart budgets stay");

        fleet.change_screen(ScreenArea::DisplayBound, both_monitors_with_a_taskbar(), false, &ctx);

        assert_eq!(
            sent_to(&renderers, &logs, first),
            vec![
                ToRenderer::SetRect([0, 0, 1920, 1040]),
                ToRenderer::SetRect([0, 0, 1920, 1080])
            ],
            "only moves, no Close and no restart"
        );
        assert_eq!(
            sent_to(&renderers, &logs, second),
            vec![
                ToRenderer::SetRect([1920, 0, 3840, 1040]),
                ToRenderer::SetRect([1920, 0, 3840, 1080])
            ]
        );
        assert_eq!(
            lock_assignments(&fleet.assignments)[&second].rect,
            [1920, 0, 3840, 1080]
        );
    }

    #[test]
    fn a_screen_layout_change_moves_a_span_surface_onto_the_union_of_the_chosen_areas() {
        let span = placement::span_target(&both_monitors(), ScreenArea::DisplayBound, "main").expect("a target");
        let (mut fleet, renderers, logs) = recording_fleet(std::slice::from_ref(&span.monitor));
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        fleet.placement.selected = "main".to_owned();
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.change_screen(ScreenArea::WorkingArea, both_monitors_with_a_taskbar(), false, &ctx);

        let slot = fleet.slots.slot_of(placement::SPAN_TARGET).expect("the span slot");
        assert_eq!(
            sent_to(&renderers, &logs, slot),
            vec![ToRenderer::SetRect([0, 0, 3840, 1040])]
        );
    }

    /// A fleet in Span on an OS that shows a window on one monitor only, with a recording renderer on each of
    /// `monitors`.
    fn split_span_fleet(monitors: &[MonitorInfo]) -> (Fleet, SharedRenderers, SentLogs) {
        let (mut fleet, renderers, logs) = recording_fleet(monitors);
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        fleet.placement.selected = "main".to_owned();
        fleet.one_window = false;
        (fleet, renderers, logs)
    }

    /// What the renderer of `slot` was sent since the last call, without the group's time base.
    fn newly_sent(renderers: &SharedRenderers, logs: &SentLogs, slot: u8) -> Vec<ToRenderer> {
        let sent = sent_to(renderers, logs, slot);
        logs[&slot].lock().unwrap_or_else(PoisonError::into_inner).clear();
        sent.into_iter()
            .filter(|message| !matches!(message, ToRenderer::TimeBase { .. }))
            .collect()
    }

    fn stored(fleet: &Fleet, slot: u8) -> Assignment {
        lock_assignments(&fleet.assignments)[&slot].clone()
    }

    /// The union of [`both_monitors`].
    const UNION: Option<[i32; 4]> = Some([0, 0, 3840, 1080]);
    const LEFT: [i32; 4] = [0, 0, 1920, 1080];
    const RIGHT: [i32; 4] = [1920, 0, 3840, 1080];

    #[test]
    fn a_split_span_gives_every_renderer_the_same_picture() {
        let (mut fleet, renderers, _logs) = split_span_fleet(&[]);
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.apply_snapshot(both_monitors(), &ctx);

        let first = stored(&fleet, fleet.slots.slot_of(D1).expect("a slot"));
        let second = stored(&fleet, fleet.slots.slot_of(D9).expect("a slot"));
        assert_eq!((first.rect, first.picture), (LEFT, UNION));
        assert_eq!((second.rect, second.picture), (RIGHT, UNION));
        assert_eq!(first.source, second.source, "one theme");
        assert!(first.time_base.is_some(), "the parts play one group");
        assert_eq!(first.time_base, second.time_base);

        // Where one window spans, Span stays the one renderer with a picture of its own size.
        let (mut fleet, renderers, _logs) = split_span_fleet(&[]);
        fleet.one_window = true;
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.apply_snapshot(both_monitors(), &ctx);
        assert_eq!(fleet.slots.active_slots().len(), 1);
        let span = stored(&fleet, fleet.slots.slot_of(SPAN_TARGET).expect("the span slot"));
        assert_eq!((span.rect, span.picture), ([0, 0, 3840, 1080], None));
    }

    #[test]
    fn a_changed_union_reaches_every_part_without_a_restart() {
        let (mut fleet, renderers, logs) = split_span_fleet(&both_monitors());
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let first = fleet.slots.slot_of(D1).expect("a slot");
        let second = fleet.slots.slot_of(D9).expect("a slot");
        fleet.apply_snapshot(both_monitors(), &ctx);
        let part = |rect, picture| ToRenderer::SetPicture { rect, picture };
        assert_eq!(newly_sent(&renderers, &logs, first), [part(LEFT, UNION)]);
        assert_eq!(newly_sent(&renderers, &logs, second), [part(RIGHT, UNION)]);

        // The second monitor grows: the first one stays where it is, and its picture changes all the same.
        let grown = [1920, 0, 4480, 1440];
        let monitors = vec![monitor_at(D1, true, LEFT), monitor_at(D9, false, grown)];
        let applied = fleet.apply_snapshot(monitors, &ctx);

        let union = Some([0, 0, 4480, 1440]);
        assert_eq!(applied, Applied::default(), "nothing started and nothing failed");
        assert_eq!(newly_sent(&renderers, &logs, first), [part(LEFT, union)]);
        assert_eq!(newly_sent(&renderers, &logs, second), [part(grown, union)]);
        assert_eq!(stored(&fleet, first).picture, union);
        assert_eq!(
            (stored(&fleet, second).rect, stored(&fleet, second).picture),
            (grown, union)
        );
    }

    #[test]
    fn a_picture_comes_and_goes_without_a_restart() {
        // A second monitor comes and goes.
        let one = vec![monitor_at(D1, true, LEFT)];
        let (mut fleet, renderers, logs) = split_span_fleet(&one);
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let first = fleet.slots.slot_of(D1).expect("a slot");
        let part = |rect, picture| ToRenderer::SetPicture { rect, picture };
        fleet.apply_snapshot(one.clone(), &ctx);
        assert_eq!(newly_sent(&renderers, &logs, first), [ToRenderer::SetRect(LEFT)]);

        let applied = fleet.apply_snapshot(both_monitors(), &ctx);
        assert_eq!(
            (applied.started, applied.failed),
            (0, 1),
            "only the new monitor's renderer is started (and cannot be here)"
        );
        assert_eq!(newly_sent(&renderers, &logs, first), [part(LEFT, UNION)]);
        assert_eq!(stored(&fleet, first).picture, UNION);
        let second = fleet.slots.slot_of(D9).expect("a slot");
        assert_eq!(stored(&fleet, second).picture, UNION);

        fleet.apply_snapshot(one.clone(), &ctx);
        assert_eq!(newly_sent(&renderers, &logs, first), [part(LEFT, None)]);
        assert_eq!(stored(&fleet, first).picture, None);
        assert_eq!(fleet.slots.slot_of(D9), None);

        // Duplicate to Span and back with the same theme: the targets are the same monitors.
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        fleet.one_window = false;
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slots = [D1, D9].map(|id| fleet.slots.slot_of(id).expect("a slot"));
        let rects = [LEFT, RIGHT];
        for (mode, picture) in [
            (DisplayScreenType::SpanAcross, UNION),
            (DisplayScreenType::SameDuplicate, None),
        ] {
            fleet.placement.mode = mode;
            let applied = fleet.apply_snapshot(both_monitors(), &ctx);

            assert_eq!(applied, Applied::default(), "{mode:?}: no renderer is started");
            for (slot, rect) in slots.into_iter().zip(rects) {
                // Every message but the time base: no Close is among them.
                assert_eq!(newly_sent(&renderers, &logs, slot), [part(rect, picture)], "{mode:?}");
                assert_eq!(stored(&fleet, slot).picture, picture, "{mode:?}");
            }
        }
        fleet.apply_snapshot(both_monitors(), &ctx);
        assert_eq!(newly_sent(&renderers, &logs, slots[0]), [ToRenderer::SetRect(LEFT)]);
    }

    #[test]
    fn a_removed_split_span_leaves_no_picture_for_per_display() {
        let (mut fleet, renderers, _logs, mut host, dir) =
            per_display_fleet(&[(D1, "main"), (D9, "main")], &both_monitors(), "remove-split-span");
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        // Per display was never used: no theme is assigned to a monitor, so Remove wallpaper leaves no job.
        fleet.placement.assignments = None;
        fleet.one_window = false;
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.apply_snapshot(both_monitors(), &ctx);
        assert_eq!(fleet.picture, UNION);
        let job = fleet.job().expect("a job").clone();

        handle_remove(None, &mut host, &mut fleet, &ctx);
        fleet.placement.mode = DisplayScreenType::PerDisplay;
        // Without a job the mode change places nothing again, so nothing else could have cleared the union.
        assert_eq!(fleet.screen(), None);
        fleet.start_target(&both_monitors()[0], job, &ctx);

        let slot = fleet.slots.slot_of(D1).expect("a slot");
        assert_eq!(stored(&fleet, slot).picture, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_picture_changed_during_the_hello_is_caught_up() {
        let (mut fleet, renderers, _logs) = recording_fleet(&both_monitors());
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of(D1).expect("a slot");
        // What the renderer was answered with at its Hello.
        let sent = stored(&fleet, slot);
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        fleet.one_window = false;
        fleet.apply_snapshot(both_monitors(), &ctx);
        let current = stored(&fleet, slot);

        assert_eq!(current.rect, sent.rect, "only the picture changed");
        assert_eq!(
            hello_catch_up(&sent, &current),
            HelloCatchUp {
                set_rect: true,
                load_source: false
            }
        );
        assert_eq!(
            place_message(sent.picture, current.rect, current.picture),
            ToRenderer::SetPicture {
                rect: LEFT,
                picture: UNION
            }
        );
        assert_eq!(
            place_message(current.picture, sent.rect, sent.picture),
            ToRenderer::SetPicture {
                rect: LEFT,
                picture: None
            },
            "a picture that went has to be said too"
        );
        assert_eq!(place_message(None, LEFT, None), ToRenderer::SetRect(LEFT));
    }

    #[test]
    fn a_screen_layout_change_while_a_rule_has_closed_a_renderer_updates_only_its_stored_rectangle() {
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let closed = fleet.slots.slot_of(D9).expect("a slot");
        let open = fleet.slots.slot_of(D1).expect("a slot");
        fleet.rule_closed.close(closed, false);
        lock(&renderers).connections.remove(&closed);

        let applied = fleet.change_screen(ScreenArea::WorkingArea, both_monitors_with_a_taskbar(), false, &ctx);

        assert_eq!(
            applied,
            Applied::default(),
            "the closed renderer is not started by a layout change"
        );
        assert_eq!(
            lock_assignments(&fleet.assignments)[&closed].rect,
            [1920, 0, 3840, 1040],
            "its restart uses the new rectangle"
        );
        assert!(fleet.rule_closed.is_closed(closed), "still closed");
        assert_eq!(
            sent_to(&renderers, &logs, open),
            vec![ToRenderer::SetRect([0, 0, 1920, 1040])]
        );
    }

    #[test]
    fn a_shuffle_change_reaches_the_renderers_and_the_web_options_of_the_job() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert!(fleet.job().expect("a job").web.shuffle, "shuffle is on by default");

        let told = fleet.apply_live(&ToRenderer::SetShuffle(false), &renderers);

        assert_eq!(told, vec![slot]);
        assert_eq!(sent_to(&renderers, &logs, slot), vec![ToRenderer::SetShuffle(false)]);
        assert!(!lock_assignments(&fleet.assignments)[&slot].web.shuffle);
        assert!(!fleet.job().expect("a job").web.shuffle);
    }

    #[test]
    fn a_changed_pause_kind_is_a_live_message_and_nothing_else_of_the_performance_keys_is() {
        for kind in PauseKind::ALL {
            assert_eq!(
                live_message(&SettingChange::PausePerformanceType(*kind)),
                Some(ToRenderer::SetPauseLevel(*kind))
            );
        }
        for change in [
            SettingChange::PerformanceCounter(true),
            SettingChange::MemoryUsage(10),
            SettingChange::FullScreenScope(FullScreenScope::AffectedMonitor),
        ] {
            assert_eq!(live_message(&change), None, "{change:?}");
        }
    }

    #[test]
    fn a_pause_kind_change_reaches_every_renderer_the_assignments_and_the_job_so_new_assignments_carry_it() {
        let (mut fleet, renderers, logs) = recording_fleet(&both_monitors());
        assert_eq!(fleet.job().expect("a job").settings.pause, PauseKind::Light);

        let told = fleet.apply_live(&ToRenderer::SetPauseLevel(PauseKind::Heavy), &renderers);

        assert_eq!(told, fleet.slots.active_slots());
        for slot in fleet.slots.active_slots() {
            assert_eq!(
                sent_to(&renderers, &logs, slot),
                vec![ToRenderer::SetPauseLevel(PauseKind::Heavy)],
                "slot {slot}"
            );
            assert_eq!(
                lock_assignments(&fleet.assignments)[&slot].settings.pause,
                PauseKind::Heavy,
                "a renderer that restarts later pauses at the new level, slot {slot}"
            );
        }
        assert_eq!(fleet.job().expect("a job").settings.pause, PauseKind::Heavy);
    }

    #[test]
    fn a_live_setting_with_no_connected_renderer_still_updates_the_assignments() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        lock(&renderers).connections.remove(&slot);

        let told = fleet.apply_live(&ToRenderer::SetLoop(false), &renderers);

        assert!(told.is_empty(), "nobody is connected to be told");
        assert!(!lock_assignments(&fleet.assignments)[&slot].settings.looping);
    }

    #[test]
    fn load_source_leaves_a_renderer_that_has_not_connected_to_read_the_new_assignment_at_its_hello() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        lock(&renderers).connections.remove(&slot);

        let job = use_job("C:/themes/new/video.mp4");
        fleet.put_everywhere(&job.folder(), &renderers);
        let told = fleet.load_source(job, &renderers);

        assert!(told.is_empty(), "nobody is connected to be told");
        assert_eq!(
            lock_assignments(&fleet.assignments)[&slot].source,
            "C:/themes/new/video.mp4"
        );
    }

    #[test]
    fn load_source_keeps_the_playback_settings_of_the_new_job_in_the_assignments() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let mut job = use_job("C:/themes/new/video.mp4");
        job.settings.looping = false;
        job.settings.stretch = Stretch::Fill;
        // The volume is the one the sound rules allow now (here the saved 100, nothing silences).
        let expected = job.settings;

        fleet.put_everywhere(&job.folder(), &renderers);
        fleet.load_source(job, &renderers);

        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert_eq!(lock_assignments(&fleet.assignments)[&slot].settings, expected);
    }

    /// D-31 gap 2: a Use in place hands the renderer the new theme's working copy (when the file exists) and folder.
    #[test]
    fn load_source_carries_the_new_themes_working_copy_and_folder() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        let dir = std::env::temp_dir().join(format!("sucrose-load-source-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let copy = dir.join("copy.json");
        std::fs::write(&copy, "{}").expect("a working copy");
        let mut with_copy = use_job("C:/themes/new/video.mp4");
        with_copy.properties = Some(copy.clone());

        fleet.put_everywhere(&with_copy.folder(), &renderers);
        fleet.load_source(with_copy.clone(), &renderers);
        // The copy file is gone: the same job now sends none.
        std::fs::remove_file(&copy).expect("the copy is removed");
        fleet.load_source(with_copy, &renderers);
        let sent = sent_to(&renderers, &logs, slot);
        let _ = std::fs::remove_dir_all(&dir);

        let fields = |message: &ToRenderer| match message {
            ToRenderer::LoadSource {
                properties, theme_dir, ..
            } => (properties.clone(), theme_dir.clone()),
            other => panic!("not a LoadSource: {other:?}"),
        };
        assert_eq!(sent.len(), 2);
        assert_eq!(
            fields(&sent[0]),
            (copy.to_str().map(str::to_owned), "C:/themes/new".to_owned()),
            "a job whose copy exists sends its path"
        );
        assert_eq!(
            fields(&sent[1]),
            (None, "C:/themes/new".to_owned()),
            "one without a copy sends none, with the folder"
        );
    }

    /// A recording fleet with one monitor whose job names a working copy that is not there yet; the stored assignment
    /// carries none. The scratch folder is removed by the caller.
    fn fleet_with_a_late_copy(tag: &str) -> (Fleet, SharedRenderers, u8, PathBuf, PathBuf) {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        let dir = std::env::temp_dir().join(format!("sucrose-late-copy-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let copy = dir.join("copy.json");
        for job in fleet.jobs.values_mut() {
            job.properties = Some(copy.clone());
        }
        assert_eq!(
            lock_assignments(&fleet.assignments)[&slot].properties,
            None,
            "the assignment was stored before the copy existed"
        );
        (fleet, renderers, slot, copy, dir)
    }

    /// WR-01: the copy the property host writes after a renderer's assignment was stored reaches the next respawn, and a
    /// copy that is deleted is gone from it.
    #[test]
    fn a_copy_made_after_the_assignment_reaches_the_next_respawn() {
        let (fleet, _renderers, slot, copy, dir) = fleet_with_a_late_copy("one");
        let copy_text = copy.to_str().map(str::to_owned);

        std::fs::write(&copy, "{}").expect("the copy is made");
        fleet.refresh_working_copies();
        let made = lock_assignments(&fleet.assignments)[&slot].properties.clone();
        std::fs::remove_file(&copy).expect("the copy is deleted");
        fleet.refresh_working_copies();
        let deleted = lock_assignments(&fleet.assignments)[&slot].properties.clone();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(made, copy_text, "the stored assignment has the copy after the refresh");
        assert_eq!(deleted, None, "a deleted copy is gone from the next respawn");
    }

    /// The refresh touches the working copy only: nothing else of a stored assignment moves, and a slot without a job
    /// keeps what it has.
    #[test]
    fn the_refresh_changes_nothing_but_the_working_copy_of_a_slot_with_a_job() {
        let (fleet, _renderers, slot, copy, dir) = fleet_with_a_late_copy("only");
        let orphan = Assignment {
            properties: Some("C:/kept/copy.json".to_owned()),
            ..lock_assignments(&fleet.assignments)[&slot].clone()
        };
        lock_assignments(&fleet.assignments).insert(60, orphan.clone());
        std::fs::write(&copy, "{}").expect("the copy is made");
        let before = lock_assignments(&fleet.assignments)[&slot].clone();

        fleet.refresh_working_copies();
        let after = lock_assignments(&fleet.assignments)[&slot].clone();
        let kept = lock_assignments(&fleet.assignments)[&60].clone();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(
            Assignment {
                properties: before.properties.clone(),
                ..after
            },
            before,
            "only the properties field differs"
        );
        assert_eq!(kept, orphan, "a slot with no job is left alone");
    }

    /// WR-01: the respawn paths the service can drive without a renderer process refresh the stored assignments before
    /// they spawn. The supervisor has begun its shutdown, so a spawn fails and nothing starts: what counts is the
    /// assignment read at a Hello, which the refresh sets before the spawn is tried. The restart after a renderer's exit
    /// (`supervisor.restart_after`) is in the service's main loop and is covered by the desktop test
    /// `a_restarted_renderer_starts_from_the_working_copy_made_after_its_start`; the flush and the property requests are
    /// in the main loop too and are covered by `a_copy_made_after_the_assignment_reaches_the_next_respawn`.
    #[test]
    fn each_respawn_path_refreshes_the_working_copy_first() {
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        supervisor.begin_shutdown();
        for path in ["respawn_closed", "shell_restarted", "revive_stopped"] {
            let (mut fleet, renderers, slot, copy, dir) = fleet_with_a_late_copy(path);
            std::fs::write(&copy, "{}").expect("the copy is made");
            let ctx = Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            };
            match path {
                "respawn_closed" => {
                    fleet.rule_closed.close(slot, true);
                    fleet.rule_closed.want_back(slot);
                    fleet.respawn_closed(&ctx);
                }
                "shell_restarted" => {
                    fleet.shell_restarted(&ctx);
                }
                _ => {
                    fleet.stopped.insert(slot);
                    fleet.revive_stopped(&supervisor);
                }
            }
            let stored = lock_assignments(&fleet.assignments)[&slot].properties.clone();
            let _ = std::fs::remove_dir_all(&dir);

            assert_eq!(stored, copy.to_str().map(str::to_owned), "{path} did not refresh first");
        }
    }

    /// The engines that restart on a Use (CEF, WebView2 and the built-in GIF renderer never load in place) hand the new
    /// renderer the new theme's working copy through the assignment it reads at its Hello.
    #[test]
    fn a_use_that_restarts_hands_the_new_renderer_the_new_themes_working_copy() {
        let dir = std::env::temp_dir().join(format!("sucrose-restart-copy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        let copy = dir.join("copy.json");
        std::fs::write(&copy, "{}").expect("a working copy");
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        let gif = Job {
            kind: WallpaperType::Gif,
            engine: EngineType::XavierLive,
            properties: Some(copy.clone()),
            ..use_job("C:/themes/anim/animation.gif")
        };
        let web = Job {
            properties: Some(copy.clone()),
            ..web_job()
        };

        let mut stored = Vec::new();
        for job in [gif, web] {
            assert!(
                !loads_in_place(EngineType::MpvPlayerLive, job.engine),
                "{:?}",
                job.engine
            );
            fleet.put_everywhere(&job.folder(), &renderers);
            let closed = fleet.restart_with(job, &renderers);
            assert_eq!(closed, [slot], "the renderer is closed to come back");
            stored.push(lock_assignments(&fleet.assignments)[&slot].properties.clone());
        }
        let _ = std::fs::remove_dir_all(&dir);

        let expected = copy.to_str().map(str::to_owned);
        assert_eq!(stored, [expected.clone(), expected]);
    }

    /// Media Foundation's player loads in place but has no property set, so a Use between two built-in video themes
    /// sends no working copy and the engine keeps the Unsupported default of `apply_theme_set`.
    #[test]
    fn the_built_in_video_player_gets_no_working_copy_on_a_use() {
        assert!(loads_in_place(EngineType::NebulaLive, EngineType::NebulaLive));
        assert_eq!(
            properties::kind_for(WallpaperType::Video, EngineId::BuiltInVideo, Path::new("C:/themes/new")),
            None,
            "the built-in video player has no property set"
        );
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        let job = Job {
            engine: EngineType::NebulaLive,
            ..use_job("C:/themes/new/video.mp4")
        };

        fleet.put_everywhere(&job.folder(), &renderers);
        fleet.load_source(job, &renderers);

        let sent = sent_to(&renderers, &logs, slot);
        assert_eq!(sent.len(), 1);
        let ToRenderer::LoadSource {
            properties, theme_dir, ..
        } = &sent[0]
        else {
            panic!("not a LoadSource: {:?}", sent[0]);
        };
        assert_eq!(*properties, None, "no working copy for an engine without a set");
        assert_eq!(theme_dir, "C:/themes/new");
    }

    #[test]
    fn the_restart_transition_closes_every_connected_renderer_and_wants_it_back() {
        let monitors = [
            monitor_at("D1", true, [0, 0, 100, 100]),
            monitor_at("D2", false, [100, 0, 200, 100]),
        ];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);

        let job = use_job("C:/themes/new/video.mp4");
        fleet.put_everywhere(&job.folder(), &renderers);
        let closed = fleet.restart_with(job, &renderers);

        assert_eq!(closed, fleet.slots.active_slots());
        for slot in fleet.slots.active_slots() {
            // sent_to would stop at the Close this very test looks for, so the log is read directly.
            let deadline = Instant::now() + Duration::from_secs(5);
            while logs[&slot].lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
                assert!(Instant::now() < deadline, "the Close of slot {slot} was not written");
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(
                *logs[&slot].lock().unwrap_or_else(PoisonError::into_inner),
                vec![ToRenderer::Close],
                "slot {slot}"
            );
            assert!(
                fleet.rule_closed.awaiting_exit(slot),
                "slot {slot} waits for its old renderer to end"
            );
            // The exit of the old renderer makes it ready to start again with the new assignment.
            assert!(fleet.rule_closed.note_exit(slot));
            assert_eq!(fleet.rule_closed.ready(), vec![slot]);
            fleet.rule_closed.forget(slot);
            assert_eq!(
                lock_assignments(&fleet.assignments)[&slot].source,
                "C:/themes/new/video.mp4"
            );
        }
    }

    #[test]
    fn a_restart_hands_the_new_engine_and_web_options_to_the_assignments_of_every_slot() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let mut job = web_job();
        job.web.allow_invalid_certificates = true;
        job.web.hardware_acceleration = false;
        job.web.user_agent = "Probe/1".to_owned();

        fleet.put_everywhere(&job.folder(), &renderers);
        fleet.restart_with(job, &renderers);

        let slot = fleet.slots.slot_of("D1").expect("a slot");
        let assignment = lock_assignments(&fleet.assignments)[&slot].clone();
        assert_eq!(assignment.engine, EngineType::CefSharpLive);
        assert!(
            assignment.web.allow_invalid_certificates,
            "a restarted renderer reads the saved switch"
        );
        assert!(!assignment.web.hardware_acceleration);
        assert_eq!(
            assignment.web.user_agent, "Probe/1",
            "a restart carries the user agent saved now"
        );
    }

    #[test]
    fn engines_running_pairs_each_running_slot_with_its_monitor_and_the_engine_of_the_job() {
        let fleet = fleet_of(&[("D1", true), ("D2", false), ("D3", false)], &[]);
        let slot_of = |id: &str| fleet.slots.slot_of(id).expect("a slot");

        let running = fleet.engines_running(&[slot_of("D1"), slot_of("D3"), 99]);

        assert_eq!(
            running,
            vec![
                ("D1".to_owned(), EngineType::MpvPlayerLive),
                ("D3".to_owned(), EngineType::MpvPlayerLive)
            ],
            "a slot without a monitor is left out"
        );
        assert!(fleet.engines_running(&[]).is_empty());
        let mut without_a_job = fleet_of(&[("D1", true)], &[]);
        without_a_job.jobs.clear();
        let slot = without_a_job.slots.slot_of("D1").expect("a slot");
        assert!(without_a_job.engines_running(&[slot]).is_empty());
    }

    #[test]
    fn open_devtools_goes_only_to_a_running_web_wallpaper_on_a_web_engine() {
        let mut slots = SlotMap::default();
        let d1 = slots.assign("D1").expect("a slot");
        let d3 = slots.assign("D3").expect("a slot");
        let web = Some((WallpaperType::Web, EngineType::CefSharpLive));

        assert_eq!(devtools_slot(web, &slots, &[d1, d3], "D3"), Some(d3));
        for kind in [WallpaperType::Url, WallpaperType::YouTube] {
            assert_eq!(
                devtools_slot(Some((kind, EngineType::WebViewLive)), &slots, &[d1], "D1"),
                Some(d1),
                "{kind:?} is a web wallpaper too"
            );
        }
        assert_eq!(devtools_slot(web, &slots, &[d1], "D3"), None, "no renderer runs on D3");
        assert_eq!(devtools_slot(web, &slots, &[d1], "D9"), None, "an unknown monitor");
        assert_eq!(devtools_slot(None, &slots, &[d1], "D1"), None, "nothing plays");
        let video = Some((WallpaperType::Video, EngineType::MpvPlayerLive));
        assert_eq!(
            devtools_slot(video, &slots, &[d1], "D1"),
            None,
            "a video has no developer tools"
        );
        let video_on_cef = Some((WallpaperType::Video, EngineType::CefSharpLive));
        assert_eq!(
            devtools_slot(video_on_cef, &slots, &[d1], "D1"),
            None,
            "only web wallpapers count"
        );
        let gif = Some((WallpaperType::Gif, EngineType::VexanaLive));
        assert_eq!(devtools_slot(gif, &slots, &[d1], "D1"), None);
    }

    #[test]
    fn a_restart_touches_only_the_wallpaper_on_a_listed_engine() {
        let cef = Some(EngineType::CefSharpLive);

        assert!(restart_affects(cef, &[EngineType::CefSharpLive]));
        assert!(restart_affects(
            cef,
            &[EngineType::WebViewLive, EngineType::CefSharpLive]
        ));
        assert!(!restart_affects(cef, &[EngineType::MpvPlayerLive]));
        assert!(!restart_affects(cef, &[]));
        assert!(!restart_affects(None, &[EngineType::CefSharpLive]));
    }

    #[test]
    fn a_restart_of_another_engine_closes_nothing_and_one_during_a_library_move_is_refused() {
        let monitors = [monitor_at("D1", true, [0, 0, 100, 100])];
        let (mut fleet, renderers, logs) = recording_fleet(&monitors);
        let host = SettingsHost::unsaved(Settings::default());

        // The job plays on mpv: a restart of the CEF wallpapers leaves it alone.
        let on = |listed: EngineType| move |_, engine| restart_affects(Some(engine), &[listed]);
        let untouched = restart_wallpapers(on(EngineType::CefSharpLive), &host, &mut fleet, None, &renderers);
        assert_eq!(untouched, Ok(0));
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        assert!(
            sent_to(&renderers, &logs, slot).is_empty(),
            "nothing was sent to the renderer"
        );
        assert!(!fleet.rule_closed.is_closed(slot));

        // Listed, but the library has no folder to build the job from.
        let no_library = restart_wallpapers(on(EngineType::MpvPlayerLive), &host, &mut fleet, None, &renderers);
        assert!(no_library.is_err());
        assert!(sent_to(&renderers, &logs, slot).is_empty());
    }

    #[test]
    fn a_restart_after_a_permission_takes_web_and_url_pages_and_leaves_a_library_move_alone() {
        use crate::permissions::takes_keys;

        let monitors = ["D1", "D2", "D3", "D4"].map(|id| monitor_at(id, id == "D1", [0, 0, 100, 100]));
        let (mut fleet, renderers, _logs) = recording_fleet(&monitors);
        let root = std::env::temp_dir().join(format!("sucrose-keys-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let themes = [
            (
                "D1",
                "web-page",
                2,
                "index.html",
                WallpaperType::Web,
                EngineType::CefSharpLive,
            ),
            (
                "D2",
                "url-page",
                1,
                "https://example.com/",
                WallpaperType::Url,
                EngineType::WebViewLive,
            ),
            (
                "D3",
                "youtube-page",
                4,
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                WallpaperType::YouTube,
                EngineType::CefSharpLive,
            ),
            (
                "D4",
                "video",
                3,
                "video.mp4",
                WallpaperType::Video,
                EngineType::MpvPlayerLive,
            ),
        ];
        for (monitor, folder, number, source, kind, engine) in themes {
            let dir = root.join("Library").join(folder);
            std::fs::create_dir_all(&dir).expect("the theme folder is made");
            let info = format!(
                r#"{{"AppVersion":"1.0.0.0","Title":"{folder}","Type":{number},"Source":"{source}","License":null}}"#
            );
            std::fs::write(dir.join("SucroseInfo.json"), info).expect("the info file is written");
            std::fs::write(dir.join("index.html"), b"<!doctype html>").expect("the page is written");
            std::fs::write(dir.join("video.mp4"), b"no real video").expect("the video is written");
            let mut job = fleet.job().expect("a job").clone();
            (job.theme_dir, job.kind, job.engine) = (dir.to_string_lossy().into_owned(), kind, engine);
            fleet.adopt_job(job);
            fleet.targets.insert(monitor.to_owned(), folder.to_owned());
        }
        let mut settings = Settings::default();
        settings.engine.web = EngineType::CefSharpLive;
        settings.engine.url = EngineType::WebViewLive;
        settings.engine.youtube = EngineType::CefSharpLive;
        settings.engine.video = EngineType::MpvPlayerLive;
        let host = SettingsHost::unsaved(settings);
        let closed = |fleet: &Fleet| {
            ["D1", "D2", "D3", "D4"].map(|id| {
                let slot = fleet.slots.slot_of(id).expect("a slot");
                fleet.rule_closed.is_closed(slot)
            })
        };

        // While the library moves nothing restarts, and nothing is kept for later: the move brings every renderer back.
        fleet.library_move = Some(a_move());
        let moving = restart_wallpapers(takes_keys, &host, &mut fleet, Some(&root), &renderers);
        assert_eq!(moving, Err(RESTART_BUSY.to_owned()));
        assert_eq!(closed(&fleet), [false; 4]);
        fleet.library_move = None;
        assert_eq!(closed(&fleet), [false; 4]);
        assert!(!fleet.rule_closed.any_awaiting());

        let restarted = restart_wallpapers(takes_keys, &host, &mut fleet, Some(&root), &renderers);
        assert_eq!(restarted, Ok(2));
        assert_eq!(closed(&fleet), [true, true, false, false]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_use_transition_is_the_one_that_keeps_the_renderers_running() {
        assert_eq!(USE_TRANSITION, UseTransition::LoadSource);
    }

    #[test]
    fn the_runtime_state_names_the_active_condition_and_forgets_it_after_the_recovery() {
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        let host = SettingsHost::unsaved(sucrose_config::model::Settings::default());
        let mut fleet = fleet_of(&[("D1", true)], &[]);

        assert_eq!(current_runtime(&host, &fleet, &supervisor, false).rule_condition, None);

        fleet.governor = Some(triggered(PerformanceType::Pause, &["D1"]));
        let runtime = current_runtime(&host, &fleet, &supervisor, false);

        assert_eq!(runtime.rule, RuleState::Paused);
        assert_eq!(runtime.rule_condition, Some(RuleCondition::FullScreen));

        let all = vec!["D1".to_owned()];
        if let Some(governor) = fleet.governor.as_mut() {
            for _ in 0..10 {
                governor.evaluate(&Signals::default(), &all, true);
            }
        }
        let runtime = current_runtime(&host, &fleet, &supervisor, false);

        assert_eq!(runtime.rule, RuleState::None);
        assert_eq!(runtime.rule_condition, None);
    }

    #[test]
    fn the_rule_state_is_none_without_a_governor_or_while_it_is_quiet() {
        let mut fleet = fleet_of(&[("D1", true)], &[]);
        assert_eq!(fleet.rule_state(), RuleState::None);

        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));

        assert_eq!(fleet.rule_state(), RuleState::None);
    }

    #[test]
    fn the_rule_state_reads_paused_and_closed_from_the_governor() {
        for (action, expected) in [
            (PerformanceType::Pause, RuleState::Paused),
            (PerformanceType::Close, RuleState::Closed),
        ] {
            let mut fleet = fleet_of(&[("D1", true)], &[]);
            fleet.governor = Some(triggered(action, &["D1"]));

            assert_eq!(fleet.rule_state(), expected, "{action:?}");
        }
    }

    /// Every rule Resume with the counter on: a test arms only the rules it names.
    fn all_resume() -> Backgroundog {
        Backgroundog {
            performance_counter: true,
            lock_performance: PerformanceType::Resume,
            focus_performance: PerformanceType::Resume,
            sleep_performance: PerformanceType::Resume,
            memory_performance: PerformanceType::Resume,
            remote_performance: PerformanceType::Resume,
            battery_performance: PerformanceType::Resume,
            console_performance: PerformanceType::Resume,
            graphic_performance: PerformanceType::Resume,
            network_performance: PerformanceType::Resume,
            session_performance: PerformanceType::Resume,
            virtual_performance: PerformanceType::Resume,
            processor_performance: PerformanceType::Resume,
            fullscreen: PerformanceType::Resume,
            screen_saver_performance: PerformanceType::Resume,
            battery_saver_performance: PerformanceType::Resume,
            ..Backgroundog::default()
        }
    }

    #[test]
    fn the_signal_worker_exists_only_while_remote_or_virtual_is_armed_and_looks_only_at_the_armed_lists() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none(), "no governor, no worker");

        // A rule that needs no process list starts none.
        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none());

        let remote = Backgroundog {
            remote_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&remote)));
        fleet.sync_signal_worker(false);
        assert_eq!(
            fleet.signal_worker.as_ref().map(SignalWorker::wants),
            Some(Wants {
                remote_tool: true,
                virtual_app: false,
                ..Wants::default()
            })
        );

        let both = Backgroundog {
            virtual_performance: PerformanceType::Close,
            ..remote
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&both)));
        fleet.sync_signal_worker(false);
        assert_eq!(
            fleet.signal_worker.as_ref().map(SignalWorker::wants),
            Some(Wants {
                remote_tool: true,
                virtual_app: true,
                ..Wants::default()
            })
        );

        fleet.sync_signal_worker(true);
        assert!(fleet.signal_worker.is_none(), "quitting ends the worker");
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_some());
        fleet.governor = None;
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none(), "no governor, no worker");
        assert!(!fleet.event_signals.remote_tool && !fleet.event_signals.virtual_app);
    }

    #[test]
    fn the_signal_worker_reads_the_processor_and_graphics_loads_only_while_their_rules_are_armed() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let adapter = GraphicTarget {
            name: "Test GPU".to_owned(),
            luid: "0x00000000_0x00000001".to_owned(),
            vendor_id: 0x10DE,
        };

        let processor = Backgroundog {
            processor_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&processor)));
        fleet.sync_signal_worker(false);
        assert_eq!(
            fleet.signal_worker.as_ref().map(SignalWorker::wants),
            Some(Wants {
                processor: true,
                ..Wants::default()
            })
        );

        // The graphics rule with no adapter resolved reads nothing: no worker for it.
        let graphic = Backgroundog {
            graphic_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&graphic)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none());

        fleet.graphic_target = Some(adapter.clone());
        fleet.sync_signal_worker(false);
        assert_eq!(
            fleet.signal_worker.as_ref().map(SignalWorker::wants),
            Some(Wants {
                graphic: Some(adapter),
                ..Wants::default()
            })
        );

        // A rule that is not armed reads nothing, whatever adapter is resolved.
        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none());
        assert!(fleet.event_signals.cpu_load.is_none() && fleet.event_signals.gpu_load.is_none());
    }

    #[test]
    fn the_signal_worker_reads_the_power_state_only_while_a_battery_rule_is_armed() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        for (battery, saver) in [(true, false), (false, true), (true, true)] {
            let rules = Backgroundog {
                battery_performance: if battery {
                    PerformanceType::Pause
                } else {
                    PerformanceType::Resume
                },
                battery_saver_performance: if saver {
                    PerformanceType::Close
                } else {
                    PerformanceType::Resume
                },
                ..all_resume()
            };
            fleet.governor = Some(Governor::new(RuleSet::from_settings(&rules)));
            fleet.sync_signal_worker(false);
            assert_eq!(
                fleet.signal_worker.as_ref().map(SignalWorker::wants),
                Some(Wants {
                    power: true,
                    ..Wants::default()
                }),
                "battery {battery} saver {saver}"
            );
        }

        // Another rule reads no power state, and a worker that only read it is gone.
        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none());
        assert!(fleet.event_signals.power.is_none());
    }

    /// A platform that lists the given graphics adapters.
    struct AdaptersFake(Vec<sucrose_platform::GpuAdapter>);

    impl sucrose_platform::Platform for AdaptersFake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities::default()
        }

        fn gpu_adapters(&self) -> Vec<sucrose_platform::GpuAdapter> {
            self.0.clone()
        }
    }

    fn gpu(name: &str, luid: &str, vendor_id: u32) -> sucrose_platform::GpuAdapter {
        sucrose_platform::GpuAdapter {
            name: name.to_owned(),
            luid: luid.to_owned(),
            dedicated_video_memory_mb: 1024,
            vendor_id,
        }
    }

    #[test]
    fn the_graphics_adapter_is_resolved_while_the_rule_is_armed_and_an_unknown_one_is_replaced_and_saved() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let platform = AdaptersFake(vec![
            gpu("Basic Render", "0x0_0x1", 0x1414),
            gpu("Real GPU", "0x0_0x2", 0x10DE),
        ]);
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-graphic-adapter", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);
        let data = DataSettings::default();
        let mut portals = PortalRegistry::default();
        let mut resolved = None;
        let mut sync = |fleet: &mut Fleet, host: &mut SettingsHost, quitting: bool| {
            sync_graphic_adapter(&mut resolved, fleet, host, &platform, &data, &mut portals, quitting);
        };

        // Not armed: nothing is resolved and nothing is saved.
        sync(&mut fleet, &mut host, false);
        assert!(fleet.graphic_target.is_none());
        assert_eq!(host.settings().backgroundog.graphic_adapter, "");

        // Armed with an empty setting: the first hardware adapter is measured and saved.
        let graphic = Backgroundog {
            graphic_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&graphic)));
        sync(&mut fleet, &mut host, false);
        assert_eq!(
            fleet.graphic_target.as_ref().map(|target| target.name.as_str()),
            Some("Real GPU")
        );
        assert_eq!(host.settings().backgroundog.graphic_adapter, "Real GPU");

        // A stored adapter the machine has is kept, software or not.
        host.apply(SettingChange::GraphicAdapter("Basic Render".to_owned()))
            .expect("a valid adapter name");
        sync(&mut fleet, &mut host, false);
        assert_eq!(
            fleet.graphic_target.as_ref().map(|target| target.name.as_str()),
            Some("Basic Render")
        );
        assert_eq!(host.settings().backgroundog.graphic_adapter, "Basic Render");

        // An adapter that is gone is replaced again.
        host.apply(SettingChange::GraphicAdapter("Unplugged GPU".to_owned()))
            .expect("a valid adapter name");
        sync(&mut fleet, &mut host, false);
        assert_eq!(host.settings().backgroundog.graphic_adapter, "Real GPU");

        // While the service quits nothing is measured.
        sync(&mut fleet, &mut host, true);
        assert!(fleet.graphic_target.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_adapter_lists_leave_out_the_software_renderer_and_save_an_auto_filled_selection() {
        let platform = AdaptersFake(vec![
            gpu("Basic Render", "0x0_0x1", 0x1414),
            gpu("Real GPU", "0x0_0x2", 0x10DE),
        ]);
        let list = || vec!["Ethernet".to_owned(), "Wi-Fi".to_owned()];
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-adapter-lists", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);

        // Nothing stored: both first adapters are chosen and saved, and the Portal hears of the saves before the lists.
        // macOS shows the network adapter it follows and saves none.
        let followed = sucrose_sysinfo::SAMPLER_FINDS_ADAPTER;
        let events = adapters_events(&mut host, &platform, &list);
        let mut wanted = vec![PortalEvent::Changed(SettingChange::GraphicAdapter(
            "Real GPU".to_owned(),
        ))];
        if !followed {
            wanted.push(PortalEvent::Changed(SettingChange::NetworkAdapter(
                "Ethernet".to_owned(),
            )));
        }
        wanted.push(PortalEvent::Adapters {
            graphics: vec!["Real GPU".to_owned()],
            network: list(),
            graphic_selected: "Real GPU".to_owned(),
            network_selected: "Ethernet".to_owned(),
        });
        assert_eq!(events, wanted);
        assert_eq!(host.settings().backgroundog.graphic_adapter, "Real GPU");
        assert_eq!(
            host.settings().backgroundog.network_adapter,
            if followed { "" } else { "Ethernet" }
        );

        // A stored selection the machine has is kept and nothing is saved.
        host.apply(SettingChange::NetworkAdapter("Wi-Fi".to_owned()))
            .expect("a valid adapter name");
        let events = adapters_events(&mut host, &platform, &list);
        assert_eq!(events.len(), 1);
        assert!(matches!(
            &events[0],
            PortalEvent::Adapters { network_selected, graphic_selected, .. }
                if network_selected == "Wi-Fi" && graphic_selected == "Real GPU"
        ));

        // A machine without adapters answers with empty lists and saves nothing.
        let bare = AdaptersFake(Vec::new());
        let events = adapters_events(&mut host, &bare, &Vec::new);
        assert!(matches!(
            events.last(),
            Some(PortalEvent::Adapters { graphics, network, graphic_selected, network_selected })
                if graphics.is_empty() && network.is_empty() && graphic_selected.is_empty() && network_selected.is_empty()
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_network_adapter_is_resolved_while_the_rule_is_armed_and_an_unknown_one_is_replaced_and_saved() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let list = || vec!["Ethernet".to_owned(), "Wi-Fi".to_owned()];
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-network-adapter", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);
        let data = DataSettings::default();
        let mut portals = PortalRegistry::default();
        let mut resolved = None;
        let mut sync = |fleet: &mut Fleet, host: &mut SettingsHost, quitting: bool| {
            sync_network_adapter(&mut resolved, fleet, host, &data, &mut portals, quitting, Some(&list));
        };

        // Not armed: nothing is resolved and nothing is saved.
        sync(&mut fleet, &mut host, false);
        assert!(fleet.network_target.is_none());
        assert_eq!(host.settings().backgroundog.network_adapter, "");

        // Armed with an empty setting: the first adapter is measured and saved; the ping is on at the default 100 ms.
        let network = Backgroundog {
            network_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&network)));
        sync(&mut fleet, &mut host, false);
        assert_eq!(
            fleet.network_target,
            Some(NetworkTarget {
                adapter: Some("Ethernet".to_owned()),
                ping_host: Some(host.settings().backgroundog.ping_type.clone()),
            })
        );
        // macOS never saves the first one (and never lists here, see the next test).
        let saved = if sucrose_sysinfo::SAMPLER_FINDS_ADAPTER {
            ["", "Unplugged"]
        } else {
            ["Ethernet", "Ethernet"]
        };
        assert_eq!(host.settings().backgroundog.network_adapter, saved[0]);

        // A stored adapter the machine lists is kept.
        host.apply(SettingChange::NetworkAdapter("Wi-Fi".to_owned()))
            .expect("a valid adapter name");
        sync(&mut fleet, &mut host, false);
        assert_eq!(
            fleet
                .network_target
                .as_ref()
                .and_then(|target| target.adapter.as_deref()),
            Some("Wi-Fi")
        );
        assert_eq!(host.settings().backgroundog.network_adapter, "Wi-Fi");

        // An adapter that is gone is replaced again.
        host.apply(SettingChange::NetworkAdapter("Unplugged".to_owned()))
            .expect("a valid adapter name");
        sync(&mut fleet, &mut host, false);
        assert_eq!(host.settings().backgroundog.network_adapter, saved[1]);
        assert_eq!(
            fleet
                .network_target
                .as_ref()
                .and_then(|target| target.adapter.as_deref()),
            Some("Ethernet")
        );

        // A ping threshold of 0 pings nothing, and the target follows the setting at once.
        host.apply(SettingChange::PingValue(0)).expect("a valid ping value");
        sync(&mut fleet, &mut host, false);
        assert_eq!(
            fleet.network_target.as_ref().map(|target| target.ping_host.clone()),
            Some(None)
        );

        // While the service quits nothing is measured.
        sync(&mut fleet, &mut host, true);
        assert!(fleet.network_target.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sampler_that_finds_the_adapter_gets_the_stored_name_and_nothing_is_saved() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-network-follow", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);
        let data = DataSettings::default();
        let mut portals = PortalRegistry::default();
        let mut resolved = None;
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&Backgroundog {
            network_performance: PerformanceType::Pause,
            ..all_resume()
        })));

        for stored in ["", "Wi-Fi (en0)", "Unplugged (en7)"] {
            host.apply(SettingChange::NetworkAdapter(stored.to_owned()))
                .expect("a valid adapter name");
            sync_network_adapter(&mut resolved, &mut fleet, &mut host, &data, &mut portals, false, None);
            assert_eq!(
                fleet.network_target,
                Some(NetworkTarget {
                    adapter: Some(stored.to_owned()),
                    ping_host: Some(host.settings().backgroundog.ping_type.clone()),
                })
            );
            assert_eq!(host.settings().backgroundog.network_adapter, stored);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_signal_worker_reads_the_network_only_while_its_rule_is_armed_and_an_adapter_is_resolved() {
        let (mut fleet, _renderers, _logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        let network = Backgroundog {
            network_performance: PerformanceType::Pause,
            ..all_resume()
        };
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&network)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none(), "no adapter resolved, nothing to read");

        let target = NetworkTarget {
            adapter: Some("Ethernet".to_owned()),
            ping_host: None,
        };
        fleet.network_target = Some(target.clone());
        fleet.sync_signal_worker(false);
        assert_eq!(
            fleet.signal_worker.as_ref().map(SignalWorker::wants),
            Some(Wants {
                network: Some(target),
                ..Wants::default()
            })
        );

        fleet.governor = Some(Governor::new(fullscreen_rules(PerformanceType::Pause)));
        fleet.sync_signal_worker(false);
        assert!(fleet.signal_worker.is_none(), "a rule that is not armed reads nothing");
        assert!(fleet.event_signals.network.is_none());
    }

    /// A one-monitor recording fleet with a governor for `settings`, and what is needed to feed it events.
    fn session_fleet(settings: Backgroundog) -> (Fleet, SharedRenderers, SentLogs, Arc<Supervisor>) {
        let (mut fleet, renderers, logs) = recording_fleet(&[monitor_at("D1", true, [0, 0, 1920, 1080])]);
        fleet.governor = Some(Governor::new(RuleSet::from_settings(&settings)));
        let supervisor = Supervisor::new(|_| {}).expect("the job object is created");
        // A spawn would fail instead of starting a process: what counts is that a slot is wanted back.
        supervisor.begin_shutdown();
        (fleet, renderers, logs, supervisor)
    }

    #[test]
    fn a_locked_session_pauses_the_renderers_and_the_unlock_resumes_them() {
        let (mut fleet, renderers, logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of("D1").expect("a slot");

        fleet.session_event(SessionEvent::Locked, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule_state(), RuleState::Paused);
        assert_eq!(fleet.rule(), Some((RuleCondition::Lock, PerformanceType::Pause)));

        fleet.session_event(SessionEvent::Unlocked, platform.as_ref(), &ctx);
        assert_eq!(
            sent_to(&renderers, &logs, slot),
            [ToRenderer::Pause(true), ToRenderer::Pause(false)]
        );
        assert_eq!(fleet.rule_state(), RuleState::None);
    }

    #[test]
    fn a_lock_user_switch_and_log_off_with_close_close_the_wallpaper_and_the_way_back_wants_it_again() {
        for (event, back, condition) in [
            (SessionEvent::Locked, SessionEvent::Unlocked, RuleCondition::Lock),
            (
                SessionEvent::ConsoleDisconnected,
                SessionEvent::ConsoleConnected,
                RuleCondition::Console,
            ),
            (SessionEvent::LoggedOff, SessionEvent::LoggedOn, RuleCondition::Session),
        ] {
            let mut settings = all_resume();
            match condition {
                RuleCondition::Lock => settings.lock_performance = PerformanceType::Close,
                RuleCondition::Console => settings.console_performance = PerformanceType::Close,
                _ => settings.session_performance = PerformanceType::Close,
            }
            let (mut fleet, renderers, _logs, supervisor) = session_fleet(settings);
            let platform = sucrose_platform::current();
            let ctx = Ctx {
                supervisor: &supervisor,
                renderers: &renderers,
            };

            fleet.session_event(event, platform.as_ref(), &ctx);
            assert_eq!(fleet.rule_state(), RuleState::Closed, "{event:?}");
            assert!(
                fleet.governor.as_ref().is_some_and(|governor| governor.closes("D1")),
                "{event:?}: the monitor stays closed while the rule holds"
            );

            fleet.session_event(back, platform.as_ref(), &ctx);
            assert_eq!(fleet.rule_state(), RuleState::None, "{back:?}");
        }
    }

    #[test]
    fn a_log_off_that_arrives_while_another_rule_holds_the_wallpaper_waits_for_that_rule() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            session_performance: PerformanceType::Close,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.session_event(SessionEvent::Locked, platform.as_ref(), &ctx);
        fleet.session_event(SessionEvent::LoggedOff, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule(), Some((RuleCondition::Lock, PerformanceType::Pause)));

        // The lock lets go; the log off is still true and takes over on the next evaluation.
        fleet.session_event(SessionEvent::Unlocked, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule_state(), RuleState::None);
        fleet.session_event(SessionEvent::LoggedOff, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule(), Some((RuleCondition::Session, PerformanceType::Close)));
    }

    #[test]
    fn a_tick_keeps_a_locked_session_locked() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.session_event(SessionEvent::Locked, platform.as_ref(), &ctx);

        for _ in 0..10 {
            fleet.governor_tick(platform.as_ref(), &ctx);
        }

        assert_eq!(
            fleet.rule_state(),
            RuleState::Paused,
            "the tick starts from what the events said"
        );
    }

    #[test]
    fn sleep_with_close_closes_at_the_suspend_and_the_resume_brings_the_wallpaper_back() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            sleep_performance: PerformanceType::Close,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.power_event(PowerEvent::Suspend, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule_state(), RuleState::Closed);
        assert_eq!(fleet.rule(), Some((RuleCondition::Sleep, PerformanceType::Close)));

        fleet.power_event(PowerEvent::Resume, platform.as_ref(), &ctx);
        assert_eq!(fleet.rule_state(), RuleState::None);
    }

    #[test]
    fn sleep_with_pause_queues_the_pause_without_waiting_and_the_resume_undoes_it() {
        let (mut fleet, renderers, logs, supervisor) = session_fleet(Backgroundog {
            sleep_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of("D1").expect("a slot");

        let started = Instant::now();
        fleet.power_event(PowerEvent::Suspend, platform.as_ref(), &ctx);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "the suspend is not held back"
        );
        assert_eq!(fleet.rule_state(), RuleState::Paused);

        fleet.power_event(PowerEvent::Resume, platform.as_ref(), &ctx);
        assert_eq!(
            sent_to(&renderers, &logs, slot),
            [ToRenderer::Pause(true), ToRenderer::Pause(false)]
        );
    }

    #[test]
    fn a_repeated_resume_changes_nothing() {
        let (mut fleet, renderers, logs, supervisor) = session_fleet(Backgroundog {
            sleep_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        let slot = fleet.slots.slot_of("D1").expect("a slot");
        fleet.power_event(PowerEvent::Suspend, platform.as_ref(), &ctx);

        fleet.power_event(PowerEvent::Resume, platform.as_ref(), &ctx);
        fleet.power_event(PowerEvent::Resume, platform.as_ref(), &ctx);

        assert_eq!(
            sent_to(&renderers, &logs, slot),
            [ToRenderer::Pause(true), ToRenderer::Pause(false)]
        );
    }

    /// A platform that reports a session which is locked when the rules start.
    struct LockedSession;

    impl sucrose_platform::Platform for LockedSession {
        fn name(&self) -> &'static str {
            "test"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities {
                performance_signals: true,
                ..sucrose_platform::Capabilities::default()
            }
        }

        fn session_snapshot(&self) -> Option<sucrose_platform::SessionSnapshot> {
            Some(sucrose_platform::SessionSnapshot {
                locked: true,
                console_connected: false,
                remote: true,
            })
        }
    }

    #[test]
    fn the_session_state_at_start_is_read_once_and_a_session_that_starts_locked_acts() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };

        fleet.read_session(&LockedSession);

        assert!(fleet.event_signals.locked);
        assert!(!fleet.event_signals.console_connected);
        assert!(fleet.event_signals.remote_session);
        assert!(fleet.event_signals.logged_on);
        assert!(!fleet.event_signals.asleep);
        // The first event evaluation acts on what was read.
        fleet.governor_event(&LockedSession, &ctx);
        assert_eq!(fleet.rule(), Some((RuleCondition::Lock, PerformanceType::Pause)));
    }

    #[test]
    fn the_loop_inputs_follow_the_armed_rules_and_event_only_rules_have_no_timer() {
        let maintainers = Governor::new(RuleSet::from_settings(&Backgroundog {
            lock_performance: PerformanceType::Close,
            sleep_performance: PerformanceType::Close,
            console_performance: PerformanceType::Close,
            session_performance: PerformanceType::Close,
            screen_saver_performance: PerformanceType::Pause,
            ..all_resume()
        }));
        assert_eq!(
            input_wish(Some(&maintainers), true, false),
            InputWish {
                timer: true,
                session: true,
                power: true
            },
            "the screen saver is the only sampled rule"
        );
        assert_eq!(
            input_wish(Some(&maintainers), false, false),
            InputWish::default(),
            "no OS support: nothing is registered and the unreadable screen saver needs no timer"
        );
        assert_eq!(
            input_wish(Some(&maintainers), true, true),
            InputWish::default(),
            "quitting"
        );
        assert_eq!(input_wish(None, true, false), InputWish::default(), "no governor");

        let events_only = Governor::new(RuleSet::from_settings(&Backgroundog {
            lock_performance: PerformanceType::Pause,
            sleep_performance: PerformanceType::Pause,
            ..all_resume()
        }));
        assert_eq!(
            input_wish(Some(&events_only), true, false),
            InputWish {
                timer: false,
                session: true,
                power: true
            }
        );

        let power_only = Governor::new(RuleSet::from_settings(&Backgroundog {
            sleep_performance: PerformanceType::Pause,
            ..all_resume()
        }));
        assert_eq!(
            input_wish(Some(&power_only), true, false),
            InputWish {
                timer: false,
                session: false,
                power: true
            }
        );
    }

    #[test]
    fn a_rule_that_holds_keeps_the_timer_so_it_recovers_even_after_it_was_set_to_resume() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.session_event(SessionEvent::Locked, platform.as_ref(), &ctx);
        assert!(
            input_wish(fleet.governor.as_ref(), true, false).timer,
            "the active rule needs the tick"
        );

        // The user sets the rule to Resume while it holds: the governor stays until it recovers.
        let timer = fleet.performance_changed(
            RuleSet::from_settings(&all_resume()),
            PauseKind::Light,
            platform.as_ref(),
            &ctx,
        );
        assert_eq!(timer, GovernorTimer::Keep);
        assert!(input_wish(fleet.governor.as_ref(), true, false).timer);

        fleet.session_event(SessionEvent::Unlocked, platform.as_ref(), &ctx);
        fleet.governor_tick(platform.as_ref(), &ctx);
        assert!(fleet.governor.is_none(), "the idle governor removes itself in the tick");
        assert_eq!(input_wish(fleet.governor.as_ref(), true, false), InputWish::default());
    }

    #[test]
    fn a_session_event_during_a_library_move_is_remembered_and_not_acted_on() {
        let (mut fleet, renderers, _logs, supervisor) = session_fleet(Backgroundog {
            lock_performance: PerformanceType::Pause,
            ..all_resume()
        });
        let platform = sucrose_platform::current();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        fleet.library_move = Some(a_move());

        fleet.session_event(SessionEvent::Locked, platform.as_ref(), &ctx);

        assert!(fleet.event_signals.locked, "remembered for the next evaluation");
        assert_eq!(fleet.rule_state(), RuleState::None);
    }

    #[test]
    fn a_portal_that_leaves_always_rechecks_the_exit_rule() {
        assert_eq!(
            portal_gone_effect(true),
            PortalGoneEffect {
                check_exit: true,
                tell_closing: true
            }
        );
        assert_eq!(
            portal_gone_effect(false),
            PortalGoneEffect {
                check_exit: true,
                tell_closing: false
            },
            "a Portal that was never registered cannot keep the service alive either, but the closing sequence does not wait for it"
        );
    }

    /// The connection of a Portal whose events are recorded instead of written to a pipe.
    fn recorded_portal() -> (PortalLink, Arc<Mutex<Vec<PortalEvent>>>) {
        let written = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&written);
        let link = PortalLink::start("test-portal-writer".to_owned(), 1, 1, move |event| {
            record.lock().unwrap_or_else(PoisonError::into_inner).push(event);
            true
        })
        .expect("the writer thread starts");
        (link, written)
    }

    /// Registers `link` as the service does when a Portal connects; the event it is welcomed with stands in for the
    /// Welcome.
    fn admit_recorded(registry: &mut PortalRegistry, link: PortalLink) {
        let admission = registry.admit(link, sucrose_ipc::portal::PORTAL_PROTOCOL_VERSION, false, || {
            PortalEvent::Focus { page: None }
        });
        assert_eq!(admission, PortalAdmission::Register);
    }

    /// A registry with one Portal whose events are recorded; the first recorded event is its Welcome stand-in.
    fn registry_with_a_portal() -> (PortalRegistry, Arc<Mutex<Vec<PortalEvent>>>) {
        let (link, written) = recorded_portal();
        let mut registry = PortalRegistry::default();
        admit_recorded(&mut registry, link);
        (registry, written)
    }

    /// The first `count` events written to a recorded Portal and whatever came after them: it waits for `count` and then
    /// a moment longer, in which an event that must not exist would show up.
    fn written_to(written: &Mutex<Vec<PortalEvent>>, count: usize) -> Vec<PortalEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        while written.lock().unwrap_or_else(PoisonError::into_inner).len() < count {
            assert!(Instant::now() < deadline, "the events were not written");
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(100));
        written.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    #[test]
    fn a_portal_is_told_the_permissions_after_its_welcome_and_never_where_the_os_asks_nothing() {
        let (mut portals, written) = registry_with_a_portal();
        let welcome = PortalEvent::Focus { page: None };
        let mut board = PermissionBoard::default();
        let mut last = None;
        let empty = PermissionsView::default();
        let refused = PermissionsView {
            causes: vec![PermissionCause::SystemAudioDenied],
        };

        assert!(
            !publish_permissions(&mut portals, &mut last, board.view(true)),
            "nothing was told yet"
        );
        board.set_listening(true);
        board.set_audio(Some(PermissionState::Granted));
        assert!(publish_permissions(&mut portals, &mut last, board.view(true)));
        assert!(
            !publish_permissions(&mut portals, &mut last, board.view(true)),
            "no change"
        );
        board.set_audio(Some(PermissionState::Denied));
        assert!(publish_permissions(&mut portals, &mut last, board.view(true)));
        // The theme ends: the cause goes, and the view without one is told.
        board.set_listening(false);
        assert!(publish_permissions(&mut portals, &mut last, board.view(true)));
        assert!(
            !publish_permissions(&mut portals, &mut last, board.view(false)),
            "an OS that asks nothing"
        );
        let told = [empty.clone(), refused, empty.clone()].map(PortalEvent::Permissions);
        assert_eq!(written_to(&written, 4), [vec![welcome.clone()], told.to_vec()].concat());

        // A Portal that registers is told the view once after its Welcome.
        let (mut portals, written) = registry_with_a_portal();
        let mut last = None;
        assert!(publish_permissions(&mut portals, &mut last, board.view(true)));
        assert!(!publish_permissions(&mut portals, &mut last, board.view(true)));
        assert_eq!(written_to(&written, 2), [welcome, PortalEvent::Permissions(empty)]);

        // Where the OS asks nothing, nothing is ever sent.
        let (mut portals, written) = registry_with_a_portal();
        let mut last = None;
        assert!(!publish_permissions(&mut portals, &mut last, board.view(false)));
        assert_eq!(written_to(&written, 1).len(), 1);
    }

    #[test]
    fn a_move_that_macos_stopped_ends_as_a_refusal_of_the_folder() {
        let failure = |refused| MoveFailure {
            reason: "a file could not be copied to the new folder: (os error 1)".to_owned(),
            refused,
        };

        assert_eq!(failed_move(failure(true)), MoveOutcome::Refused(MoveRefusal::Denied));
        assert_eq!(
            failed_move(failure(false)),
            MoveOutcome::Failed {
                reason: failure(false).reason
            }
        );
    }

    #[test]
    fn a_blocked_wallpaper_is_told_once_and_to_a_portal_that_comes_later() {
        const PANEL: &str = "http://192.168.1.10:8123/lovelace";
        let welcome = PortalEvent::Focus { page: None };
        let told = [welcome.clone(), PortalEvent::LocalNetworkBlocked];
        let (mut portals, written) = registry_with_a_portal();
        let mut looks = LocalNetworkLooks::default();

        let (look, host, port) = looks
            .started(0, 10, PANEL)
            .expect("a home network address is looked at");
        assert_eq!((host.as_str(), port), ("192.168.1.10", 8123));
        assert_eq!(looks.started(0, 10, PANEL), None, "once for a start");
        assert_eq!(
            looks.started(1, 11, PANEL),
            None,
            "a second monitor waits for the same look"
        );
        assert_eq!(looks.started(2, 12, "https://example.com/"), None);
        assert_eq!(looks.started(3, 13, "/themes/page/index.html"), None);
        looks.greet(&mut portals);
        looks.answered(look, true, &mut portals);
        looks.answered(look, true, &mut portals);
        assert_eq!(written_to(&written, 2), told);

        // A Portal that comes later is told after its Welcome, while the wallpaper runs.
        let (mut later, written) = registry_with_a_portal();
        looks.retain(|slot, _| (slot <= 1).then_some(PANEL));
        looks.greet(&mut later);
        assert_eq!(written_to(&written, 2), told);

        // The wallpaper changes: nothing is kept.
        looks.retain(|_, _| Some("https://example.com/"));
        assert!(looks.is_empty());
        let (mut after, written) = registry_with_a_portal();
        looks.greet(&mut after);
        assert_eq!(written_to(&written, 1), std::slice::from_ref(&welcome));

        // A new start is looked at again. An answer for a wallpaper that is gone tells nobody, as "not blocked" does.
        let (mut portals, written) = registry_with_a_portal();
        let (gone, ..) = looks.started(0, 20, PANEL).expect("another start");
        looks.retain(|_, _| None);
        looks.answered(gone, true, &mut portals);
        let (open, ..) = looks.started(0, 21, PANEL).expect("another start");
        looks.answered(open, false, &mut portals);
        looks.greet(&mut portals);
        assert_eq!(written_to(&written, 1), std::slice::from_ref(&welcome));

        // The renderer of a slot that starts again is looked at again, whatever was said before.
        let (again, ..) = looks.started(0, 22, PANEL).expect("the renderer started again");
        looks.answered(again, true, &mut portals);
        assert_eq!(written_to(&written, 2), told);
    }

    fn open_editor(monitor: &str) -> PortalEvent {
        PortalEvent::OpenEditor {
            monitor_id: monitor.to_owned(),
        }
    }

    #[test]
    fn a_reopen_opens_the_portal_like_a_second_start() {
        let now = Instant::now();
        let mut portals = PortalRegistry::default();
        // What a second `sucrose` does without a page.
        let (mut second, mut launched) = (None, Vec::new());
        let answer = launch_portal(None, false, &mut portals, &mut second, now, |page| {
            launched.push(page);
            Ok(())
        });
        assert_eq!(answer, LaunchReply::Opened);

        let (mut spawned, mut reopened) = (None, Vec::new());
        reopen_portal(false, &mut portals, &mut spawned, now, |page| {
            reopened.push(page);
            Ok(())
        });
        assert_eq!(reopened, [None]);
        assert_eq!((reopened, spawned), (launched, second));
        assert_eq!(spawned, Some(now));
        // While that Portal starts, the app opened once more starts no second one.
        reopen_portal(false, &mut portals, &mut spawned, now + Duration::from_secs(1), |_| {
            panic!("a second Portal was started")
        });
        assert_eq!(spawned, Some(now));

        // A Portal that cannot be started leaves nothing pending, so the next reopen tries again.
        let mut failed = None;
        reopen_portal(false, &mut portals, &mut failed, now, |_| {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        });
        assert_eq!(failed, None);
    }

    #[test]
    fn a_reopen_with_a_portal_open_focuses_it() {
        let (mut portals, written) = registry_with_a_portal();
        let mut spawned = None;
        reopen_portal(false, &mut portals, &mut spawned, Instant::now(), |_| {
            panic!("a second Portal was started")
        });
        assert_eq!(
            written_to(&written, 2),
            [PortalEvent::Focus { page: None }, PortalEvent::Focus { page: None }],
            "the welcome stand-in, then the Focus of the reopen"
        );
        assert_eq!(spawned, None);
    }

    #[test]
    fn a_started_program_that_ended_is_waited_for() {
        // Windows has no zombies and `reap` does nothing there.
        if !cfg!(unix) {
            return;
        }
        let child = std::process::Command::new("/bin/sh")
            .args(["-c", "exit 0"])
            .spawn()
            .expect("the shell starts");
        let pid = child.id();
        reap(child);

        // Signal 0 is taken by a zombie too, so the process is only unknown once it was waited for.
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let still_there = std::process::Command::new("/bin/sh")
                .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
                .status()
                .expect("the shell runs")
                .success();
            if !still_there {
                break;
            }
            assert!(Instant::now() < deadline, "process {pid} was not waited for");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_reopen_while_closing_is_ignored() {
        let (mut portals, written) = registry_with_a_portal();
        let mut spawned = None;
        reopen_portal(true, &mut portals, &mut spawned, Instant::now(), |_| {
            panic!("a Portal was started while the service stops")
        });
        reopen_portal(
            true,
            &mut PortalRegistry::default(),
            &mut spawned,
            Instant::now(),
            |_| panic!("a Portal was started while the service stops"),
        );
        assert_eq!(written_to(&written, 1).len(), 1, "only the welcome stand-in");
        assert_eq!(spawned, None);
    }

    #[test]
    fn a_tray_customize_goes_to_the_open_portal_at_once_and_asks_for_no_second_portal() {
        let (mut fleet, _renderers, _logs, _host, dir) =
            per_display_fleet(&[(D1, "main")], &both_monitors(), "tray-customize-open-portal");
        span_of_main(&mut fleet);
        let (mut portals, written) = registry_with_a_portal();
        let now = Instant::now();

        // The item of a Span stands for the span surface, the item of a monitor for that monitor.
        assert!(!customize_from_tray(
            &mut portals,
            &fleet,
            SPAN_TARGET.to_owned(),
            None,
            now
        ));
        assert!(!customize_from_tray(&mut portals, &fleet, D9.to_owned(), None, now));
        // Nothing was held for a later Portal.
        portals.deliver_held(now);

        assert_eq!(
            written_to(&written, 3),
            [PortalEvent::Focus { page: None }, open_editor(D1), open_editor(D9)],
            "each choice reaches the Portal once, the span named by its primary monitor"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tray_customize_without_a_portal_asks_for_one_and_its_event_follows_the_welcome() {
        let (fleet, _renderers, _logs) = recording_fleet(&both_monitors());
        let mut portals = PortalRegistry::default();
        let clicked = Instant::now();

        assert!(
            customize_from_tray(&mut portals, &fleet, D1.to_owned(), None, clicked),
            "no Portal is open and none is starting: the caller starts one"
        );
        // The caller started it at `clicked`. A second choice a second later replaces the first and starts nothing.
        assert!(
            !customize_from_tray(
                &mut portals,
                &fleet,
                D9.to_owned(),
                Some(clicked),
                clicked + Duration::from_secs(1)
            ),
            "a Portal that is starting is not started a second time"
        );

        let (link, written) = recorded_portal();
        admit_recorded(&mut portals, link);
        portals.deliver_held(clicked + Duration::from_secs(2));

        assert_eq!(
            written_to(&written, 2),
            [PortalEvent::Focus { page: None }, open_editor(D9)],
            "the Welcome first, then the latest choice, once"
        );
    }

    #[test]
    fn a_tray_customize_starts_a_portal_again_when_the_one_started_before_never_came() {
        let (fleet, _renderers, _logs) = recording_fleet(&both_monitors());
        let mut portals = PortalRegistry::default();
        let started = Instant::now();
        assert!(customize_from_tray(&mut portals, &fleet, D1.to_owned(), None, started));

        // Past the window in which a started Portal is expected to register (10 s).
        let later = started + Duration::from_secs(11);
        assert!(
            customize_from_tray(&mut portals, &fleet, D9.to_owned(), Some(started), later),
            "the Portal of the first choice never registered: the next choice starts one"
        );

        let (link, written) = recorded_portal();
        admit_recorded(&mut portals, link);
        portals.deliver_held(later + Duration::from_secs(1));

        assert_eq!(
            written_to(&written, 2),
            [PortalEvent::Focus { page: None }, open_editor(D9)],
            "the Portal that comes gets the choice it was started for, not the old one"
        );
    }

    fn runtime(selected: &str, rule: RuleState) -> RuntimeState {
        RuntimeState {
            selected: Some(selected.to_owned()),
            running: true,
            rule,
            rule_condition: None,
            library_moving: false,
            tray_visible: false,
            running_engines: Vec::new(),
            displays: Vec::new(),
        }
    }

    #[test]
    fn the_runtime_state_is_published_only_when_it_differs_from_the_last_one() {
        let (mut portals, written) = registry_with_a_portal();
        let mut last = None;

        assert!(publish_runtime(&mut portals, &mut last, runtime("a", RuleState::None)));
        assert!(!publish_runtime(&mut portals, &mut last, runtime("a", RuleState::None)));
        assert!(publish_runtime(
            &mut portals,
            &mut last,
            runtime("a", RuleState::Paused)
        ));
        assert!(!publish_runtime(
            &mut portals,
            &mut last,
            runtime("a", RuleState::Paused)
        ));

        let expected = vec![
            PortalEvent::Focus { page: None },
            PortalEvent::Runtime(runtime("a", RuleState::None)),
            PortalEvent::Runtime(runtime("a", RuleState::Paused)),
        ];
        let deadline = Instant::now() + Duration::from_secs(5);
        while written.lock().unwrap_or_else(PoisonError::into_inner).len() < expected.len() {
            assert!(Instant::now() < deadline, "the events were not written");
            thread::sleep(Duration::from_millis(10));
        }
        // Time for an event that must not exist to show up.
        thread::sleep(Duration::from_millis(100));
        assert_eq!(*written.lock().unwrap_or_else(PoisonError::into_inner), expected);
    }

    #[test]
    fn a_destination_text_must_be_an_absolute_path_without_parent_parts() {
        let absolute = if cfg!(windows) {
            r"C:\Libraries\New"
        } else {
            "/libraries/new"
        };
        assert_eq!(parse_destination(absolute), Ok(PathBuf::from(absolute)));

        let relative = parse_destination("New");
        let parent = parse_destination(&format!(
            "{absolute}{}..{}x",
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR
        ));
        let nul = parse_destination(&format!("{absolute}\0"));
        let long = parse_destination(&format!("{absolute}{}", "a".repeat(MAX_PATH_TEXT)));
        for refused in [relative, parent, nul, long] {
            assert_eq!(refused, Err(MoveOutcome::Refused(MoveRefusal::Missing)));
        }
    }

    #[test]
    fn a_move_waits_for_every_closed_renderer_to_have_ended() {
        let mut closed = RuleClosed::default();
        assert!(!closed.any_awaiting(), "nothing closed, nothing to wait for");

        closed.close(1, false);
        closed.close(2, true);
        assert!(closed.any_awaiting(), "slot 1 has not ended");

        assert!(closed.note_exit(1));
        assert!(!closed.any_awaiting());

        closed.close(3, false);
        closed.forget(3);
        assert!(
            !closed.any_awaiting(),
            "a slot that was forgotten (its monitor went) is not waited for"
        );
    }

    #[test]
    fn only_refresh_startup_acts_while_quitting() {
        let change = PortalRequest::Change(SettingChange::AppVisible(true));
        let used = PortalRequest::Use {
            folder: "Theme".to_owned(),
        };
        let moved = PortalRequest::MoveLibrary {
            destination: "C:/Library".to_owned(),
        };
        let startup = PortalRequest::SetStartup(StartupMode::Normal);
        let store_cards = PortalRequest::StoreCards { cards: Vec::new() };
        let store_preview = PortalRequest::StorePreview {
            card: sucrose_ipc::portal::StoreCardRef {
                category: String::new(),
                key: String::new(),
            },
        };
        for request in [
            change,
            used,
            PortalRequest::MaintainLibrary,
            moved,
            startup,
            PortalRequest::StoreRefresh,
            store_cards,
            store_preview,
        ] {
            assert!(
                !acts_while_quitting(&request),
                "{request:?} must not be acted on while quitting"
            );
        }
        assert!(acts_while_quitting(&PortalRequest::RefreshStartup));
    }

    #[test]
    fn a_move_asked_for_while_quitting_is_refused_busy() {
        let moved = PortalRequest::MoveLibrary {
            destination: "C:/Library".to_owned(),
        };

        assert_eq!(
            quitting_answer(&moved),
            Some(PortalEvent::MoveResult(MoveOutcome::Refused(MoveRefusal::Busy)))
        );
        let used = PortalRequest::Use {
            folder: "Theme".to_owned(),
        };
        assert_eq!(
            quitting_answer(&used),
            None,
            "a request that is only dropped has no answer"
        );
        assert_eq!(quitting_answer(&PortalRequest::RefreshStartup), None);
    }

    #[test]
    fn quitting_waits_for_the_library_move_before_exit() {
        assert!(!may_exit(true, true, false), "a move that runs holds the exit");
        assert!(may_exit(true, false, false));
        assert!(!may_exit(false, false, false), "nothing is done yet");
        assert!(!may_exit(false, true, false));
    }

    #[test]
    fn quitting_waits_for_a_startup_request_on_its_worker_before_exit() {
        assert!(
            !may_exit(true, false, true),
            "the entries the worker writes must not be left without their setting"
        );
        assert!(!may_exit(true, true, true));
        assert!(!may_exit(false, false, true));
        let mut held = false;
        assert!(!settle_exit(true, false, true, &mut held));
        assert!(held, "the wait is logged once");
        assert!(
            settle_exit(true, false, false, &mut held),
            "the exit follows the answer"
        );
    }

    #[test]
    fn the_exit_waits_for_a_startup_request_only_for_a_bounded_time() {
        // A request on its worker holds the exit, as before.
        assert!(startup_holds_exit(true, false));
        assert!(!may_exit(true, false, startup_holds_exit(true, false)));
        // The wait is armed once, when the exit is ready and only the request holds it back.
        let mut armed = false;
        assert!(!arm_startup_exit_wait(false, true, &mut armed), "not ready to exit yet");
        assert!(
            !arm_startup_exit_wait(true, false, &mut armed),
            "no request holds the exit"
        );
        assert!(arm_startup_exit_wait(true, true, &mut armed));
        assert!(!arm_startup_exit_wait(true, true, &mut armed), "only once");
        // When the wait ran out the request no longer holds the exit: a prompt left open cannot keep the service alive.
        assert!(!startup_holds_exit(true, true));
        assert!(may_exit(true, false, startup_holds_exit(true, true)));
        // A library move still holds it.
        assert!(!may_exit(true, true, startup_holds_exit(true, true)));
        const { assert!(STARTUP_EXIT_WAIT_MS > 0 && STARTUP_EXIT_WAIT_MS <= 60_000) };
        const { assert!(STARTUP_EXIT_TIMER != MOVE_TIMER && STARTUP_EXIT_TIMER != DEVTOOLS_TIMER) };
    }

    #[test]
    fn close_applications_with_a_prompt_left_open_exits_when_the_bounded_wait_is_over() {
        // Close Applications was chosen while the elevation prompt of a startup request waits: two renderers and the
        // Portal are closing, and the request holds the exit.
        let mut closing = Closing::new(2, true);
        let holds = startup_holds_exit(true, false);
        let mut armed = false;
        assert!(
            !arm_startup_exit_wait(exit_work_done(false, Some(&closing), false), holds, &mut armed),
            "the wait starts only when nothing but the request is left"
        );
        closing.renderers_ended();
        assert!(
            !exit_work_done(false, Some(&closing), false),
            "the Portal is still closing"
        );
        closing.portal_gone();
        let finished = exit_work_done(false, Some(&closing), false);
        assert!(!may_exit(finished, false, holds), "the request holds the exit");
        assert!(
            arm_startup_exit_wait(finished, holds, &mut armed),
            "the bounded wait starts"
        );

        // The timer fires with the prompt still open: the request is given up and the service exits.
        let over = startup_exit_wait_over(true, true, finished, false);

        assert_eq!(
            over,
            StartupExitWaitOver {
                gave_up: true,
                exit: true
            }
        );
    }

    #[test]
    fn quit_with_a_prompt_left_open_exits_when_the_bounded_wait_is_over() {
        // Quit has no `closing`: the renderers are all it waits for.
        assert!(!exit_work_done(false, None, false), "the renderers have not ended yet");
        let finished = exit_work_done(true, None, false);
        let holds = startup_holds_exit(true, false);
        let mut armed = false;
        assert!(!may_exit(finished, false, holds), "the request holds the exit");
        assert!(
            arm_startup_exit_wait(finished, holds, &mut armed),
            "the bounded wait starts"
        );

        let over = startup_exit_wait_over(true, true, finished, false);

        assert_eq!(
            over,
            StartupExitWaitOver {
                gave_up: true,
                exit: true
            }
        );
    }

    #[test]
    fn the_end_of_the_bounded_wait_exits_only_a_closing_service_with_nothing_else_to_wait_for() {
        let outcome = |gave_up, exit| StartupExitWaitOver { gave_up, exit };
        // The request ended just before the timer fired: nothing is given up, and the exit follows as usual.
        assert_eq!(startup_exit_wait_over(false, true, true, false), outcome(false, true));
        // A library move still holds the exit; the request no longer does.
        let moving = startup_exit_wait_over(true, true, true, true);
        assert_eq!(moving, outcome(true, false));
        assert!(
            may_exit(true, false, startup_holds_exit(true, moving.gave_up)),
            "once the move ended the exit check no longer waits for the request"
        );
        // The renderers or the Portal are not gone yet: no exit here, and the request is given up all the same.
        assert_eq!(startup_exit_wait_over(true, true, false, false), outcome(true, false));
        // A service that is not closing does not exit because the timer fired.
        assert_eq!(startup_exit_wait_over(true, false, true, false), outcome(true, false));
        assert_eq!(startup_exit_wait_over(false, false, true, false), outcome(false, false));
    }

    #[test]
    fn a_move_that_ends_while_quitting_starts_no_renderer() {
        assert!(!resume_after_move(true));
        assert!(resume_after_move(false));
    }

    /// A platform with a desktop whose icons the test controls: it counts the commands it was given, and it can refuse
    /// them or have no icons at all. Nothing here reaches the real desktop.
    struct IconsFake {
        capable: bool,
        visible: std::sync::Mutex<Option<bool>>,
        refuses: bool,
        sets: std::sync::Mutex<Vec<bool>>,
    }

    impl IconsFake {
        fn new(capable: bool, visible: Option<bool>, refuses: bool) -> Self {
            Self {
                capable,
                visible: std::sync::Mutex::new(visible),
                refuses,
                sets: std::sync::Mutex::default(),
            }
        }
    }

    impl sucrose_platform::Platform for IconsFake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities {
                desktop_icons: self.capable,
                ..sucrose_platform::Capabilities::default()
            }
        }

        fn desktop_icons_visible(&self) -> Option<bool> {
            *self.visible.lock().expect("the fake's lock")
        }

        fn set_desktop_icons_visible(&self, visible: bool) -> Result<bool, PlatformError> {
            self.sets.lock().expect("the fake's lock").push(visible);
            if self.refuses {
                return Err(PlatformError::Failed {
                    context: "desktop icons",
                    message: "the shell has no desktop icon window now".to_owned(),
                });
            }
            *self.visible.lock().expect("the fake's lock") = Some(visible);
            Ok(visible)
        }
    }

    #[test]
    fn a_read_of_the_desktop_icons_reports_the_state_and_changes_nothing() {
        let fake = IconsFake::new(true, Some(false), false);

        let answer = desktop_icons_answer(&fake, None);

        assert_eq!(
            answer,
            PortalEvent::DesktopIcons {
                visible: Some(false),
                failed: false
            }
        );
        assert!(
            fake.sets.lock().expect("the fake's lock").is_empty(),
            "a read sends no command"
        );
    }

    #[test]
    fn a_desktop_without_the_capability_reports_no_state_and_changes_nothing() {
        let fake = IconsFake::new(false, Some(true), false);

        assert_eq!(
            desktop_icons_answer(&fake, None),
            PortalEvent::DesktopIcons {
                visible: None,
                failed: false
            }
        );
        // A change is refused by the platform and answered with no state and failed.
        let fake = IconsFake::new(false, None, true);
        assert_eq!(
            desktop_icons_answer(&fake, Some(false)),
            PortalEvent::DesktopIcons {
                visible: None,
                failed: true
            }
        );
    }

    #[test]
    fn a_change_of_the_desktop_icons_answers_the_state_read_back() {
        let fake = IconsFake::new(true, Some(true), false);

        let hidden = desktop_icons_answer(&fake, Some(false));
        let shown = desktop_icons_answer(&fake, Some(true));

        assert_eq!(
            hidden,
            PortalEvent::DesktopIcons {
                visible: Some(false),
                failed: false
            }
        );
        assert_eq!(
            shown,
            PortalEvent::DesktopIcons {
                visible: Some(true),
                failed: false
            }
        );
        assert_eq!(*fake.sets.lock().expect("the fake's lock"), vec![false, true]);
    }

    #[test]
    fn a_change_of_the_desktop_icons_that_fails_answers_the_live_state_and_failed() {
        let fake = IconsFake::new(true, Some(true), true);

        let answer = desktop_icons_answer(&fake, Some(false));

        assert_eq!(
            answer,
            PortalEvent::DesktopIcons {
                visible: Some(true),
                failed: true
            }
        );
    }

    /// A governor whose fullscreen condition, with the scope `scope`, acted with `action` while a fullscreen window
    /// covered `covered` of the surfaces `all`.
    fn fullscreen_on(action: PerformanceType, scope: FullScreenScope, covered: &[&str], all: &[&str]) -> Governor {
        let ids = |list: &[&str]| list.iter().map(|id| (*id).to_owned()).collect::<Vec<String>>();
        let mut governor = Governor::new(RuleSet::from_settings(&Backgroundog {
            performance_counter: true,
            fullscreen: action,
            full_screen_scope: scope,
            screen_saver_performance: PerformanceType::Resume,
            session_performance: PerformanceType::Resume,
            console_performance: PerformanceType::Resume,
            sleep_performance: PerformanceType::Resume,
            lock_performance: PerformanceType::Resume,
            ..Backgroundog::default()
        }));
        let signals = Signals {
            fullscreen: ids(covered),
            ..Signals::default()
        };
        let all = ids(all);
        for _ in 0..50 {
            governor.evaluate(&signals, &all, true);
            if governor.state().is_some() {
                return governor;
            }
        }
        panic!("the rule never acted");
    }

    #[test]
    fn stay_awake_holds_for_the_wallpaper_a_rule_of_one_monitor_leaves_playing() {
        // Per display and Duplicate both have one renderer per monitor.
        for mode in [DisplayScreenType::PerDisplay, DisplayScreenType::SameDuplicate] {
            for (action, state) in [
                (PerformanceType::Pause, RuleState::Paused),
                (PerformanceType::Close, RuleState::Closed),
            ] {
                let mut fleet = fleet_of(&[("a", true), ("b", false)], &["a", "b"]);
                fleet.placement.mode = mode;
                assert_eq!(fleet.awake_inputs(), (2, RuleState::None), "no rule: both count");

                // "Only that screen": the fullscreen window is on a, so only a's renderer is paused or closed.
                fleet.governor = Some(fullscreen_on(
                    action,
                    FullScreenScope::AffectedMonitor,
                    &["a"],
                    &["a", "b"],
                ));
                assert_eq!(fleet.rule_state(), state, "the rule is active ({mode:?}, {action:?})");
                let (playing, rule) = fleet.awake_inputs();
                assert_eq!(
                    (playing, rule),
                    (1, RuleState::None),
                    "b plays on ({mode:?}, {action:?})"
                );
                assert!(keep_awake::wanted(true, playing, rule));
                // The exit of a renderer the rule closed changes nothing for the one that plays.
                let a = fleet.slots.slot_of("a").expect("a slot");
                fleet.playing.remove(&a);
                assert_eq!(fleet.awake_inputs(), (1, RuleState::None));

                // The window covers both monitors: every wallpaper is paused or closed.
                let mut fleet = fleet_of(&[("a", true), ("b", false)], &["a", "b"]);
                fleet.placement.mode = mode;
                fleet.governor = Some(fullscreen_on(
                    action,
                    FullScreenScope::AffectedMonitor,
                    &["a", "b"],
                    &["a", "b"],
                ));
                let (playing, rule) = fleet.awake_inputs();
                assert_eq!((playing, rule), (0, state), "both are held ({mode:?}, {action:?})");
                assert!(!keep_awake::wanted(true, playing, rule));

                // "All screens": a window on a alone holds every wallpaper.
                fleet.governor = Some(fullscreen_on(action, FullScreenScope::AllMonitors, &["a"], &["a", "b"]));
                let (playing, rule) = fleet.awake_inputs();
                assert_eq!(
                    (playing, rule),
                    (0, state),
                    "all monitors are held ({mode:?}, {action:?})"
                );
                assert!(!keep_awake::wanted(true, playing, rule));
            }
        }
    }

    #[test]
    fn stay_awake_holds_nothing_while_a_fullscreen_window_covers_a_part_of_a_span() {
        // In Span one renderer plays on a surface that lies over every monitor.
        let mut fleet = fleet_of(&[(SPAN_TARGET, true)], &[SPAN_TARGET]);
        fleet.placement.mode = DisplayScreenType::SpanAcross;
        assert_eq!(fleet.awake_inputs(), (1, RuleState::None));

        // A fullscreen window on one monitor covers the span surface, whatever the scope says.
        let covered = covered_surfaces(vec![D1.to_owned()], &fleet.monitor_ids(), SPAN_TARGET);
        let covered: Vec<&str> = covered.iter().map(String::as_str).collect();
        for scope in [FullScreenScope::AffectedMonitor, FullScreenScope::AllMonitors] {
            fleet.governor = Some(fullscreen_on(PerformanceType::Pause, scope, &covered, &[SPAN_TARGET]));

            let (playing, rule) = fleet.awake_inputs();

            assert_eq!((playing, rule), (0, RuleState::Paused), "{scope:?}");
            assert!(!keep_awake::wanted(true, playing, rule));
        }
    }

    #[test]
    fn stay_awake_holds_nothing_after_the_wallpaper_was_closed_from_the_tray() {
        let (mut fleet, renderers, _logs) = recording_fleet(&both_monitors());
        for slot in fleet.slots.active_slots() {
            fleet.playing.insert(slot);
        }
        let supervisor = no_spawn_supervisor();
        let ctx = Ctx {
            supervisor: &supervisor,
            renderers: &renderers,
        };
        assert_eq!(fleet.awake_inputs(), (2, RuleState::None));

        assert_eq!(fleet.close_by_user(&ctx), 2);

        // The renderers were told to close and their exits have not been seen yet: they count no more.
        assert!(fleet.closed_by_user);
        assert_eq!(fleet.playing.len(), 2);
        let (playing, rule) = fleet.awake_inputs();
        assert_eq!((playing, rule), (0, RuleState::None));
        assert!(!keep_awake::wanted(true, playing, rule));
    }

    /// A platform that can or cannot keep the system awake, and nothing else.
    struct AwakeFake(bool);

    impl sucrose_platform::Platform for AwakeFake {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> sucrose_platform::Capabilities {
            sucrose_platform::Capabilities {
                keep_awake: self.0,
                ..sucrose_platform::Capabilities::default()
            }
        }
    }

    /// The settings of a scratch folder with Stay Awake stored as on.
    fn stay_awake_host(name: &str) -> (SettingsHost, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("sucrose-service-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut host, _) = SettingsHost::open(&dir, None);
        host.update(|settings| settings.engine.stay_awake = true)
            .expect("the settings are saved");
        (host, dir)
    }

    #[test]
    fn stay_awake_starts_no_module_where_the_os_cannot_keep_the_system_awake() {
        let (host, dir) = stay_awake_host("awake-incapable");
        let incapable = AwakeFake(false);
        // A wallpaper plays, so only the missing capability keeps the module away.
        let fleet = fleet_of(&[("a", true)], &["a"]);
        assert_eq!(fleet.awake_inputs(), (1, RuleState::None));

        // At the start of the service, and after every event of the loop.
        let mut module = start_keep_awake(&host, &incapable, &fleet);
        assert!(module.is_none(), "nothing is created at the start");
        refresh_keep_awake(&mut module, &host, &incapable, &fleet, false);
        assert!(module.is_none(), "nothing is created after an event");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stay_awake_starts_its_module_where_the_os_can_keep_the_system_awake() {
        let (mut host, dir) = stay_awake_host("awake-capable");
        let capable = AwakeFake(true);
        // Nothing plays, so the module exists and asks the OS for nothing.
        let fleet = fleet_with_a_job();
        assert_eq!(fleet.awake_inputs(), (0, RuleState::None));

        let mut module = start_keep_awake(&host, &capable, &fleet);
        assert!(module.is_some(), "the module starts with the setting on");
        refresh_keep_awake(&mut module, &host, &capable, &fleet, false);
        assert!(module.is_some(), "an event keeps it");

        // The setting goes off: the module goes, and a start with the setting off creates none.
        host.update(|settings| settings.engine.stay_awake = false)
            .expect("the settings are saved");
        refresh_keep_awake(&mut module, &host, &capable, &fleet, false);
        assert!(module.is_none());
        assert!(start_keep_awake(&host, &capable, &fleet).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_slideshow_wishes_need_the_slideshow_capability() {
        let mut settings = Settings::default();
        settings.engine.background_image = true;
        settings.engine.disable_slideshow = true;
        settings.engine.disable_slideshow_live = true;
        let mut fleet = fleet_of(&[("a", true)], &[]);
        fleet.targets.insert("a".to_owned(), "main".to_owned());
        let wanted = |slideshow: bool| {
            let (library, cache) = (PathBuf::from("lib"), PathBuf::from("cache"));
            os_picture_wanted(&settings, &fleet, library, cache, false, slideshow)
        };

        let with = wanted(true);
        assert!(with.background && with.disable_slideshow && with.live);
        // macOS: the settings brought over from Windows ask for nothing of the slideshow, and Background Image stays.
        let without = wanted(false);
        assert!(without.background && !without.disable_slideshow && !without.live);
        assert_eq!(without.targets, with.targets);
    }

    #[test]
    fn the_default_settings_ask_nothing_of_the_windows_picture_at_start_while_running_at_a_tray_close_and_at_exit() {
        let settings = Settings::default();
        let wanted = |fleet: &Fleet, closing: bool| {
            os_picture_wanted(
                &settings,
                fleet,
                PathBuf::from("lib"),
                PathBuf::from("cache"),
                closing,
                true,
            )
        };
        let mut driver = OsPicture::new(true);
        // The start: a job, no monitor plays yet.
        let mut fleet = fleet_of(&[("a", true), ("b", false)], &[]);
        assert!(driver.follow(wanted(&fleet, false), "").is_none(), "the start");
        // While it runs: one monitor plays, then both.
        fleet.targets.insert("a".to_owned(), "main".to_owned());
        assert!(driver.follow(wanted(&fleet, false), "").is_none(), "a wallpaper placed");
        fleet.targets.insert("b".to_owned(), "main".to_owned());
        assert!(driver.follow(wanted(&fleet, false), "").is_none(), "a second monitor");
        // The tray Close: nothing counts as placed, and the two rows are still off.
        fleet.closed_by_user = true;
        let closed = wanted(&fleet, false);
        assert!(closed.targets.is_empty() && !closed.background && !closed.disable_slideshow && !closed.live);
        assert!(driver.follow(closed, "").is_none(), "the tray Close");
        fleet.closed_by_user = false;
        assert!(driver.follow(wanted(&fleet, false), "").is_none(), "Open Wallpaper");
        // A rule closes every wallpaper, and lets go again.
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Close,
            FullScreenScope::AllMonitors,
            &["a"],
            &["a", "b"],
        ));
        let closed = wanted(&fleet, false);
        assert!(closed.targets.is_empty() && !closed.background);
        assert!(driver.follow(closed, "").is_none(), "the rule Close");
        fleet.governor = None;
        assert!(driver.follow(wanted(&fleet, false), "").is_none(), "the rule lets go");
        // The exit: the service is closing with the wallpaper still placed, then the renderers are gone.
        let closing = wanted(&fleet, true);
        assert!(closing.targets.is_empty() && !closing.background && !closing.disable_slideshow && !closing.live);
        assert!(driver.follow(closing, "").is_none(), "the exit");
        fleet.targets.clear();
        assert!(driver.follow(wanted(&fleet, true), "").is_none(), "the exit, later");
        assert!(!driver.busy(), "nothing holds the exit");
    }

    #[test]
    fn with_background_image_on_every_stop_asks_for_one_restore_and_a_wallpaper_placed_again_for_an_apply() {
        let mut settings = Settings::default();
        settings.engine.background_image = true;
        let wanted = |fleet: &Fleet, closing: bool| {
            os_picture_wanted(
                &settings,
                fleet,
                PathBuf::from("lib"),
                PathBuf::from("cache"),
                closing,
                true,
            )
        };
        let ended = |generation| os_wallpaper::Finished {
            generation,
            failed: None,
            not_ready: false,
            set: Vec::new(),
            previous_unknown: false,
            owed_spaces: false,
            copies_left: false,
            restored: false,
        };
        // The look asks for an apply on both monitors, which runs to its end.
        let applies = |driver: &mut OsPicture, fleet: &Fleet, step: &str| {
            let Some((generation, job)) = driver.follow(wanted(fleet, false), "saved") else {
                panic!("an apply: {step}");
            };
            assert!(!job.restore, "{step}");
            assert_eq!(job.apply.map(|apply| apply.targets.len()), Some(2), "{step}");
            assert!(driver.done(&ended(generation), "saved").job.is_none());
        };
        // The look asks for one restore and nothing else, which runs to its end; the same look again asks for nothing.
        let restores = |driver: &mut OsPicture, fleet: &Fleet, closing: bool, step: &str| {
            let Some((generation, job)) = driver.follow(wanted(fleet, closing), "saved") else {
                panic!("a restore: {step}");
            };
            assert!(job.restore && job.apply.is_none() && !job.live, "{step}");
            assert!(driver.busy(), "the restore holds the exit while it runs");
            assert!(driver.done(&ended(generation), "saved").job.is_none());
            assert!(!driver.busy());
            assert!(driver.follow(wanted(fleet, closing), "saved").is_none(), "once: {step}");
        };
        let mut driver = OsPicture::new(true);
        let mut fleet = fleet_of(&[("a", true), ("b", false)], &["a", "b"]);
        fleet.targets.insert("a".to_owned(), "main".to_owned());
        fleet.targets.insert("b".to_owned(), "main".to_owned());
        applies(&mut driver, &fleet, "the start");

        // The tray Close puts the saved picture back; Open Wallpaper applies the thumbnails again.
        fleet.closed_by_user = true;
        restores(&mut driver, &fleet, false, "the tray Close");
        fleet.closed_by_user = false;
        applies(&mut driver, &fleet, "Open Wallpaper");

        // A rule that pauses, and a rule that closes the wallpaper of one monitor of two, change nothing: a wallpaper is
        // still placed.
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Pause,
            FullScreenScope::AllMonitors,
            &["a"],
            &["a", "b"],
        ));
        assert!(driver.follow(wanted(&fleet, false), "saved").is_none(), "a rule Pause");
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Close,
            FullScreenScope::AffectedMonitor,
            &["a"],
            &["a", "b"],
        ));
        assert_eq!(wanted(&fleet, false).targets.len(), 2);
        assert!(
            driver.follow(wanted(&fleet, false), "saved").is_none(),
            "a rule Close of one monitor while the other plays"
        );
        // A rule that closes every wallpaper puts the saved picture back; when it lets go the thumbnails are applied again.
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Close,
            FullScreenScope::AllMonitors,
            &["a"],
            &["a", "b"],
        ));
        restores(&mut driver, &fleet, false, "the rule Close");
        fleet.governor = None;
        applies(&mut driver, &fleet, "the rule lets go");
        // So does the fullscreen window that covers every monitor with the scope of one.
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Close,
            FullScreenScope::AffectedMonitor,
            &["a", "b"],
            &["a", "b"],
        ));
        restores(&mut driver, &fleet, false, "the rule Close of each monitor");
        fleet.governor = None;
        applies(&mut driver, &fleet, "the rule lets go again");

        // What the Windows Slideshow gate calls "a wallpaper is applied" is the same rule.
        assert!(!os_picture_stopped(&fleet));
        fleet.governor = Some(fullscreen_on(
            PerformanceType::Close,
            FullScreenScope::AllMonitors,
            &["a"],
            &["a", "b"],
        ));
        assert!(os_picture_stopped(&fleet));
        fleet.governor = None;
        fleet.closed_by_user = true;
        assert!(os_picture_stopped(&fleet));
        fleet.closed_by_user = false;
        assert!(os_picture_stopped(&fleet_with_a_job()), "nothing is placed");

        // The exit: the service is closing with the wallpaper still placed. One restore, and nothing after it.
        restores(&mut driver, &fleet, true, "the exit");
        fleet.targets.clear();
        assert!(
            driver.follow(wanted(&fleet, true), "saved").is_none(),
            "the exit, later"
        );
    }

    #[test]
    fn the_exit_waits_for_the_windows_picture_until_it_is_put_back_and_no_longer_than_the_bound() {
        // Nothing was to put back: the loop let go before the shutdown worker asks.
        let (hold, done) = crossbeam_channel::bounded::<()>(0);
        drop(hold);
        assert!(wait_for_os_picture(&done, Duration::from_secs(60)));
        // The restore ends while the worker waits: the wait ends with it, long before the bound.
        let (hold, done) = crossbeam_channel::bounded::<()>(0);
        let restore = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            drop(hold);
        });
        let started = Instant::now();
        assert!(wait_for_os_picture(&done, Duration::from_secs(60)));
        assert!(started.elapsed() < Duration::from_secs(30));
        restore.join().expect("the thread ends");
        // A restore that does not end: the wait is over at the bound, and says so.
        let (hold, done) = crossbeam_channel::bounded::<()>(0);
        assert!(!wait_for_os_picture(&done, Duration::from_millis(50)));
        drop(hold);
        const { assert!(OS_PICTURE_EXIT_WAIT.as_secs() >= 1 && OS_PICTURE_EXIT_WAIT.as_secs() <= 10) };

        // The loop does not exit while the hold is there, also on a route that has nothing else to wait for.
        assert!(!exit_work_done(true, None, true), "Quit, the renderers ended");
        assert!(exit_work_done(true, None, false));
        let closing = Closing::new(0, false);
        assert!(closing.done(), "no renderer and no Portal to close");
        assert!(!exit_work_done(false, Some(&closing), true), "Close Applications");
        assert!(exit_work_done(false, Some(&closing), false));
    }
}
