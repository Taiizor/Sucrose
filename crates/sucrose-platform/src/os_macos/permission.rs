//! What macOS says about a permission, and its question (06-61). The permission for the sound of the Mac has no public
//! function that reads it or asks for it before a tap exists, so two functions of the private TCC framework do, the ones
//! 06-CONTEXT D-64 (2) names. Apple does not document them: both are looked up at run time, and where one is missing
//! nothing is known and macOS asks by itself when a tap is built.
//!
//! Input Monitoring has public functions: `IOHIDCheckAccess` reads it and `CGRequestListenEventAccess` asks. Whether an
//! event tap can be made is never taken for the answer: macOS makes a tap for a process it has not allowed and hands it
//! nothing. Nor is Accessibility asked for in its place. Nothing here writes a permission.
//!
//! Accessibility has two states only (`accessibility.rs`): macOS does not tell a refusal from a question nobody got.
//!
//! The microphone and the camera have public functions of AVFoundation. macOS ends a program that asks for one of them
//! without a usage text in its bundle, so the text is looked for first: a build that runs outside `Sucrose.app` refuses
//! instead. Nothing here opens a device.

use std::{
    ffi::{CStr, c_int, c_void},
    mem, ptr,
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::Duration,
};

use block2::{Block, RcBlock};
use objc2::{rc::autoreleasepool, runtime::Bool};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo};
use objc2_core_foundation::{CFDictionary, CFString};
use objc2_core_graphics::CGRequestListenEventAccess;
use objc2_foundation::{NSBundle, NSString};
use objc2_io_kit::{IOHIDAccessType, IOHIDCheckAccess, IOHIDRequestType};

use super::accessibility;
use crate::{
    Permission, PermissionState,
    permission::{may_ask, wait_for_answer},
};

/// How long the person's answer about Input Monitoring is looked for.
const INPUT_ANSWER_LIMIT: Duration = Duration::from_secs(120);

/// Where the framework lies. A system library, so it is found by this path also where no file of it is on the disk.
const FRAMEWORK: &CStr = c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC";

/// `int TCCAccessPreflight(CFStringRef service, CFDictionaryRef options)`: 0 granted, 1 refused, else not asked. Asks
/// nobody.
type Preflight = unsafe extern "C" fn(&CFString, *const CFDictionary) -> c_int;

/// `void TCCAccessRequest(CFStringRef service, CFDictionaryRef options, void (^)(Boolean granted))`: shows the question
/// where the person has not answered it, and calls the block on a queue of its own.
type Request = unsafe extern "C" fn(&CFString, *const CFDictionary, &Block<dyn Fn(u8)>);

#[derive(Clone, Copy)]
struct Functions {
    preflight: Preflight,
    request: Request,
}

