//! Wallpaper cycling (SVC-01, D-20, D-21): the service changes the wallpaper on an interval, in the library's sort order
//! or at random, skipping the themes of the shared exclusion list, as the legacy engine did
//! (`Sucrose.Shared.Space/Helper/Cycyling.cs`: `Check` and `Change`).
//!
//! This module holds the pure model (which theme each monitor gets next) and the small state of the optional module
//! (D-008): the module and its loop timer exist only while `Cycling.Active` is on. The service applies a plan through
//! its own Use path, so the stored placement and `Library.Selected` stay consistent.

use std::{
    hash::{BuildHasher, Hasher},
    time::{Duration, Instant},
};

use sucrose_core::{
    library::{Compatibility, LibraryTheme, sort},
    settings::{CycleMonitorType, DisplayScreenType, SortKind, SortMode, TransitionCycleType},
    theme::WallpaperType,
};

use crate::{modules::start_module, topology::TimerCommand};

/// The loop timer of the cycling module (1 and 2 belong to the topology debounce, 3 to the performance rules, 4 to the
/// memory report, 5 to the close grace, 6 to a move, 7 to DevTools, 8 to properties, 9 to sound, 10 to the startup exit).
pub const CYCLING_TIMER: u32 = 11;

/// The module's name in the log.
pub const MODULE: &str = "cycling";

/// What decides the next theme of each monitor.
#[derive(Debug, Clone)]
pub struct CycleInput {
    /// The folders of the library's themes this build can play, in the library's sort order.
    pub themes: Vec<String>,
    /// The folders cycling skips (`Cycling.Exclusion`).
    pub exclusion: Vec<String>,
    /// Random or Sequential (`Cycling.TransitionType`).
    pub mode: TransitionCycleType,
    /// How several monitors are treated (`Cycling.MonitorType`, D-20).
    pub scope: CycleMonitorType,
    /// How the wallpaper is spread over the monitors: only Per display has a theme per monitor.
    pub display_type: DisplayScreenType,
    /// `Library.Selected`: the one theme of Span and Duplicate.
    pub selected: String,
    /// The monitors that play a wallpaper, by id, with the folder each plays now (Per display).
    pub monitors: Vec<(String, String)>,
    /// The id of the Display Preferences target monitor, empty when the OS reports none.
    pub target: String,
}

/// One monitor, or the one theme of Span and Duplicate, and the theme it gets next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleChange {
    /// The monitor id; `None` is the one theme of Span and Duplicate.
    pub monitor: Option<String>,
    /// The folder of the theme to use.
    pub folder: String,
}

/// What a cycling step changes; empty when nothing can change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CyclePlan {
    /// The changes to apply, in order: the target monitor's last, so `Library.Selected` ends as its theme.
    pub changes: Vec<CycleChange>,
}

/// The legacy `Change()` list for a monitor that plays `current`: the library's themes in sort order that are
/// not excluded, plus the current theme even when it is excluded (when the library has it).
fn candidates<'a>(input: &'a CycleInput, current: &str) -> Vec<&'a str> {
    input
        .themes
        .iter()
        .filter(|theme| theme.as_str() == current || !input.exclusion.contains(theme))
        .map(String::as_str)
        .collect()
}

/// The theme that follows `current` in `list`, or a random other one. A change needs more than one entry in the list
/// (the legacy `Themes.Count > 1`). In Random a theme in `taken` is avoided while another one is left.
fn pick(
    mode: TransitionCycleType,
    list: &[&str],
    current: &str,
    taken: &[String],
    random: &mut impl FnMut(usize) -> usize,
) -> Option<String> {
    if list.len() < 2 {
        return None;
    }
    match mode {
        TransitionCycleType::Sequential => {
            // A current theme that is not in the list starts at the first one (legacy `Index = 0`).
            let next = match list.iter().position(|theme| *theme == current) {
                Some(index) => list[(index + 1) % list.len()],
                None => list[0],
            };
            (next != current).then(|| next.to_owned())
        }
        TransitionCycleType::Random => {
            let others: Vec<&str> = list.iter().copied().filter(|theme| *theme != current).collect();
            let fresh: Vec<&str> = others
                .iter()
                .copied()
                .filter(|theme| !taken.iter().any(|picked| picked == theme))
                .collect();
            let pool = if fresh.is_empty() { &others } else { &fresh };
            if pool.is_empty() {
                return None;
            }
            Some(pool[random(pool.len()) % pool.len()].to_owned())
        }
    }
}

