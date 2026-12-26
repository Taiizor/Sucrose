//! The names of the running processes, for the Remote and Virtual rules (PERF-09, D-23, D-36). The service holds a
//! [`ProcessWatch`] only while one of those rules is armed (D-008) and reads it every 2 s.
//!
//! D-36 outcome: a non-elevated session may not subscribe to `Win32_ProcessStartTrace` (access denied, 0x80041003, on
//! the maintainer's medium-integrity session), so the names come from a ToolHelp snapshot of the processes. Only the
//! caller's match against the legacy lists leaves this module's result: the names themselves are never logged here.

use crate::SysInfoError;

/// The source of the running process names.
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
        #[cfg(not(windows))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
    }

    /// The file names of the processes running now, as Windows reports them (UTF-16 converted), in no particular order.
    pub fn names(&mut self) -> Result<Vec<String>, SysInfoError> {
        #[cfg(windows)]
        {
            snapshot::names()
        }
        #[cfg(not(windows))]
        {
            Err(SysInfoError::Unsupported("the process list"))
        }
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
    fn a_program_of_another_user_is_found_by_its_path() {
        // launchd is root's: the paths of other users' programs are readable, which the Screen Sharing daemon needs.
        assert!(mac::runs("/sbin/launchd").expect("the processes are listed"));
        assert!(!mac::runs("/sbin/no-such-program").expect("the processes are listed"));
    }
}
