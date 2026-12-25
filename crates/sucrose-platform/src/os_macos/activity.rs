//! The activity a process holds while a wallpaper moves (D-087): one `NSProcessInfo` activity per process, of the kind
//! "user initiated work that allows idle system sleep". It asks macOS not to slow the process down (App Nap) and never
//! keeps the Mac or its display awake: Stay Awake (awake.rs) is the only thing that does. macOS ends it with the process.
//!
//! What it does to the timers of a covered process was not seen on the hosted images: there they were as late with it as
//! without it (06-PROBE.md, `c_app_nap`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

/// The reason macOS records for the activity.
const REASON: &str = "Sucrose: a wallpaper is playing";

/// The object macOS answered for the activity; it is handed back to end it.
struct Token(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// SAFETY: the token is an opaque object that nothing here reads. It is only handed back to `endActivity:`, which
// `NSProcessInfo`, a thread-safe class, takes on any thread, and retaining and releasing an object is thread-safe. The
// lock below lets one thread at a time reach it.
unsafe impl Send for Token {}

/// The activity of this process.
struct Held {
    token: Option<Token>,
    /// How many activities this process has begun; the held one has this number.
    begun: u64,
}

static HELD: Mutex<Held> = Mutex::new(Held { token: None, begun: 0 });

fn held() -> MutexGuard<'static, Held> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Begins the activity (`on`) or ends it. A process that holds one keeps the one it has.
pub(super) fn set_playing_activity(on: bool) {
    let mut held = held();
    if on == held.token.is_some() {
        return;
    }
    // Any thread may call: the pool takes what Foundation autoreleases on a thread that has none of its own.
    autoreleasepool(|_| {
        let process = NSProcessInfo::processInfo();
        if let Some(Token(activity)) = held.token.take() {
            // SAFETY: the object is the one `beginActivityWithOptions:reason:` answered, and it is ended once: it was
            // taken out of the lock's state here.
            unsafe { process.endActivity(&activity) };
            tracing::debug!("the playing activity ended");
        } else {
            let activity = process.beginActivityWithOptions_reason(
                NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                &NSString::from_str(REASON),
            );
            held.token = Some(Token(activity));
            held.begun += 1;
            tracing::debug!(number = held.begun, "the playing activity began");
        }
    });
}

/// The number of the activity this process holds now, `None` while it holds none: what the runner test reads.
#[must_use]
pub fn playing_activity() -> Option<u64> {
    let held = held();
    held.token.is_some().then_some(held.begun)
}
