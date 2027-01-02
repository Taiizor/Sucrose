//! The lists of remote-control tools and of virtual machine or emulator programs, as data (PERF-09, D-23): the Remote
//! and Virtual rules are true while a process whose file name is in the list runs. The legacy lists keep the order and
//! the spelling of `Remote.cs` and `Virtual.cs` of the C# app; macOS has lists of its own (06-CONTEXT D-14, D-46, as
//! amended by D-64). A name is matched whole, ignoring ASCII case only.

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

/// The remote-control programs of macOS (06-CONTEXT D-64 (3)). The names are those of the executables. The programs in
/// [`ALWAYS_RUNNING_MACOS`] are not here: a session into this Mac through one of them does not make the Remote rule true,
/// one through macOS Screen Sharing does. Three names of this list also belong to a program that can wait in the background
/// as the signed-in user all the time: AnyDesk, TeamViewer and RustDesk (`RustDesk --server`, its LaunchAgent). The reader
/// of the processes names them only while they are in use (`sucrose-sysinfo`, `WAITING_TOOLS`; D-68 (1)). Parsec stands with
/// the end of its path, because a part of macOS has its name (`CoreParsec.framework/parsecd`, Siri Suggestions).
pub const REMOTE_TOOLS_MACOS: &[&str] = &[
    "AnyDesk",
    "TeamViewer",
    "RustDesk",
    "Splashtop Business",
    "vncviewer",
    "rvncconnect",
    "TurboVNC Viewer",
    "Windows App",
    "Microsoft Remote Desktop",
    "Parallels Client",
    "Jump Desktop",
    "LogMeIn Client",
    "nxplayer",
    "Parsec.app/Contents/MacOS/parsecd",
    "remote_assistance_host",
    "Screen Sharing",
    "Remote Desktop", // not checked on a Mac
    "GoToMyPC",       // not checked on a Mac
    "Zoho Assist",    // not checked on a Mac
    "RemotePC",       // not checked on a Mac
    "xfreerdp",       // not checked on a Mac
];

/// The virtual machine and emulator programs of macOS (06-CONTEXT D-64 (3) and (4)). An entry with a slash is the end of
/// a path, for a program whose own name says nothing. `com.apple.Virtualization.VirtualMachine` runs for every virtual
/// machine of Apple's framework, Docker Desktop's too, as WSL2 and Docker count on Windows.
pub const VIRTUAL_APPS_MACOS: &[&str] = &[
    "prl_client_app",
    "prl_vm_app",
    "prl_macvm_app",
    "VMware Fusion", // not checked on a Mac
    // Not checked on a Mac. VMware calls it a process of root, and only programs of the signed-in user count: a virtual
    // machine that runs without the Fusion window probably does not make the rule true.
    "vmware-vmx",
    "UTM",
    "QEMULauncher",
    "VirtualBox",
    "VirtualBoxVM",
    "VBoxHeadless",
    "VirtualBuddy",
    "com.apple.Virtualization.VirtualMachine",
    "qemu-system-aarch64",
    "qemu-system-aarch64-headless",
    "qemu-system-x86_64",          // not checked on a Mac
    "qemu-system-x86_64-headless", // not checked on a Mac
    "qemu-system-armel",
    "qemu-system-armel-headless",
    "genymotion",
    "player.app/Contents/MacOS/player", // Genymotion's device window
    "BlueStacks",                       // not checked on a Mac
    "NoxAppPlayer",                     // not checked on a Mac
    "MuMuPlayer",                       // not checked on a Mac
];

/// What is left out of the macOS lists because it runs all the time once its product is installed or switched on and
/// would hold a rule for ever (06-CONTEXT D-64 (3)); of the listed names that could, [`REMOTE_TOOLS_MACOS`] speaks: the Chrome Remote Desktop host and
/// its helpers, the RealVNC servers and agents, Splashtop Streamer, JumpConnect, the NoMachine server, TeamViewer's
/// service, Apple's Remote Management agent, and the Parallels and VirtualBox services.
pub const ALWAYS_RUNNING_MACOS: &[&str] = &[
    "remoting_me2me_host",
    "remoting_me2me_host_service",
    "remoting_agent_process_broker",
    "vncserver",
    "vncserver_service",
    "vncagent",
    "vncserverui",
    "rvncserver",
    "rvncagent",
    "rvncserverui",
    "Splashtop Streamer",
    "SRStreamerDaemon",
    "JumpConnect",
    "nxserver",
    "nxnode",
    "nxrunner",
    "TeamViewer_Service",
    "ARDAgent",
    "prl_disp_service",
    "VBoxSVC",
];

/// The remote-control list of the OS named `os`, a value of `std::env::consts::OS`: macOS has its own, every other OS
/// the legacy one.
#[must_use]
pub fn remote_tools(os: &str) -> &'static [&'static str] {
    if os == "macos" {
        REMOTE_TOOLS_MACOS
    } else {
        REMOTE_TOOLS
    }
}

