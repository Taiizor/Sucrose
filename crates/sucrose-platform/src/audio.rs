//! Which audio sessions a renderer may change (T-04-112). The renderer sets the volume of the audio sessions of its own
//! process tree (itself and the web engine processes it started) and of no other process, so the tree is worked out here,
//! without any OS call, from one snapshot of (process id, parent process id) pairs. The Windows module takes that snapshot
//! and applies the level; every other OS reports the call as unsupported.
//!
//! Also here, without any OS call, is which sound is another application's (the "play sound only when all applications
//! are silent" rule): [`plays_for_another`] over the audio sessions of Windows and [`sounds_for_another`] over the
//! process objects of Core Audio on macOS, [`heard_twice`], which asks again before it believes a yes there, and
//! [`BoundedRead`], which keeps a read of Core Audio that does not return from holding its caller.

use std::{
    collections::{BTreeSet, HashMap},
    marker::PhantomData,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

/// The process `root` and every process whose parent chain reaches it, in ascending order, each once.
///
/// A process the list does not connect to `root` is never part of the answer, a list that holds a cycle (a reused process
/// id can make one) ends instead of looping, and `root` 0 (the idle process, which owns the system sounds) gives nothing.
#[must_use]
pub fn descendants(root: u32, processes: &[(u32, u32)]) -> Vec<u32> {
    if root == 0 {
        return Vec::new();
    }
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(process, parent) in processes {
        children.entry(parent).or_default().push(process);
    }
    let mut tree = BTreeSet::from([root]);
    let mut next = vec![root];
    while let Some(parent) = next.pop() {
        for &child in children.get(&parent).map_or(&[][..], Vec::as_slice) {
            // A process already in the tree ends a cycle instead of being walked again.
            if tree.insert(child) {
                next.push(child);
            }
        }
    }
    tree.into_iter().collect()
}

/// What one audio session of the default render device says about itself, read without changing it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionReading {
    /// The process that owns the session; 0 for the system sounds.
    pub process: u32,
    /// Whether this is the system sounds session (the Windows notification sounds).
    pub system_sounds: bool,
    /// Whether the session is active: it has a stream that runs now.
    pub active: bool,
    /// Whether the session is muted.
    pub muted: bool,
    /// The session volume, 0.0 to 1.0.
    pub volume: f32,
}

/// Whether any of `sessions` is sound of another application: active, unmuted, above volume 0.0, owned by a process that is
/// not in `tree` (the service's own process tree) and not the system sounds (PLAY-04). With no session the answer is no,
/// and it does not depend on the order of the sessions. Only these fields are read; no name is ever looked at.
#[must_use]
pub fn plays_for_another(sessions: &[SessionReading], tree: &[u32]) -> bool {
    sessions.iter().any(|session| {
        session.active
            && !session.muted
            && session.volume > 0.0
            && !session.system_sounds
            && session.process != 0
            && !tree.contains(&session.process)
    })
}

/// The bundle id macOS gives the process that plays its alert sound (06-54 d_sound_beep). Like the notification sounds
/// of Windows it is no application's sound.
pub const ALERT_SOUNDS: &str = "systemsoundserverd";

/// The beginnings of the bundle ids of processes that play for an application without being its descendant: WebKit
/// plays a page's sound in a process that launchd starts (06-54 d_sound_own).
pub const PLAYS_FOR_AN_APP: &[&str] = &["com.apple.WebKit."];

/// One process object of Core Audio on macOS, with what tells whose sound it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacSound {
    /// The process that holds the object.
    pub process: u32,
    /// Its parent process; 0 where macOS does not tell.
    pub parent: u32,
    /// The process macOS holds responsible for it; `None` where macOS gives no answer.
    pub responsible: Option<u32>,
    /// Its bundle id; empty for a process without one.
    pub bundle: String,
    /// Whether its output runs now.
    pub running: bool,
}

