//! The running processes, for the Remote and Virtual rules (PERF-09, D-23, D-36), and on macOS whether somebody controls
//! this Mac through Screen Sharing (06-CONTEXT D-14, D-46). The service holds a [`ProcessWatch`] only while one of those
//! rules is armed (D-008) and reads it every 2 s.
//!
//! D-36 outcome: a non-elevated session may not subscribe to `Win32_ProcessStartTrace` (access denied, 0x80041003, on
//! the maintainer's medium-integrity session), so on Windows the file names come from a ToolHelp snapshot of the
//! processes. macOS gives the program paths of the signed-in user's processes (06-CONTEXT D-64 (5)), and those of a remote
//! tool that waits in the background only while the tool is in use (D-68 (1)). Only the caller's match against the lists
//! leaves this module's result: the names and paths themselves are never logged here.

use crate::SysInfoError;

/// The source of the running processes.
#[derive(Debug)]
pub struct ProcessWatch {
    _private: (),
}

impl ProcessWatch {
    /// Opens the source. Fails where the OS has no process list to read.
    pub fn start() -> Result<Self, SysInfoError> {
        #[cfg(windows)]
        {
            snapshot::names().map(|_| Self { _private: () })
        }
        #[cfg(target_os = "macos")]
        {
            mac::user_programs().map(|_| Self { _private: () })
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
    }

    /// The processes running now, in no particular order: on Windows the file names of all of them as the OS reports them
    /// (UTF-16 converted), on macOS the program paths of those of the signed-in user, without AnyDesk, TeamViewer and
    /// RustDesk while nobody uses them.
    pub fn names(&mut self) -> Result<Vec<String>, SysInfoError> {
        #[cfg(windows)]
        {
            snapshot::names()
        }
        #[cfg(target_os = "macos")]
        {
            mac::user_programs()
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
    }

    /// Whether somebody controls this Mac through Screen Sharing now: its daemon runs and a connection to its port is
    /// established. Only macOS answers; a macOS whose table of connections has another layout answers
    /// [`SysInfoError::Unsupported`], never a guess.
    pub fn incoming_session(&mut self) -> Result<bool, SysInfoError> {
        #[cfg(target_os = "macos")]
        {
            mac::incoming_session()
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(SysInfoError::Unsupported("an incoming Screen Sharing session"))
        }
    }
}

/// A remote-control program of macOS whose processes can wait in the background as the signed-in user for as long as it is
/// installed. By its name alone it would hold the Remote rule all the time, so it counts only while it is in use: while a
/// process of it keeps the Mac awake. RustDesk does so on both sides of a session and not while it waits, and AnyDesk's
/// program holds the words "Awake display for incoming Anydesk connection" for it (06-PROBE.md, "Remote tools that wait").
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WaitingTool {
    /// The name of its executable, as `REMOTE_TOOLS_MACOS` of `sucrose-core` has it, and of its app.
    name: &'static str,
    /// Whether a window of it on screen counts as use too. A session that nobody has watched on a Mac would otherwise be
    /// missed: one out of this Mac with AnyDesk, any with TeamViewer.
    by_window: bool,
}

/// The waiting tools.
#[cfg(any(target_os = "macos", test))]
const WAITING_TOOLS: &[WaitingTool] = &[
    WaitingTool {
        name: "AnyDesk",
        by_window: true,
    },
    WaitingTool {
        name: "TeamViewer",
        by_window: true,
    },
    WaitingTool {
        name: "RustDesk",
        by_window: false,
    },
];

#[cfg(any(target_os = "macos", test))]
impl WaitingTool {
    /// Whether the program at `path` is the tool itself, by the file name the list of remote tools has.
    fn is(self, path: &str) -> bool {
        path.rsplit('/')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(self.name))
    }

    /// Whether the program at `path` is the tool itself or another program inside its app.
    fn owns(self, path: &str) -> bool {
        let app = format!("/{}.app/", self.name.to_ascii_lowercase());
        self.is(path) || path.to_ascii_lowercase().contains(&app)
    }
}

/// The paths of `programs`, process ids and program paths, without the waiting tools that are not in use. `awake` gives
/// the paths of the processes that keep the Mac awake, whoever they belong to, and `shows_window` says whether a process
/// has a window on screen. Both are asked only while a waiting tool runs.
#[cfg(any(target_os = "macos", test))]
fn in_use(
    programs: Vec<(u32, String)>,
    awake: impl FnOnce() -> Vec<String>,
    shows_window: impl Fn(u32) -> bool,
) -> Vec<String> {
    let mut idle: Vec<WaitingTool> = WAITING_TOOLS
        .iter()
        .copied()
        .filter(|tool| programs.iter().any(|(_, path)| tool.is(path)))
        .collect();
    if !idle.is_empty() {
        let awake = awake();
        idle.retain(|tool| {
            let held = awake.iter().any(|path| tool.owns(path));
            let shown = || programs.iter().any(|(pid, path)| tool.owns(path) && shows_window(*pid));
            !(held || tool.by_window && shown())
        });
    }
    programs
        .into_iter()
        .map(|(_, path)| path)
        .filter(|path| !idle.iter().any(|tool| tool.is(path)))
        .collect()
}

// The table `sysctlbyname("net.inet.tcp.pcblist_n")` gives. Its structures are private: the XNU headers
// bsd/netinet/in_pcb.h (`xinpgen`, `xinpcb_n`), bsd/netinet/tcp_var.h (`xtcpcb_n`) and bsd/sys/socketvar.h (the `XSO_`
// kinds), all under `#pragma pack(4)`, and `get_pcblist_n` of bsd/netinet/in_pcblist.c, the same in xnu-11417 (macOS 15)
// and xnu-12377 (macOS 26). The offsets were computed from those definitions and compared with `netstat` on macOS 15 and
// 26 (06-PROBE.md, d_tcp).

/// The length of `struct xinpgen`, which starts the table and closes it; its first word is that length.
#[cfg(any(target_os = "macos", test))]
const HEADER: usize = 24;
/// Where `xinpgen` holds how many connections follow.
#[cfg(any(target_os = "macos", test))]
const ANNOUNCED: usize = 4;
/// The kind of an `xinpcb_n` item.
#[cfg(any(target_os = "macos", test))]
const INPUT_BLOCK: u32 = 0x010;
/// The kind of an `xtcpcb_n` item.
#[cfg(any(target_os = "macos", test))]
const CONTROL_BLOCK: u32 = 0x020;
/// Where `xinpcb_n` holds the local port, in network byte order.
#[cfg(any(target_os = "macos", test))]
const LOCAL_PORT: usize = 18;
/// Where `xtcpcb_n` holds the state of the connection.
#[cfg(any(target_os = "macos", test))]
const STATE: usize = 36;
/// `TCPS_ESTABLISHED` of bsd/netinet/tcp_fsm.h.
#[cfg(any(target_os = "macos", test))]
const ESTABLISHED: u32 = 4;

/// Whether `table` holds an established connection whose local port is `local_port`; `None` when the table is not of the
/// layout above, or when its header announces connections and none could be read. An item starts with its length and its
/// kind and the next one follows at the next multiple of 8; an item no longer than the header ends the table, as
/// `netstat` reads it. A connection is one item of each of several kinds, of which the two named above are read.
#[cfg(any(target_os = "macos", test))]
fn established(table: &[u8], local_port: u16) -> Option<bool> {
    let word = |at: usize| -> Option<u32> {
        let bytes = table.get(at..at.checked_add(4)?)?;
        Some(u32::from_ne_bytes(bytes.try_into().ok()?))
    };
    if table.len() < HEADER || usize::try_from(word(0)?).ok()? != HEADER {
        return None;
    }
    let announced = word(ANNOUNCED)?;
    let mut read = false;
    let (mut port, mut state) = (None, None);
    let mut at = HEADER;
    while let (Some(length), Some(kind)) = (word(at), word(at + 4)) {
        let length = usize::try_from(length).ok()?;
        if length <= HEADER {
            break;
        }
        let item = table.get(at..at.checked_add(length)?)?;
        match kind {
            INPUT_BLOCK => {
                // A kind that comes a second time starts the next connection.
                if port.is_some() {
                    state = None;
                }
                let bytes = item.get(LOCAL_PORT..LOCAL_PORT + 2)?;
                port = Some(u16::from_be_bytes(bytes.try_into().ok()?));
            }
            CONTROL_BLOCK => {
                if state.is_some() {
                    port = None;
                }
                let bytes = item.get(STATE..STATE + 4)?;
                state = Some(u32::from_ne_bytes(bytes.try_into().ok()?));
            }
            _ => {}
        }
        if let (Some(local), Some(now)) = (port, state) {
            read = true;
            if local == local_port && now == ESTABLISHED {
                return Some(true);
            }
            (port, state) = (None, None);
        }
        at = at.checked_add(length.checked_next_multiple_of(8)?)?;
    }
    (read || announced == 0).then_some(false)
}

/// The processes and the table of connections of a Mac. No call here needs a permission or an administrator.
#[cfg(target_os = "macos")]
mod mac {
    use std::{
        ffi::{CStr, c_int, c_void},
        io,
        ptr::{self, NonNull},
    };

