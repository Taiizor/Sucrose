//! The Windows desktop picture and the Windows slideshow (DESK-09): `IDesktopWallpaper` lists the monitors with their
//! pictures, sets a picture for one monitor or for all of them, and the slideshow is turned off by setting each monitor's
//! current picture again as a static one (the legacy `DisableSlideshow`). It replaces the legacy registry style writes.
//!
//! Reading (the monitor list, the pictures, the slideshow state) changes nothing. Every write goes through
//! [`set_wallpaper`] or [`disable_slideshow`]; nothing here runs at start-up or on its own.

use std::{
    ffi::c_void,
    path::{Path, PathBuf},
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{ERROR_SUCCESS, RECT, RPC_E_CHANGED_MODE},
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        UI::{
            Shell::{DSS_SLIDESHOW, DWPOS_FILL, DesktopWallpaper, IDesktopWallpaper},
            WindowsAndMessaging::{
                SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDWININICHANGE, SPIF_UPDATEINIFILE,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
            },
        },
    },
    core::{PCWSTR, PWSTR},
};

use super::{autostart::wide, os_error};
use crate::{OsWallpaper, PlatformError};

/// The key and value the shell keeps the kind of the desktop background in (0 picture, 1 colour, 2 slideshow, 3 Spotlight).
const WALLPAPERS_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers";
const BACKGROUND_TYPE: &str = "BackgroundType";
/// The value of `BackgroundType` for a slideshow.
const SLIDESHOW_TYPE: u32 = 2;
/// How long [`disable_slideshow`] waits, after it set the pictures again, for the shell to record that the background is
/// no longer a slideshow. The shell empties its slideshow (`GetSlideshow`) at once but clears the `DSS_SLIDESHOW` bit of
/// `GetStatus` only after `SetWallpaper` returned: on a slideshow made in Windows Settings the bit was still set 32 ms
/// after the call and cleared within 3.9 s (DESK-09 debug session, build 26300). Chosen with margin over that, not
/// measured further.
const SETTLE_BOUND: Duration = Duration::from_secs(5);
/// How often [`disable_slideshow`] reads the slideshow state while it waits ([`SETTLE_BOUND`]).
const SETTLE_STEP: Duration = Duration::from_millis(100);

/// COM on the calling thread for the length of one call; a thread that already is a single-threaded apartment keeps it.
struct Com {
    owned: bool,
}

impl Com {
    fn enter() -> Result<Self, PlatformError> {
        // SAFETY: no pointer is passed; a success (S_OK or S_FALSE) is paired with the CoUninitialize in Drop.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if result.is_ok() {
            Ok(Self { owned: true })
        } else if result == RPC_E_CHANGED_MODE {
            Ok(Self { owned: false })
        } else {
            Err(os_error(
                "initialising COM for the desktop wallpaper",
                &windows::core::Error::from(result),
            ))
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: pairs the successful CoInitializeEx of `enter` on this thread; every COM object of the call was dropped
            // before, because the guard is the first local of the caller.
            unsafe { CoUninitialize() };
        }
    }
}

fn desktop() -> Result<IDesktopWallpaper, PlatformError> {
    // SAFETY: no outer object is passed; the call returns an owned interface pointer the wrapper releases on drop.
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
        .map_err(|error| os_error("creating IDesktopWallpaper", &error))
}

/// The text of a string the shell allocated with `CoTaskMemAlloc`, which is freed here.
fn take(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: `text` is a NUL-terminated UTF-16 string the shell returned; it is read once and freed once, here.
    unsafe {
        let owned = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast::<c_void>().cast_const()));
        owned
    }
}

/// Whether an answer of `GetMonitorRECT` names a monitor that is attached now. The shell's count also covers monitors
/// that are detached but still have a picture assigned, and the rectangle is its documented way to tell them apart:
/// for a detached monitor the call fails (`None` here), or it answers `S_FALSE`, which the `windows` crate hands on as
/// a success with the rectangle it zeroed before the call. So only a rectangle with an area says "attached".
fn is_attached(rect: Option<RECT>) -> bool {
    rect.is_some_and(|rect| rect.right > rect.left && rect.bottom > rect.top)
}

