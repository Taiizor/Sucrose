//! Which audio sessions a renderer may change (T-04-112). The renderer sets the volume of the audio sessions of its own
//! process tree (itself and the web engine processes it started) and of no other process, so the tree is worked out here,
//! without any OS call, from one snapshot of (process id, parent process id) pairs. The Windows module takes that snapshot
//! and applies the level; every other OS reports the call as unsupported.

use std::collections::{BTreeSet, HashMap};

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
}
