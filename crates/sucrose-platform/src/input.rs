//! Input forwarding to a web wallpaper, as pure values: the events a renderer receives from raw input, the legacy
//! Win32 messages they become and the filters that decide whether one is forwarded at all (WAPI-07, engines.md section 5).
//!
//! Nothing here touches the OS, so it is built and tested on every platform. The Windows side (RawInput registration and
//! decoding) lives in `os_windows/raw_input.rs`, that of macOS (the global monitors of NSEvent) in `os_macos/input.rs`
//! and `input_mac.rs`; both only produce [`InputEvent`]s.

use std::time::Duration;

use sucrose_core::settings::InputType;

/// `WM_MOUSEMOVE`.
pub const WM_MOUSEMOVE: u32 = 0x0200;
/// `WM_LBUTTONDOWN`.
pub const WM_LBUTTONDOWN: u32 = 0x0201;
/// `WM_LBUTTONUP`.
pub const WM_LBUTTONUP: u32 = 0x0202;
/// `WM_RBUTTONDOWN`.
pub const WM_RBUTTONDOWN: u32 = 0x0204;
/// `WM_RBUTTONUP`.
pub const WM_RBUTTONUP: u32 = 0x0205;
/// `WM_MBUTTONDOWN`.
pub const WM_MBUTTONDOWN: u32 = 0x0207;
/// `WM_MBUTTONUP`.
pub const WM_MBUTTONUP: u32 = 0x0208;

/// `WM_KEYDOWN`.
pub const WM_KEYDOWN: u32 = 0x0100;
/// `WM_KEYUP`.
pub const WM_KEYUP: u32 = 0x0101;

/// `RAWKEYBOARD.Flags`: the key was released.
const RI_KEY_BREAK: u16 = 0x1;
/// `RAWKEYBOARD.Flags`: the scan code has the `E0` prefix (an extended key).
const RI_KEY_E0: u16 = 0x2;

/// Both coordinates of the legacy focus click: far outside any page.
const FOCUS_CLICK_AT: i32 = 99999;

/// The wParam the legacy app sends with a mouse move.
pub const MOVE_WPARAM: usize = 0x20;
/// The wParam the legacy app sends with the left button messages.
pub const LEFT_WPARAM: usize = 0x1;
/// The wParam the legacy app sends with the right button messages.
pub const RIGHT_WPARAM: usize = 0x2;
/// The wParam the legacy app sends with the middle button messages.
pub const MIDDLE_WPARAM: usize = 0x10;

/// A mouse button the page can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    /// The left button.
    Left,
    /// The right button.
    Right,
    /// The middle button (the wheel's).
    Middle,
}

/// The modifier keys that are held at a key of macOS, as its event says.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyModifiers {
    /// A Shift key.
    pub shift: bool,
    /// A Control key.
    pub control: bool,
    /// An Option key.
    pub option: bool,
    /// A Command key.
    pub command: bool,
    /// Caps Lock is on.
    pub caps_lock: bool,
    /// The key lies on the number pad or among the arrows.
    pub numeric_pad: bool,
    /// The key is one of the function row or among those beside it.
    pub function: bool,
}

/// What a key of macOS did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeKind {
    /// A key went down; a key that repeats goes down again.
    Down,
    /// A key came up.
    Up,
    /// A modifier key (Shift, Control, Option, Command, Caps Lock) changed, which types nothing by itself.
    Modifier {
        /// `true` for a press (for Caps Lock: it is on now), `false` for a release.
        down: bool,
    },
}

/// One key of macOS with what it types (06-CONTEXT D-11).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct KeyStroke {
    /// The key code of macOS (`kVK_…`), which says where the key lies.
    pub code: u16,
    /// The Windows virtual-key code of that place, 0 where Windows has none.
    pub vk: u16,
    /// The one UTF-16 unit the key types with the held modifiers, 0 where it types none or more than one.
    pub character: u16,
    /// As `character`, without what Control, Option and Command change.
    pub unmodified: u16,
    /// The held modifiers.
    pub modifiers: KeyModifiers,
    /// What the key did.
    pub kind: StrokeKind,
}

impl KeyStroke {
    /// The UTF-16 unit a press of this key types into the page: none for a key without text (Escape, Tab, Delete, the
    /// arrows and function keys, whose code points are AppKit's own), and none while Command or Control is held, which
    /// makes it a shortcut. Return and the keypad's Enter type a carriage return.
    #[must_use]
    pub fn typed(&self) -> Option<u16> {
        if self.modifiers.command || self.modifiers.control {
            return None;
        }
        match self.character {
            // Return, and what AppKit calls the keypad's Enter.
            0x0D | 0x03 => Some(0x0D),
            0..0x20 | 0x7F => None,
            character if APPKIT_FUNCTION_KEYS.contains(&character) => None,
            character => Some(character),
        }
    }

    /// The two characters for an engine that takes a key with neither of them for a modifier (CEF). A key that went
    /// down or up and types more than one unit gets one of AppKit's function code points, which types nothing.
    #[must_use]
    pub fn engine_characters(&self) -> (u16, u16) {
        let modifier = matches!(self.kind, StrokeKind::Modifier { .. });
        match (self.character, self.unmodified) {
            // `NSModeSwitchFunctionKey`.
            (0, 0) if !modifier => (0, 0xF747),
            both => both,
        }
    }
}

/// The code points AppKit gives the keys that type nothing (arrows, function keys, Home and the like).
const APPKIT_FUNCTION_KEYS: std::ops::RangeInclusive<u16> = 0xF700..=0xF8FF;

/// A key stroke prints what the key did and nothing of the key: a log or a panic message must not carry what the user
/// types (T-06-143).
impl std::fmt::Debug for KeyStroke {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyStroke")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// One input event from the OS. Coordinates are physical pixels on the virtual screen (the cursor position when the
/// event arrived), not relative to any wallpaper.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    /// The cursor moved.
    MouseMove {
        /// Cursor x on the virtual screen.
        x: i32,
        /// Cursor y on the virtual screen.
        y: i32,
    },
    /// A button went down or up.
    Button {
        /// Which button.
        button: MouseButton,
        /// `true` for down, `false` for up.
        down: bool,
        /// Cursor x on the virtual screen.
        x: i32,
        /// Cursor y on the virtual screen.
        y: i32,
    },
    /// The wheel turned; `delta` is the amount in the unit of the OS, positive away from the user: 120 per notch on
    /// Windows, whole pixels on macOS, where a line of a wheel counts 40.
    Wheel {
        /// The wheel amount.
        delta: i32,
        /// Cursor x on the virtual screen.
        x: i32,
        /// Cursor y on the virtual screen.
        y: i32,
    },
    /// A key went down or up.
    Key {
        /// The Windows virtual-key code.
        vk: u16,
        /// The scan code.
        scan: u16,
        /// `true` for down, `false` for up.
        down: bool,
        /// Whether the key is an extended key (the `E0` prefix).
        extended: bool,
    },
    /// The one click a keyboard-only wallpaper needs before its first key, so the page has the keyboard focus. The
    /// renderer makes it itself; it never comes from the OS.
    FocusClick,
    /// A key of macOS, which has no Windows message.
    KeyStroke(KeyStroke),
}

/// A key event prints only whether it was a press or a release, never which key it was: a log or a panic message must not
/// carry what the user types (T-04-45).
impl std::fmt::Debug for InputEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::MouseMove { x, y } => f.debug_struct("MouseMove").field("x", &x).field("y", &y).finish(),
            Self::Button { button, down, x, y } => f
                .debug_struct("Button")
                .field("button", &button)
                .field("down", &down)
                .field("x", &x)
                .field("y", &y)
                .finish(),
            Self::Wheel { x, y, .. } => f
                .debug_struct("Wheel")
                .field("x", &x)
                .field("y", &y)
                .finish_non_exhaustive(),
            Self::Key { down, .. } => f.debug_struct("Key").field("down", &down).finish_non_exhaustive(),
            Self::FocusClick => f.write_str("FocusClick"),
            Self::KeyStroke(stroke) => std::fmt::Debug::fmt(&stroke, f),
        }
    }
}