/// The monitors of the shell's list that are attached now, and how many it lists besides them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Listed {
    /// Their device paths in the order of `IDesktopWallpaper`'s index.
    paths: Vec<String>,
    /// How many listed monitors were left out because they are not attached ([`is_attached`]).
    detached: usize,
}

impl Listed {
    /// Whether the shell lists monitors and none of them is attached. No picture can be read or set then, and that
    /// must not read as "the desktop has no monitor": the one call that sets every monitor would write without the
    /// picture it replaces being known.
    fn none_attached(&self) -> bool {
        self.paths.is_empty() && self.detached > 0
    }
}

/// The shell's monitors in the order of `IDesktopWallpaper`'s index. A monitor the shell names with an empty path is
/// left out, and so is one that is not attached now ([`is_attached`]): its picture is never read, set or restored.
fn listed(desktop: &IDesktopWallpaper) -> Result<Listed, PlatformError> {
    // SAFETY: plain COM call on a live interface.
    let count = unsafe { desktop.GetMonitorDevicePathCount() }
        .map_err(|error| os_error("counting the monitors of the desktop wallpaper", &error))?;
    let mut listed = Listed::default();
    for index in 0..count {
        // SAFETY: the index is below the count just read.
        let path = unsafe { desktop.GetMonitorDevicePathAt(index) }
            .map(take)
            .map_err(|error| os_error("reading a monitor path of the desktop wallpaper", &error))?;
        if path.is_empty() {
            continue;
        }
        let monitor_id = wide(&path);
        // SAFETY: `monitor_id` is NUL-terminated and outlives the call.
        let rect = unsafe { desktop.GetMonitorRECT(PCWSTR(monitor_id.as_ptr())) }.ok();
        if is_attached(rect) {
            listed.paths.push(path);
        } else {
            listed.detached += 1;
        }
    }
    if listed.detached > 0 {
        tracing::debug!(
            attached = listed.paths.len(),
            detached = listed.detached,
            "monitors of the desktop wallpaper that are not attached were left out"
        );
    }
    Ok(listed)
}

/// The device paths of the shell's attached monitors ([`listed`]).
///
/// # Errors
/// When the list cannot be read, or the shell lists monitors and none of them is attached ([`Listed::none_attached`]).
fn monitor_paths(desktop: &IDesktopWallpaper) -> Result<Vec<String>, PlatformError> {
    let listed = listed(desktop)?;
    if listed.none_attached() {
        return Err(PlatformError::Failed {
            context: "reading the monitors of the desktop wallpaper",
            message: "none of the monitors the shell lists is attached".to_owned(),
        });
    }
    Ok(listed.paths)
}

/// The picture the monitor `path` shows now; empty when it shows none.
fn picture_of(desktop: &IDesktopWallpaper, path: &str) -> Result<PathBuf, PlatformError> {
    let wide_path = wide(path);
    // SAFETY: `wide_path` is NUL-terminated and outlives the call.
    unsafe { desktop.GetWallpaper(PCWSTR(wide_path.as_ptr())) }
        .map(|file| take(file).into())
        .map_err(|error| os_error("reading the desktop wallpaper of a monitor", &error))
}

/// The attached monitors and their pictures. Reads only. A monitor count, a monitor path or a picture that cannot be read
/// is an error and never "no monitor" or "no picture": the caller saves the user's picture from this answer before it
/// writes. A monitor the shell still lists but that is not attached now is left out ([`listed`]), so its picture, which
/// may not be readable, cannot fail the read; a list with no attached monitor in it is an error.
/// Where [`set_wallpaper`] falls back to the old call (COM cannot be entered or the shell object cannot be created), the
/// answer is the one picture that call would replace, under an empty monitor path, so that it can be saved first.
pub(super) fn wallpapers() -> Result<Vec<OsWallpaper>, PlatformError> {
    let com = Com::enter();
    let desktop = com.as_ref().ok().map(|_| desktop());
    match desktop {
        Some(Ok(desktop)) => monitor_paths(&desktop)?
            .into_iter()
            .map(|monitor_path| {
                let file = picture_of(&desktop, &monitor_path)?;
                Ok(OsWallpaper {
                    monitor_path,
                    file,
                    layout: None,
                })
            })
            .collect(),
        _ => Ok(vec![OsWallpaper {
            monitor_path: String::new(),
            file: picture_from_parameters()?,
            layout: None,
        }]),
    }
}