/// Whether `sound` is Sucrose's own, for a service whose process tree is `tree` and for which macOS holds
/// `service_responsible` responsible. It is when
///
/// 1. its process is in the tree, or
/// 2. the process macOS holds responsible for it is in the tree (an opened `Sucrose.app`), or
/// 3. its bundle id begins with an entry of [`PLAYS_FOR_AN_APP`] and the process held responsible for it is the
///    service's (a service started from a shell), is missing or is itself.
///
/// By rule 3 the WebKit process of another program counts as own where macOS names nobody but that process.
#[must_use]
pub fn is_own(sound: &MacSound, tree: &[u32], service_responsible: Option<u32>) -> bool {
    if tree.contains(&sound.process) || sound.responsible.is_some_and(|holder| tree.contains(&holder)) {
        return true;
    }
    PLAYS_FOR_AN_APP.iter().any(|start| sound.bundle.starts_with(start))
        && sound
            .responsible
            .is_none_or(|holder| holder == sound.process || Some(holder) == service_responsible)
}

/// Whether any of `sounds` is sound of another application: its output runs, and it is neither process 0, nor the
/// alert sound ([`ALERT_SOUNDS`]), nor Sucrose's own ([`is_own`]). With no sound the answer is no, and it does not
/// depend on the order.
#[must_use]
pub fn sounds_for_another(sounds: &[MacSound], tree: &[u32], service_responsible: Option<u32>) -> bool {
    sounds.iter().any(|sound| {
        sound.running && sound.process != 0 && sound.bundle != ALERT_SOUNDS && !is_own(sound, tree, service_responsible)
    })
}

/// Whether two readings in a row say that another program has sound; a no is believed at once. One reading takes the list
/// of sounds before the list of processes, so an own process that ends between the two is in the first only and looks like
/// another program there. The next reading no longer has it.
///
/// # Errors
/// The first error of `heard`.
pub fn heard_twice<E>(mut heard: impl FnMut() -> Result<bool, E>) -> Result<bool, E> {
    Ok(heard()? && heard()?)
}

/// A read that may never return, run where no caller waits for it longer than the limit it gives: a call of Core Audio
/// while macOS's question about the sound stands (06-54 d_tap_unasked).
///
/// One job runs at a time, on a thread of its own. A caller that comes while the job of another is still within its
/// limit waits for its turn; while an earlier job has outlived its limit every caller gets `None` at once and nothing
/// is started, until that job has ended.
pub struct BoundedRead<T> {
    turns: Arc<Turns>,
    result: PhantomData<fn() -> T>,
}

/// Who may run next.
#[derive(Default)]
struct Turns {
    /// When the job that runs now is overdue; `None` while none runs.
    due: Mutex<Option<Instant>>,
    free: Condvar,
}