impl InputEvent {
    /// The cursor position this event carries, if it carries one.
    #[must_use]
    pub fn position(&self) -> Option<(i32, i32)> {
        match *self {
            Self::MouseMove { x, y } | Self::Button { x, y, .. } | Self::Wheel { x, y, .. } => Some((x, y)),
            Self::Key { .. } | Self::FocusClick | Self::KeyStroke(_) => None,
        }
    }

    /// Whether this is a key, of whatever OS.
    #[must_use]
    pub fn is_key(&self) -> bool {
        matches!(self, Self::Key { .. } | Self::KeyStroke(_))
    }
}

/// What the user configured about input forwarding (`InputType`, `InputDesktop`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputFilter {
    /// Which devices are forwarded.
    pub input_type: InputType,
    /// Forward only while the desktop is the foreground window (`InputDesktop`).
    pub desktop_only: bool,
}

/// The legacy mouse lParam: the y coordinate in the high word, the x coordinate in the low word (`(Y << 16) | X`).
/// Each coordinate is cut to 16 bits, as the message format has no room for more.
#[must_use]
pub fn mouse_lparam(x: i32, y: i32) -> isize {
    let packed = ((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF);
    packed as usize as isize
}

/// The legacy message for a mouse event, as `(message, wParam, lParam)`, with the position made relative to
/// `origin` (the left and top of the wallpaper's rectangle on the virtual screen). `None` for an event that is not a
/// plain mouse message.
#[must_use]
pub fn mouse_message(event: &InputEvent, origin: (i32, i32)) -> Option<(u32, usize, isize)> {
    match *event {
        InputEvent::MouseMove { x, y } => Some((
            WM_MOUSEMOVE,
            MOVE_WPARAM,
            mouse_lparam(x.saturating_sub(origin.0), y.saturating_sub(origin.1)),
        )),
        InputEvent::Button { button, down, x, y } => {
            let (message, wparam) = match (button, down) {
                (MouseButton::Left, true) => (WM_LBUTTONDOWN, LEFT_WPARAM),
                (MouseButton::Left, false) => (WM_LBUTTONUP, LEFT_WPARAM),
                (MouseButton::Right, true) => (WM_RBUTTONDOWN, RIGHT_WPARAM),
                (MouseButton::Right, false) => (WM_RBUTTONUP, RIGHT_WPARAM),
                (MouseButton::Middle, true) => (WM_MBUTTONDOWN, MIDDLE_WPARAM),
                (MouseButton::Middle, false) => (WM_MBUTTONUP, MIDDLE_WPARAM),
            };
            Some((
                message,
                wparam,
                mouse_lparam(x.saturating_sub(origin.0), y.saturating_sub(origin.1)),
            ))
        }
        InputEvent::Wheel { .. } | InputEvent::Key { .. } | InputEvent::FocusClick | InputEvent::KeyStroke(_) => None,
    }
}

/// The legacy lParam of a key message: repeat count 1, the scan code in bits 16 to 23, the extended-key bit always set
/// (as the legacy app does) and, for a key up, the previous-state and transition bits (`3 << 30`). The context
/// (Alt) bit is never set: Alt combinations are not promised, as in the legacy app.
#[must_use]
pub fn key_lparam(scan: u16, down: bool) -> isize {
    let mut lparam = 1_u32 | (u32::from(scan & 0xFF) << 16) | (1 << 24);
    if !down {
        lparam |= 3 << 30;
    }
    lparam as usize as isize
}

/// The legacy message of a key event, as `(message, wParam, lParam)`: `WM_KEYDOWN` or `WM_KEYUP` with the virtual-key
/// code as wParam. `None` for any other event.
#[must_use]
pub fn key_message(event: &InputEvent) -> Option<(u32, usize, isize)> {
    match *event {
        InputEvent::Key { vk, scan, down, .. } => Some((
            if down { WM_KEYDOWN } else { WM_KEYUP },
            usize::from(vk),
            key_lparam(scan, down),
        )),
        _ => None,
    }
}

/// Whether the result of `MapVirtualKey(vk, MAPVK_VK_TO_CHAR)` marks a dead key (its high bit).
#[must_use]
pub fn is_dead_key(mapped: u32) -> bool {
    mapped & 0x8000_0000 != 0
}

/// The key event of one raw keyboard record, or `None` for a dead key, which the legacy app skips. `flags` is
/// `RAWKEYBOARD.Flags` (bit 0 break, bit 1 `E0`) and `mapped_char` the `MapVirtualKey` result for `vk`.
#[must_use]
pub fn key_event(vk: u16, scan: u16, flags: u16, mapped_char: u32) -> Option<InputEvent> {
    if is_dead_key(mapped_char) {
        return None;
    }
    Some(InputEvent::Key {
        vk,
        scan,
        down: flags & RI_KEY_BREAK == 0,
        extended: flags & RI_KEY_E0 != 0,
    })
}

/// The two messages of the legacy one-time click at (99999, 99999), far outside the page, that gives it the keyboard
/// focus: left button down, then up.
#[must_use]
pub fn focus_click_messages() -> [(u32, usize, isize); 2] {
    let lparam = mouse_lparam(FOCUS_CLICK_AT, FOCUS_CLICK_AT);
    [
        (WM_LBUTTONDOWN, LEFT_WPARAM, lparam),
        (WM_LBUTTONUP, LEFT_WPARAM, lparam),
    ]
}

/// Whether the foreground window class is the desktop: `WorkerW`, `SHELLDLL_DefView` or `Progman` (`InputDesktop`).
#[must_use]
pub fn is_desktop_class(class_name: &str) -> bool {
    matches!(class_name, "Progman" | "WorkerW" | "SHELLDLL_DefView")
}

/// Whether a window whose root window (its top-level ancestor through the parents, `GetAncestor` with `GA_ROOT`) has the
/// class `root_class` belongs to the desktop: `Progman` or `WorkerW`, the shell windows that hold the desktop icons and
/// the wallpaper in every desktop layout. The taskbars (`Shell_TrayWnd`, `Shell_SecondaryTrayWnd`), Start, the flyouts,
/// menus and every program have a root of their own, also where a window inside them has a `WorkerW` parent (the button
/// list of a secondary taskbar), so only the root's class is asked.
#[must_use]
pub fn is_desktop_root(root_class: &str) -> bool {
    matches!(root_class, "Progman" | "WorkerW")
}

/// The devices raw input has to be registered for under `input_type`: `(mouse, keyboard)`. `Close` registers nothing.
#[must_use]
pub fn devices(input_type: InputType) -> (bool, bool) {
    match input_type {
        InputType::Close => (false, false),
        InputType::OnlyMouse => (true, false),
        InputType::OnlyKeyboard => (false, true),
        InputType::MouseKeyboard => (true, true),
    }
}

/// Whether the cursor at `(x, y)` is inside `rect` (left, top, right, bottom; the right and bottom edges are outside).
#[must_use]
pub fn cursor_inside(rect: [i32; 4], (x, y): (i32, i32)) -> bool {
    let [left, top, right, bottom] = rect;
    x >= left && x < right && y >= top && y < bottom
}

/// The raw mouse button flags (`RAWMOUSE.usButtonFlags`) the legacy app reacts to.
mod ri {
    pub const LEFT_DOWN: u16 = 0x0001;
    pub const LEFT_UP: u16 = 0x0002;
    pub const RIGHT_DOWN: u16 = 0x0004;
    pub const RIGHT_UP: u16 = 0x0008;
    pub const MIDDLE_DOWN: u16 = 0x0010;
    pub const MIDDLE_UP: u16 = 0x0020;
    pub const WHEEL: u16 = 0x0400;
}

/// Turns the button flags of one raw mouse record into events at the cursor position `(x, y)`: a record without any
/// button flag is a movement (the legacy app sends a move only for those), each button flag is one press or release.
pub fn mouse_events(button_flags: u16, button_data: u16, (x, y): (i32, i32), mut emit: impl FnMut(InputEvent)) {
    let buttons = [
        (ri::LEFT_DOWN, MouseButton::Left, true),
        (ri::LEFT_UP, MouseButton::Left, false),
        (ri::RIGHT_DOWN, MouseButton::Right, true),
        (ri::RIGHT_UP, MouseButton::Right, false),
        (ri::MIDDLE_DOWN, MouseButton::Middle, true),
        (ri::MIDDLE_UP, MouseButton::Middle, false),
    ];
    if button_flags == 0 {
        emit(InputEvent::MouseMove { x, y });
        return;
    }
    for (flag, button, down) in buttons {
        if button_flags & flag != 0 {
            emit(InputEvent::Button { button, down, x, y });
        }
    }
    if button_flags & ri::WHEEL != 0 {
        // The wheel amount is a signed 16-bit value stored in an unsigned field.
        emit(InputEvent::Wheel {
            delta: i32::from(button_data as i16),
            x,
            y,
        });
    }
}

/// Whether a renderer forwards `event`: `cursor_inside` is whether the cursor is inside this renderer's rectangle,
/// `desktop_foreground` whether the desktop is the foreground window.
#[must_use]
pub fn should_forward(filter: &InputFilter, event: &InputEvent, cursor_inside: bool, desktop_foreground: bool) -> bool {
    if filter.desktop_only && !desktop_foreground {
        return false;
    }
    let (mouse, keyboard) = devices(filter.input_type);
    let device_on = match event {
        InputEvent::MouseMove { .. } | InputEvent::Button { .. } | InputEvent::Wheel { .. } => mouse,
        InputEvent::Key { .. } | InputEvent::KeyStroke(_) | InputEvent::FocusClick => keyboard,
    };
    device_on && cursor_inside
}

/// Whether a renderer posts `event`, once [`should_forward`] let it through. A key is not posted while the page's own
/// window has the keyboard focus of the window the user works in (`page_has_keyboard_focus`, only asked for a key):
/// the desktop surface shares the input state of the shell's desktop thread, so Windows then delivers the real key to
/// the page itself, and posting it as well would make the page see every key twice. Mouse events are always posted:
/// a real click on the desktop goes to the shell's icons window; a press is only posted once the shell has read the
/// real one (see [`ShellPress`]).
#[must_use]
pub fn should_post(event: &InputEvent, page_has_keyboard_focus: impl FnOnce() -> bool) -> bool {
    match event {
        InputEvent::Key { .. } | InputEvent::KeyStroke(_) => !page_has_keyboard_focus(),
        _ => true,
    }
}

/// Keeps a button press that another window receives, and its release, from the page while `InputDesktop` is on (debug
/// session taskbar-click-reaches-page, D14; the maintainer's choice of 2026-12-02). The foreground check of
/// [`should_forward`] only says that the desktop is in front: a click on the taskbar, Start, a menu or another window over
/// the monitor is still that window's click, and a posted copy made the page react to it as well. So with
/// `InputDesktop` on a press is forwarded only when the window under the cursor belongs to the desktop (its root window,
/// see [`is_desktop_root`]), and a release only when its press was: the release of a press kept back here, or of one
/// that [`should_forward`] dropped, is kept back too. The foreground answer of [`should_forward`] is kept for up to a
/// second, so it can turn to the desktop between a press and its release (a click that brings the desktop to the front),
/// and the page then got a release without its press. The release of a forwarded press is never kept back here; it is
/// left to [`should_forward`], wherever it ends. With `InputDesktop` off every click is forwarded, as in the legacy app,
/// the release of a press that was dropped included. Moves, the wheel, keys and the focus click are never kept back here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PressGate {
    /// `InputDesktop`: the window under the cursor decides whether a press is forwarded.
    desktop_only: bool,
    /// The buttons (left, right, middle) whose press was not forwarded and whose release has not come yet.
    kept_back: [bool; 3],
}

