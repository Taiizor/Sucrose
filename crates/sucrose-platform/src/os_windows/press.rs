//! Whether the shell has read the real press of a mouse button yet, for a renderer that posts its own copy of the press
//! to a page inside its desktop surface (see [`ShellPress`], debug session web-duplicate-mousedown), and whether a press
//! lands on the desktop at all (see [`PressGate`](crate::input::PressGate), debug session taskbar-click-reaches-page).
//!
//! The surface is a child window of the shell, so Windows attaches the renderer's input queue (and that of a browser
//! widget embedded in the surface) to the shell's desktop thread: one input queue, one synchronous key state and one
//! mouse capture. The synchronous state of a button (`GetKeyState`) changes when a thread of that queue reads the
//! button's message, so the renderer's thread sees when the shell has taken the real press. Only key state, window
//! ownership and window classes are read; no input is made, read or removed.

use std::{
    mem::size_of,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{
            GA_PARENT, GA_ROOT, GUITHREADINFO, GetAncestor, GetClassNameW, GetGUIThreadInfo, GetSystemMetrics,
            GetWindowThreadProcessId, MSG, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW, SM_SWAPBUTTON,
            WindowFromPoint,
        },
    },
};

use crate::input::{MouseButton, ShellPress, is_desktop_root};

/// How long the wait sleeps between two looks at the key state.
const LOOK_EVERY: Duration = Duration::from_micros(200);

/// `GetKeyState`: the key is down.
const KEY_DOWN: u16 = 0x8000;
/// `GetKeyState`: the toggle bit, which every press read from the queue flips.
const KEY_TOGGLED: u16 = 0x0001;

/// Waits at most `limit` until the shell has read the real press of `button` that the user made at `at` (physical
/// pixels on the virtual screen); `surface` is the desktop surface of the calling thread. Only a press that goes to a
/// window of the thread that owns the surface's parent (the shell's desktop thread) while no window holds the mouse
/// capture is waited for. Messages other threads send to this thread's windows are answered during the wait; nothing
/// posted is dispatched, so the events after the press keep their order.
pub(super) fn wait_for_shell_press(surface: HWND, button: MouseButton, at: (i32, i32), limit: Duration) -> ShellPress {
    if !press_goes_to_shell(surface, at) {
        return ShellPress::NotShared;
    }
    let vk = button_vk(button, buttons_swapped());
    let first = key_state(vk);
    match wait_answering_sent(limit, LOOK_EVERY, || press_read(first, key_state(vk))) {
        (true, waited) => ShellPress::Read { waited },
        (false, waited) => ShellPress::TimedOut { waited },
    }
}

/// Whether the real press at `at` is read by the shell's desktop thread, which shares its input queue with
/// `surface`: nothing holds the mouse capture of that queue (a captured press goes to the capture holder) and the
/// window under the cursor belongs to that thread.
fn press_goes_to_shell(surface: HWND, at: (i32, i32)) -> bool {
    // SAFETY: a read-only query on a window handle of this thread.
    let parent = unsafe { GetAncestor(surface, GA_PARENT) };
    if parent.is_invalid() {
        return false;
    }
    // SAFETY: any handle value is accepted; a window that is gone gives thread id 0.
    let shell_thread = unsafe { GetWindowThreadProcessId(parent, None) };
    if shell_thread == 0 {
        return false;
    }
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid out pointer whose cbSize is set to its size, as the call requires; it only reads the
    // input state of the thread, which may have ended (the call then fails).
    if unsafe { GetGUIThreadInfo(shell_thread, &mut info) }.is_err() {
        return false;
    }
    let (x, y) = at;
    // SAFETY: a read-only hit test of a screen point; it returns a handle or null.
    let target = unsafe { WindowFromPoint(POINT { x, y }) };
    let target_thread = if target.is_invalid() {
        0
    } else {
        // SAFETY: any handle value is accepted; a window that is gone gives thread id 0.
        unsafe { GetWindowThreadProcessId(target, None) }
    };
    shares_press(shell_thread, !info.hwndCapture.is_invalid(), target_thread)
}

/// The rule of [`press_goes_to_shell`] on the values it reads: the window under the cursor belongs to the shell's
/// thread and no window holds the capture.
fn shares_press(shell_thread: u32, capture_held: bool, target_thread: u32) -> bool {
    shell_thread != 0 && !capture_held && target_thread == shell_thread
}