/// Both functions, looked up once; `None` when this macOS lacks the framework or one of them, which one line says.
fn functions() -> Option<Functions> {
    static FUNCTIONS: OnceLock<Option<Functions>> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| {
        // SAFETY: a NUL-terminated path of a system framework. The handle is never closed, so what is looked up in it
        // stays valid for the life of the process.
        let framework = unsafe { libc::dlopen(FRAMEWORK.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if framework.is_null() {
            tracing::warn!("the TCC framework cannot be loaded, the permissions of macOS cannot be read");
            return None;
        }
        let preflight = symbol(framework, c"TCCAccessPreflight");
        let request = symbol(framework, c"TCCAccessRequest");
        let (Some(preflight), Some(request)) = (preflight, request) else {
            return None;
        };
        // SAFETY: the symbol of this name is a function of the signature of `Preflight`.
        let preflight = unsafe { mem::transmute::<*mut c_void, Preflight>(preflight) };
        // SAFETY: the symbol of this name is a function of the signature of `Request`.
        let request = unsafe { mem::transmute::<*mut c_void, Request>(request) };
        Some(Functions { preflight, request })
    })
}

/// The address of `name` in `framework`; a missing one is logged by its name.
fn symbol(framework: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    // SAFETY: `framework` is a handle `dlopen` returned and nobody closes, `name` is NUL-terminated.
    let symbol = unsafe { libc::dlsym(framework, name.as_ptr()) };
    if symbol.is_null() {
        tracing::warn!(
            function = %name.to_string_lossy(),
            "macOS no longer has this function, the permissions cannot be read"
        );
        return None;
    }
    Some(symbol)
}

/// The name TCC keeps the sound of the Mac under.
const AUDIO_CAPTURE: &str = "kTCCServiceAudioCapture";

/// What macOS says about `permission`, without a question; `None` when it cannot be asked. A running process may keep
/// getting its first answer.
pub(super) fn state(permission: Permission) -> Option<PermissionState> {
    match permission {
        Permission::SystemAudio => audio_state(),
        Permission::InputMonitoring => Some(input_state()),
        Permission::Accessibility => Some(accessibility_state()),
        Permission::Microphone => capture_state(&microphone()),
        Permission::Camera => capture_state(&camera()),
    }
}

/// What macOS says about Accessibility for this process. It tells no third state.
fn accessibility_state() -> PermissionState {
    if accessibility::trusted() {
        PermissionState::Granted
    } else {
        PermissionState::Denied
    }
}

/// What macOS says about reading keys (Input Monitoring) for this process.
fn input_state() -> PermissionState {
    match IOHIDCheckAccess(IOHIDRequestType::ListenEvent) {
        IOHIDAccessType::Granted => PermissionState::Granted,
        IOHIDAccessType::Denied => PermissionState::Denied,
        _ => PermissionState::NotAsked,
    }
}

fn audio_state() -> Option<PermissionState> {
    let functions = functions()?;
    autoreleasepool(|_| {
        let service = CFString::from_static_str(AUDIO_CAPTURE);
        // SAFETY: the service is a live CFString for the length of the call, and no options are allowed (null).
        let answer = unsafe { (functions.preflight)(&service, ptr::null()) };
        Some(match answer {
            0 => PermissionState::Granted,
            1 => PermissionState::Denied,
            _ => PermissionState::NotAsked,
        })
    })
}

/// Asks the person for `permission` where they have not answered yet, and hands `done` the answer on another thread;
/// nothing waits for it. For the sound of the Mac without its function `done` gets a yes, so the caller looks at
/// [`state`] first: `None` there means not to ask.
pub(super) fn request(permission: Permission, done: Box<dyn FnOnce(bool) + Send>) {
    match permission {
        Permission::SystemAudio => request_audio(done),
        Permission::InputMonitoring => request_input(done),
        Permission::Accessibility => {
            accessibility::ask();
            // The person answers later, in System Settings: the caller hears what holds now and looks again later.
            done(accessibility::trusted());
        }
        Permission::Microphone => request_capture(&microphone(), done),
        Permission::Camera => request_capture(&camera(), done),
    }
}

/// A capture device as AVFoundation names it, with the key of `Info.plist` whose text macOS's question shows.
struct Capture {
    media: Option<&'static AVMediaType>,
    usage_key: &'static str,
}

fn microphone() -> Capture {
    Capture {
        // SAFETY: a constant of AVFoundation that is never written.
        media: unsafe { AVMediaTypeAudio },
        usage_key: "NSMicrophoneUsageDescription",
    }
}

fn camera() -> Capture {
    Capture {
        // SAFETY: a constant of AVFoundation that is never written.
        media: unsafe { AVMediaTypeVideo },
        usage_key: "NSCameraUsageDescription",
    }
}

/// What macOS says about a capture device, without a question.
fn capture_state(device: &Capture) -> Option<PermissionState> {
    let media = device.media?;
    autoreleasepool(|_| {
        // SAFETY: one of the two media types the method takes; it raises an exception for every other.
        let status = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
        Some(match status {
            AVAuthorizationStatus::Authorized => PermissionState::Granted,
            AVAuthorizationStatus::NotDetermined => PermissionState::NotAsked,
            // Refused by the person, or restricted by a rule of the computer.
            _ => PermissionState::Denied,
        })
    })
}

/// Whether the main bundle holds a text under `key`. A program outside a bundle holds none.
fn has_usage_text(key: &str) -> bool {
    autoreleasepool(|_| {
        NSBundle::mainBundle()
            .objectForInfoDictionaryKey(&NSString::from_str(key))
            .and_then(|value| value.downcast::<NSString>().ok())
            .is_some_and(|text| text.length() > 0)
    })
}

/// macOS's question for a capture device, shown once for the life of the permission. `done` gets a yes at once where the
/// device is allowed already, and a no at once where nobody may be asked.
fn request_capture(device: &Capture, done: Box<dyn FnOnce(bool) + Send>) {
    let (Some(media), Some(state)) = (device.media, capture_state(device)) else {
        done(false);
        return;
    };
    if state == PermissionState::Granted {
        done(true);
        return;
    }
    let has_text = has_usage_text(device.usage_key);
    if !may_ask(state, has_text) {
        if !has_text {
            tracing::warn!(
                key = device.usage_key,
                "the program has no usage text for this device, macOS is not asked and a page gets nothing"
            );
        }
        done(false);
        return;
    }
    // A block can be called through a shared reference only, so the closure that runs once lies behind a lock that
    // nobody else holds.
    let done = Mutex::new(Some(done));
    let answered = RcBlock::new(move |granted: Bool| {
        let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(done) = done {
            done(granted.as_bool());
        }
    });
    autoreleasepool(|_| {
        // SAFETY: one of the two media types the method takes. The block is on the heap and AVFoundation copies it to
        // call it later, on a queue of its own: what it holds is Send and reached through a Mutex only.
        unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &answered) };
    });
}

/// macOS answers the request for Input Monitoring at once and calls nobody later, so a thread asks and then reads the
/// state once a second until it is granted, for at most [`INPUT_ANSWER_LIMIT`]. Only a grant ends the wait early: what
/// macOS says while its question is still on the screen is not known.
fn request_input(done: Box<dyn FnOnce(bool) + Send>) {
    let spawned = thread::Builder::new()
        .name("input-permission".to_owned())
        .spawn(move || {
            CGRequestListenEventAccess();
            let granted = wait_for_answer(
                || (input_state() == PermissionState::Granted).then_some(()),
                thread::sleep,
                INPUT_ANSWER_LIMIT,
            );
            done(granted.is_some());
        });
    if let Err(error) = spawned {
        // `done` went with the closure, so the caller hears nothing and asks again at a later start.
        tracing::warn!(%error, "cannot ask for Input Monitoring");
    }
}

fn request_audio(done: Box<dyn FnOnce(bool) + Send>) {
    let Some(functions) = functions() else {
        done(true);
        return;
    };
    // A block can be called through a shared reference only, so the closure that runs once lies behind a lock that
    // nobody else holds.
    let done = Mutex::new(Some(done));
    // `Boolean` of CoreFoundation is an unsigned byte, read as one: any value but 0 is a yes.
    let answered = RcBlock::new(move |granted: u8| {
        let done = done.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(done) = done {
            done(granted != 0);
        }
    });
    autoreleasepool(|_| {
        let service = CFString::from_static_str(AUDIO_CAPTURE);
        // SAFETY: the service is a live CFString and no options are allowed (null). The block is on the heap and macOS
        // copies it to call it later, on another thread: what it holds is Send and reached through a Mutex only.
        unsafe { (functions.request)(&service, ptr::null(), &answered) };
    });
}