impl PressGate {
    /// A gate for a renderer whose `InputDesktop` setting is `desktop_only`.
    #[must_use]
    pub fn new(desktop_only: bool) -> Self {
        Self {
            desktop_only,
            kept_back: [false; 3],
        }
    }

    /// Whether `event`, which [`should_forward`] answered `forwarded` for, is still forwarded. `on_desktop` tells whether
    /// the window under the cursor at a position belongs to the desktop; it is asked only for a forwarded press while
    /// `InputDesktop` is on.
    #[must_use]
    pub fn forwards(
        &mut self,
        event: &InputEvent,
        forwarded: bool,
        on_desktop: impl FnOnce((i32, i32)) -> bool,
    ) -> bool {
        match *event {
            InputEvent::Button {
                button,
                down: true,
                x,
                y,
            } => {
                // With InputDesktop on, a release goes to the page only when its press did.
                let kept_back = self.desktop_only && !(forwarded && on_desktop((x, y)));
                self.kept_back[button_slot(button)] = kept_back;
                forwarded && !kept_back
            }
            InputEvent::Button {
                button, down: false, ..
            } => {
                let kept_back = std::mem::take(&mut self.kept_back[button_slot(button)]);
                forwarded && !kept_back
            }
            InputEvent::MouseMove { .. }
            | InputEvent::Wheel { .. }
            | InputEvent::Key { .. }
            | InputEvent::FocusClick
            | InputEvent::KeyStroke(_) => forwarded,
        }
    }
}

/// The index of `button` in [`PressGate`]'s list.
fn button_slot(button: MouseButton) -> usize {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
    }
}

/// The longest a renderer holds a button press until the shell has read the real one (see [`ShellPress`]). After it
/// the press is posted anyway, as it was before the wait existed.
pub const SHELL_PRESS_LIMIT: Duration = Duration::from_millis(50);

/// What came of waiting for the shell to read the real press of a mouse button before a renderer posts its own copy
/// to the page (debug session web-duplicate-mousedown, D13). The desktop surface is a child window of the shell, so
/// the shell's desktop thread, the renderer and a browser embedded in the surface share one input queue and one mouse
/// capture. A copy posted while the real press was still unread made the browser take the capture, and Windows then
/// handed the real press to the browser as well: the page saw one click as two presses (the second with `detail` 2)
/// and a `dblclick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellPress {
    /// The real press goes to a window that does not share the surface's input queue (another program, the taskbar)
    /// or to the window that holds the mouse capture: there is no race, the copy is posted at once.
    NotShared,
    /// The shell had read the real press after `waited` (zero when it had read it before the first look).
    Read {
        /// How long the press was held.
        waited: Duration,
    },
    /// The shell had not read the real press within the limit; the copy is posted anyway.
    TimedOut {
        /// How long the press was held.
        waited: Duration,
    },
}

/// The button and the cursor position of `event` when it is a press that a renderer holds until the shell has read
/// the real one (see [`ShellPress`]): every button press from the OS. Releases, moves, the wheel, keys and the
/// renderer's own focus click are posted at once.
#[must_use]
pub fn held_press(event: &InputEvent) -> Option<(MouseButton, (i32, i32))> {
    match *event {
        InputEvent::Button {
            button,
            down: true,
            x,
            y,
        } => Some((button, (x, y))),
        _ => None,
    }
}

/// Whether a renderer gives its page the keyboard focus back once a click is over (debug session
/// click-focus-goes-to-desktop, D15). The shell handles a press it has read ([`ShellPress::Read`], or
/// [`ShellPress::TimedOut`]: it reads it later) like a click on a desktop without a wallpaper: its icons window takes
/// the keyboard focus of the input state the desktop surface shares, so real keys would go to the desktop icons and not
/// to the page. When the primary button of such a press (the one whose messages are the left-button ones) is released
/// and that release was posted to the page, the page gets the keyboard back; the shell still handles the press itself
/// (icons, the selection box). The secondary button is left alone: its release opens the desktop's context menu, which
/// needs the keyboard. A press the shell never saw ([`ShellPress::NotShared`]: the taskbar, another program) gave it
/// nothing to take.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardBack {
    /// The primary button while a press of it that the shell took is held.
    shell_click: Option<MouseButton>,
}

