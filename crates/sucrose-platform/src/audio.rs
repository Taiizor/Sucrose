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

/// `level` held to the range of a session volume, 0.0 to 1.0; a value that is not a number is silence.
#[must_use]
pub fn clamp_level(level: f32) -> f32 {
    if level.is_nan() { 0.0 } else { level.clamp(0.0, 1.0) }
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

    #[test]
    fn a_level_is_held_between_silence_and_full_volume() {
        assert_eq!(clamp_level(0.5), 0.5);
        assert_eq!(clamp_level(-0.2), 0.0);
        assert_eq!(clamp_level(1.7), 1.0);
        assert_eq!(clamp_level(f32::NAN), 0.0, "not a number is silence, never full volume");
        assert_eq!(clamp_level(f32::INFINITY), 1.0);
    }
}
