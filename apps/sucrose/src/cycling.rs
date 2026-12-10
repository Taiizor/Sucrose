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

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    time::SystemTime,
};

use sucrose_core::{
    library::{Compatibility, LibraryTheme, is_staging, sort},
    settings::{CycleMonitorType, DisplayScreenType, RuleCondition, SortKind, SortMode, TransitionCycleType},
    theme::{INFO_FILE, WallpaperType},
};
pub use sucrose_ipc::portal::CyclingView;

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

/// What the library scan of the cycling lists was made for: when none of it changes, the list of folders is the same.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ThemeKey {
    location: PathBuf,
    /// What the library held, by [`library_stamp`]; `None` when it could not be listed.
    entries: Option<Vec<EntryStamp>>,
    mode: SortMode,
    kind: SortKind,
    locale: String,
}

/// One entry of the library as the scan sees it, without opening a theme's files: its name, when the entry itself last
/// changed (for a theme folder: a file added, removed or renamed inside it) and when its SucroseInfo.json last changed
/// (`None` while there is none). The description decides compatibility and holds the title the sort reads.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EntryStamp {
    name: OsString,
    modified: Option<SystemTime>,
    info: Option<SystemTime>,
}

/// The stamps of the entries of the library in `location` that the scan looks at (staging folders are skipped, as the scan
/// skips them), in name order; `None` when the folder cannot be listed. The library folder's own modified time is not enough:
/// the file system gives two changes close together the same time, and a write inside a theme folder never moves it. The
/// times are read from each item itself: on Windows the copy that a folder listing returns is updated late.
fn library_stamp(location: &Path) -> Option<Vec<EntryStamp>> {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|metadata| metadata.modified()).ok();
    let mut stamps = Vec::new();
    for entry in std::fs::read_dir(location).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        if is_staging(&name.to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        stamps.push(EntryStamp {
            modified: modified(&path),
            info: modified(&path.join(INFO_FILE)),
            name,
        });
    }
    stamps.sort_by(|left, right| left.name.cmp(&right.name));
    Some(stamps)
}

/// The folders cycling may pick from, kept between two events. The tray menu and the Portal's cycling view are made after
/// every loop event and must not run the compatibility check of every theme each time on the loop thread (D-012), so the list
/// is kept until an entry of the library (see [`library_stamp`]), the sort or the language change, or until
/// [`ThemeCache::invalidate`]. Telling whether the library changed costs one listing of the folder and two metadata reads
/// per theme; no theme file is opened.
#[derive(Debug, Default)]
pub struct ThemeCache {
    kept: Option<(ThemeKey, Vec<String>)>,
}

impl ThemeCache {
    /// Forgets the list, so the next [`ThemeCache::themes`] scans again.
    pub fn invalidate(&mut self) {
        self.kept = None;
    }

    /// The cycling folders of the library in `location` sorted by `mode` and `kind`: the kept list while nothing it was made
    /// for changed, else `scan`'s answer, which is kept.
    pub fn themes(
        &mut self,
        location: &Path,
        mode: SortMode,
        kind: SortKind,
        locale: &str,
        scan: impl FnOnce() -> Vec<String>,
    ) -> &[String] {
        let key = ThemeKey {
            location: location.to_owned(),
            entries: library_stamp(location),
            mode,
            kind,
            locale: locale.to_owned(),
        };
        if self.kept.as_ref().is_none_or(|(kept, _)| *kept != key) {
            self.kept = Some((key, scan()));
        }
        self.kept.as_ref().map_or(&[], |(_, themes)| themes.as_slice())
    }
}

/// The running module: when its interval started and how long it is.
#[derive(Debug, Clone, Copy)]
struct Running {
    armed_at: Instant,
    interval: Duration,
    /// How much of the interval had passed when a rule stopped the clock (D-21); `None` while it runs.
    held: Option<Duration>,
}

impl Running {
    /// How much of the interval has passed at `now`, never more than the interval.
    fn elapsed(&self, now: Instant) -> Duration {
        self.held
            .unwrap_or_else(|| now.saturating_duration_since(self.armed_at))
            .min(self.interval)
    }