impl Turns {
    /// Every change of `due` is one assignment, so a panic of another holder leaves it whole.
    fn due(&self) -> MutexGuard<'_, Option<Instant>> {
        self.due.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The turn of one job: dropped when the job ends, also by a panic, and when its thread cannot start.
struct Turn(Arc<Turns>);

impl Drop for Turn {
    fn drop(&mut self) {
        *self.0.due() = None;
        self.0.free.notify_all();
    }
}

impl<T: Send + 'static> BoundedRead<T> {
    /// A reader that runs nothing yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            turns: Arc::default(),
            result: PhantomData,
        }
    }

    /// Runs `job` and gives what it returned, if it did within `limit` of this call.
    pub fn read(&self, limit: Duration, job: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let until = Instant::now() + limit;
        let mut due = self.turns.due();
        while let Some(overdue) = *due {
            let now = Instant::now();
            if now >= overdue || now >= until {
                return None;
            }
            due = self
                .turns
                .free
                .wait_timeout(due, overdue.min(until) - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *due = Some(Instant::now() + limit);
        drop(due);
        let turn = Turn(Arc::clone(&self.turns));
        let (sender, answer) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("bounded-read".to_owned())
            .spawn(move || {
                let value = job();
                // Free before the answer goes out, so the caller's next read finds it free.
                drop(turn);
                // Nobody listens any more when the job was too late.
                let _ = sender.send(value);
            })
            .ok()?;
        answer
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .ok()
    }
}

impl<T: Send + 'static> Default for BoundedRead<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// `level` held to the range of a session volume, 0.0 to 1.0; a value that is not a number is silence.
#[must_use]
pub fn clamp_level(level: f32) -> f32 {
    if level.is_nan() { 0.0 } else { level.clamp(0.0, 1.0) }
}

/// What reaches the speakers of a session: the session volume times the peak of its stream, each held to 0.0 to 1.0. A volume
/// of 0.0 or a peak of 0.0 is silence, a volume of 1.0 with any peak above 0.0 is not, and a value that is not a number is
/// silence (never full volume).
#[must_use]
pub fn audible(level: f32, peak: f32) -> f32 {
    clamp_level(level) * clamp_level(peak)
}

/// One audio session of the default render device as a measurement reads it, without changing it (never judge a loudness
/// by ear): who owns it, whether it runs, its volume and mute, and the peak of its stream at the moment of the reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionLevel {
    /// The process that owns the session.
    pub process: u32,
    /// Whether the session is active: it has a stream that runs now.
    pub active: bool,
    /// Whether the session is muted.
    pub muted: bool,
    /// The session volume, 0.0 to 1.0.
    pub level: f32,
    /// The peak sample value of the session's stream, 0.0 to 1.0.
    pub peak: f32,
}