/// The fallback of [`wallpapers`]: the one picture `SystemParametersInfoW(SPI_GETDESKWALLPAPER)` reports for every
/// monitor (empty when there is none), as the legacy app read it. Reads only.
fn picture_from_parameters() -> Result<PathBuf, PlatformError> {
    // MAX_PATH wide characters, the size SPI_GETDESKWALLPAPER documents.
    let mut picture = [0_u16; 260];
    // SAFETY: `picture` is writable for the 260 wide characters passed as uiParam and outlives the call; flags 0 write
    // nothing and broadcast nothing.
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            picture.len() as u32,
            Some(picture.as_mut_ptr().cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_err(|error| os_error("reading the desktop wallpaper", &error))?;
    let length = picture.iter().position(|unit| *unit == 0).unwrap_or(picture.len());
    Ok(String::from_utf16_lossy(&picture[..length]).into())
}

/// Sets `file` as the picture of the monitor `monitor_path`, or of every monitor with `None`, and fills it.
pub(super) fn set_wallpaper(monitor_path: Option<&str>, file: &Path) -> Result<(), PlatformError> {
    let com = Com::enter();
    let desktop = com.as_ref().ok().map(|_| desktop());
    match desktop {
        Some(Ok(desktop)) => {
            let picture = wide(&file.to_string_lossy());
            let monitor = monitor_path.map(wide);
            let monitor_id = monitor.as_ref().map_or_else(PCWSTR::null, |text| PCWSTR(text.as_ptr()));
            // SAFETY: both strings are NUL-terminated and outlive the calls; a null monitor id means every monitor.
            unsafe { desktop.SetWallpaper(monitor_id, PCWSTR(picture.as_ptr())) }
                .map_err(|error| os_error("setting the desktop wallpaper", &error))?;
            // SAFETY: plain COM call on a live interface.
            unsafe { desktop.SetPosition(DWPOS_FILL) }
                .map_err(|error| os_error("setting the desktop wallpaper position", &error))
        }
        // The shell object cannot be created (an unusual shell): the old call sets the picture of every monitor.
        _ => set_with_parameters(file),
    }
}

/// The fallback of [`set_wallpaper`]: `SystemParametersInfoW(SPI_SETDESKWALLPAPER)`, which sets one picture for all monitors.
fn set_with_parameters(file: &Path) -> Result<(), PlatformError> {
    let mut picture = wide(&file.to_string_lossy());
    // SAFETY: `picture` is a writable NUL-terminated buffer that outlives the call, which only reads it.
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(picture.as_mut_ptr().cast::<c_void>()),
            SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE,
        )
    }
    .map_err(|error| os_error("setting the desktop wallpaper", &error))
}

/// The kind of the desktop background as the registry stores it; `None` when the value cannot be read.
fn background_type() -> Option<u32> {
    let key = wide(WALLPAPERS_KEY);
    let name = wide(BACKGROUND_TYPE);
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: both strings are NUL-terminated and outlive the call; the output is one u32 and its size is passed.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast::<c_void>()),
            Some(&raw mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

/// Whether a `GetStatus` answer says that a slideshow is set. Only `DSS_SLIDESHOW` does: `DSS_ENABLED` says that
/// slideshows are allowed, which a desktop with a static picture reports too.
fn status_is_slideshow(state: i32) -> bool {
    state & DSS_SLIDESHOW.0 != 0
}

/// Whether [`disable_slideshow`] has a slideshow to turn off: only one that is known to be active. A state that cannot be
/// read writes nothing, as the legacy app writes nothing then.
fn slideshow_to_disable(active: Option<bool>) -> bool {
    active == Some(true)
}

/// One reading of what tells whether the desktop background is a slideshow ([`SlideshowReading::active`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct SlideshowReading {
    /// `BackgroundType` (0 picture, 1 colour, 2 slideshow, 3 Spotlight); `None` when it cannot be read.
    kind: Option<u32>,
    /// The raw `GetStatus` bits of the shell; `None` when they cannot be read.
    status: Option<i32>,
    /// How many images the shell's slideshow holds ([`slideshow_images`]); `None` when that cannot be read.
    images: Option<u32>,
}