impl KeyboardBack {
    /// Notes one input event the renderer received and answers whether the page gets the keyboard focus now (after the
    /// event was handed to the engine). `posted` is whether the renderer posted `event` to the page, `shell` what
    /// came of waiting for the shell before a posted press (`None` for anything else), and `primary` names the button
    /// whose messages are the left-button ones (the swapped-buttons setting followed); it is only asked for a press.
    #[must_use]
    pub fn after(
        &mut self,
        event: &InputEvent,
        posted: bool,
        shell: Option<ShellPress>,
        primary: impl FnOnce() -> MouseButton,
    ) -> bool {
        match *event {
            InputEvent::Button { button, down: true, .. } => {
                self.pressed(button, primary(), shell);
                false
            }
            InputEvent::Button {
                button, down: false, ..
            } => self.released(button, posted),
            _ => false,
        }
    }

    /// Notes a press of `button`. Only a press of the primary button changes anything: it is noted when the shell
    /// took it, and it replaces an earlier one either way.
    fn pressed(&mut self, button: MouseButton, primary: MouseButton, shell: Option<ShellPress>) {
        if button == primary {
            let taken = matches!(shell, Some(ShellPress::Read { .. } | ShellPress::TimedOut { .. }));
            self.shell_click = taken.then_some(button);
        }
    }

    /// Whether the page gets the keyboard focus at the release of `button`. The release of the noted press ends the
    /// click either way.
    fn released(&mut self, button: MouseButton, posted: bool) -> bool {
        if self.shell_click != Some(button) {
            return false;
        }
        self.shell_click = None;
        posted
    }
}

/// Which mouse buttons are down, as far as the presses and releases seen so far say. Nothing asks the OS for the buttons
/// of the moment, which can be past the event in hand (06-CONTEXT D-65 (9)).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HeldButtons([bool; 3]);

impl HeldButtons {
    /// Notes a press of `button`.
    pub fn press(&mut self, button: MouseButton) {
        self.0[button_slot(button)] = true;
    }

    /// Notes the release of `button`; `false` when it was not held.
    pub fn release(&mut self, button: MouseButton) -> bool {
        std::mem::take(&mut self.0[button_slot(button)])
    }

    /// Whether the left, the right and the middle button are held.
    #[must_use]
    pub fn held(&self) -> [bool; 3] {
        self.0
    }
}

/// How far apart, in each direction, the presses of a double click may be, in the unit of their places (points of the
/// page on macOS).
const CLICK_DISTANCE: u32 = 4;

/// Counts the presses of a double or triple click, for an engine that has to tell its page the count itself (macOS).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ClickCounter {
    last: Option<Click>,
}

/// The latest press [`ClickCounter`] counted.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Click {
    button: MouseButton,
    at: (i32, i32),
    seconds: f64,
    count: u8,
}

impl ClickCounter {
    /// The click count of a press of `button` at `at`, at `seconds` of a clock that never goes back: one more than the
    /// count of the press before it when that one was of the same button, at most 4 units away and at most `interval`
    /// seconds earlier, else 1.
    pub fn press(&mut self, button: MouseButton, at: (i32, i32), seconds: f64, interval: f64) -> u8 {
        let near = |a: i32, b: i32| a.abs_diff(b) <= CLICK_DISTANCE;
        let count = match self.last {
            Some(last)
                if last.button == button
                    && near(last.at.0, at.0)
                    && near(last.at.1, at.1)
                    && seconds - last.seconds <= interval =>
            {
                last.count.saturating_add(1)
            }
            _ => 1,
        };
        self.last = Some(Click {
            button,
            at,
            seconds,
            count,
        });
        count
    }
}

/// The releases a page was not told (06-CONTEXT D-65 (9)). A button pressed over the display and released elsewhere
/// would stay pressed in the page for ever: macOS owes the page that release, and gives it with the next event that is
/// posted. Windows and Linux drop it, as the legacy app does.
#[derive(Debug, Default, Clone, Copy)]
pub struct LateReleases {
    on: bool,
    /// The buttons whose press was posted and whose release has not come.
    posted: HeldButtons,
    /// The buttons whose release came and was not posted.
    owed: HeldButtons,
}

impl LateReleases {
    /// Gives the late releases when `on`, else never one.
    #[must_use]
    pub fn new(on: bool) -> Self {
        Self { on, ..Self::default() }
    }

    /// The releases as this OS owes them: on for macOS only.
    #[must_use]
    pub fn for_this_os() -> Self {
        Self::new(cfg!(target_os = "macos"))
    }

    /// Notes `event`, which the renderer posts or does not (`posted`), and gives the releases that go to the page before
    /// it: those owed, at the place of a posted move, wheel or press. Every event is to be told here.
    pub fn due(&mut self, event: &InputEvent, posted: bool) -> Vec<InputEvent> {
        if !self.on {
            return Vec::new();
        }
        if let InputEvent::Button {
            button, down: false, ..
        } = *event
        {
            let held = self.posted.release(button);
            if posted {
                self.owed.release(button);
            } else if held {
                self.owed.press(button);
            }
            return Vec::new();
        }
        let Some((x, y)) = event.position().filter(|_| posted) else {
            return Vec::new();
        };
        let releases = [MouseButton::Left, MouseButton::Right, MouseButton::Middle]
            .into_iter()
            .filter(|&button| self.owed.release(button))
            .map(|button| InputEvent::Button {
                button,
                down: false,
                x,
                y,
            })
            .collect();
        if let InputEvent::Button { button, down: true, .. } = *event {
            self.posted.press(button);
        }
        releases
    }
}

/// Whether the desktop is in front, for `InputDesktop`: `foreground` is the class of the foreground window, `None` where
/// there is none, which is the desktop where `none_is_desktop` (macOS).
#[must_use]
pub fn desktop_in_front(foreground: Option<&str>, none_is_desktop: bool) -> bool {
    foreground.map_or(none_is_desktop, is_desktop_class)
}