/// Whether the window under the cursor at `at` (physical pixels on the virtual screen) belongs to the desktop: its root
/// window is one of the shell's desktop windows ([`is_desktop_root`]). Only the window tree and class names are read.
pub(crate) fn press_lands_on_desktop(at: (i32, i32)) -> bool {
    let (x, y) = at;
    // SAFETY: a read-only hit test of a screen point; it returns a handle or null.
    let target = unsafe { WindowFromPoint(POINT { x, y }) };
    root_class(target).is_some_and(|class| is_desktop_root(&class))
}

/// The class name of the root window of `window` (`GA_ROOT`: the top-level window reached through the parents, never
/// the owners), or `None` for a null handle or a window that is gone.
fn root_class(window: HWND) -> Option<String> {
    if window.is_invalid() {
        return None;
    }
    // SAFETY: any handle value is accepted; a window that is gone gives null.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    if root.is_invalid() {
        return None;
    }
    let mut class = [0_u16; 256];
    // SAFETY: the slice is writable for its whole length, which is what the call is told; it returns the number of
    // UTF-16 units copied, without the terminating NUL, or 0 on failure (a window that is gone).
    let copied = unsafe { GetClassNameW(root, &mut class) };
    let copied = usize::try_from(copied)
        .ok()
        .filter(|len| *len > 0 && *len <= class.len())?;
    Some(String::from_utf16_lossy(&class[..copied]))
}

/// The physical button whose messages are the left-button ones (`WM_LBUTTONDOWN`, `WM_LBUTTONUP`): the right button
/// while the buttons are swapped in the mouse settings, the left one otherwise.
pub(crate) fn primary_button() -> MouseButton {
    primary_for(buttons_swapped())
}

/// Whether the mouse buttons are swapped in the mouse settings (`SM_SWAPBUTTON`).
fn buttons_swapped() -> bool {
    // SAFETY: a plain query of a system metric; it takes and keeps nothing.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) };
    swapped != 0
}

/// The rule of [`primary_button`] on the swapped-buttons setting.
fn primary_for(swapped: bool) -> MouseButton {
    if swapped { MouseButton::Right } else { MouseButton::Left }
}

/// The virtual key whose synchronous state follows the message the real press of `button` becomes. Raw input names
/// the physical button; with the buttons swapped in the mouse settings the physical left button sends the right
/// button's messages, and the other way round.
fn button_vk(button: MouseButton, swapped: bool) -> u16 {
    match (button, swapped) {
        (MouseButton::Left, false) | (MouseButton::Right, true) => VK_LBUTTON.0,
        (MouseButton::Right, false) | (MouseButton::Left, true) => VK_RBUTTON.0,
        (MouseButton::Middle, _) => VK_MBUTTON.0,
    }
}

/// The synchronous state of `vk` in this thread's (shared) input queue, as the bits `GetKeyState` returns.
fn key_state(vk: u16) -> u16 {
    // SAFETY: a plain lookup by value in the calling thread's key state; it keeps nothing.
    unsafe { GetKeyState(i32::from(vk)) as u16 }
}

/// Whether the queue has read a press since the state `first` was taken: the button is down now, or a press came and
/// went in between (the toggle bit flipped).
fn press_read(first: u16, now: u16) -> bool {
    now & KEY_DOWN != 0 || (now ^ first) & KEY_TOGGLED != 0
}

/// Looks at `done` every `every` until it is true or `limit` has passed, answering the messages other threads send
/// to this thread's windows in between, so a shell thread that sends one to the surface is never left waiting.
/// Returns whether `done` became true and how long it took (zero when it was true at the first look).
fn wait_answering_sent(limit: Duration, every: Duration, mut done: impl FnMut() -> bool) -> (bool, Duration) {
    let start = Instant::now();
    if done() {
        return (true, Duration::ZERO);
    }
    loop {
        let waited = start.elapsed();
        if waited >= limit {
            return (false, waited);
        }
        answer_sent_messages();
        std::thread::sleep(every.min(limit - waited));
        if done() {
            return (true, start.elapsed());
        }
    }
}

