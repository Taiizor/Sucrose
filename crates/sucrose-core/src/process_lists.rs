//! The legacy lists of remote-control tools and of virtual machine or emulator programs, as data (PERF-09, D-23): the
//! Remote and Virtual rules are true while a process whose file name is in the list runs. The lists keep the order and
//! the spelling of `Remote.cs` and `Virtual.cs` of the C# app; a name is matched whole, ignoring ASCII case only.

/// The remote-control tools of the legacy `Remote.GetApp` (52 entries).
pub const REMOTE_TOOLS: &[&str] = &[
    "rdp.exe",
    "rdpv.exe",
    "mstsc.exe",
    "rdpclip.exe",
    "rdpinit.exe",
    "rdpshell.exe",
    "rdpviewer.exe",
    "shadow.exe",
    "msra.exe",
    "quickassist.exe",
    "anydesk.exe",
    "alpemix.exe",
    "teamviewer.exe",
    "rustdesk.exe",
    "radmin.exe",
    "tightvnc.exe",
    "ultravnc_viewer.exe",
    "vncviewer.exe",
    "realvnc.exe",
    "turbovnc.exe",
    "ammyy_admin.exe",
    "remoteutilities.exe",
    "dwrcs.exe",
    "dwrcsui.exe",
    "logmein.exe",
    "logmeinrescue.exe",
    "connectwisecontrol.exe",
    "screenconnect.exe",
    "bomgar-scc.exe",
    "bomgar.exe",
    "gotomypc.exe",
    "join.me.exe",
    "parallels_client.exe",
    "chrome_remote_desktop_host.exe",
    "chrome_remote_desktop.exe",
    "splashtop.exe",
    "splashtop-streamer.exe",
    "zohoassist.exe",
    "vncserver.exe",
    "remotepc.exe",
    "thinfinity.remote.exe",
    "supremo.exe",
    "lite_manager.exe",
    "aeroadmin.exe",
    "anyplacecontrol.exe",
    "ivycontrol.exe",
    "helpdesk.exe",
    "vncagent.exe",
    "remoteassist.exe",
    "xfreerdp.exe",
    "remmina.exe",
    "vinagre.exe",
];

/// The virtual machine and emulator programs of the legacy `Virtual.GetApp` (40 entries). The list stays whole, the
/// Hyper-V services `vmms.exe` and `vmwp.exe` included, so a running WSL2 or Docker host counts as a virtual machine
/// (maintainer decision, 2026-11-29).
pub const VIRTUAL_APPS: &[&str] = &[
    "nox.exe",
    "noxplayer.exe",
    "noxvmhandle.exe",
    "memu.exe",
    "MEmuPlayer.exe",
    "ldplayer.exe",
    "ldplayer7.exe",
    "ldconsole.exe",
    "bluestacks.exe",
    "hd-player.exe",
    "HD-Player.exe",
    "HD-Agent.exe",
    "dnplayer.exe",
    "droid4x.exe",
    "andyd.exe",
    "andy.exe",
    "genymotion.exe",
    "player.exe",
    "tencent_emulator.exe",
    "vmware.exe",
    "vmplayer.exe",
    "vmware-vmx.exe",
    "vmware-authd.exe",
    "virtualbox.exe",
    "virtualboxvm.exe",
    "VBoxSVC.exe",
    "VBoxService.exe",
    "VBoxHeadless.exe",
    "vboxmanage.exe",
    "qemu-system-x86_64.exe",
    "qemu-system.exe",
    "qemu.exe",
    "vmms.exe",
    "vmconnect.exe",
    "vmwp.exe",
    "windowssandbox.exe",
    "WindowsSandbox.exe",
    "WindowsSandboxClient.exe",
    "sandboxie.exe",
    "SbieSvc.exe",
];

/// The first entry of `list`, in list order, whose name equals one of `names` ignoring ASCII case, spelled as the list
/// has it; `None` when none does, for an empty list or no names alike. Only the returned list entry is ever worth logging:
/// the process names are the caller's data and are dropped.
#[must_use]
pub fn matched<'a>(names: impl IntoIterator<Item = &'a str>, list: &[&'static str]) -> Option<&'static str> {
    let running: std::collections::HashSet<String> = names.into_iter().map(str::to_ascii_lowercase).collect();
    list.iter()
        .copied()
        .find(|entry| running.contains(&entry.to_ascii_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::{REMOTE_TOOLS, VIRTUAL_APPS, matched};

    #[test]
    fn the_lists_keep_the_legacy_length() {
        assert_eq!(REMOTE_TOOLS.len(), 52);
        assert_eq!(VIRTUAL_APPS.len(), 40);
    }

    #[test]
    fn the_lists_keep_the_legacy_order_at_both_ends() {
        assert_eq!(REMOTE_TOOLS.first(), Some(&"rdp.exe"));
        assert_eq!(REMOTE_TOOLS.last(), Some(&"vinagre.exe"));
        assert_eq!(VIRTUAL_APPS.first(), Some(&"nox.exe"));
        assert_eq!(VIRTUAL_APPS.last(), Some(&"SbieSvc.exe"));
    }

    #[test]
    fn a_name_matches_ignoring_ascii_case() {
        assert_eq!(matched(["Notepad.exe", "PLAYER.EXE"], VIRTUAL_APPS), Some("player.exe"));
        assert_eq!(matched(["TeamViewer.exe"], REMOTE_TOOLS), Some("teamviewer.exe"));
    }

    #[test]
    fn only_a_whole_file_name_matches() {
        assert_eq!(matched(["myplayer.exe"], VIRTUAL_APPS), None);
        assert_eq!(matched(["player.exe.bak"], VIRTUAL_APPS), None);
        assert_eq!(matched(["player"], VIRTUAL_APPS), None);
        assert_eq!(matched([" player.exe"], VIRTUAL_APPS), None);
    }

    #[test]
    fn nothing_matches_an_empty_list_or_no_names() {
        assert_eq!(matched(["player.exe"], &[]), None);
        assert_eq!(matched(std::iter::empty::<&str>(), VIRTUAL_APPS), None);
    }

    #[test]
    fn names_are_compared_with_ascii_case_folding_only() {
        // U+0130 (capital dotted I) does not fold to an ASCII i: a name that differs by it is another name.
        assert_eq!(matched(["V\u{130}rtualbox.exe"], VIRTUAL_APPS), None);
        // A name with non-ASCII letters beside a list entry is no match; the entry still matches on its own.
        assert_eq!(
            matched(["\u{e7}\u{131}\u{11f}.exe", "vmware.exe"], VIRTUAL_APPS),
            Some("vmware.exe")
        );
    }

    #[test]
    fn the_match_does_not_depend_on_the_order_of_the_names() {
        let forward = matched(["vmware.exe", "nox.exe"], VIRTUAL_APPS);
        let backward = matched(["nox.exe", "vmware.exe"], VIRTUAL_APPS);
        assert_eq!(forward, backward);
    }

    #[test]
    fn the_first_entry_in_list_order_is_named() {
        // nox.exe comes before vmware.exe in the list, whatever the order the processes were listed in.
        assert_eq!(matched(["vmware.exe", "nox.exe"], VIRTUAL_APPS), Some("nox.exe"));
        assert_eq!(matched(["nox.exe", "vmware.exe"], VIRTUAL_APPS), Some("nox.exe"));
    }

    #[test]
    fn a_list_name_with_capitals_is_returned_as_the_list_spells_it() {
        assert_eq!(matched(["memuplayer.exe"], VIRTUAL_APPS), Some("MEmuPlayer.exe"));
    }
}