impl SessionLevel {
    /// What reaches the speakers: 0.0 for a muted session, else [`audible`] of its volume and peak.
    #[must_use]
    pub fn audible(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            audible(self.level, self.peak)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    #[test]
    fn the_root_and_everything_below_it_belong_to_the_tree() {
        // 10 starts 11 and 12; 11 starts 13; 20 is another application's process.
        let processes = [(11, 10), (12, 10), (13, 11), (20, 4)];

        assert_eq!(descendants(10, &processes), vec![10, 11, 12, 13]);
    }

    #[test]
    fn the_order_of_the_snapshot_does_not_matter() {
        let forward = [(11, 10), (13, 11), (14, 13)];
        let backward = [(14, 13), (13, 11), (11, 10)];

        assert_eq!(descendants(10, &forward), vec![10, 11, 13, 14]);
        assert_eq!(descendants(10, &backward), descendants(10, &forward));
    }

    #[test]
    fn a_process_whose_parent_chain_does_not_reach_the_root_is_never_included() {
        // 30 and 31 hang under 20, which hangs under 4: no way to 10. 9 is the root's own parent, not its child.
        let processes = [(30, 20), (31, 30), (20, 4), (10, 9), (11, 10)];

        let tree = descendants(10, &processes);

        assert_eq!(tree, vec![10, 11]);
        for other in [9, 20, 30, 31, 4] {
            assert!(!tree.contains(&other), "{other} is not part of the tree");
        }
    }

    #[test]
    fn a_root_that_is_not_in_the_snapshot_is_still_the_root_of_its_tree() {
        assert_eq!(descendants(10, &[(11, 10)]), vec![10, 11]);
        assert_eq!(descendants(10, &[]), vec![10]);
    }

    #[test]
    fn a_cycle_in_the_snapshot_ends_and_adds_only_what_the_root_reaches() {
        // 21 and 22 name each other as parents (a reused id), neither reaches 10. 12 and 10 form a cycle through the root.
        let processes = [(21, 22), (22, 21), (12, 10), (10, 12), (13, 12)];

        assert_eq!(descendants(10, &processes), vec![10, 12, 13]);
        assert_eq!(descendants(21, &processes), vec![21, 22]);
    }

    #[test]
    fn a_process_listed_twice_is_in_the_tree_once() {
        let processes = [(11, 10), (11, 10), (12, 11), (12, 11)];

        assert_eq!(descendants(10, &processes), vec![10, 11, 12]);
    }

    #[test]
    fn process_id_zero_is_never_a_root() {
        // The idle process is its own parent and owns the system sounds session: nothing of it is ever changed.
        assert!(descendants(0, &[(0, 0), (4, 0), (10, 4)]).is_empty());
    }

    fn playing(process: u32) -> SessionReading {
        SessionReading {
            process,
            system_sounds: false,
            active: true,
            muted: false,
            volume: 1.0,
        }
    }

    #[test]
    fn no_session_means_nobody_plays() {
        assert!(!plays_for_another(&[], &[10]));
    }

    #[test]
    fn an_active_unmuted_session_of_another_process_counts() {
        assert!(plays_for_another(&[playing(20)], &[10, 11]));
    }

    #[test]
    fn a_session_of_the_own_process_tree_never_counts() {
        assert!(!plays_for_another(&[playing(10), playing(11)], &[10, 11]));
    }

    #[test]
    fn the_system_sounds_and_process_zero_never_count() {
        let system = SessionReading {
            system_sounds: true,
            ..playing(20)
        };
        assert!(!plays_for_another(&[system, playing(0)], &[10]));
    }

    #[test]
    fn an_inactive_or_muted_session_does_not_count() {
        let idle = SessionReading {
            active: false,
            ..playing(20)
        };
        let muted = SessionReading {
            muted: true,
            ..playing(21)
        };
        assert!(!plays_for_another(&[idle, muted], &[10]));
    }

    #[test]
    fn any_volume_above_zero_counts_and_zero_does_not() {
        let faint = SessionReading {
            volume: 0.0001,
            ..playing(20)
        };
        let silent = SessionReading {
            volume: 0.0,
            ..playing(21)
        };
        let unknown = SessionReading {
            volume: f32::NAN,
            ..playing(22)
        };
        assert!(plays_for_another(&[faint], &[10]));
        assert!(!plays_for_another(&[silent, unknown], &[10]));
    }

    #[test]
    fn the_answer_does_not_depend_on_the_order_of_the_sessions() {
        let own = playing(10);
        let other = playing(20);
        let muted = SessionReading {
            muted: true,
            ..playing(30)
        };
        assert!(plays_for_another(&[own, muted, other], &[10]));
        assert!(plays_for_another(&[other, muted, own], &[10]));
        assert!(plays_for_another(&[muted, other, own], &[10]));
        assert!(!plays_for_another(&[own, muted], &[10]));
        assert!(!plays_for_another(&[muted, own], &[10]));
    }

    fn level_of(level: f32, peak: f32, muted: bool) -> SessionLevel {
        SessionLevel {
            process: 10,
            active: true,
            muted,
            level,
            peak,
        }
    }

    #[test]
    fn a_session_at_level_zero_or_with_peak_zero_is_silent_and_one_with_both_above_zero_is_not() {
        assert_eq!(audible(0.0, 0.8), 0.0, "level 0 is silence whatever the peak");
        assert_eq!(audible(1.0, 0.0), 0.0, "peak 0 is silence whatever the level");
        assert_eq!(audible(0.0, 0.0), 0.0);
        assert!(audible(1.0, 0.05) > 0.0, "level 1.0 with any peak above 0 is audible");
        assert_eq!(audible(1.0, 1.0), 1.0);
        assert!((audible(0.5, 0.5) - 0.25).abs() < f32::EPSILON);
    }

    #[test]
    fn a_value_that_is_not_a_number_or_out_of_range_never_makes_a_session_louder() {
        assert_eq!(audible(f32::NAN, 1.0), 0.0);
        assert_eq!(audible(1.0, f32::NAN), 0.0);
        assert_eq!(audible(2.0, 3.0), 1.0, "values above 1.0 are held to full scale");
        assert_eq!(audible(-1.0, 1.0), 0.0);
    }

    #[test]
    fn a_muted_session_is_silent_whatever_its_level_and_peak() {
        assert_eq!(level_of(1.0, 1.0, true).audible(), 0.0);
        assert_eq!(level_of(1.0, 1.0, false).audible(), 1.0);
        assert_eq!(level_of(0.0, 1.0, false).audible(), 0.0);
    }

    #[test]
    fn a_level_is_held_between_silence_and_full_volume() {
        assert_eq!(clamp_level(0.5), 0.5);
        assert_eq!(clamp_level(-0.2), 0.0);
        assert_eq!(clamp_level(1.7), 1.0);
        assert_eq!(clamp_level(f32::NAN), 0.0, "not a number is silence, never full volume");
        assert_eq!(clamp_level(f32::INFINITY), 1.0);
    }

    /// A process object of Core Audio with its output running: by default another application that launchd started.
    fn sounding(process: u32, bundle: &str, responsible: Option<u32>) -> MacSound {
        MacSound {
            process,
            parent: 1,
            responsible,
            bundle: bundle.to_owned(),
            running: true,
        }
    }

    /// The service (100) with one renderer (101), for which macOS holds the program 7 responsible, as it does for a
    /// program started from a shell (06-54 d_responsible).
    const TREE: [u32; 2] = [100, 101];
    const HOLDER: Option<u32> = Some(7);
    const WEBKIT: &str = "com.apple.WebKit.GPU";

    #[test]
    fn own_sound_is_known_by_tree_responsibility_and_webkit() {
        let own = |sound: MacSound| is_own(&sound, &TREE, HOLDER);

        assert!(own(sounding(101, "", HOLDER)), "a descendant of the service");
        assert!(
            own(sounding(500, "com.example.helper", Some(100))),
            "a process the service is held responsible for"
        );
        assert!(
            own(sounding(501, WEBKIT, Some(101))),
            "WebKit for a renderer of an opened app"
        );
        assert!(
            own(sounding(502, WEBKIT, HOLDER)),
            "WebKit with the service's responsible program"
        );
        assert!(
            !own(sounding(503, WEBKIT, Some(600))),
            "WebKit that Safari is responsible for"
        );
        assert!(
            !own(sounding(504, "com.apple.afplay", HOLDER)),
            "a player from the same shell shares the responsible program and is another program"
        );
        assert!(
            !own(sounding(505, "com.apple.WebKitten.player", HOLDER)),
            "only the bundle ids that begin with the entry"
        );
    }

    #[test]
    fn a_webkit_process_nobody_answers_for_counts_as_own() {
        for responsible in [None, Some(500)] {
            assert!(
                is_own(&sounding(500, WEBKIT, responsible), &TREE, HOLDER),
                "WebKit with {responsible:?}"
            );
            for bundle in ["com.example.player", "", "com.apple.Music"] {
                assert!(
                    !is_own(&sounding(500, bundle, responsible), &TREE, HOLDER),
                    "{bundle:?} with {responsible:?} is another program"
                );
            }
        }
        // The same where macOS answers nothing about the service either.
        assert!(is_own(&sounding(500, WEBKIT, None), &TREE, None));
        assert!(!is_own(&sounding(500, WEBKIT, Some(600)), &TREE, None));
    }

    #[test]
    fn only_running_output_of_another_program_counts() {
        let heard = |sounds: &[MacSound]| sounds_for_another(sounds, &TREE, HOLDER);
        let other = sounding(900, "com.example.player", Some(900));
        let idle = MacSound {
            running: false,
            ..sounding(901, "com.example.player", Some(901))
        };
        let alert = sounding(902, ALERT_SOUNDS, None);
        let nobody = sounding(0, "", None);
        let own = sounding(101, "", HOLDER);
        let quiet = [idle, alert, nobody, own];

        assert!(!heard(&[]), "an empty list is silence");
        assert!(
            !heard(&quiet),
            "no output, the alert sound, process 0 and Sucrose's own sound do not count"
        );
        assert!(heard(std::slice::from_ref(&other)));
        for place in 0..=quiet.len() {
            let mut sounds = quiet.to_vec();
            sounds.insert(place, other.clone());
            assert!(heard(&sounds), "another program at place {place}");
        }
    }

    #[test]
    fn an_own_process_that_ends_while_it_is_read_is_no_other_program() {
        /// The sounds and then the process tree of one reading.
        type Reading = Result<(Vec<MacSound>, Vec<u32>), &'static str>;
        // The answer to these readings, one after the other, and how many were taken.
        let ask = |readings: &[Reading]| {
            let mut taken = 0;
            let answer = heard_twice(|| {
                let reading = readings[taken].clone();
                taken += 1;
                reading.map(|(sounds, tree)| sounds_for_another(&sounds, &tree, HOLDER))
            });
            (answer, taken)
        };
        let renderer = sounding(101, "", HOLDER);
        let other = sounding(900, "com.example.player", Some(900));

        assert_eq!(
            ask(&[Ok((vec![renderer.clone()], vec![100])), Ok((vec![], vec![100]))]),
            (Ok(false), 2),
            "the renderer had sound in the first list and was gone from the process table"
        );
        assert_eq!(
            ask(&[
                Ok((vec![renderer.clone(), other.clone()], vec![100])),
                Ok((vec![other], vec![100]))
            ]),
            (Ok(true), 2),
            "another program is still there in the second reading"
        );
        assert_eq!(
            ask(&[Ok((vec![renderer], TREE.to_vec()))]),
            (Ok(false), 1),
            "a no is not asked again"
        );
        assert_eq!(ask(&[Err("no answer")]), (Err("no answer"), 1));
    }

    #[test]
    fn a_read_that_hangs_costs_its_limit_once() {
        let reads = Arc::new(BoundedRead::new());
        let (release, hang) = mpsc::channel::<()>();
        let limit = Duration::from_millis(200);

        let started = Instant::now();
        let first = reads.read(limit, move || {
            let _ = hang.recv();
            1
        });
        assert_eq!(first, None, "a read that does not end gives nothing");
        assert!(started.elapsed() >= limit, "after its limit: {:?}", started.elapsed());

        let ran = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&ran);
        let asked = Instant::now();
        let second = reads.read(Duration::from_secs(60), move || {
            count.fetch_add(1, Ordering::SeqCst);
            2
        });
        assert_eq!(second, None, "while the first hangs");
        assert!(
            asked.elapsed() < Duration::from_secs(10),
            "at once: {:?}",
            asked.elapsed()
        );
        assert_eq!(
            ran.load(Ordering::SeqCst),
            0,
            "nothing is started beside the read that hangs"
        );

        release.send(()).expect("the first read still waits");
        let deadline = Instant::now() + Duration::from_secs(30);
        let again = loop {
            if let Some(value) = reads.read(Duration::from_secs(10), || 3) {
                break value;
            }
            assert!(Instant::now() < deadline, "reads work again once the first has ended");
            thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(again, 3);

        // Two callers at the same moment: the second waits for its turn instead of being turned away.
        let reads = Arc::new(BoundedRead::new());
        let together = Arc::new(Barrier::new(2));
        let running = Arc::new(AtomicUsize::new(0));
        let callers = [4, 5].map(|value| {
            let (reads, together, running) = (Arc::clone(&reads), Arc::clone(&together), Arc::clone(&running));
            thread::spawn(move || {
                together.wait();
                reads.read(Duration::from_secs(30), move || {
                    let beside = running.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(100));
                    running.fetch_sub(1, Ordering::SeqCst);
                    (value, beside)
                })
            })
        });
        let answers = callers.map(|caller| caller.join().expect("a caller ends"));
        assert_eq!(
            answers,
            [Some((4, 0)), Some((5, 0))],
            "both get their answer, one read at a time"
        );
    }
}