    /// What is left of the interval at `now`.
    fn left(&self, now: Instant) -> Duration {
        self.interval.saturating_sub(self.elapsed(now))
    }
}

/// The cycling module: it exists only while `Cycling.Active` is on (D-008). The cycle starts from zero when the service
/// starts (D-21): nothing of the legacy `PassingTime` is kept.
#[derive(Debug, Default)]
pub struct CyclingModule {
    running: Option<Running>,
    /// Counts every change of the clock (start, stop, a new interval, a hold, a restart): the Portal's countdown is sent again
    /// when it moves.
    epoch: u64,
}

/// How long after an interval started a timer event or a Change Wallpaper counts as the same change (the shortest interval is
/// 10 s, so no ordinary timer event is this early).
const FRESH_INTERVAL: Duration = Duration::from_secs(1);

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
                        held: None,
                    })
                });
                self.epoch += 1;
                self.running.map(|_| TimerCommand::Arm {
                    id: CYCLING_TIMER,
                    ms: period_ms(interval),
                })
            }
            (Some(_), false) => {
                self.running = None;
                self.epoch += 1;
                crate::modules::module_off(MODULE);
                Some(TimerCommand::Kill(CYCLING_TIMER))
            }
            (Some(running), true) if running.interval != interval => {
                running.interval = interval;
                self.epoch += 1;
                // A held clock stays held: it counts what had passed against the new interval when it continues.
                if running.held.is_some() {
                    return None;
                }
                Some(TimerCommand::Arm {
                    id: CYCLING_TIMER,
                    ms: period_ms(running.left(now)),
                })
            }
            _ => None,
        }
    }

    /// Whether the module exists.
    pub fn exists(&self) -> bool {
        self.running.is_some()
    }

    /// The timer fired, or Change Wallpaper was chosen: the next interval starts now in full; `None` while the module is off
    /// or a rule holds the clock.
    pub fn restart(&mut self, now: Instant) -> Option<TimerCommand> {
        let running = self.running.as_mut().filter(|running| running.held.is_none())?;
        running.armed_at = now;
        self.epoch += 1;
        Some(TimerCommand::Arm {
            id: CYCLING_TIMER,
            ms: period_ms(running.interval),
        })
    }

    /// A rule pauses or closes the wallpaper: the clock stops and keeps what had passed (D-21). Nothing while the module is off
    /// or the clock is held already.
    pub fn pause(&mut self, now: Instant) -> Option<TimerCommand> {
        let running = self.running.as_mut().filter(|running| running.held.is_none())?;
        running.held = Some(running.elapsed(now));
        self.epoch += 1;
        tracing::info!(left_ms = period_ms(running.left(now)), "cycling paused");
        Some(TimerCommand::Kill(CYCLING_TIMER))
    }

    /// The wallpaper plays again: the clock continues with the time that was left (D-21). Nothing unless it was held.
    pub fn resume(&mut self, now: Instant) -> Option<TimerCommand> {
        let running = self.running.as_mut().filter(|running| running.held.is_some())?;
        let left = running.left(now);
        running.armed_at = now.checked_sub(running.elapsed(now)).unwrap_or(now);
        running.held = None;
        self.epoch += 1;
        tracing::info!(remaining_ms = period_ms(left), "cycling resumed");
        Some(TimerCommand::Arm {
            id: CYCLING_TIMER,
            ms: period_ms(left),
        })
    }

    /// Whether a rule holds the clock.
    pub fn paused(&self) -> bool {
        self.running.is_some_and(|running| running.held.is_some())
    }

    /// The time until the next change at `now`: the time that is left, frozen while a rule holds the clock; `None` while the
    /// module is off.
    pub fn remaining(&self, now: Instant) -> Option<Duration> {
        self.running.map(|running| running.left(now))
    }

    /// Whether the interval started less than [`FRESH_INTERVAL`] ago: a timer event that arrives then was on its way when
    /// Change Wallpaper (or the timer itself) restarted the interval, and the wallpaper changed just now, so it changes once.
    pub fn fresh(&self, now: Instant) -> bool {
        self.running
            .is_some_and(|running| running.held.is_none() && running.elapsed(now) < FRESH_INTERVAL)
    }

    /// A number that changes whenever the clock does (start, stop, a new interval, a hold, a restart).
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// What the Portal is told about cycling (SVC-01, D-21): the time to the next change, the condition that holds the clock, whether
/// the library has too few themes to cycle and whether the wallpaper is one theme on every screen. `input` is what the next
/// step would be made from.
pub fn view(module: &CyclingModule, now: Instant, paused_by: Option<RuleCondition>, input: &CycleInput) -> CyclingView {
    let current: Vec<&str> = std::iter::once(input.selected.as_str())
        .chain(input.monitors.iter().map(|(_, theme)| theme.as_str()))
        .collect();
    CyclingView {
        next_in_ms: module.remaining(now).map(period_ms_or_zero),
        paused_by: paused_by.filter(|_| module.paused()),
        too_few: current.iter().all(|theme| candidates(input, theme).len() < 2),
        single_wallpaper: input.display_type != DisplayScreenType::PerDisplay,
    }
}