    use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFType};
    use objc2_io_kit::{IOPMCopyAssertionsByProcess, kIOReturnSuccess};

    use crate::SysInfoError;

    /// `PROC_UID_ONLY` of bsd/sys/proc_info.h: the processes of one user. The `libc` crate has no name for it.
    const PROC_UID_ONLY: u32 = 4;
    /// The program of Apple's Screen Sharing server, which `launchd` starts when somebody connects (06-PROBE.md,
    /// d_apple_names, d_screen_sharing). It runs as root.
    pub(super) const SCREEN_SHARING: &str =
        "/System/Library/CoreServices/RemoteManagement/screensharingd.bundle/Contents/MacOS/screensharingd";
    /// The port Screen Sharing is reached at.
    const SCREEN_SHARING_PORT: u16 = 5900;

    /// The process ids `list` writes. `list` is given a buffer and its size in bytes and returns how many ids it wrote,
    /// or for a null buffer about how many there are. An empty list is an error: there is always a process.
    fn pids(call: &'static str, list: impl Fn(*mut c_void, c_int) -> usize) -> Result<Vec<libc::pid_t>, SysInfoError> {
        let mut room = list(ptr::null_mut(), 0).saturating_add(64);
        // A list that fills the buffer may have been cut short: it is read again into twice the room.
        for _ in 0..4 {
            let mut pids: Vec<libc::pid_t> = vec![0; room];
            let bytes = c_int::try_from(size_of_val(pids.as_slice())).map_err(|_| SysInfoError::Os {
                call,
                message: "too many processes".to_owned(),
            })?;
            let count = list(pids.as_mut_ptr().cast(), bytes);
            if count == 0 {
                break;
            }
            if count < room {
                pids.truncate(count);
                return Ok(pids);
            }
            room = room.saturating_mul(2);
        }
        Err(SysInfoError::Os {
            call,
            message: "no complete list of processes".to_owned(),
        })
    }