/// The virtual machine list of the OS named `os`, as [`remote_tools`] takes it.
#[must_use]
pub fn virtual_apps(os: &str) -> &'static [&'static str] {
    if os == "macos" {
        VIRTUAL_APPS_MACOS
    } else {
        VIRTUAL_APPS
    }
}

/// The first entry of `list`, in list order, that one of `names` is, ignoring ASCII case, spelled as the list has it;
/// `None` when none does, for an empty list or no names alike. A name is a file name or a path with either separator: an
/// entry is compared with its last part, and an entry that holds a slash with the end of the path from a separator on.
/// Only the returned list entry is ever worth logging: the names are the caller's data and are dropped.
#[must_use]
pub fn matched<'a>(names: impl IntoIterator<Item = &'a str>, list: &[&'static str]) -> Option<&'static str> {
    let paths: Vec<String> = names.into_iter().map(str::to_ascii_lowercase).collect();
    let files: std::collections::HashSet<&str> = paths.iter().map(|path| last_part(path)).collect();
    list.iter().copied().find(|entry| {
        let entry = entry.to_ascii_lowercase();
        if entry.contains('/') {
            paths.iter().any(|path| ends_with_parts(path, &entry))
        } else {
            files.contains(entry.as_str())
        }
    })
}

/// What follows the last separator of `path`; all of it when it has none.
fn last_part(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Whether `path` ends with the whole parts `tail`.
fn ends_with_parts(path: &str, tail: &str) -> bool {
    path.strip_suffix(tail)
        .is_some_and(|before| before.is_empty() || before.ends_with(['/', '\\']))
}

#[cfg(test)]
mod tests {
    use super::{
        ALWAYS_RUNNING_MACOS, REMOTE_TOOLS, REMOTE_TOOLS_MACOS, VIRTUAL_APPS, VIRTUAL_APPS_MACOS, matched,
        remote_tools, virtual_apps,
    };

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
    fn a_name_matches_the_last_part_of_a_path() {
        let list: &[&str] = &["UTM"];
        assert_eq!(matched(["/Applications/UTM.app/Contents/MacOS/UTM"], list), Some("UTM"));
        assert_eq!(matched([r"C:\tools\utm"], list), Some("UTM"));
        assert_eq!(matched(["/x/utm"], list), Some("UTM"));
        assert_eq!(matched(["/x/UTM Helper"], list), None);
        assert_eq!(matched(["/x/UTM/helper"], list), None);
    }

    #[test]
    fn a_generic_name_needs_the_end_of_its_path() {
        let genymotion = "/Applications/Genymotion.app/Contents/MacOS/player.app/Contents/MacOS/player";
        let entry = "player.app/Contents/MacOS/player";
        assert_eq!(matched([genymotion], &[entry]), Some(entry));
        assert_eq!(matched([genymotion], VIRTUAL_APPS_MACOS), Some(entry));
        assert_eq!(matched(["/usr/local/bin/player"], VIRTUAL_APPS_MACOS), None);
        // The end of the path counts only from a separator on.
        assert_eq!(
            matched(["/Applications/myplayer.app/Contents/MacOS/player"], &[entry]),
            None
        );
    }

    #[test]
    fn the_part_of_macos_named_as_parsec_is_no_remote_tool() {
        let apple = "/System/Library/PrivateFrameworks/CoreParsec.framework/parsecd";
        assert_eq!(matched([apple], REMOTE_TOOLS_MACOS), None);
        let parsec = "/Applications/Parsec.app/Contents/MacOS/parsecd";
        assert_eq!(
            matched([apple, parsec], REMOTE_TOOLS_MACOS),
            Some("Parsec.app/Contents/MacOS/parsecd")
        );
    }

    #[test]
    fn the_macos_lists_leave_out_what_runs_all_the_time() {
        let entries: Vec<String> = REMOTE_TOOLS_MACOS
            .iter()
            .chain(VIRTUAL_APPS_MACOS)
            .map(|entry| entry.to_ascii_lowercase())
            .collect();
        for name in ALWAYS_RUNNING_MACOS {
            assert!(!entries.contains(&name.to_ascii_lowercase()), "{name} is on a list");
            assert_eq!(matched([*name], REMOTE_TOOLS_MACOS), None, "{name}");
            assert_eq!(matched([*name], VIRTUAL_APPS_MACOS), None, "{name}");
        }
        let distinct: std::collections::HashSet<&String> = entries.iter().collect();
        assert_eq!(distinct.len(), entries.len(), "an entry stands twice");
    }

    #[test]
    fn each_os_gets_its_own_lists() {
        assert_eq!(remote_tools("macos"), REMOTE_TOOLS_MACOS);
        assert_eq!(virtual_apps("macos"), VIRTUAL_APPS_MACOS);
        for os in ["windows", "linux"] {
            assert_eq!(remote_tools(os), REMOTE_TOOLS, "{os}");
            assert_eq!(virtual_apps(os), VIRTUAL_APPS, "{os}");
        }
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