/// The Windows messages of one input event, in their order, with a mouse position relative to `origin`: a mouse or key
/// message, or the two of the focus click. None for the wheel, which goes to the browser itself.
pub fn legacy_messages(event: &InputEvent, origin: (i32, i32)) -> impl Iterator<Item = (u32, usize, isize)> {
    let messages = match event {
        InputEvent::FocusClick => focus_click_messages().map(Some),
        _ => [mouse_message(event, origin).or_else(|| key_message(event)), None],
    };
    messages.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUSE_KEYBOARD: InputFilter = InputFilter {
        input_type: InputType::MouseKeyboard,
        desktop_only: false,
    };

    #[test]
    fn a_mouse_move_is_made_relative_to_the_monitor_and_carries_the_move_flag() {
        let message = mouse_message(&InputEvent::MouseMove { x: 2100, y: 300 }, (1920, 0));

        assert_eq!(message, Some((WM_MOUSEMOVE, 0x20, (300 << 16) | 180)));
    }

    #[test]
    fn the_buttons_map_to_the_legacy_messages_and_wparams() {
        let button = |button, down| {
            mouse_message(
                &InputEvent::Button {
                    button,
                    down,
                    x: 10,
                    y: 20,
                },
                (0, 0),
            )
        };
        let lparam = (20 << 16) | 10;

        assert_eq!(button(MouseButton::Left, true), Some((WM_LBUTTONDOWN, 0x1, lparam)));
        assert_eq!(button(MouseButton::Left, false), Some((WM_LBUTTONUP, 0x1, lparam)));
        assert_eq!(button(MouseButton::Right, true), Some((WM_RBUTTONDOWN, 0x2, lparam)));
        assert_eq!(button(MouseButton::Right, false), Some((WM_RBUTTONUP, 0x2, lparam)));
        assert_eq!(button(MouseButton::Middle, true), Some((WM_MBUTTONDOWN, 0x10, lparam)));
        assert_eq!(button(MouseButton::Middle, false), Some((WM_MBUTTONUP, 0x10, lparam)));
    }

    #[test]
    fn the_cursor_rule_takes_the_left_and_top_edges_in_and_the_right_and_bottom_edges_out() {
        let rect = [1920, 0, 3840, 1080];

        assert!(cursor_inside(rect, (1920, 0)));
        assert!(cursor_inside(rect, (3839, 1079)));
        assert!(!cursor_inside(rect, (1919, 500)));
        assert!(!cursor_inside(rect, (3840, 500)));
        assert!(!cursor_inside(rect, (2000, 1080)));
    }

    #[test]
    fn a_raw_record_without_button_flags_is_a_move_and_each_button_flag_is_one_event() {
        let collect = |flags| {
            let mut events = Vec::new();
            mouse_events(flags, 0, (7, 8), |event| events.push(event));
            events
        };

        assert_eq!(collect(0), [InputEvent::MouseMove { x: 7, y: 8 }]);
        assert_eq!(
            collect(0x0001),
            [InputEvent::Button {
                button: MouseButton::Left,
                down: true,
                x: 7,
                y: 8
            }]
        );
        assert_eq!(
            collect(0x0020),
            [InputEvent::Button {
                button: MouseButton::Middle,
                down: false,
                x: 7,
                y: 8
            }]
        );
        assert_eq!(collect(0x0004 | 0x0002).len(), 2);
    }

    const ALL_OFF: InputFilter = InputFilter {
        input_type: InputType::Close,
        desktop_only: false,
    };
    const MOUSE_EVENT: InputEvent = InputEvent::MouseMove { x: 1, y: 1 };
    const WHEEL_EVENT: InputEvent = InputEvent::Wheel { delta: 120, x: 1, y: 1 };
    const KEY_EVENT: InputEvent = InputEvent::Key {
        vk: 0x41,
        scan: 0x1E,
        down: true,
        extended: false,
    };

    const STROKE_OF_A: KeyStroke = KeyStroke {
        code: 12,
        vk: 0x41,
        character: b'a' as u16,
        unmodified: b'a' as u16,
        modifiers: KeyModifiers {
            shift: false,
            control: false,
            option: false,
            command: false,
            caps_lock: false,
            numeric_pad: false,
            function: false,
        },
        kind: StrokeKind::Down,
    };

    /// The log must not carry what the person types (T-06-143): a stroke says what it did and nothing of the key.
    #[test]
    fn a_key_stroke_prints_whether_it_went_down_and_nothing_else() {
        for (kind, printed) in [
            (StrokeKind::Down, "KeyStroke { kind: Down, .. }"),
            (StrokeKind::Up, "KeyStroke { kind: Up, .. }"),
            (
                StrokeKind::Modifier { down: true },
                "KeyStroke { kind: Modifier { down: true }, .. }",
            ),
        ] {
            let stroke = KeyStroke { kind, ..STROKE_OF_A };

            assert_eq!(format!("{stroke:?}"), printed);
            assert_eq!(format!("{:?}", InputEvent::KeyStroke(stroke)), printed);
        }
    }

    #[test]
    fn a_key_stroke_follows_the_rules_of_a_key() {
        for kind in [StrokeKind::Down, StrokeKind::Up, StrokeKind::Modifier { down: false }] {
            let event = InputEvent::KeyStroke(KeyStroke { kind, ..STROKE_OF_A });

            assert!(event.is_key(), "{event:?}");
            assert_eq!(event.position(), None);
            for input_type in [
                InputType::Close,
                InputType::OnlyMouse,
                InputType::OnlyKeyboard,
                InputType::MouseKeyboard,
            ] {
                for (desktop_only, inside, desktop) in [
                    (false, true, false),
                    (false, false, true),
                    (true, true, false),
                    (true, true, true),
                ] {
                    let filter = filter(input_type, desktop_only);

                    assert_eq!(
                        should_forward(&filter, &event, inside, desktop),
                        should_forward(&filter, &KEY_EVENT, inside, desktop),
                        "{input_type:?} desktop_only={desktop_only} inside={inside} desktop={desktop}"
                    );
                }
            }
            assert!(!should_post(&event, || true), "the page has the real key already");
            assert!(should_post(&event, || false));
            let mut gate = PressGate::new(true);
            assert!(gate.forwards(&event, true, never_asked));
            assert!(!gate.forwards(&event, false, never_asked));
            let mut back = KeyboardBack::default();
            assert!(!back.after(&event, true, None, || panic!("no press to name a button for")));
            assert_eq!(mouse_message(&event, (0, 0)), None);
            assert_eq!(key_message(&event), None);
            assert_eq!(legacy_messages(&event, (0, 0)).count(), 0);
            assert!(LateReleases::new(true).due(&event, true).is_empty());
            assert_eq!(held_press(&event), None);
        }
        assert!(KEY_EVENT.is_key());
        assert!(!MOUSE_EVENT.is_key() && !WHEEL_EVENT.is_key() && !InputEvent::FocusClick.is_key());
    }

    fn filter(input_type: InputType, desktop_only: bool) -> InputFilter {
        InputFilter {
            input_type,
            desktop_only,
        }
    }

    #[test]
    fn closed_forwards_nothing_and_the_two_single_device_types_drop_the_other_device() {
        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT, InputEvent::FocusClick] {
            assert!(!should_forward(&ALL_OFF, &event, true, true), "{event:?}");
        }
        let only_mouse = filter(InputType::OnlyMouse, false);
        assert!(should_forward(&only_mouse, &MOUSE_EVENT, true, true));
        assert!(should_forward(&only_mouse, &WHEEL_EVENT, true, true));
        assert!(!should_forward(&only_mouse, &KEY_EVENT, true, true));
        let only_keyboard = filter(InputType::OnlyKeyboard, false);
        assert!(should_forward(&only_keyboard, &KEY_EVENT, true, true));
        assert!(!should_forward(&only_keyboard, &MOUSE_EVENT, true, true));
        assert!(!should_forward(&only_keyboard, &WHEEL_EVENT, true, true));
        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT] {
            assert!(should_forward(&MOUSE_KEYBOARD, &event, true, true), "{event:?}");
        }
    }

    #[test]
    fn keys_follow_the_cursor_rule_like_the_mouse() {
        assert!(!should_forward(&MOUSE_KEYBOARD, &KEY_EVENT, false, true));
        assert!(!should_forward(&MOUSE_KEYBOARD, &WHEEL_EVENT, false, true));
    }

    #[test]
    fn with_input_desktop_on_nothing_is_forwarded_unless_the_desktop_is_in_front() {
        let desktop_only = filter(InputType::MouseKeyboard, true);

        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT] {
            assert!(!should_forward(&desktop_only, &event, true, false), "{event:?}");
            assert!(should_forward(&desktop_only, &event, true, true), "{event:?}");
        }
    }

    #[test]
    fn close_and_only_mouse_never_forward_a_key_or_the_focus_click() {
        for input_type in [InputType::Close, InputType::OnlyMouse] {
            for desktop_only in [false, true] {
                for desktop_foreground in [false, true] {
                    for event in [KEY_EVENT, InputEvent::FocusClick] {
                        assert!(
                            !should_forward(&filter(input_type, desktop_only), &event, true, desktop_foreground),
                            "{input_type:?} desktop_only={desktop_only} desktop_foreground={desktop_foreground} {event:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn input_desktop_keeps_keys_from_the_page_while_another_window_is_in_front() {
        for input_type in [InputType::MouseKeyboard, InputType::OnlyKeyboard] {
            let desktop_only = filter(input_type, true);

            for event in [KEY_EVENT, InputEvent::FocusClick] {
                assert!(
                    !should_forward(&desktop_only, &event, true, false),
                    "{input_type:?} {event:?}"
                );
                assert!(
                    should_forward(&desktop_only, &event, true, true),
                    "{input_type:?} {event:?}"
                );
            }
        }
    }

    /// CR-02, kept for legacy parity (the maintainer's decision of 2026-12-01, 04-CONTEXT D-31): with the legacy
    /// defaults ("Interaction Method" Mouse & Keyboard, "Process interaction only when desktop is focused" off,
    /// docs/legacy/formats.md) a key typed in another window reaches the page while the cursor is over it, as in the
    /// C# app. Closed, Mouse Only or the desktop-focus setting keep keys from pages (the two tests above).
    #[test]
    fn the_legacy_defaults_forward_a_key_typed_in_another_window_over_the_page() {
        let legacy = filter(InputType::default(), false);

        assert_eq!(legacy.input_type, InputType::MouseKeyboard);
        assert!(should_forward(&legacy, &KEY_EVENT, true, false));
        assert!(!should_forward(&legacy, &KEY_EVENT, false, false));
    }

    #[test]
    fn the_key_lparam_is_the_legacy_value() {
        assert_eq!(key_lparam(0x1E, true), 0x011E_0001);
        assert_eq!(
            key_lparam(0x1E, false),
            (0x011E_0001_u32 | 0xC000_0000) as usize as isize
        );
        assert_eq!(
            key_lparam(0xFF, true) >> 16 & 0xFF,
            0xFF,
            "the scan code is bits 16 to 23"
        );
    }

    #[test]
    fn a_dead_key_is_not_forwarded_and_a_live_key_keeps_its_flags() {
        assert!(is_dead_key(0x8000_005E));
        assert!(!is_dead_key(0x41));
        assert_eq!(key_event(0xDE, 0x28, 0, 0x8000_0027), None);
        assert_eq!(
            key_event(0x41, 0x1E, 0, 0x41),
            Some(InputEvent::Key {
                vk: 0x41,
                scan: 0x1E,
                down: true,
                extended: false
            })
        );
        assert_eq!(
            key_event(0x25, 0x4B, 0x1 | 0x2, 0),
            Some(InputEvent::Key {
                vk: 0x25,
                scan: 0x4B,
                down: false,
                extended: true
            })
        );
    }

    #[test]
    fn a_key_event_becomes_wm_keydown_or_wm_keyup_with_the_virtual_key_as_wparam() {
        let down = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: true,
            extended: false,
        };
        let up = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: false,
            extended: false,
        };

        assert_eq!(key_message(&down), Some((WM_KEYDOWN, 0x41, 0x011E_0001)));
        assert_eq!(
            key_message(&up).map(|(message, wparam, _)| (message, wparam)),
            Some((WM_KEYUP, 0x41))
        );
        assert_eq!(key_message(&InputEvent::MouseMove { x: 0, y: 0 }), None);
    }

    #[test]
    fn one_key_press_posts_exactly_one_keydown_and_one_keyup() {
        // One raw make record and one raw break record of the A key, as the raw input decoder reads them.
        let messages: Vec<_> = [0x0, RI_KEY_BREAK]
            .into_iter()
            .filter_map(|flags| key_event(0x41, 0x1E, flags, 0x41))
            .filter_map(|event| key_message(&event))
            .collect();

        assert_eq!(
            messages,
            [
                (WM_KEYDOWN, 0x41, 0x011E_0001),
                (WM_KEYUP, 0x41, 0xC11E_0001_u32 as usize as isize)
            ],
            "the legacy pair and nothing else: no WM_CHAR, no second keydown"
        );
    }

    #[test]
    fn a_key_is_left_to_windows_while_the_page_has_the_keyboard_focus_itself() {
        let up = InputEvent::Key {
            vk: 0x41,
            scan: 0x1E,
            down: false,
            extended: false,
        };

        for key in [KEY_EVENT, up] {
            assert!(!should_post(&key, || true), "{key:?} reaches the focused page already");
            assert!(
                should_post(&key, || false),
                "{key:?} is posted to a page without the focus"
            );
        }
    }

    #[test]
    fn mouse_events_are_always_posted_and_never_look_up_the_keyboard_focus() {
        let button = InputEvent::Button {
            button: MouseButton::Left,
            down: true,
            x: 1,
            y: 1,
        };

        for event in [MOUSE_EVENT, WHEEL_EVENT, button] {
            assert!(
                should_post(&event, || panic!("the focus is only looked up for a key")),
                "{event:?}"
            );
        }
    }

    #[test]
    fn the_focus_click_is_a_left_click_far_outside_the_page() {
        let [down, up] = focus_click_messages();

        assert_eq!(down, (WM_LBUTTONDOWN, 0x1, 0x869F_869F_u32 as usize as isize));
        assert_eq!(up, (WM_LBUTTONUP, 0x1, 0x869F_869F_u32 as usize as isize));
    }

    #[test]
    fn the_wheel_flag_gives_a_signed_delta_at_the_cursor() {
        let collect = |data| {
            let mut events = Vec::new();
            mouse_events(0x0400, data, (7, 8), |event| events.push(event));
            events
        };

        assert_eq!(collect(120), [InputEvent::Wheel { delta: 120, x: 7, y: 8 }]);
        assert_eq!(
            collect(0xFF88),
            [InputEvent::Wheel {
                delta: -120,
                x: 7,
                y: 8
            }]
        );
    }

    #[test]
    fn the_desktop_is_progman_workerw_or_the_icons_window() {
        assert!(is_desktop_class("Progman"));
        assert!(is_desktop_class("WorkerW"));
        assert!(is_desktop_class("SHELLDLL_DefView"));
        assert!(!is_desktop_class("Chrome_WidgetWin_1"));
        assert!(!is_desktop_class(""));
    }

    #[test]
    fn only_a_window_whose_root_is_progman_or_workerw_belongs_to_the_desktop() {
        // The roots the read-only hit test found on the maintainer's desktop (24H2 layout): the icons view and the
        // wallpaper under Progman; the classic layout's top-level WorkerW.
        assert!(is_desktop_root("Progman"));
        assert!(is_desktop_root("WorkerW"));
        // The primary and the secondary taskbar (the secondary taskbar's button list has a WorkerW parent, but its root
        // is Shell_SecondaryTrayWnd), a menu, Start and the flyouts, a browser, no window at all.
        for root in [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "#32768",
            "Windows.UI.Core.CoreWindow",
            "Chrome_WidgetWin_1",
            "SHELLDLL_DefView",
            "",
        ] {
            assert!(!is_desktop_root(root), "{root}");
        }
    }

    const LEFT_DOWN: InputEvent = InputEvent::Button {
        button: MouseButton::Left,
        down: true,
        x: 1144,
        y: 1048,
    };
    const LEFT_UP: InputEvent = InputEvent::Button {
        button: MouseButton::Left,
        down: false,
        x: 1144,
        y: 1048,
    };

    /// `on_desktop` for an event the gate must not hit-test.
    fn never_asked(at: (i32, i32)) -> bool {
        panic!("the window under the cursor was asked at {at:?}")
    }

    #[test]
    fn with_input_desktop_off_every_click_is_forwarded_and_nothing_is_hit_tested() {
        let mut gate = PressGate::new(false);

        for event in [
            LEFT_DOWN,
            LEFT_UP,
            button(MouseButton::Right, true),
            button(MouseButton::Right, false),
        ] {
            assert!(gate.forwards(&event, true, never_asked), "{event:?}");
            assert!(
                !gate.forwards(&event, false, never_asked),
                "{event:?} that should_forward dropped"
            );
        }
    }

    #[test]
    fn with_input_desktop_on_a_press_over_another_window_and_its_release_are_kept_back() {
        let mut gate = PressGate::new(true);
        let mut asked = Vec::new();

        assert!(!gate.forwards(&LEFT_DOWN, true, |at| {
            asked.push(at);
            false
        }));
        assert!(
            !gate.forwards(&LEFT_UP, true, never_asked),
            "the release follows its press"
        );
        assert_eq!(
            asked,
            [(1144, 1048)],
            "the press is hit-tested once, at its own position"
        );
    }

    #[test]
    fn with_input_desktop_on_a_press_on_the_desktop_is_forwarded_and_its_release_wherever_it_ends() {
        let mut gate = PressGate::new(true);

        assert!(gate.forwards(&LEFT_DOWN, true, |_| true));
        // The release is never hit-tested: a drag from the desktop that ends over the taskbar still lets the page see
        // the button come up.
        assert!(gate.forwards(&LEFT_UP, true, never_asked));
        assert!(
            !gate.forwards(&LEFT_UP, false, never_asked),
            "a release should_forward drops stays dropped"
        );
    }

    #[test]
    fn a_kept_back_click_does_not_keep_back_the_next_one() {
        let mut gate = PressGate::new(true);
        let _ = gate.forwards(&LEFT_DOWN, true, |_| false);
        let _ = gate.forwards(&LEFT_UP, true, never_asked);

        assert!(gate.forwards(&LEFT_DOWN, true, |_| true));
        assert!(gate.forwards(&LEFT_UP, true, never_asked));
    }

    #[test]
    fn a_new_press_of_the_same_button_replaces_a_kept_back_one_whose_release_was_lost() {
        let mut gate = PressGate::new(true);
        let _ = gate.forwards(&LEFT_DOWN, true, |_| false);

        assert!(gate.forwards(&LEFT_DOWN, true, |_| true));
        assert!(gate.forwards(&LEFT_UP, true, never_asked));
    }

    #[test]
    fn each_button_keeps_its_own_press() {
        let mut gate = PressGate::new(true);
        let _ = gate.forwards(&LEFT_DOWN, true, |_| false);

        assert!(gate.forwards(&button(MouseButton::Right, true), true, |_| true));
        assert!(gate.forwards(&button(MouseButton::Right, false), true, never_asked));
        assert!(!gate.forwards(&button(MouseButton::Middle, true), true, |_| false));
        assert!(
            !gate.forwards(&LEFT_UP, true, never_asked),
            "the left press was kept back"
        );
        assert!(!gate.forwards(&button(MouseButton::Middle, false), true, never_asked));
    }

    #[test]
    fn with_input_desktop_on_a_press_should_forward_dropped_is_not_hit_tested_and_its_release_is_kept_back_too() {
        // The foreground answer is kept for up to a second and can turn to the desktop during the hold; the page then
        // got a release without its press (maintainer run of 2026-12-02, one per engine).
        let mut gate = PressGate::new(true);

        assert!(!gate.forwards(&LEFT_DOWN, false, never_asked));
        assert!(
            !gate.forwards(&LEFT_UP, true, never_asked),
            "a release reaches the page only if its press did"
        );
        assert!(
            gate.forwards(&LEFT_DOWN, true, |_| true),
            "the next click is not kept back"
        );
        assert!(gate.forwards(&LEFT_UP, true, never_asked));
    }

    #[test]
    fn with_input_desktop_off_the_release_of_a_press_should_forward_dropped_is_still_forwarded() {
        let mut gate = PressGate::new(false);

        assert!(!gate.forwards(&LEFT_DOWN, false, never_asked));
        assert!(
            gate.forwards(&LEFT_UP, true, never_asked),
            "every click is forwarded as in the legacy app"
        );
    }

    #[test]
    fn moves_the_wheel_keys_and_the_focus_click_pass_the_gate_even_during_a_kept_back_click() {
        let mut gate = PressGate::new(true);
        let _ = gate.forwards(&LEFT_DOWN, true, |_| false);

        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT, InputEvent::FocusClick] {
            assert!(gate.forwards(&event, true, never_asked), "{event:?}");
            assert!(!gate.forwards(&event, false, never_asked), "{event:?}");
        }
        assert!(
            !gate.forwards(&LEFT_UP, true, never_asked),
            "the click is still kept back"
        );
    }

    #[test]
    fn a_key_event_never_shows_which_key_it_was_when_printed() {
        let text = format!("{KEY_EVENT:?}");

        assert!(
            !text.contains("65") && !text.contains("30") && !text.contains("0x"),
            "{text}"
        );
        assert!(text.contains("Key"), "{text}");
    }

    #[test]
    fn raw_input_is_registered_only_for_the_devices_the_input_type_leaves_on() {
        assert_eq!(devices(InputType::Close), (false, false));
        assert_eq!(devices(InputType::OnlyMouse), (true, false));
        assert_eq!(devices(InputType::OnlyKeyboard), (false, true));
        assert_eq!(devices(InputType::MouseKeyboard), (true, true));
    }

    #[test]
    fn a_mouse_event_is_forwarded_only_while_the_cursor_is_inside_the_renderers_rectangle() {
        let moved = InputEvent::MouseMove { x: 5, y: 5 };

        assert!(should_forward(&MOUSE_KEYBOARD, &moved, true, true));
        assert!(!should_forward(&MOUSE_KEYBOARD, &moved, false, true));
    }

    #[test]
    fn every_button_press_waits_for_the_shell_and_nothing_else_does() {
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            let press = InputEvent::Button {
                button,
                down: true,
                x: 3,
                y: -4,
            };
            let release = InputEvent::Button {
                button,
                down: false,
                x: 3,
                y: -4,
            };

            assert_eq!(held_press(&press), Some((button, (3, -4))), "{press:?}");
            assert_eq!(held_press(&release), None, "{release:?} is posted at once");
        }
        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT, InputEvent::FocusClick] {
            assert_eq!(held_press(&event), None, "{event:?} is posted at once");
        }
    }

    #[test]
    fn a_held_press_waits_at_most_fifty_milliseconds() {
        assert_eq!(SHELL_PRESS_LIMIT, Duration::from_millis(50));
    }

    const READ: ShellPress = ShellPress::Read {
        waited: Duration::from_millis(2),
    };
    const TIMED_OUT: ShellPress = ShellPress::TimedOut {
        waited: Duration::from_millis(50),
    };

    fn button(button: MouseButton, down: bool) -> InputEvent {
        InputEvent::Button {
            button,
            down,
            x: 3,
            y: 4,
        }
    }

    /// Hands a press of `which` to `back` (posted, with `shell`) while `primary` is the primary button.
    fn press(back: &mut KeyboardBack, which: MouseButton, primary: MouseButton, shell: Option<ShellPress>) -> bool {
        back.after(&button(which, true), shell.is_some(), shell, || primary)
    }

    /// Hands a release of `which` to `back`.
    fn release(back: &mut KeyboardBack, which: MouseButton, posted: bool) -> bool {
        back.after(&button(which, false), posted, None, || {
            panic!("the primary button is only asked at a press")
        })
    }

    #[test]
    fn the_page_gets_the_keyboard_back_at_the_release_of_a_primary_click_the_shell_took() {
        for shell in [READ, TIMED_OUT] {
            let mut back = KeyboardBack::default();

            assert!(
                !press(&mut back, MouseButton::Left, MouseButton::Left, Some(shell)),
                "not at the press"
            );
            assert!(release(&mut back, MouseButton::Left, true), "{shell:?}");
            assert!(!release(&mut back, MouseButton::Left, true), "one release per click");
        }
    }

    #[test]
    fn a_press_the_shell_never_saw_or_that_was_not_posted_leaves_the_keyboard_where_it_is() {
        for shell in [Some(ShellPress::NotShared), None] {
            let mut back = KeyboardBack::default();

            let _ = press(&mut back, MouseButton::Left, MouseButton::Left, shell);

            assert!(!release(&mut back, MouseButton::Left, true), "{shell:?}");
        }
    }

    #[test]
    fn a_release_that_was_not_posted_ends_the_click_without_moving_the_keyboard() {
        let mut back = KeyboardBack::default();
        let _ = press(&mut back, MouseButton::Left, MouseButton::Left, Some(READ));

        assert!(!release(&mut back, MouseButton::Left, false));
        assert!(!release(&mut back, MouseButton::Left, true), "the click is over");
    }

    #[test]
    fn the_secondary_and_middle_buttons_keep_the_keyboard_with_the_desktop() {
        let mut back = KeyboardBack::default();

        for which in [MouseButton::Right, MouseButton::Middle] {
            let _ = press(&mut back, which, MouseButton::Left, Some(READ));

            assert!(!release(&mut back, which, true), "{which:?}");
        }
    }

    #[test]
    fn with_swapped_buttons_the_physical_right_button_is_the_primary_one() {
        let mut back = KeyboardBack::default();

        let _ = press(&mut back, MouseButton::Left, MouseButton::Right, Some(READ));
        assert!(
            !release(&mut back, MouseButton::Left, true),
            "the left button opens the context menu"
        );

        let _ = press(&mut back, MouseButton::Right, MouseButton::Right, Some(READ));
        assert!(release(&mut back, MouseButton::Right, true));
    }

    #[test]
    fn another_button_released_during_a_click_does_not_end_it() {
        let mut back = KeyboardBack::default();
        let _ = press(&mut back, MouseButton::Left, MouseButton::Left, Some(READ));
        let _ = press(&mut back, MouseButton::Right, MouseButton::Left, Some(READ));

        assert!(!release(&mut back, MouseButton::Right, true));
        assert!(release(&mut back, MouseButton::Left, true));
    }

    #[test]
    fn a_new_primary_press_replaces_the_noted_one() {
        let mut back = KeyboardBack::default();
        let _ = press(&mut back, MouseButton::Left, MouseButton::Left, Some(READ));
        let _ = press(
            &mut back,
            MouseButton::Left,
            MouseButton::Left,
            Some(ShellPress::NotShared),
        );

        assert!(!release(&mut back, MouseButton::Left, true));
    }

    #[test]
    fn moves_the_wheel_and_keys_never_move_the_keyboard_and_never_ask_for_the_primary_button() {
        let mut back = KeyboardBack::default();
        let _ = press(&mut back, MouseButton::Left, MouseButton::Left, Some(READ));

        for event in [MOUSE_EVENT, WHEEL_EVENT, KEY_EVENT, InputEvent::FocusClick] {
            assert!(
                !back.after(&event, true, None, || panic!("asked for {event:?}")),
                "{event:?}"
            );
        }
        assert!(release(&mut back, MouseButton::Left, true), "the click is still on");
    }

    fn button_at(button: MouseButton, down: bool, x: i32, y: i32) -> InputEvent {
        InputEvent::Button { button, down, x, y }
    }

    const fn moved(x: i32, y: i32) -> InputEvent {
        InputEvent::MouseMove { x, y }
    }

    #[test]
    fn a_press_whose_release_ended_elsewhere_is_released_with_the_next_move() {
        let press = button_at(MouseButton::Left, true, 10, 10);
        let release = button_at(MouseButton::Left, false, 5000, 10);
        let late = |x, y| vec![button_at(MouseButton::Left, false, x, y)];
        let wheel = InputEvent::Wheel {
            delta: 40,
            x: 30,
            y: 31,
        };
        for next in [moved(20, 21), wheel, button_at(MouseButton::Right, true, 40, 41)] {
            let mut late_releases = LateReleases::new(true);
            assert!(late_releases.due(&press, true).is_empty());
            assert!(
                late_releases.due(&release, false).is_empty(),
                "the pointer had left the display"
            );
            assert!(
                late_releases.due(&next, false).is_empty(),
                "an event that is not posted gives none"
            );
            assert!(late_releases.due(&KEY_EVENT, true).is_empty(), "a key has no place");

            let (x, y) = next.position().expect("a mouse event has a place");
            assert_eq!(late_releases.due(&next, true), late(x, y), "{next:?}");
            assert!(late_releases.due(&moved(22, 23), true).is_empty(), "once");
        }

        // A press of the same button comes after the release it is owed.
        let mut late_releases = LateReleases::new(true);
        let _ = late_releases.due(&press, true);
        let _ = late_releases.due(&release, false);
        let again = button_at(MouseButton::Left, true, 50, 51);
        assert_eq!(late_releases.due(&again, true), late(50, 51));
        assert!(
            late_releases
                .due(&button_at(MouseButton::Left, false, 50, 51), true)
                .is_empty()
        );
        assert!(late_releases.due(&moved(52, 53), true).is_empty());

        // A press the page never got owes nothing, and neither does a release it got.
        for (pressed, released) in [(false, false), (true, true), (false, true)] {
            let mut late_releases = LateReleases::new(true);
            let _ = late_releases.due(&press, pressed);
            let _ = late_releases.due(&release, released);
            assert!(late_releases.due(&moved(1, 2), true).is_empty(), "{pressed} {released}");
        }

        // Windows and Linux drop such a release, as the legacy app does.
        let mut off = LateReleases::new(false);
        let _ = off.due(&press, true);
        let _ = off.due(&release, false);
        assert!(off.due(&moved(1, 2), true).is_empty());
        assert_eq!(
            LateReleases::for_this_os().on,
            cfg!(target_os = "macos"),
            "only macOS releases late"
        );
    }

    #[test]
    fn a_drag_names_its_button_and_a_move_after_the_release_none() {
        let mut held = HeldButtons::default();
        assert_eq!(held.held(), [false; 3]);

        held.press(MouseButton::Right);
        assert_eq!(held.held(), [false, true, false]);
        held.press(MouseButton::Middle);
        assert_eq!(held.held(), [false, true, true]);

        assert!(held.release(MouseButton::Right));
        assert!(held.release(MouseButton::Middle));
        assert_eq!(held.held(), [false; 3]);
        held.press(MouseButton::Left);
        assert_eq!(held.held(), [true, false, false]);
    }

    #[test]
    fn a_release_without_a_press_is_dropped() {
        let mut held = HeldButtons::default();
        assert!(!held.release(MouseButton::Left));

        held.press(MouseButton::Left);
        assert!(!held.release(MouseButton::Right), "another button is held");
        assert!(held.release(MouseButton::Left));
        assert!(!held.release(MouseButton::Left), "it was released already");
    }

    #[test]
    fn two_quick_presses_at_one_place_are_a_double_click() {
        const INTERVAL: f64 = 0.5;
        let mut clicks = ClickCounter::default();
        assert_eq!(clicks.press(MouseButton::Left, (100, 100), 10.0, INTERVAL), 1);
        assert_eq!(clicks.press(MouseButton::Left, (104, 96), 10.5, INTERVAL), 2);
        assert_eq!(
            clicks.press(MouseButton::Left, (104, 96), 10.75, INTERVAL),
            3,
            "a triple"
        );

        assert_eq!(
            clicks.press(MouseButton::Right, (104, 96), 10.8, INTERVAL),
            1,
            "another button"
        );
        assert_eq!(
            clicks.press(MouseButton::Right, (109, 96), 10.9, INTERVAL),
            1,
            "5 points away"
        );
        assert_eq!(
            clicks.press(MouseButton::Right, (109, 101), 11.0, INTERVAL),
            1,
            "5 points down"
        );
        assert_eq!(
            clicks.press(MouseButton::Right, (109, 101), 11.6, INTERVAL),
            1,
            "too late"
        );
        assert_eq!(clicks.press(MouseButton::Right, (109, 101), 11.7, INTERVAL), 2);
    }

    #[test]
    fn no_window_in_front_is_the_desktop_on_macos_only() {
        assert!(desktop_in_front(None, true), "macOS: no window in front");
        assert!(!desktop_in_front(None, false), "Windows: only the shell's windows are");
        for none_is_desktop in [false, true] {
            for class in ["Progman", "WorkerW", "SHELLDLL_DefView"] {
                assert!(desktop_in_front(Some(class), none_is_desktop), "{class}");
            }
            for class in ["Shell_TrayWnd", "com.apple.finder", ""] {
                assert!(!desktop_in_front(Some(class), none_is_desktop), "{class}");
            }
        }
    }

    #[test]
    fn the_windows_messages_of_an_event_are_the_legacy_ones() {
        let origin = (1920, 0);
        let messages = |event| legacy_messages(&event, origin).collect::<Vec<_>>();

        let mut events = vec![moved(2100, 300)];
        for which in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            events.push(button_at(which, true, 2100, 300));
            events.push(button_at(which, false, 2100, 300));
        }
        for event in events {
            let legacy = mouse_message(&event, origin).expect("a mouse message");
            assert_eq!(messages(event), [legacy], "{event:?}");
        }
        for down in [true, false] {
            let key = InputEvent::Key {
                vk: 0x41,
                scan: 0x1E,
                down,
                extended: false,
            };
            assert_eq!(messages(key), [key_message(&key).expect("a key message")]);
        }
        let click = focus_click_messages();
        assert_eq!(click[0].0, WM_LBUTTONDOWN);
        assert_eq!(click[1].0, WM_LBUTTONUP);
        assert_eq!(messages(InputEvent::FocusClick), click);
        assert_eq!(messages(WHEEL_EVENT), [], "the wheel goes through the browser");
    }
}