/// The next theme of each monitor (SVC-01, D-20). `random` returns an index below its argument.
///
/// Span and Duplicate have one theme (`Library.Selected`) and so one change. In Per display: Own advances each monitor
/// from its own theme, Same gives every monitor the next theme of the target monitor, Target changes only the target
/// monitor. In Random two monitors get the same theme only when no other candidate is left.
pub fn next_assignments(input: &CycleInput, random: &mut impl FnMut(usize) -> usize) -> CyclePlan {
    let mut changes = Vec::new();
    if input.display_type != DisplayScreenType::PerDisplay {
        let list = candidates(input, &input.selected);
        if let Some(folder) = pick(input.mode, &list, &input.selected, &[], random) {
            changes.push(CycleChange { monitor: None, folder });
        }
        return CyclePlan { changes };
    }
    match input.scope {
        CycleMonitorType::Own => {
            let mut taken: Vec<String> = Vec::new();
            for (id, current) in &input.monitors {
                let list = candidates(input, current);
                if let Some(folder) = pick(input.mode, &list, current, &taken, random) {
                    taken.push(folder.clone());
                    changes.push(CycleChange {
                        monitor: Some(id.clone()),
                        folder,
                    });
                }
            }
        }
        CycleMonitorType::Same => {
            let leader = input
                .monitors
                .iter()
                .find(|(id, _)| *id == input.target)
                .or_else(|| input.monitors.first());
            if let Some((_, current)) = leader {
                let list = candidates(input, current);
                if let Some(folder) = pick(input.mode, &list, current, &[], random) {
                    for (id, shown) in &input.monitors {
                        if *shown != folder {
                            changes.push(CycleChange {
                                monitor: Some(id.clone()),
                                folder: folder.clone(),
                            });
                        }
                    }
                }
            }
        }
        CycleMonitorType::Target => {
            if let Some((id, current)) = input.monitors.iter().find(|(id, _)| *id == input.target) {
                let list = candidates(input, current);
                if let Some(folder) = pick(input.mode, &list, current, &[], random) {
                    changes.push(CycleChange {
                        monitor: Some(id.clone()),
                        folder,
                    });
                }
            }
        }
    }
    // The target monitor goes last: the Use path stores the theme it applies as `Library.Selected`.
    changes.sort_by_key(|change| change.monitor.as_deref() == Some(input.target.as_str()));
    CyclePlan { changes }
}

/// Whether a cycling step would change anything now (the legacy `Check` joined with the count rule of `Change`).
pub fn can_cycle(input: &CycleInput) -> bool {
    !next_assignments(input, &mut |_| 0).changes.is_empty()
}