    /// The path of the program of the process `pid`; `None` for one that is gone or whose program was replaced.
    fn path_of(pid: libc::pid_t) -> Option<String> {
        let mut buffer = [0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: `buffer` has room for the bytes the call is told of, which is the size it asks for.
        let length = unsafe { libc::proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
        Some(String::from_utf8_lossy(buffer.get(..length)?).into_owned())
    }

    /// The paths of the programs whose processes hold a power assertion now, which is what `pmset -g assertions` lists: they
    /// keep the Mac or its display awake. Of every user, and without a permission. Empty when macOS does not answer.
    pub(super) fn awake() -> Vec<String> {
        let mut held: *const CFDictionary = ptr::null();
        // SAFETY: `held` is writable; on success the call stores a dictionary there that the caller owns.
        let status = unsafe { IOPMCopyAssertionsByProcess(&raw mut held) };
        let Some(held) = NonNull::new(held.cast_mut()).filter(|_| status == kIOReturnSuccess) else {
            tracing::debug!(status, "macOS does not say which processes keep it awake");
            return Vec::new();
        };
        // SAFETY: the dictionary is the caller's to release, which the retained pointer does once.
        let held = unsafe { CFRetained::from_raw(held) };
        // SAFETY: every key and value of a dictionary of IOKit is a Core Foundation object; the type of a key is checked
        // before it is used.
        let held = unsafe { held.cast_unchecked::<CFType, CFType>() };
        let (pids, _) = held.to_vecs();
        pids.iter()
            .filter_map(|pid| pid.downcast_ref::<CFNumber>()?.as_i32())
            .filter_map(path_of)
            .collect()
    }

    /// Whether the process `pid` has an ordinary window on screen. A window of the menu bar or a panel is of another level.
    fn shows_window(pid: u32) -> bool {
        sucrose_platform::macos::window_server_windows(pid)
            .iter()
            .any(|window| window.onscreen && window.layer == 0)
    }

    /// The program paths of the processes of the signed-in user, without the waiting tools that are not in use.
    pub(super) fn user_programs() -> Result<Vec<String>, SysInfoError> {
        // SAFETY: no preconditions.
        let user = unsafe { libc::getuid() };
        let own = pids("proc_listpids", |buffer, bytes| {
            // SAFETY: `buffer` is null with a size of 0, or has room for `bytes` bytes. This call answers in bytes.
            let written = unsafe { libc::proc_listpids(PROC_UID_ONLY, user, buffer, bytes) };
            usize::try_from(written).unwrap_or(0) / size_of::<libc::pid_t>()
        })?;
        let programs: Vec<(u32, String)> = own
            .into_iter()
            .filter(|pid| *pid > 0)
            .filter_map(|pid| Some((u32::try_from(pid).ok()?, path_of(pid)?)))
            .collect();
        if programs.is_empty() {
            return Err(SysInfoError::Os {
                call: "proc_pidpath",
                message: "no process of this user has a path".to_owned(),
            });
        }
        Ok(super::in_use(programs, awake, shows_window))
    }

    /// Whether the program at `path` runs, whoever the user is.
    pub(super) fn runs(path: &str) -> Result<bool, SysInfoError> {
        let every = pids("proc_listallpids", |buffer, bytes| {
            // SAFETY: `buffer` is null with a size of 0, or has room for `bytes` bytes. This call answers in processes.
            let written = unsafe { libc::proc_listallpids(buffer, bytes) };
            usize::try_from(written).unwrap_or(0)
        })?;
        Ok(every
            .into_iter()
            .filter(|pid| *pid > 0)
            .any(|pid| path_of(pid).is_some_and(|found| found == path)))
    }

    /// Every TCP connection of the Mac, as the kernel lays them out.
    pub(super) fn tcp_table() -> Result<Vec<u8>, SysInfoError> {
        const NAME: &CStr = c"net.inet.tcp.pcblist_n";
        let failed = || SysInfoError::Os {
            call: "sysctlbyname",
            message: io::Error::last_os_error().to_string(),
        };
        let mut length: libc::size_t = 0;
        // SAFETY: `NAME` is NUL-terminated; a null buffer asks for the length only, and no new value is given.
        let status = unsafe { libc::sysctlbyname(NAME.as_ptr(), ptr::null_mut(), &mut length, ptr::null_mut(), 0) };
        if status != 0 {
            return Err(failed());
        }
        // Room for the connections that are made between the two calls; with more the call fails and is made again at the
        // next poll.
        let mut table = vec![0_u8; length + length / 4 + 4096];
        let mut length: libc::size_t = table.len();
        // SAFETY: `table` has room for the `length` bytes the call is told of, and no new value is given.
        let status = unsafe {
            libc::sysctlbyname(
                NAME.as_ptr(),
                table.as_mut_ptr().cast(),
                &mut length,
                ptr::null_mut(),
                0,
            )
        };
        if status != 0 {
            return Err(failed());
        }
        table.truncate(length);
        Ok(table)
    }

    /// Whether somebody controls this Mac through Screen Sharing. The table is only read while its server runs.
    pub(super) fn incoming_session() -> Result<bool, SysInfoError> {
        if !runs(SCREEN_SHARING)? {
            return Ok(false);
        }
        super::established(&tcp_table()?, SCREEN_SHARING_PORT)
            .ok_or(SysInfoError::Unsupported("an incoming Screen Sharing session"))
    }
}

#[cfg(windows)]
mod snapshot {
    use std::mem::size_of;

    use windows::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        },
    };

