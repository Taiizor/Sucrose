//! What the macOS platform layer reads and asks for, checked against the OS itself on a real macOS (a GitHub runner in
//! CI). Nothing here needs the process main thread, so the default harness runs it. Each test prints what it measured.
#![cfg(target_os = "macos")]
#![allow(clippy::print_stdout)]

use std::{process::Command, thread};

/// The reason the platform layer gives its power assertion.
const ASSERTION_NAME: &str = "Sucrose: a wallpaper is playing";

/// The lines `pmset -g assertions` prints for assertions of this process. A runner has assertions of other processes,
/// so only the own pid counts.
fn own_assertions() -> Vec<String> {
    let output = Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .expect("pmset runs");
    assert!(output.status.success(), "pmset failed: {}", output.status);
    let own = format!("pid {}(", std::process::id());
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| line.contains(&own))
        .map(str::to_owned)
        .collect()
}

#[test]
fn an_assertion_is_listed_while_it_is_held_and_gone_after() {
    let platform = sucrose_platform::current();
    assert!(platform.capabilities().keep_awake);
    let held = |lines: &[String]| {
        lines.len() == 1 && lines[0].contains("PreventUserIdleDisplaySleep") && lines[0].contains(ASSERTION_NAME)
    };
    // The assertion belongs to the thread that took it, so each half runs on a thread of its own, joined before the
    // next read: a join returns after the thread's own values are dropped.
    thread::spawn(move || {
        let platform = sucrose_platform::current();
        assert_eq!(own_assertions(), Vec::<String>::new(), "nothing is held at the start");
        platform.set_thread_awake(true).expect("the assertion is taken");
        let lines = own_assertions();
        println!("held: {lines:?}");
        assert!(held(&lines), "{lines:?}");
        platform.set_thread_awake(true).expect("asking twice is accepted");
        let lines = own_assertions();
        println!("held after asking twice: {lines:?}");
        assert!(held(&lines), "asking twice keeps one: {lines:?}");
        platform.set_thread_awake(false).expect("the assertion is released");
        let lines = own_assertions();
        println!("released: {lines:?}");
        assert!(lines.is_empty(), "{lines:?}");
    })
    .join()
    .expect("the thread that takes and releases ends well");

    thread::spawn(move || {
        let platform = sucrose_platform::current();
        platform.set_thread_awake(true).expect("the assertion is taken");
        let lines = own_assertions();
        println!("held by a thread that ends: {lines:?}");
        assert!(held(&lines), "{lines:?}");
    })
    .join()
    .expect("the thread that ends while it holds ends well");
    let lines = own_assertions();
    println!("after that thread ended: {lines:?}");
    assert!(lines.is_empty(), "the thread's end releases: {lines:?}");
}
