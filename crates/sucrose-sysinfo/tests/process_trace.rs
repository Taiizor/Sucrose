//! D-36 spike: may the user's own (non-elevated) session subscribe to `Win32_ProcessStartTrace`? The outcome decides how
//! the process watcher learns the running processes (docs/FEATURES.md, "Remote desktop, virtual machine / emulator").

#![allow(clippy::print_stderr)]

/// Subscribes to the process start trace on a thread, starts `cmd.exe /c exit 0` and prints the verdict. A denial is a
/// result, not a failure: the watcher falls back to a snapshot of the processes.
#[cfg(windows)]
#[test]
#[ignore = "subscribes WMI process events; plan 60 runs it"]
fn process_start_trace_for_this_session() {
    use std::{collections::HashMap, process::Command, sync::mpsc, thread, time::Duration};

    use wmi::{Variant, WMIConnection};

    fn hresult(error: &wmi::WMIError) -> String {
        match error {
            wmi::WMIError::HResultError { hres } => format!("0x{:08X}", hres.cast_unsigned()),
            _ => "no HRESULT".to_string(),
        }
    }

    enum Outcome {
        Subscribed,
        Denied(String),
        Event,
    }

    let (sender, receiver) = mpsc::channel();
    // The event iterator blocks without a bound, so the thread is left to the end of the test process.
    thread::spawn(move || {
        let connection = match WMIConnection::new() {
            Ok(connection) => connection,
            Err(error) => {
                let _ = sender.send(Outcome::Denied(format!("connect: {error:?}")));
                return;
            }
        };
        let mut events =
            match connection.raw_notification::<HashMap<String, Variant>>("SELECT * FROM Win32_ProcessStartTrace") {
                Ok(events) => events,
                Err(error) => {
                    let _ = sender.send(Outcome::Denied(format!("subscribe: {error:?} ({})", hresult(&error))));
                    return;
                }
            };
        let _ = sender.send(Outcome::Subscribed);
        match events.next() {
            Some(Ok(_)) => {
                let _ = sender.send(Outcome::Event);
            }
            Some(Err(error)) => {
                let _ = sender.send(Outcome::Denied(format!("first event: {error:?} ({})", hresult(&error))));
            }
            None => {
                let _ = sender.send(Outcome::Denied("the event stream ended".to_string()));
            }
        }
    });

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut started = false;
    let verdict = loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match receiver.recv_timeout(left) {
            Ok(Outcome::Subscribed) => {
                if !started {
                    started = true;
                    // Give the provider a moment to settle before the process that should raise the event.
                    thread::sleep(Duration::from_millis(500));
                    let _ = Command::new("cmd.exe").args(["/c", "exit", "0"]).status();
                }
            }
            Ok(Outcome::Event) => break "process start trace: allowed".to_string(),
            Ok(Outcome::Denied(error)) => break format!("process start trace: denied {error}"),
            Err(_) => break "process start trace: no event in 10 s".to_string(),
        }
    };
    eprintln!("{verdict}");
}

#[cfg(not(windows))]
#[test]
#[ignore = "subscribes WMI process events; plan 60 runs it"]
fn process_start_trace_for_this_session() {}