/// A random index below `bound` (at least 1) from std's randomly keyed hasher: cycling needs no more, and the workspace
/// takes no random-number crate for it.
pub fn random_below(bound: usize) -> usize {
    let value = std::collections::hash_map::RandomState::new().build_hasher().finish();
    usize::try_from(value % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
}

/// The folders cycling may pick from, in the library's sort order (as the Portal lists them): the themes of a scan this
/// build can use (compatible and of a playable type). Themes with equal sort keys keep their folder-name order.
pub fn library_order(
    mut themes: Vec<LibraryTheme>,
    playable: &[WallpaperType],
    mode: SortMode,
    kind: SortKind,
    locale: &str,
) -> Vec<String> {
    themes.retain(|theme| theme.compatibility == Compatibility::Compatible && playable.contains(&theme.info.kind));
    sort(&mut themes, mode, kind, locale);
    themes.into_iter().map(|theme| theme.folder).collect()
}

/// The running module: when its interval started and how long it is.
#[derive(Debug, Clone, Copy)]
struct Running {
    armed_at: Instant,
    interval: Duration,
}

/// The cycling module: it exists only while `Cycling.Active` is on (D-008). The cycle starts from zero when the service
/// starts (D-21): nothing of the legacy `PassingTime` is kept.
#[derive(Debug, Default)]
pub struct CyclingModule {
    running: Option<Running>,
}

/// The interval as a timer period, at least 1 ms.
fn period_ms(interval: Duration) -> u32 {
    u32::try_from(interval.as_millis().max(1)).unwrap_or(u32::MAX)
}

impl CyclingModule {
    /// Starts or stops the module to match `Cycling.Active` and follows `TransitionTime` (seconds); the timer to arm or
    /// kill, if any. A changed interval re-arms the timer with the new interval minus the time already passed.
    pub fn follow(&mut self, active: bool, seconds: u32, now: Instant) -> Option<TimerCommand> {
        let interval = Duration::from_secs(u64::from(seconds));
        match (&mut self.running, active) {
            (None, true) => {
                self.running = start_module(MODULE, true, || {
                    Ok(Running {
                        armed_at: now,
                        interval,
                    })
                });
                self.running.map(|_| TimerCommand::Arm {
                    id: CYCLING_TIMER,
                    ms: period_ms(interval),
                })
            }
            (Some(_), false) => {
                self.running = None;
                crate::modules::module_off(MODULE);
                Some(TimerCommand::Kill(CYCLING_TIMER))
            }
            (Some(running), true) if running.interval != interval => {
                running.interval = interval;
                let left = interval.saturating_sub(now.saturating_duration_since(running.armed_at));
                Some(TimerCommand::Arm {
                    id: CYCLING_TIMER,
                    ms: period_ms(left),
                })
            }
            _ => None,
        }
    }

    /// Whether the module exists.
    pub fn exists(&self) -> bool {
        self.running.is_some()
    }

    /// The timer fired: the next interval starts now; `None` while the module is off.
    pub fn restart(&mut self, now: Instant) -> Option<TimerCommand> {
        self.running.as_mut().map(|running| {
            running.armed_at = now;
            TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: period_ms(running.interval),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use sucrose_core::{library::scan, version::LegacyVersion};

    use super::*;

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items
            .iter()
            .map(|(id, theme)| ((*id).to_owned(), (*theme).to_owned()))
            .collect()
    }

    /// A library of the themes a, b, c, d in that order, Per display, Own, Sequential, nothing excluded.
    fn input() -> CycleInput {
        CycleInput {
            themes: names(&["a", "b", "c", "d"]),
            exclusion: Vec::new(),
            mode: TransitionCycleType::Sequential,
            scope: CycleMonitorType::Own,
            display_type: DisplayScreenType::PerDisplay,
            selected: "a".to_owned(),
            monitors: pairs(&[("M1", "a")]),
            target: "M1".to_owned(),
        }
    }

    /// A random source that answers from a script and then with 0.
    fn scripted(answers: &[usize]) -> impl FnMut(usize) -> usize {
        let mut answers = answers.iter().copied();
        move |_| answers.next().unwrap_or(0)
    }

    fn change(monitor: Option<&str>, folder: &str) -> CycleChange {
        CycleChange {
            monitor: monitor.map(str::to_owned),
            folder: folder.to_owned(),
        }
    }

    #[test]
    fn sequential_takes_the_next_theme_in_the_library_order_and_wraps() {
        let mut one = input();
        one.monitors = pairs(&[("M1", "b")]);
        assert_eq!(
            next_assignments(&one, &mut scripted(&[])).changes,
            [change(Some("M1"), "c")]
        );
        one.monitors = pairs(&[("M1", "d")]);
        assert_eq!(
            next_assignments(&one, &mut scripted(&[])).changes,
            [change(Some("M1"), "a")],
            "after the last theme the first one follows"
        );
        // A current theme the library does not have starts at the first theme.
        one.monitors = pairs(&[("M1", "gone")]);
        assert_eq!(
            next_assignments(&one, &mut scripted(&[])).changes,
            [change(Some("M1"), "a")]
        );
    }

    #[test]
    fn random_never_picks_the_current_theme() {
        let mut one = input();
        one.mode = TransitionCycleType::Random;
        one.monitors = pairs(&[("M1", "b")]);
        for pick in 0..3 {
            let plan = next_assignments(&one, &mut scripted(&[pick]));
            assert_eq!(plan.changes.len(), 1);
            assert_ne!(plan.changes[0].folder, "b", "pick {pick}");
        }
        // Whatever the source answers, the index is kept inside the candidates.
        let plan = next_assignments(&one, &mut |_| 1_000_003);
        assert_ne!(plan.changes[0].folder, "b");
    }

    #[test]
    fn two_monitors_get_different_themes_in_random_unless_one_is_left() {
        let mut two = input();
        two.mode = TransitionCycleType::Random;
        // Both monitors show a: whatever the source answers, they get two different themes.
        two.monitors = pairs(&[("M1", "a"), ("M2", "a")]);
        for first in 0..3 {
            for second in 0..3 {
                let plan = next_assignments(&two, &mut scripted(&[first, second]));
                assert_eq!(plan.changes.len(), 2);
                assert_ne!(plan.changes[0].folder, plan.changes[1].folder, "{first} {second}");
            }
        }
        // With one other theme left both get it.
        two.themes = names(&["a", "b"]);
        let plan = next_assignments(&two, &mut scripted(&[]));
        // The target monitor (M1) is applied last.
        assert_eq!(plan.changes, [change(Some("M2"), "b"), change(Some("M1"), "b")]);
    }

    #[test]
    fn each_monitor_in_its_own_order_advances_from_its_own_theme() {
        let mut two = input();
        two.monitors = pairs(&[("M1", "a"), ("M2", "c")]);
        two.target = "M2".to_owned();
        assert_eq!(
            next_assignments(&two, &mut scripted(&[])).changes,
            [change(Some("M1"), "b"), change(Some("M2"), "d")]
        );
        // Two monitors that show the same theme each advance from it.
        two.monitors = pairs(&[("M1", "b"), ("M2", "b")]);
        assert_eq!(
            next_assignments(&two, &mut scripted(&[])).changes,
            [change(Some("M1"), "c"), change(Some("M2"), "c")]
        );
    }

    #[test]
    fn all_monitors_get_the_same_next_theme() {
        let mut two = input();
        two.scope = CycleMonitorType::Same;
        two.monitors = pairs(&[("M1", "a"), ("M2", "c")]);
        two.target = "M2".to_owned();
        // The next theme is the one after the target monitor's theme; a monitor that shows it already is left alone.
        assert_eq!(
            next_assignments(&two, &mut scripted(&[])).changes,
            [change(Some("M1"), "d"), change(Some("M2"), "d")]
        );
        two.monitors = pairs(&[("M1", "a"), ("M2", "d")]);
        assert_eq!(
            next_assignments(&two, &mut scripted(&[])).changes,
            [change(Some("M2"), "a")],
            "M2 shows d, the next after d is a, M1 shows a already"
        );
        two.mode = TransitionCycleType::Random;
        two.monitors = pairs(&[("M1", "a"), ("M2", "c")]);
        let plan = next_assignments(&two, &mut scripted(&[1]));
        assert_eq!(plan.changes.len(), 2);
        assert_eq!(plan.changes[0].folder, plan.changes[1].folder);
        assert_ne!(plan.changes[0].folder, "c");
    }

    #[test]
    fn only_the_target_monitor_changes() {
        let mut two = input();
        two.scope = CycleMonitorType::Target;
        two.monitors = pairs(&[("M1", "a"), ("M2", "c")]);
        two.target = "M2".to_owned();
        assert_eq!(
            next_assignments(&two, &mut scripted(&[])).changes,
            [change(Some("M2"), "d")]
        );
        // A target that plays nothing changes nothing.
        two.target = "M3".to_owned();
        assert!(next_assignments(&two, &mut scripted(&[])).changes.is_empty());
    }

    #[test]
    fn span_and_duplicate_change_their_one_theme() {
        for display in [DisplayScreenType::SpanAcross, DisplayScreenType::SameDuplicate] {
            let mut every = input();
            every.display_type = display;
            every.selected = "b".to_owned();
            every.monitors = pairs(&[("M1", "b"), ("M2", "b")]);
            // Whatever the several-monitors choice says, there is one theme and one change.
            for scope in [CycleMonitorType::Own, CycleMonitorType::Same, CycleMonitorType::Target] {
                every.scope = scope;
                assert_eq!(
                    next_assignments(&every, &mut scripted(&[])).changes,
                    [change(None, "c")],
                    "{display:?} {scope:?}"
                );
            }
        }
    }

    #[test]
    fn excluded_themes_are_skipped_but_the_current_one_still_counts() {
        let mut one = input();
        one.exclusion = names(&["b", "c"]);
        one.monitors = pairs(&[("M1", "a")]);
        assert_eq!(
            next_assignments(&one, &mut scripted(&[])).changes,
            [change(Some("M1"), "d")],
            "b and c are skipped"
        );
        // The current theme is excluded and still the place the order continues from.
        one.exclusion = names(&["a", "c"]);
        assert_eq!(
            next_assignments(&one, &mut scripted(&[])).changes,
            [change(Some("M1"), "b")]
        );
        one.mode = TransitionCycleType::Random;
        for pick in 0..4 {
            let plan = next_assignments(&one, &mut scripted(&[pick]));
            assert!(matches!(plan.changes[0].folder.as_str(), "b" | "d"), "{plan:?}");
        }
    }

    #[test]
    fn an_empty_or_one_theme_library_does_not_cycle() {
        let mut empty = input();
        empty.themes = Vec::new();
        assert!(!can_cycle(&empty));
        assert!(next_assignments(&empty, &mut scripted(&[])).changes.is_empty());

        let mut single = input();
        single.themes = names(&["a"]);
        assert!(!can_cycle(&single));

        // The other themes are all excluded (or, as a library without them, incompatible).
        let mut excluded = input();
        excluded.exclusion = names(&["b", "c", "d"]);
        assert!(!can_cycle(&excluded));
        for mode in [TransitionCycleType::Sequential, TransitionCycleType::Random] {
            excluded.mode = mode;
            assert!(next_assignments(&excluded, &mut scripted(&[])).changes.is_empty());
        }

        // No monitor plays: nothing to change in Per display.
        let mut nothing = input();
        nothing.monitors = Vec::new();
        assert!(!can_cycle(&nothing));
        assert!(can_cycle(&input()));
    }

    /// A scratch folder of its own (per process and per test), removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "sucrose-cycling-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("the scratch folder can be created");
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A video theme with the title "Same" in the folder `name` of `library`; `app_version` is the version it was made for.
    fn write_theme(library: &std::path::Path, name: &str, app_version: &str) {
        let dir = library.join(name);
        fs::create_dir_all(&dir).expect("the theme folder");
        let info = format!(
            r#"{{"AppVersion":"{app_version}","Version":"1.0.0.0","Title":"Same","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}}"#
        );
        fs::write(dir.join("SucroseInfo.json"), info).expect("info");
        for file in ["th.jpg", "pv.gif", "v.mp4"] {
            fs::write(dir.join(file), b"x").expect("file");
        }
    }

    #[test]
    fn themes_with_equal_sort_keys_keep_their_folder_order() {
        let scratch = Scratch::new();
        // Written out of order, all with the same title: the sort keys are equal, so the folder names decide.
        for name in ["c", "a", "d", "b"] {
            write_theme(&scratch.0, name, "1.0.0.0");
        }
        // A staging folder and a theme that needs a newer app are never candidates.
        write_theme(&scratch.0, "e.tmp", "1.0.0.0");
        write_theme(&scratch.0, "f", "99.0.0.0");
        let found = scan(&scratch.0, &LegacyVersion::parse("1.0.0.0").expect("a version")).expect("the library scans");
        let playable = [WallpaperType::Video];
        for kind in [SortKind::Ascending, SortKind::Descending] {
            let order = library_order(found.themes.clone(), &playable, SortMode::Name, kind, "en");
            assert_eq!(order, ["a", "b", "c", "d"], "{kind:?}");
        }
        // A type the service does not play is no candidate either.
        assert!(
            library_order(
                found.themes,
                &[WallpaperType::Web],
                SortMode::Name,
                SortKind::Ascending,
                "en"
            )
            .is_empty()
        );
    }

    #[test]
    fn the_cycling_module_exists_only_while_cycling_is_on() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        assert_eq!(module.follow(false, 1800, start), None, "off: nothing starts");
        assert!(!module.exists());
        assert_eq!(module.restart(start), None);

        assert_eq!(
            module.follow(true, 1800, start),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 1_800_000
            })
        );
        assert!(module.exists());
        assert_eq!(
            module.follow(true, 1800, start + Duration::from_secs(5)),
            None,
            "already running"
        );

        // A new interval counts the time that already passed.
        assert_eq!(
            module.follow(true, 600, start + Duration::from_secs(100)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 500_000
            })
        );
        assert_eq!(
            module.follow(true, 60, start + Duration::from_secs(1000)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 1
            }),
            "an interval that already passed fires at once"
        );
        // A fired timer starts the next interval in full.
        assert_eq!(
            module.restart(start + Duration::from_secs(1001)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 60_000
            })
        );

        assert_eq!(module.follow(false, 60, start), Some(TimerCommand::Kill(CYCLING_TIMER)));
        assert!(!module.exists());
        assert_eq!(module.follow(false, 60, start), None);
        assert_eq!(module.restart(start), None);
    }

    #[test]
    fn an_excluded_current_theme_with_one_other_theme_switches_to_it() {
        // The legacy Change(): the list is the themes not excluded plus the current one, and it needs two entries.
        for mode in [TransitionCycleType::Sequential, TransitionCycleType::Random] {
            let mut one = input();
            one.mode = mode;
            one.themes = names(&["a", "b"]);
            one.exclusion = names(&["a"]);
            one.monitors = pairs(&[("M1", "a")]);
            assert!(can_cycle(&one));
            assert_eq!(
                next_assignments(&one, &mut scripted(&[])).changes,
                [change(Some("M1"), "b")],
                "{mode:?}"
            );
        }
    }

    #[test]
    fn one_candidate_without_the_current_theme_in_the_list_does_not_switch() {
        // Only b can be picked and the current theme is not in the library (deleted, or nothing selected): the legacy
        // Check would fire, the legacy Change() finds one entry and changes nothing.
        for mode in [TransitionCycleType::Sequential, TransitionCycleType::Random] {
            let mut one = input();
            one.mode = mode;
            one.themes = names(&["a", "b"]);
            one.exclusion = names(&["a"]);
            one.monitors = pairs(&[("M1", "gone")]);
            assert!(!can_cycle(&one), "{mode:?}");
            assert!(next_assignments(&one, &mut scripted(&[])).changes.is_empty());
            one.display_type = DisplayScreenType::SameDuplicate;
            one.selected = String::new();
            assert!(next_assignments(&one, &mut scripted(&[])).changes.is_empty());
        }
    }
}