    use crate::SysInfoError;

    /// Closes the snapshot handle on every way out.
    struct Snapshot(HANDLE);

    impl Drop for Snapshot {
        fn drop(&mut self) {
            // SAFETY: the handle was returned by CreateToolhelp32Snapshot and is closed once, here; a failure only leaks it.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// The file name of an entry: the UTF-16 text up to the first NUL.
    fn file_name(entry: &PROCESSENTRY32W) -> String {
        let end = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        String::from_utf16_lossy(&entry.szExeFile[..end])
    }

    /// The file names of all processes in one snapshot.
    pub(super) fn names() -> Result<Vec<String>, SysInfoError> {
        // SAFETY: no pointer is passed; the returned handle is owned by `Snapshot`, which closes it.
        let handle = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|error| SysInfoError::Os {
            call: "taking a snapshot of the processes",
            message: error.to_string(),
        })?;
        let snapshot = Snapshot(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0),
            ..PROCESSENTRY32W::default()
        };
        let mut names = Vec::new();
        // SAFETY: `snapshot` holds the live snapshot handle and `entry` is a writable PROCESSENTRY32W whose `dwSize` is its
        // size, as both functions require; they keep no pointer.
        let mut more = unsafe { Process32FirstW(snapshot.0, &raw mut entry) }.is_ok();
        while more {
            names.push(file_name(&entry));
            // SAFETY: as for Process32FirstW above.
            more = unsafe { Process32NextW(snapshot.0, &raw mut entry) }.is_ok();
        }
        Ok(names)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::{
        path::PathBuf,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    use super::ProcessWatch;

    const TEST_NAME: &str = "sucrose-watch-test.exe";

    fn listed(watch: &mut ProcessWatch) -> bool {
        watch
            .names()
            .is_ok_and(|names| names.iter().any(|name| name.eq_ignore_ascii_case(TEST_NAME)))
    }

    fn wait_until(watch: &mut ProcessWatch, wanted: bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if listed(watch) == wanted {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    #[test]
    fn process_watch_lists_a_running_process_and_not_after_it_ends() {
        // A copy of PING.EXE under the target folder (beside the test binary), so the name is ours and cannot be mistaken
        // for a program of the machine.
        let folder: PathBuf = std::env::current_exe()
            .expect("the test binary has a path")
            .parent()
            .expect("the test binary is in a folder")
            .join(format!("process-watch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the scratch folder under target can be made");
        let copy = folder.join(TEST_NAME);
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        std::fs::copy(system.join("System32").join("PING.EXE"), &copy).expect("PING.EXE can be copied");

        let mut watch = ProcessWatch::start().expect("the process list can be read");
        assert!(!listed(&mut watch), "the test process is not running yet");
        let mut child = Command::new(&copy)
            .args(["-n", "20", "127.0.0.1"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the copy of PING.EXE starts");
        let appeared = wait_until(&mut watch, true);
        let _ = child.kill();
        let _ = child.wait();
        let gone = wait_until(&mut watch, false);
        let _ = std::fs::remove_dir_all(&folder);
        assert!(appeared, "the running process is listed");
        assert!(gone, "the ended process is not listed");
    }
}

/// Which waiting tools count, on lists made here: it runs on every OS.
#[cfg(test)]
mod waiting_tests {
    use std::cell::Cell;

    use super::in_use;

    const FINDER: &str = "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder";
    const ANYDESK: &str = "/Applications/AnyDesk.app/Contents/MacOS/AnyDesk";
    const TEAMVIEWER: &str = "/Applications/TeamViewer.app/Contents/MacOS/TeamViewer";
    const RUSTDESK: &str = "/Applications/RustDesk.app/Contents/MacOS/RustDesk";

    /// What counts of `programs`, whose process ids are 1, 2 and so on, while the programs `awake` keep the Mac awake and
    /// the processes `windows` show a window.
    fn counted(programs: &[&str], awake: &[&str], windows: &[u32]) -> Vec<String> {
        let programs = (1..).zip(programs.iter().map(|path| (*path).to_owned())).collect();
        in_use(
            programs,
            || awake.iter().map(|path| (*path).to_owned()).collect(),
            |pid| windows.contains(&pid),
        )
    }

    #[test]
    fn a_tool_that_waits_does_not_count() {
        let programs = [FINDER, ANYDESK, TEAMVIEWER, RUSTDESK, RUSTDESK];
        assert_eq!(counted(&programs, &[], &[]), [FINDER]);
        // A process of its own keeps no other tool in use, and neither does somebody else's.
        assert_eq!(counted(&programs, &["/usr/bin/caffeinate"], &[1]), [FINDER]);
    }

    #[test]
    fn a_tool_that_keeps_the_mac_awake_counts_alone() {
        for tool in [ANYDESK, TEAMVIEWER, RUSTDESK] {
            let programs = [ANYDESK, TEAMVIEWER, RUSTDESK];
            assert_eq!(counted(&programs, &[tool], &[]), [tool]);
        }
        // The request can come from another program of the app, also from one of root that is not among the programs.
        let helper = "/Applications/TeamViewer.app/Contents/MacOS/TeamViewer_Service";
        assert_eq!(counted(&[TEAMVIEWER], &[helper], &[]), [TEAMVIEWER]);
        assert_eq!(counted(&[TEAMVIEWER], &["/opt/TeamViewer.app.old/x"], &[]), [""; 0]);
    }

    #[test]
    fn a_window_counts_where_no_session_was_watched() {
        let programs = [ANYDESK, TEAMVIEWER, RUSTDESK];
        assert_eq!(counted(&programs, &[], &[1]), [ANYDESK]);
        assert_eq!(counted(&programs, &[], &[2]), [TEAMVIEWER]);
        assert_eq!(counted(&programs, &[], &[3]), [""; 0], "RustDesk says it itself");
    }

    #[test]
    fn nothing_is_asked_while_none_of_them_runs() {
        let asked = Cell::new(0);
        let count = || asked.set(asked.get() + 1);
        // A name that only begins like one of them is another program.
        let others = ["/usr/local/bin/vncviewer".to_owned(), format!("{ANYDESK} Helper")];
        let programs = (1..).zip(others.clone()).collect();
        let counted = in_use(
            programs,
            || {
                count();
                Vec::new()
            },
            |_| {
                count();
                false
            },
        );
        assert_eq!(counted, others);
        assert_eq!(asked.get(), 0);
    }
}

/// The parser of the TCP table, on tables made here: it runs on every OS.
#[cfg(test)]
mod table_tests {
    use super::established;

    /// The listen port of Screen Sharing.
    const PORT: u16 = 5900;

    const HEADER: u32 = 24;
    const SOCKET: u32 = 0x001;
    const RECEIVE_BUFFER: u32 = 0x002;
    const SEND_BUFFER: u32 = 0x004;
    const STATISTICS: u32 = 0x008;
    const INPCB: u32 = 0x010;
    const TCPCB: u32 = 0x020;

    const LISTEN: u32 = 1;
    const ESTABLISHED: u32 = 4;
    const CLOSE_WAIT: u32 = 5;
    const TIME_WAIT: u32 = 10;

    const IPV4: u8 = 1;
    const IPV6: u8 = 2;

    /// Appends one item: its length and kind, zeros up to the length, and the padding to the next multiple of 8. Returns
    /// where the item starts.
    fn item(table: &mut Vec<u8>, length: u32, kind: u32) -> usize {
        let start = table.len();
        let bytes = length as usize;
        table.resize(start + bytes.max(8).next_multiple_of(8), 0);
        table[start..start + 4].copy_from_slice(&length.to_ne_bytes());
        table[start + 4..start + 8].copy_from_slice(&kind.to_ne_bytes());
        start
    }

    /// The six items of one connection, with the lengths macOS 15 and 26 give them.
    fn connection(table: &mut Vec<u8>, local_port: u16, state: u32, version: u8) {
        let pcb = item(table, 104, INPCB);
        table[pcb + 18..pcb + 20].copy_from_slice(&local_port.to_be_bytes());
        table[pcb + 44] = version;
        item(table, 104, SOCKET);
        item(table, 32, RECEIVE_BUFFER);
        item(table, 32, SEND_BUFFER);
        item(table, 136, STATISTICS);
        let control = item(table, 204, TCPCB);
        table[control + 36..control + 40].copy_from_slice(&state.to_ne_bytes());
    }

    /// A table of `connections`, with the header before them and its copy behind them.
    fn table(connections: &[(u16, u32, u8)]) -> Vec<u8> {
        let mut table = Vec::new();
        item(&mut table, HEADER, 0);
        for (local_port, state, version) in connections {
            connection(&mut table, *local_port, *state, *version);
        }
        item(&mut table, HEADER, 0);
        table
    }

    #[test]
    fn an_established_connection_to_the_port_is_found() {
        for version in [IPV4, IPV6] {
            let quiet = [
                (PORT, LISTEN, version),
                (PORT, CLOSE_WAIT, version),
                (PORT, TIME_WAIT, version),
            ];
            assert_eq!(established(&table(&quiet), PORT), Some(false), "{version}");
            let mut shared = quiet.to_vec();
            shared.push((PORT, ESTABLISHED, version));
            assert_eq!(established(&table(&shared), PORT), Some(true), "{version}");
            // Another local port is not ours: a session of this Mac to another one has 5900 at the far end only.
            let other = [(PORT, LISTEN, version), (50_000, ESTABLISHED, version)];
            assert_eq!(established(&table(&other), PORT), Some(false), "{version}");
        }
        assert_eq!(established(&table(&[]), PORT), Some(false));
    }

    #[test]
    fn a_table_of_another_layout_is_not_read() {
        assert_eq!(established(&[], PORT), None);
        assert_eq!(established(&[24, 0, 0, 0], PORT), None, "shorter than its header");
        let mut other_header = table(&[(PORT, ESTABLISHED, IPV4)]);
        other_header[..4].copy_from_slice(&32_u32.to_ne_bytes());
        assert_eq!(established(&other_header, PORT), None);
        let mut short = Vec::new();
        item(&mut short, HEADER, 0);
        item(&mut short, 32, TCPCB);
        item(&mut short, HEADER, 0);
        assert_eq!(established(&short, PORT), None);
    }

    #[test]
    fn a_table_whose_connections_cannot_be_read_is_not_known() {
        // The kinds have other numbers: the header announces a connection and no pair is found.
        let mut renumbered = Vec::new();
        item(&mut renumbered, HEADER, 0);
        renumbered[4..8].copy_from_slice(&1_u32.to_ne_bytes());
        item(&mut renumbered, 104, 0x400);
        item(&mut renumbered, 204, 0x800);
        item(&mut renumbered, HEADER, 0);
        assert_eq!(established(&renumbered, PORT), None);

        // An item no longer than the header in front ends the table before its first connection.
        let mut in_front = Vec::new();
        item(&mut in_front, HEADER, 0);
        in_front[4..8].copy_from_slice(&1_u32.to_ne_bytes());
        item(&mut in_front, 16, 0x400);
        connection(&mut in_front, PORT, ESTABLISHED, IPV4);
        assert_eq!(established(&in_front, PORT), None);

        // One that was read is enough, whatever the header says.
        let mut known = table(&[(PORT, LISTEN, IPV4)]);
        known[4..8].copy_from_slice(&2_u32.to_ne_bytes());
        assert_eq!(established(&known, PORT), Some(false));
    }

    #[test]
    fn a_cut_item_an_empty_one_and_an_unknown_kind_do_no_harm() {
        let whole = table(&[(PORT, ESTABLISHED, IPV4)]);
        for length in 0..=whole.len() {
            // Whatever is cut off, the answer is one of the three and nothing is read past the end.
            let _ = established(&whole[..length], PORT);
        }
        assert_eq!(
            established(&whole[..100], PORT),
            None,
            "the first item runs past the end"
        );

        let mut ended = Vec::new();
        item(&mut ended, HEADER, 0);
        item(&mut ended, 0, INPCB);
        connection(&mut ended, PORT, ESTABLISHED, IPV4);
        assert_eq!(established(&ended, PORT), Some(false), "a length of 0 ends the table");

        let mut unknown = Vec::new();
        item(&mut unknown, HEADER, 0);
        item(&mut unknown, 48, 0x400);
        connection(&mut unknown, PORT, ESTABLISHED, IPV4);
        item(&mut unknown, HEADER, 0);
        assert_eq!(
            established(&unknown, PORT),
            Some(true),
            "an unknown kind is stepped over"
        );
    }
}

/// The private layout against the kernel that writes it: a connection of this test on the loopback interface.
#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use std::{
        net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream},
        thread,
        time::Duration,
    };

    use super::{established, mac};

    #[test]
    fn the_tcp_table_of_this_mac_shows_an_own_connection() {
        for (family, listener) in [
            ("ipv4", TcpListener::bind((Ipv4Addr::LOCALHOST, 0))),
            ("ipv6", TcpListener::bind((Ipv6Addr::LOCALHOST, 0))),
        ] {
            let listener = listener.expect("the loopback interface takes a listener");
            let address = listener.local_addr().expect("the listener has an address");
            let table = mac::tcp_table().expect("the table reads");
            let listening = established(&table, address.port());
            let _client = TcpStream::connect(address).expect("the listener takes a connection");
            let _server = listener.accept().expect("the connection is accepted");
            thread::sleep(Duration::from_millis(100));
            let table = mac::tcp_table().expect("the table reads");
            let connected = established(&table, address.port());
            crate::report(format_args!(
                "macos system: tcp table {family} bytes={} listening={listening:?} connected={connected:?}",
                table.len()
            ));
            assert_eq!(listening, Some(false), "{family}: a listener is no session");
            assert_eq!(connected, Some(true), "{family}: the connection is found");
        }
    }

    #[test]
    fn the_screen_sharing_server_is_where_it_is_looked_for() {
        // It does not run on a hosted Mac, so a wrong path would read as "no session" there.
        assert!(
            std::path::Path::new(mac::SCREEN_SHARING).is_file(),
            "{} is not on this Mac",
            mac::SCREEN_SHARING
        );
    }

    #[test]
    fn a_process_that_keeps_this_mac_awake_is_named() {
        let own = std::env::current_exe().expect("the test program has a path");
        let named = || {
            mac::awake()
                .iter()
                .any(|path| std::path::Path::new(path).file_name() == own.file_name())
        };
        let platform = sucrose_platform::current();
        let before = named();
        platform.set_thread_awake(true).expect("macOS takes the request");
        let held = named();
        platform.set_thread_awake(false).expect("and lets it go");
        let after = named();
        crate::report(format_args!(
            "macos system: keeps the mac awake before={before} held={held} after={after}"
        ));
        assert_eq!((before, held, after), (false, true, false));
    }

    #[test]
    fn a_program_of_another_user_is_found_by_its_path() {
        // launchd is root's: the paths of other users' programs are readable, which the Screen Sharing daemon needs.
        let launchd = mac::runs("/sbin/launchd").expect("the processes are listed");
        let missing = mac::runs("/sbin/no-such-program").expect("the processes are listed");
        crate::report(format_args!(
            "macos system: processes of another user launchd_found={launchd} missing_found={missing}"
        ));
        assert!(launchd, "launchd is not among the processes by its path");
        assert!(!missing);
    }
}