/// Runs the window procedures of the messages other threads sent to this thread's windows. Nothing is removed from the
/// queue and no posted or input message is dispatched.
fn answer_sent_messages() {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid out pointer; a null window handle covers every window of this thread, and with
    // PM_QS_SENDMESSAGE as the only queue filter the call only delivers sent messages (it never returns one), while
    // PM_NOREMOVE leaves the queue untouched.
    let _ = unsafe { PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE) };
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        ffi::c_void,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
    };

    use windows::{
        Win32::{
            Foundation::{LPARAM, RECT, WPARAM},
            UI::{
                HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
                WindowsAndMessaging::{
                    CreateWindowExW, DestroyWindow, FindWindowExW, GetWindowRect, SMTO_NORMAL, SendMessageTimeoutW,
                    WINDOW_EX_STYLE, WM_NULL, WS_CHILD, WS_POPUP,
                },
            },
        },
        core::{PCWSTR, w},
    };

    use super::*;

    /// A hidden window of the built-in STATIC class (no window procedure of ours), a child of `parent` when given.
    fn static_window(parent: Option<HWND>) -> HWND {
        system_window(w!("STATIC"), parent)
    }

    /// A hidden window of the built-in `class` (no window procedure of ours), a child of `parent` when given.
    fn system_window(class: PCWSTR, parent: Option<HWND>) -> HWND {
        let style = if parent.is_some() { WS_CHILD } else { WS_POPUP };
        // SAFETY: a system class and literal strings; no menu, instance or creation data; nothing is shown.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                None,
                style,
                0,
                0,
                10,
                10,
                parent,
                None,
                None,
                None,
            )
        }
        .expect("a STATIC window")
    }

    #[test]
    fn the_root_class_is_read_from_the_top_level_ancestor_through_the_parents() {
        // Hidden windows of this thread only; nothing is sent to any window.
        let root = system_window(w!("BUTTON"), None);
        let child = static_window(Some(root));
        let grandchild = static_window(Some(child));
        let classes = [grandchild, child, root].map(root_class);
        for window in [grandchild, child, root] {
            // SAFETY: a window created above by this thread.
            let _ = unsafe { DestroyWindow(window) };
        }

        for class in classes {
            assert!(
                class
                    .as_deref()
                    .is_some_and(|class| class.eq_ignore_ascii_case("Button")),
                "{class:?}"
            );
        }
        assert_eq!(root_class(HWND::default()), None, "a null handle");
        assert_eq!(root_class(grandchild), None, "a window that is gone");
    }

    #[test]
    #[ignore = "reads the real taskbars of this desktop (read-only: no input is made and nothing is sent to any window)"]
    fn no_point_of_a_visible_taskbar_lands_on_the_desktop() {
        // Physical pixels, as the renderer (per-monitor aware) reads them; this thread only.
        // SAFETY: a predefined awareness context; it changes only the calling thread.
        let _ = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let mut taskbars = Vec::new();
        for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            let mut after = None;
            // SAFETY: a literal class name and a null title, which matches any; the handles come from the OS.
            while let Ok(found) = unsafe { FindWindowExW(None, after, class, PCWSTR::null()) } {
                if found.is_invalid() {
                    break;
                }
                taskbars.push(found);
                after = Some(found);
            }
        }
        assert!(!taskbars.is_empty(), "no taskbar on this desktop");

        for taskbar in taskbars {
            let mut rect = RECT::default();
            // SAFETY: `rect` is a valid out pointer; a window that is gone only makes the call fail.
            unsafe { GetWindowRect(taskbar, &mut rect) }.expect("the taskbar's rectangle");
            let middle = (rect.top + rect.bottom) / 2;
            for at in [
                (rect.left + 8, middle),
                ((rect.left + rect.right) / 2, middle),
                (rect.right - 8, middle),
            ] {
                let (x, y) = at;
                // SAFETY: a read-only hit test of a screen point.
                let target = unsafe { WindowFromPoint(POINT { x, y }) };
                assert!(
                    !press_lands_on_desktop(at),
                    "{at:?} in {rect:?}: root {:?}",
                    root_class(target)
                );
            }
        }
    }

    #[test]
    fn a_press_counts_as_read_once_the_button_is_down_or_its_toggle_flipped() {
        let (up, down, toggled) = (0x0000, 0x8000, 0x0001);

        assert!(!press_read(up, up), "nothing read yet");
        assert!(
            press_read(up, down),
            "the shell read the press and the button is still down"
        );
        assert!(press_read(up, down | toggled), "down, toggle flipped");
        assert!(press_read(up, toggled), "a press and its release were read in between");
        assert!(!press_read(toggled, toggled), "the toggle as before: nothing read yet");
        assert!(
            press_read(toggled, up),
            "a press flipped the toggle back and was released"
        );
        assert!(press_read(down, down), "down at the first look: read already");
        assert!(!press_read(up, 0x0100), "bits other than down and toggle mean nothing");
    }

    #[test]
    fn the_key_of_a_press_follows_the_swapped_buttons() {
        assert_eq!(button_vk(MouseButton::Left, false), VK_LBUTTON.0);
        assert_eq!(button_vk(MouseButton::Right, false), VK_RBUTTON.0);
        assert_eq!(button_vk(MouseButton::Middle, false), VK_MBUTTON.0);
        assert_eq!(button_vk(MouseButton::Left, true), VK_RBUTTON.0);
        assert_eq!(button_vk(MouseButton::Right, true), VK_LBUTTON.0);
        assert_eq!(button_vk(MouseButton::Middle, true), VK_MBUTTON.0);
    }

    #[test]
    fn the_primary_button_is_the_one_that_sends_the_left_button_messages() {
        assert_eq!(primary_for(false), MouseButton::Left);
        assert_eq!(primary_for(true), MouseButton::Right);
        for swapped in [false, true] {
            assert_eq!(
                button_vk(primary_for(swapped), swapped),
                VK_LBUTTON.0,
                "swapped: {swapped}"
            );
        }
    }

    #[test]
    fn only_a_press_on_a_window_of_the_shells_thread_without_a_capture_is_waited_for() {
        assert!(shares_press(7, false, 7), "the desktop under the cursor, no capture");
        assert!(!shares_press(7, true, 7), "a held capture takes the press itself");
        assert!(
            !shares_press(7, false, 8),
            "another thread's window (the taskbar, another program)"
        );
        assert!(!shares_press(7, false, 0), "no window under the cursor");
        assert!(!shares_press(0, false, 0), "no shell thread to share with");
    }

    #[test]
    fn a_wait_that_is_done_at_once_takes_no_time() {
        let looks = Cell::new(0);
        let seen = wait_answering_sent(Duration::from_millis(50), LOOK_EVERY, || {
            looks.set(looks.get() + 1);
            true
        });

        assert_eq!(seen, (true, Duration::ZERO));
        assert_eq!(looks.get(), 1);
    }

    #[test]
    fn a_wait_ends_at_the_look_that_sees_the_press() {
        let looks = Cell::new(0);
        let (read, waited) = wait_answering_sent(Duration::from_secs(1), LOOK_EVERY, || {
            looks.set(looks.get() + 1);
            looks.get() == 4
        });

        assert!(read);
        assert_eq!(looks.get(), 4, "no look after the one that saw it");
        assert!(
            waited > Duration::ZERO && waited < Duration::from_millis(500),
            "{waited:?}"
        );
    }

    #[test]
    fn a_wait_that_never_sees_the_press_ends_at_its_limit() {
        let limit = Duration::from_millis(50);
        let started = Instant::now();
        let (read, waited) = wait_answering_sent(limit, LOOK_EVERY, || false);
        let took = started.elapsed();

        assert!(!read);
        assert!(waited >= limit, "{waited:?}");
        assert!(took < limit + Duration::from_millis(100), "bounded: {took:?}");
    }

    #[test]
    fn a_message_another_thread_sends_is_answered_during_the_wait() {
        let window = static_window(None);
        let handle = window.0 as isize;
        let answered = Arc::new(AtomicBool::new(false));
        let sender_answered = Arc::clone(&answered);
        let sender = thread::spawn(move || {
            let window = HWND(handle as *mut c_void);
            // SAFETY: plain handle and integers; WM_NULL does nothing, and the call returns 0 when the window's thread
            // did not answer within the 2 s.
            let result = unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_NORMAL, 2000, None) };
            sender_answered.store(result.0 != 0, Ordering::SeqCst);
        });

        let (read, waited) =
            wait_answering_sent(Duration::from_secs(1), LOOK_EVERY, || answered.load(Ordering::SeqCst));
        let joined = sender.join();
        // SAFETY: a window created above by this thread.
        let _ = unsafe { DestroyWindow(window) };

        assert!(joined.is_ok());
        assert!(
            read,
            "the sent message was answered while the press was held, after {waited:?}"
        );
        assert!(waited < Duration::from_millis(500), "{waited:?}");
    }

    #[test]
    fn a_press_over_a_window_of_another_thread_is_not_waited_for() {
        // Hidden windows are never under the cursor, so whatever WindowFromPoint finds is not on this thread, which owns
        // the surface's parent here.
        let parent = static_window(None);
        let surface = static_window(Some(parent));
        let started = Instant::now();
        let seen = wait_for_shell_press(surface, MouseButton::Left, (0, 0), Duration::from_millis(200));
        let took = started.elapsed();
        for window in [surface, parent] {
            // SAFETY: a window created above by this thread.
            let _ = unsafe { DestroyWindow(window) };
        }

        assert_eq!(seen, ShellPress::NotShared);
        assert!(took < Duration::from_millis(100), "{took:?}");
    }
}