impl SlideshowReading {
    /// The registry kind now, and the shell's answers when there is a shell object. Reads only.
    fn now(desktop: Option<&IDesktopWallpaper>) -> Self {
        let kind = background_type();
        desktop.map_or(
            Self {
                kind,
                ..Self::default()
            },
            |desktop| Self {
                kind,
                status: shell_status(desktop),
                images: slideshow_images(desktop),
            },
        )
    }

    /// Whether this reading is a slideshow. The shell decides: one is set while `GetStatus` has `DSS_SLIDESHOW` or the
    /// shell holds slideshow images. `BackgroundType` is not the shell's: Windows Settings keeps it. After a per-monitor
    /// `SetWallpaper` had ended a slideshow (no image left, `DSS_SLIDESHOW` cleared, no new slide), it stayed 2 for minutes
    /// until the Settings background page was opened, which showed Picture and wrote 0 then (DESK-09 debug session). So 2
    /// alone is no slideshow; the kind only rules one out (a picture, a colour or Spotlight is never one, as for the legacy
    /// `GetModeRegistry` check) and decides alone when the shell cannot be read. `None` when nothing can be read.
    fn active(self) -> Option<bool> {
        if self.kind.is_some_and(|kind| kind != SLIDESHOW_TYPE) {
            return Some(false);
        }
        let shell = match (self.status.map(status_is_slideshow), self.images) {
            (Some(true), _) | (_, Some(1..)) => Some(true),
            (None, None) => None,
            _ => Some(false),
        };
        shell.or(self.kind.map(|_| true))
    }

    /// Whether `BackgroundType` still says slideshow while the shell holds none: what a per-monitor set leaves behind
    /// until Windows Settings is opened.
    fn kind_stale(self) -> bool {
        self.kind == Some(SLIDESHOW_TYPE) && self.active() == Some(false)
    }
}

/// Whether the desktop background is a slideshow now ([`SlideshowReading::active`]): the shell's state, where the
/// registry kind does not rule a slideshow out (then the shell is not asked). `None` when neither can be read. Reads
/// only.
pub(super) fn slideshow_active() -> Option<bool> {
    if background_type().is_some_and(|kind| kind != SLIDESHOW_TYPE) {
        return Some(false);
    }
    let com = Com::enter().ok();
    let desktop = com.as_ref().and_then(|_| desktop().ok());
    let reading = SlideshowReading::now(desktop.as_ref());
    if reading.kind_stale() {
        tracing::debug!(
            background_type = ?reading.kind,
            status = ?reading.status,
            images = ?reading.images,
            "os slideshow kind is stale: the shell holds no slideshow"
        );
    }
    reading.active()
}

/// The raw `GetStatus` bits of the shell's slideshow state; `None` when they cannot be read. Reads only.
fn shell_status(desktop: &IDesktopWallpaper) -> Option<i32> {
    // SAFETY: plain COM call on a live interface.
    unsafe { desktop.GetStatus() }.ok().map(|state| state.0)
}

/// How many images the shell's slideshow holds: `Some(0)` when it holds none, `None` when that cannot be read. In the
/// DESK-09 debug session the shell had cleared them 32 ms after a per-monitor set. Reads only.
fn slideshow_images(desktop: &IDesktopWallpaper) -> Option<u32> {
    // SAFETY: plain COM call on a live interface; the array it returns is released on drop.
    match unsafe { desktop.GetSlideshow() } {
        // SAFETY: plain COM call on the live array just returned.
        Ok(items) => unsafe { items.GetCount() }.ok(),
        // No slideshow: the shell answers S_FALSE with no array, which the `windows` crate hands on as an error whose
        // code is a success.
        Err(error) if error.code().is_ok() => Some(0),
        Err(_) => None,
    }
}

