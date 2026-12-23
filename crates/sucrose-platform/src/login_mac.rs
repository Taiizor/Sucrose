//! The decisions of the macOS login item (D-07, D-19, D-50), without macOS: which state the two possible entries make
//! together, which of them is kept after a change, what the service puts right at its start and from where nothing is
//! registered. The calls that ask macOS and touch the file are in `os_macos/login_item.rs`; this module is built into
//! the tests of every OS.

use std::{path::Path, time::Duration};

use crate::autostart::AutostartState;

/// How often the item is asked for again when macOS does not take it. An unregistration ends the agent's job after its
/// call has returned, and a registration in that gap is refused ("Operation not permitted").
pub(crate) const REGISTER_RETRIES: u32 = 4;

/// How long is waited before each of those attempts.
pub(crate) const REGISTER_PAUSE: Duration = Duration::from_millis(500);

/// What macOS says about the login item inside the app (`SMAppServiceStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemStatus {
    /// Registered and allowed to run.
    Enabled,
    /// Registered; the person has to allow it in System Settings, also after they turned it off there.
    NeedsApproval,
    /// Never registered by this user, or unregistered.
    NotRegistered,
    /// macOS cannot find the item.
    NotFound,
}

impl ItemStatus {
    /// The word of a raw `SMAppServiceStatus`. A value macOS may add later counts as not found: nothing is promised for
    /// it, so the file is used.
    pub(crate) const fn of_code(code: isize) -> Self {
        match code {
            0 => Self::NotRegistered,
            1 => Self::Enabled,
            2 => Self::NeedsApproval,
            _ => Self::NotFound,
        }
    }

    /// Whether macOS has the item: it starts Sucrose, or would once the person allows it.
    pub(crate) const fn is_registered(self) -> bool {
        matches!(self, Self::Enabled | Self::NeedsApproval)
    }
}

/// What Sucrose's start entry is, from the item inside the app (`None` outside a bundle) and from the file in
/// `~/Library/LaunchAgents`. A registered item counts; without one the file says.
pub(crate) fn entry_of(status: Option<ItemStatus>, file: AutostartState) -> AutostartState {
    match status {
        Some(status) if status.is_registered() => AutostartState {
            entry_present: true,
            disabled_by_os: status == ItemStatus::NeedsApproval,
            legacy_entry: false,
        },
        _ => file,
    }
}

/// The entry that is kept after startup is turned on. The other one is removed, so there is never more than one start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// The item inside the app.
    Bundled,
    /// The file in `~/Library/LaunchAgents`.
    File,
}

/// Which entry to keep, from whether the program runs inside a bundle and what macOS says about the item after it was
/// asked to register it. What macOS says decides, not whether the call reported an error: an item that waits for the
/// person's approval is reported with an error and is kept.
pub(crate) fn plan_enable(in_bundle: bool, after_register: Option<ItemStatus>) -> Keep {
    match after_register {
        Some(status) if in_bundle && status.is_registered() => Keep::Bundled,
        _ => Keep::File,
    }
}

/// Asks for the item until macOS has it, at most [`REGISTER_RETRIES`] more times, [`REGISTER_PAUSE`] apart. Answers what
/// macOS said last. `register` makes one attempt and `pause` waits.
pub(crate) fn register_with_retries(
    mut register: impl FnMut() -> ItemStatus,
    mut pause: impl FnMut(Duration),
) -> ItemStatus {
    let mut status = register();
    for _ in 0..REGISTER_RETRIES {
        if status.is_registered() {
            break;
        }
        pause(REGISTER_PAUSE);
        status = register();
    }
    status
}

/// What the service does to the file at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Repair {
    /// Leave it as it is, or there is none.
    Nothing,
    /// The item inside the app is registered too: the file goes.
    RemoveFile,
    /// The file stands where the item inside the app belongs: the item is asked for again, and the file goes when macOS
    /// takes it. Otherwise the file stays, written again when it names a place the app has left.
    UseItem,
    /// The file names a place the app has left while Normal is stored: it is written again.
    RewriteFile,
}