/// `left` in milliseconds, 0 for none.
fn period_ms_or_zero(left: Duration) -> u32 {
    u32::try_from(left.as_millis()).unwrap_or(u32::MAX)
}

/// What decides that the Portal is told about cycling again: the clock's epoch and the parts of the view that are not the
/// countdown (the Portal counts down by itself).
pub type ViewKey = (u64, Option<RuleCondition>, bool, bool, bool);

/// The [`ViewKey`] of `view` made at the clock's `epoch`.
pub fn view_key(epoch: u64, view: &CyclingView) -> ViewKey {
    (
        epoch,
        view.paused_by,
        view.too_few,
        view.single_wallpaper,
        view.next_in_ms.is_some(),
    )
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// The SucroseInfo.json of a video theme with the title "Same"; `app_version` is the version it was made for.
    fn theme_info(app_version: &str) -> String {
        format!(
            r#"{{"AppVersion":"{app_version}","Version":"1.0.0.0","Title":"Same","Thumbnail":"th.jpg","Preview":"pv.gif","Type":3,"Source":"v.mp4"}}"#
        )
    }

    /// A video theme with the title "Same" in the folder `name` of `library`; `app_version` is the version it was made for.
    fn write_theme(library: &std::path::Path, name: &str, app_version: &str) {
        let dir = library.join(name);
        fs::create_dir_all(&dir).expect("the theme folder");
        fs::write(dir.join("SucroseInfo.json"), theme_info(app_version)).expect("info");
        for file in ["th.jpg", "pv.gif", "v.mp4"] {
            fs::write(dir.join(file), b"x").expect("file");
        }
    }

    /// Sets the modified time of a file or a folder. A test makes the file system's clock explicit with it: the time a change
    /// left unmoved (two changes within one step of the clock) or moved by one step.
    pub(crate) fn set_modified(path: &std::path::Path, time: SystemTime) {
        let mut options = fs::OpenOptions::new();
        options.write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // FILE_FLAG_BACKUP_SEMANTICS opens a folder.
            options.custom_flags(0x0200_0000);
        }
        #[cfg(not(windows))]
        {
            if path.is_dir() {
                options.write(false).read(true);
            }
        }
        options
            .open(path)
            .and_then(|file| file.set_modified(time))
            .expect("the modified time is set");
    }

    /// The modified time of a file or a folder, read from the item itself.
    pub(crate) fn modified(path: &std::path::Path) -> SystemTime {
        fs::metadata(path)
            .and_then(|metadata| metadata.modified())
            .expect("a modified time")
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
    fn a_pausing_or_closing_rule_stops_the_clock_and_the_resume_continues_from_where_it_was() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        // Off: nothing to hold or continue.
        assert_eq!(module.pause(start), None);
        assert_eq!(module.resume(start), None);
        assert_eq!(module.remaining(start), None);

        assert!(module.follow(true, 600, start).is_some());
        let epoch = module.epoch();
        // A rule pauses the wallpaper 100 s in: the timer is killed and 500 s are left.
        let at = start + Duration::from_secs(100);
        assert_eq!(module.pause(at), Some(TimerCommand::Kill(CYCLING_TIMER)));
        assert!(module.paused());
        assert_ne!(module.epoch(), epoch);
        assert_eq!(module.pause(at), None, "held already");
        // However long the rule holds, the time left does not move.
        assert_eq!(
            module.remaining(start + Duration::from_secs(5000)),
            Some(Duration::from_secs(500))
        );
        // A timer that was already on its way finds the clock held: nothing restarts.
        assert_eq!(module.restart(start + Duration::from_secs(5000)), None);
        // The rule lets go much later: the clock continues with 500 s.
        let later = start + Duration::from_secs(9000);
        assert_eq!(
            module.resume(later),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 500_000
            })
        );
        assert!(!module.paused());
        assert_eq!(module.resume(later), None, "running already");
        assert_eq!(
            module.remaining(later + Duration::from_secs(200)),
            Some(Duration::from_secs(300))
        );
        // A second hold counts the time since the resume.
        assert_eq!(
            module.pause(later + Duration::from_secs(200)),
            Some(TimerCommand::Kill(CYCLING_TIMER))
        );
        assert_eq!(
            module.resume(later + Duration::from_secs(900)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 300_000
            })
        );
        // Switching cycling off while held ends the module and kills the timer once more.
        module.pause(later + Duration::from_secs(1000));
        assert_eq!(
            module.follow(false, 600, later + Duration::from_secs(1000)),
            Some(TimerCommand::Kill(CYCLING_TIMER))
        );
        assert!(!module.exists() && !module.paused());
    }

    #[test]
    fn a_new_interval_counts_the_time_already_passed() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        module.follow(true, 600, start);
        // Running: 100 s passed, the new interval is 400 s, so 300 s are left.
        assert_eq!(
            module.follow(true, 400, start + Duration::from_secs(100)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 300_000
            })
        );
        // Held: no timer is armed, and the passed time counts against the new interval when it continues.
        let held_at = start + Duration::from_secs(150);
        module.pause(held_at);
        assert_eq!(module.follow(true, 1000, held_at + Duration::from_secs(50)), None);
        assert!(module.paused());
        assert_eq!(module.remaining(held_at), Some(Duration::from_secs(850)));
        assert_eq!(
            module.resume(held_at + Duration::from_secs(60)),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 850_000
            })
        );
        // A held clock whose new interval is already over fires at once when it continues.
        module.pause(held_at + Duration::from_secs(60));
        module.follow(true, 100, held_at);
        assert_eq!(
            module.resume(held_at),
            Some(TimerCommand::Arm {
                id: CYCLING_TIMER,
                ms: 1
            })
        );
    }

    #[test]
    fn the_view_says_next_change_paused_or_too_few() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        let mut one = input();
        // Off: no countdown, nothing paused.
        let off = view(&module, start, None, &one);
        assert_eq!(off.next_in_ms, None);
        assert_eq!(off.paused_by, None);
        assert!(!off.too_few && !off.single_wallpaper);

        module.follow(true, 600, start);
        let running = view(
            &module,
            start + Duration::from_secs(100),
            Some(RuleCondition::Lock),
            &one,
        );
        assert_eq!(running.next_in_ms, Some(500_000));
        assert_eq!(running.paused_by, None, "a condition says nothing while the clock runs");

        module.pause(start + Duration::from_secs(100));
        let held = view(
            &module,
            start + Duration::from_secs(900),
            Some(RuleCondition::Lock),
            &one,
        );
        assert_eq!(held.next_in_ms, Some(500_000), "the time that is left, frozen");
        assert_eq!(held.paused_by, Some(RuleCondition::Lock));

        // One theme in the library, or every other one excluded: too few. The current theme counts even when excluded.
        one.themes = names(&["a"]);
        assert!(view(&module, start, None, &one).too_few);
        one.themes = names(&["a", "b", "c"]);
        one.exclusion = names(&["b", "c"]);
        assert!(view(&module, start, None, &one).too_few);
        one.exclusion = names(&["a", "c"]);
        assert!(!view(&module, start, None, &one).too_few);

        // One theme on every screen in Span and Duplicate.
        for display in [DisplayScreenType::SpanAcross, DisplayScreenType::SameDuplicate] {
            one.display_type = display;
            assert!(view(&module, start, None, &one).single_wallpaper, "{display:?}");
        }
        one.display_type = DisplayScreenType::PerDisplay;
        assert!(!view(&module, start, None, &one).single_wallpaper);
    }

    #[test]
    fn a_tray_change_and_a_timer_that_arrive_together_change_the_wallpaper_once() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        module.follow(true, 600, start);
        // Nothing fresh at the start's own timer: the interval is the whole 600 s.
        assert!(!module.fresh(start + Duration::from_secs(600)));
        // Change Wallpaper restarts the interval; the timer event that was on its way finds it fresh and does nothing.
        let at = start + Duration::from_secs(600);
        assert!(module.restart(at).is_some());
        assert!(module.fresh(at + Duration::from_millis(5)));
        assert!(!module.fresh(at + Duration::from_secs(2)));
        // The same the other way round: the timer restarted the interval, a Change Wallpaper right behind it is the same change.
        module.restart(at + Duration::from_secs(600));
        assert!(module.fresh(at + Duration::from_secs(600) + Duration::from_millis(5)));
        // A held clock has no fresh interval, and a module that is off has none either.
        module.pause(at + Duration::from_secs(601));
        assert!(!module.fresh(at + Duration::from_secs(601)));
        module.follow(false, 600, at);
        assert!(!module.fresh(at));
    }

    #[test]
    fn the_view_is_sent_again_when_the_clock_or_what_the_portal_shows_changes() {
        let start = Instant::now();
        let mut module = CyclingModule::default();
        let one = input();
        module.follow(true, 600, start);
        let first = view_key(module.epoch(), &view(&module, start, None, &one));
        // Time passing alone is the Portal's own countdown: the key stays.
        let later = view(&module, start + Duration::from_secs(30), None, &one);
        assert_eq!(first, view_key(module.epoch(), &later));
        // A restart moves the clock, a hold changes what is shown.
        module.restart(start + Duration::from_secs(30));
        assert_ne!(first, view_key(module.epoch(), &view(&module, start, None, &one)));
        let before = view_key(module.epoch(), &view(&module, start, Some(RuleCondition::Lock), &one));
        module.pause(start + Duration::from_secs(40));
        assert_ne!(
            before,
            view_key(module.epoch(), &view(&module, start, Some(RuleCondition::Lock), &one))
        );
    }

    #[test]
    fn the_theme_list_is_scanned_again_only_when_the_library_or_the_sort_changes() {
        let scratch = Scratch::new();
        let mut cache = ThemeCache::default();
        let scans = std::cell::Cell::new(0_u32);
        let scan = || {
            scans.set(scans.get() + 1);
            vec!["a".to_owned()]
        };
        for _ in 0..3 {
            assert_eq!(
                cache.themes(&scratch.0, SortMode::Name, SortKind::Ascending, "en", scan),
                ["a"]
            );
        }
        assert_eq!(scans.get(), 1, "kept while nothing changed");
        cache.themes(&scratch.0, SortMode::Name, SortKind::Descending, "en", scan);
        assert_eq!(scans.get(), 2, "another sort");
        cache.themes(&scratch.0, SortMode::Name, SortKind::Descending, "tr", scan);
        assert_eq!(scans.get(), 3, "another language");
        cache.invalidate();
        cache.themes(&scratch.0, SortMode::Name, SortKind::Descending, "tr", scan);
        assert_eq!(scans.get(), 4, "forgotten");
    }

    #[test]
    fn a_theme_added_filled_edited_or_removed_is_seen_even_when_the_library_folder_keeps_its_time() {
        let scratch = Scratch::new();
        let library = scratch.0.as_path();
        let app = LegacyVersion::parse("1.0.0.0").expect("a version");
        let scans = std::cell::Cell::new(0_u32);
        let mut cache = ThemeCache::default();
        let mut look = || {
            cache
                .themes(library, SortMode::Name, SortKind::Ascending, "en", || {
                    scans.set(scans.get() + 1);
                    let found = scan(library, &app).expect("the library scans");
                    library_order(
                        found.themes,
                        &[WallpaperType::Video],
                        SortMode::Name,
                        SortKind::Ascending,
                        "en",
                    )
                })
                .to_vec()
        };
        let step = Duration::from_secs(1);

        write_theme(library, "a", "1.0.0.0");
        assert_eq!(look(), ["a"]);
        assert_eq!(look(), ["a"]);
        assert_eq!(scans.get(), 1, "kept while nothing changed");

        // A theme added within one clock step of the last change: the library folder keeps its time.
        let before = modified(library);
        write_theme(library, "b", "1.0.0.0");
        set_modified(library, before);
        assert_eq!(look(), ["a", "b"], "the new folder is seen by its name");

        // A folder made first and filled afterwards (an import or a copy into the final folder): what is written inside it
        // never moves the library folder's time.
        fs::create_dir(library.join("c")).expect("an empty folder");
        assert_eq!(look(), ["a", "b"], "an empty folder is no theme");
        write_theme(library, "c", "1.0.0.0");
        assert_eq!(look(), ["a", "b", "c"], "its description appeared");

        // The description first, the pictures and the video later: only the theme folder's own time moves.
        let d = library.join("d");
        fs::create_dir(&d).expect("a folder");
        fs::write(d.join("SucroseInfo.json"), theme_info("1.0.0.0")).expect("info");
        assert_eq!(
            look(),
            ["a", "b", "c"],
            "a description without its files is no theme yet"
        );
        let before = modified(&d);
        for file in ["th.jpg", "pv.gif", "v.mp4"] {
            fs::write(d.join(file), b"x").expect("file");
        }
        set_modified(&d, before + step);
        assert_eq!(look(), ["a", "b", "c", "d"], "its files arrived");

        // The description edited in place: no folder changes, only the file's own time moves.
        let info = library.join("a").join("SucroseInfo.json");
        let (folder_time, info_time) = (modified(&library.join("a")), modified(&info));
        fs::write(&info, theme_info("99.0.0.0")).expect("an edit");
        set_modified(&library.join("a"), folder_time);
        set_modified(&info, info_time + step);
        assert_eq!(
            look(),
            ["b", "c", "d"],
            "a theme that needs a newer app is no candidate"
        );
        fs::write(&info, theme_info("1.0.0.0")).expect("the edit undone");
        set_modified(&info, info_time + step * 2);
        assert_eq!(look(), ["a", "b", "c", "d"], "compatible again");

        // A theme removed within one clock step of the last change.
        let before = modified(library);
        fs::remove_dir_all(library.join("b")).expect("a theme is removed");
        set_modified(library, before);
        assert_eq!(look(), ["a", "c", "d"], "the removed folder is missed by its name");

        // A theme renamed within one clock step of the last change: the folder keeps its own times.
        let before = modified(library);
        fs::rename(library.join("c"), library.join("c2")).expect("a theme is renamed");
        set_modified(library, before);
        assert_eq!(look(), ["a", "c2", "d"], "the renamed folder is seen by its new name");

        // A staging folder is skipped by the scan, so filling it is no reason to scan again.
        let scanned = scans.get();
        write_theme(library, "e.tmp", "1.0.0.0");
        fs::write(library.join("e.tmp").join("more.bin"), b"x").expect("file");
        assert_eq!(look(), ["a", "c2", "d"]);
        assert_eq!(look(), ["a", "c2", "d"]);
        assert_eq!(scans.get(), scanned, "nothing the scan looks at changed");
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