/// How long [`disable_slideshow`] waits for the shell after its writes: [`SETTLE_BOUND`] when it set a picture again, nothing
/// when it set none (no write the shell could still be recording).
fn settle_bound(changed: bool) -> Duration {
    if changed { SETTLE_BOUND } else { Duration::ZERO }
}

/// Reads `active` until it no longer says that a slideshow is active ([`slideshow_to_disable`]): once straight away, then
/// once after each `step` passed to `sleep`, until `bound` has been waited. `Ok` with the time waited when the slideshow
/// reads off (a state that can no longer be read counts as off, as in the check before the writes), `Err` with the
/// time waited when it still reads on at the bound. A zero `bound` (or `step`) reads once.
fn settle(
    mut active: impl FnMut() -> Option<bool>,
    mut sleep: impl FnMut(Duration),
    bound: Duration,
    step: Duration,
) -> Result<Duration, Duration> {
    let mut waited = Duration::ZERO;
    loop {
        if !slideshow_to_disable(active()) {
            return Ok(waited);
        }
        if waited >= bound || step.is_zero() {
            return Err(waited);
        }
        sleep(step);
        waited += step;
    }
}

/// Turns the slideshow off by setting each monitor's current picture again as a static one, and reports whether
/// anything was changed (`false` when no slideshow is active or its state cannot be read: nothing is written then).
/// The set ends the slideshow at once, but the shell clears `DSS_SLIDESHOW` only a moment later, so after a set the state
/// ([`SlideshowReading::active`]) is read again until it says off, for at most [`SETTLE_BOUND`] ([`settle`]); with
/// nothing set it is read once. `BackgroundType` is not waited for: Windows Settings writes it, not the shell. Each step
/// is logged at debug level by monitor index, never with a path: the registry kind, the shell's status and its slideshow
/// image count before and after, for each attached monitor whether its picture was read and set again, and how long the
/// check waited (DESK-09 W2).
pub(super) fn disable_slideshow() -> Result<bool, PlatformError> {
    if !slideshow_to_disable(slideshow_active()) {
        return Ok(false);
    }
    let _com = Com::enter()?;
    let desktop = desktop()?;
    let before = SlideshowReading::now(Some(&desktop));
    tracing::debug!(
        background_type = ?before.kind,
        status = ?before.status,
        images = ?before.images,
        "os slideshow disable started"
    );
    let mut changed = false;
    for (monitor, path) in monitor_paths(&desktop)?.into_iter().enumerate() {
        // A monitor that shows no picture, or whose picture cannot be read, has nothing to set again.
        let file = match picture_of(&desktop, &path) {
            Ok(file) if !file.as_os_str().is_empty() => file,
            Ok(_) => {
                tracing::debug!(monitor, reason = "no picture", "os slideshow monitor skipped");
                continue;
            }
            Err(error) => {
                tracing::debug!(monitor, %error, reason = "picture unreadable", "os slideshow monitor skipped");
                continue;
            }
        };
        let monitor_id = wide(&path);
        let picture = wide(&file.to_string_lossy());
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { desktop.SetWallpaper(PCWSTR(monitor_id.as_ptr()), PCWSTR(picture.as_ptr())) }.map_err(|error| {
            tracing::debug!(monitor, code = error.code().0, "os slideshow monitor set failed");
            os_error("setting the current desktop wallpaper as a static picture", &error)
        })?;
        tracing::debug!(monitor, "os slideshow monitor set again");
        changed = true;
    }
    let settled = settle(
        || SlideshowReading::now(Some(&desktop)).active(),
        std::thread::sleep,
        settle_bound(changed),
        SETTLE_STEP,
    );
    let waited = match settled {
        Ok(waited) | Err(waited) => waited,
    };
    let waited_ms = u64::try_from(waited.as_millis()).unwrap_or(u64::MAX);
    let after = SlideshowReading::now(Some(&desktop));
    tracing::debug!(
        background_type = ?after.kind,
        status = ?after.status,
        images = ?after.images,
        changed,
        off = settled.is_ok(),
        waited_ms,
        "os slideshow disable checked"
    );
    if settled.is_err() {
        let message = if changed {
            format!("the desktop background is still a slideshow {waited_ms} ms after the pictures were set")
        } else {
            "the desktop background is still a slideshow and no monitor's picture could be set again".to_owned()
        };
        return Err(PlatformError::Failed {
            context: "disabling the Windows slideshow",
            message,
        });
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, time::Duration};

    use windows::Win32::Foundation::RECT;

    use super::{
        Com, Listed, SETTLE_BOUND, SETTLE_STEP, SlideshowReading, desktop, is_attached, listed,
        picture_from_parameters, settle, settle_bound, slideshow_to_disable, status_is_slideshow,
    };

    /// A reading of the registry kind, the `GetStatus` bits and the slideshow's image count.
    fn reading(kind: Option<u32>, status: Option<i32>, images: Option<u32>) -> SlideshowReading {
        SlideshowReading { kind, status, images }
    }

    /// Runs [`settle`] over `readings` (the last one repeats) and returns its answer, how many times it read and the
    /// sleeps it asked for.
    fn settle_over(
        readings: &[Option<bool>],
        bound: Duration,
        step: Duration,
    ) -> (Result<Duration, Duration>, usize, Vec<Duration>) {
        let reads = RefCell::new(0_usize);
        let mut sleeps = Vec::new();
        let answer = settle(
            || {
                let mut count = reads.borrow_mut();
                let reading = readings[(*count).min(readings.len() - 1)];
                *count += 1;
                reading
            },
            |pause| sleeps.push(pause),
            bound,
            step,
        );
        (answer, reads.into_inner(), sleeps)
    }

    #[test]
    fn a_slideshow_that_reads_off_at_once_is_not_waited_for() {
        let (answer, reads, sleeps) = settle_over(&[Some(false)], SETTLE_BOUND, SETTLE_STEP);
        assert_eq!(answer, Ok(Duration::ZERO));
        assert_eq!(reads, 1);
        assert!(sleeps.is_empty());
    }

    #[test]
    fn a_slideshow_ended_with_the_kind_left_at_slideshow_reads_off() {
        // DESK-09 human-verify run, Windows Settings closed: a slideshow made in Settings read kind 2, DSS_ENABLED |
        // DSS_SLIDESHOW and one image; the per-monitor set emptied the shell's slideshow at once and cleared
        // DSS_SLIDESHOW within 3.9 s, while BackgroundType stayed 2 until the Settings page was opened.
        let running = reading(Some(2), Some(3), Some(1));
        let just_set = reading(Some(2), Some(3), Some(0));
        let ended = reading(Some(2), Some(1), Some(0));
        let settings_opened = reading(Some(0), Some(1), Some(0));
        assert_eq!(running.active(), Some(true));
        assert_eq!(just_set.active(), Some(true), "DSS_SLIDESHOW still set: waited for");
        assert_eq!(
            ended.active(),
            Some(false),
            "the shell holds no slideshow: off, whatever the kind says"
        );
        assert!(ended.kind_stale());
        assert_eq!(settings_opened.active(), Some(false));
        assert!(!settings_opened.kind_stale() && !running.kind_stale());
        // The check after the sets passes on the run's readings, once DSS_SLIDESHOW is cleared...
        let readings = [just_set, just_set, ended];
        let (answer, reads, _) = settle_over(&readings.map(SlideshowReading::active), SETTLE_BOUND, SETTLE_STEP);
        assert_eq!(answer, Ok(SETTLE_STEP * 2));
        assert_eq!(reads, 3);
        // ...where the kind alone, the check of b8b1bda1 and of the legacy `GetModeRegistry`, still said slideshow at the
        // bound, refused the toggle and made every later toggle find the same slideshow again.
        let by_kind = readings.map(|reading| reading.kind.map(|kind| kind == 2));
        let (answer, _, _) = settle_over(&by_kind, SETTLE_BOUND, SETTLE_STEP);
        assert_eq!(answer, Err(SETTLE_BOUND));
    }

    #[test]
    fn the_shell_decides_and_the_kind_only_rules_a_slideshow_out() {
        // Any kind other than slideshow is none, whatever the shell says: Spotlight, a picture or a colour is never
        // turned off (the legacy check read the kind alone).
        for kind in [0, 1, 3] {
            assert_eq!(reading(Some(kind), Some(3), Some(5)).active(), Some(false), "{kind}");
        }
        // A static picture as the shell reports it: DSS_ENABLED only, no slideshow images.
        assert_eq!(reading(Some(0), Some(1), Some(0)).active(), Some(false));
        // Either answer of the shell is enough for a slideshow (05-18: an API-made slideshow read DSS_ENABLED only).
        assert_eq!(reading(Some(2), Some(1), Some(4)).active(), Some(true));
        assert_eq!(reading(Some(2), Some(3), None).active(), Some(true));
        assert_eq!(reading(Some(2), None, Some(1)).active(), Some(true));
        // One readable answer of the shell saying none is none.
        assert_eq!(reading(Some(2), Some(1), None).active(), Some(false));
        assert_eq!(reading(Some(2), None, Some(0)).active(), Some(false));
        // The shell cannot be read: the kind decides alone, as the legacy check did.
        assert_eq!(reading(Some(2), None, None).active(), Some(true));
        assert!(!reading(Some(2), None, None).kind_stale());
        // The kind cannot be read: the shell decides alone.
        assert_eq!(reading(None, Some(3), Some(0)).active(), Some(true));
        assert_eq!(reading(None, Some(1), Some(0)).active(), Some(false));
        // Nothing can be read: unknown, and nothing is written ([`slideshow_to_disable`]).
        assert_eq!(reading(None, None, None).active(), None);
        assert!(!slideshow_to_disable(reading(None, None, None).active()));
    }

    #[test]
    fn a_state_that_reads_off_late_is_waited_for_and_passes() {
        // DESK-09: 32 ms after the set the shell still said "slideshow", seconds after it "picture".
        let late = [Some(true), Some(true), Some(true), Some(false)];
        let step = Duration::from_millis(100);
        let (answer, reads, sleeps) = settle_over(&late, settle_bound(true), step);
        assert_eq!(answer, Ok(step * 3));
        assert_eq!(reads, 4);
        assert_eq!(sleeps, vec![step; 3]);
        // The check made at once, the only one before the fix (05-18 W2), fails on the same readings.
        let (answer, reads, _) = settle_over(&late, Duration::ZERO, step);
        assert_eq!(answer, Err(Duration::ZERO));
        assert_eq!(reads, 1);
    }

    #[test]
    fn a_slideshow_that_still_reads_on_at_the_bound_fails_after_the_bound_and_no_later() {
        let bound = Duration::from_millis(500);
        let step = Duration::from_millis(100);
        let (answer, reads, sleeps) = settle_over(&[Some(true)], bound, step);
        assert_eq!(answer, Err(bound));
        // One read at once and one after each of the five steps.
        assert_eq!(reads, 6);
        assert_eq!(sleeps.iter().sum::<Duration>(), bound);
        // The bound of the real call is a few seconds: long enough for the shell's write, short enough for a toggle.
        assert!(SETTLE_BOUND >= Duration::from_secs(3) && SETTLE_BOUND <= Duration::from_secs(10));
        assert!(SETTLE_STEP > Duration::ZERO && SETTLE_STEP < SETTLE_BOUND);
    }

    #[test]
    fn a_state_that_can_no_longer_be_read_counts_as_off() {
        let (answer, reads, _) = settle_over(&[Some(true), None], SETTLE_BOUND, SETTLE_STEP);
        assert_eq!(answer, Ok(SETTLE_STEP));
        assert_eq!(reads, 2);
    }

    #[test]
    fn with_nothing_set_the_state_is_read_once() {
        // No monitor was set again: there is nothing to wait for.
        assert_eq!(settle_bound(true), SETTLE_BOUND);
        assert_eq!(settle_bound(false), Duration::ZERO);
        let (answer, reads, sleeps) = settle_over(&[Some(true)], settle_bound(false), SETTLE_STEP);
        assert_eq!(answer, Err(Duration::ZERO));
        assert_eq!(reads, 1);
        assert!(sleeps.is_empty());
        let (answer, reads, _) = settle_over(&[Some(true)], SETTLE_BOUND, Duration::ZERO);
        assert_eq!(answer, Err(Duration::ZERO), "a zero step never loops");
        assert_eq!(reads, 1);
    }

    #[test]
    fn only_the_slideshow_bit_of_the_status_says_a_slideshow_is_set() {
        // 1 is DSS_ENABLED (slideshows are allowed), 4 is DSS_DISABLED_BY_REMOTE_SESSION: a static desktop reports them.
        for state in [0, 1, 4, 5] {
            assert!(!status_is_slideshow(state), "{state}");
        }
        // 2 is DSS_SLIDESHOW: a slideshow is set.
        for state in [2, 3] {
            assert!(status_is_slideshow(state), "{state}");
        }
    }

    #[test]
    fn only_a_slideshow_that_is_known_to_be_active_is_turned_off() {
        assert!(slideshow_to_disable(Some(true)));
        assert!(!slideshow_to_disable(Some(false)));
        assert!(!slideshow_to_disable(None), "an unknown state writes nothing");
    }

    #[test]
    fn only_a_monitor_whose_rectangle_has_an_area_is_attached() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // Attached: the primary monitor, and one to the left of and above it (negative coordinates).
        assert!(is_attached(Some(rect(0, 0, 1920, 1080))));
        assert!(is_attached(Some(rect(-2560, -1440, 0, 0))));
        // Detached by error: the call failed.
        assert!(!is_attached(None));
        // Detached by the empty rectangle: the call answered S_FALSE and left the rectangle zeroed.
        assert!(!is_attached(Some(RECT::default())));
        assert!(!is_attached(Some(rect(1920, 0, 1920, 1080))), "no width");
        assert!(!is_attached(Some(rect(0, 1080, 1920, 1080))), "no height");

        // A list with only detached monitors in it is not "no monitor"; an empty list and a mixed one are what they say.
        let only_detached = Listed {
            paths: Vec::new(),
            detached: 1,
        };
        assert!(only_detached.none_attached());
        assert!(!Listed::default().none_attached());
        let mixed = Listed {
            paths: vec!["m-a".to_owned()],
            detached: 1,
        };
        assert!(!mixed.none_attached());
    }

    /// The shell's monitor list on the real desktop: how many monitors it lists as attached and how many are left out as
    /// detached. Reads only (the count, the paths and the rectangles), and prints counts only: a monitor path names the
    /// user's hardware.
    #[test]
    #[ignore = "reads the real shell's monitor list; run by hand on Windows"]
    #[allow(clippy::print_stdout, reason = "the probe's reading is quoted in the plan summary")]
    fn os_wallpaper_probe_counts_listed_and_left_out_monitors() {
        let _com = Com::enter().expect("COM can be entered");
        let desktop = desktop().expect("the shell's desktop wallpaper object");
        let listed = listed(&desktop).expect("the shell's monitor list can be read");
        println!(
            "os wallpaper probe: listed={} left_out={}",
            listed.paths.len(),
            listed.detached
        );
        assert!(!listed.none_attached(), "at least one monitor is attached");
    }

    /// The fallback read of `wallpapers` on the real desktop: one `SPI_GETDESKWALLPAPER` call, which changes nothing. It
    /// prints nothing, because the answer is a path of the user.
    #[test]
    #[ignore = "reads the real desktop picture path; run by hand on Windows"]
    fn the_old_call_reads_the_one_picture_of_every_monitor() {
        let picture = picture_from_parameters().expect("SPI_GETDESKWALLPAPER answers");
        assert!(picture.as_os_str().len() <= 260);
    }
}