/// What to do at the service's start. `file.entry_present` says that the file exists, whatever it names.
pub(crate) fn plan_repair(
    status: Option<ItemStatus>,
    file: AutostartState,
    file_names_this_exe: bool,
    normal_stored: bool,
) -> Repair {
    if !file.entry_present {
        Repair::Nothing
    } else if status.is_some_and(ItemStatus::is_registered) {
        Repair::RemoveFile
    } else if !normal_stored {
        Repair::Nothing
    } else if status.is_some() && !file.disabled_by_os {
        // Inside a bundle. A file the person turned off is left alone: the item would turn start at login on again.
        Repair::UseItem
    } else if !file_names_this_exe {
        Repair::RewriteFile
    } else {
        Repair::Nothing
    }
}

/// Why nothing may be registered for a program at `exe`, whose volume is `read_only` or not: the entry would name a
/// place that is gone at the next login. `None` where an entry can be made.
pub(crate) fn place_refusal(exe: &Path, read_only: bool) -> Option<&'static str> {
    if exe.to_string_lossy().contains("/AppTranslocation/") {
        Some("macOS runs a temporary copy of the app, move Sucrose.app to the Applications folder first")
    } else if read_only {
        // A mounted disk image (below /Volumes) is the usual case.
        Some("the app runs from a disk image or a read-only volume, move Sucrose.app to the Applications folder first")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autostart::{EntryKind, entry_text};

    /// Every status there is.
    const ALL: [ItemStatus; 4] = [
        ItemStatus::Enabled,
        ItemStatus::NeedsApproval,
        ItemStatus::NotRegistered,
        ItemStatus::NotFound,
    ];

    /// The file is there and names this program.
    const FILE: AutostartState = AutostartState {
        entry_present: true,
        disabled_by_os: false,
        legacy_entry: false,
    };

    /// No file.
    const NO_FILE: AutostartState = AutostartState {
        entry_present: false,
        disabled_by_os: false,
        legacy_entry: false,
    };

    #[test]
    fn the_status_words_map_to_the_entry_state() {
        assert_eq!(
            [0, 1, 2, 3].map(ItemStatus::of_code),
            [
                ItemStatus::NotRegistered,
                ItemStatus::Enabled,
                ItemStatus::NeedsApproval,
                ItemStatus::NotFound,
            ]
        );
        assert_eq!(ItemStatus::of_code(9), ItemStatus::NotFound);

        assert_eq!(entry_of(Some(ItemStatus::Enabled), NO_FILE), FILE);
        assert_eq!(
            entry_of(Some(ItemStatus::NeedsApproval), NO_FILE),
            AutostartState {
                disabled_by_os: true,
                ..FILE
            }
        );
        // Without a registered item the file says, and its own "turned off" comes along.
        let off_file = AutostartState {
            disabled_by_os: true,
            ..FILE
        };
        for status in [None, Some(ItemStatus::NotRegistered), Some(ItemStatus::NotFound)] {
            for file in [NO_FILE, FILE, off_file] {
                assert_eq!(entry_of(status, file), file, "{status:?}");
            }
        }
    }

    #[test]
    fn an_accepted_item_removes_the_file() {
        for status in [ItemStatus::Enabled, ItemStatus::NeedsApproval] {
            assert_eq!(plan_enable(true, Some(status)), Keep::Bundled, "{status:?}");
        }
    }

    #[test]
    fn a_refused_item_writes_the_file() {
        for status in [ItemStatus::NotRegistered, ItemStatus::NotFound] {
            assert_eq!(plan_enable(true, Some(status)), Keep::File, "{status:?}");
        }
        assert_eq!(plan_enable(true, None), Keep::File);
        // Outside a bundle there is no item, whatever is said about one.
        assert_eq!(plan_enable(false, None), Keep::File);
        for status in ALL {
            assert_eq!(plan_enable(false, Some(status)), Keep::File, "{status:?}");
        }
    }

    #[test]
    fn a_file_beside_a_working_item_is_removed_at_the_next_start() {
        for status in [ItemStatus::Enabled, ItemStatus::NeedsApproval] {
            for names_this_exe in [false, true] {
                for normal_stored in [false, true] {
                    assert_eq!(
                        plan_repair(Some(status), FILE, names_this_exe, normal_stored),
                        Repair::RemoveFile,
                        "{status:?}"
                    );
                }
            }
            assert_eq!(plan_repair(Some(status), NO_FILE, false, true), Repair::Nothing);
        }
    }

    #[test]
    fn a_file_with_an_old_path_is_written_again() {
        // Outside a bundle there is no item to go back to.
        assert_eq!(plan_repair(None, FILE, false, true), Repair::RewriteFile);
        // The file that names this program is right, and a stored mode that is not Normal asks for nothing.
        assert_eq!(plan_repair(None, FILE, true, true), Repair::Nothing);
        for status in [None, Some(ItemStatus::NotRegistered), Some(ItemStatus::NotFound)] {
            assert_eq!(plan_repair(status, FILE, false, false), Repair::Nothing, "{status:?}");
            // No file: nothing is made up at a start.
            assert_eq!(plan_repair(status, NO_FILE, false, true), Repair::Nothing, "{status:?}");
        }
    }

    #[test]
    fn a_file_in_place_of_the_item_goes_back_to_the_item() {
        let turned_off = AutostartState {
            disabled_by_os: true,
            ..FILE
        };
        for status in [ItemStatus::NotRegistered, ItemStatus::NotFound] {
            for names_this_exe in [false, true] {
                assert_eq!(
                    plan_repair(Some(status), FILE, names_this_exe, true),
                    Repair::UseItem,
                    "{status:?}"
                );
            }
            // What the person turned off stays off: only the place in the file may be put right.
            assert_eq!(plan_repair(Some(status), turned_off, true, true), Repair::Nothing);
            assert_eq!(plan_repair(Some(status), turned_off, false, true), Repair::RewriteFile);
        }
    }

    #[test]
    fn a_registration_refused_after_an_unregistration_is_tried_again() {
        let run = |answers: &[ItemStatus]| {
            let mut asked = 0;
            let mut pauses = Vec::new();
            let status = register_with_retries(
                || {
                    let status = answers[asked.min(answers.len() - 1)];
                    asked += 1;
                    status
                },
                |pause| pauses.push(pause),
            );
            (status, asked, pauses)
        };
        let refused = ItemStatus::NotRegistered;

        assert_eq!(run(&[ItemStatus::Enabled]), (ItemStatus::Enabled, 1, Vec::new()));
        assert_eq!(
            run(&[refused, refused, ItemStatus::Enabled]),
            (ItemStatus::Enabled, 3, vec![REGISTER_PAUSE; 2])
        );
        // An item that waits for the person's approval is taken: nothing is asked again.
        assert_eq!(run(&[refused, ItemStatus::NeedsApproval]).1, 2);
        for never in [ItemStatus::NotRegistered, ItemStatus::NotFound] {
            let (status, asked, pauses) = run(&[never]);
            assert_eq!(
                (status, asked, pauses.len()),
                (never, 1 + REGISTER_RETRIES as usize, REGISTER_RETRIES as usize)
            );
        }
    }

    #[test]
    fn a_translocated_or_read_only_place_is_refused() {
        let installed = Path::new("/Applications/Sucrose.app/Contents/MacOS/sucrose");
        let translocated =
            Path::new("/private/var/folders/x/T/AppTranslocation/0/d/Sucrose.app/Contents/MacOS/sucrose");
        let image = Path::new("/Volumes/Sucrose/Sucrose.app/Contents/MacOS/sucrose");

        assert_eq!(place_refusal(installed, false), None);
        // A writable external drive is a place like any other.
        assert_eq!(place_refusal(image, false), None);
        assert!(place_refusal(image, true).is_some());
        assert!(place_refusal(installed, true).is_some());
        for read_only in [false, true] {
            assert!(
                place_refusal(translocated, read_only).is_some_and(|reason| reason.contains("temporary copy")),
                "{read_only}"
            );
        }
    }

    #[test]
    fn the_fallback_plist_passes_the_login_flag() {
        let exe = Path::new("/Applications/Sucrose.app/Contents/MacOS/sucrose");
        let plist = entry_text(EntryKind::LaunchAgent, exe).expect("a usable path");

        for entry in [
            "<key>Label</key>\n\t<string>dev.sucrose.Sucrose</string>",
            "<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/Applications/Sucrose.app/Contents/MacOS/sucrose</string>\n\t\t<string>--login</string>\n\t</array>",
            "<key>RunAtLoad</key>\n\t<true/>",
            "<key>AbandonProcessGroup</key>\n\t<true/>",
            "<key>ProcessType</key>\n\t<string>Interactive</string>",
        ] {
            assert!(plist.contains(entry), "{entry} in {plist}");
        }
        assert!(!plist.contains("KeepAlive"), "a Sucrose that was closed stays closed");
    }
}
