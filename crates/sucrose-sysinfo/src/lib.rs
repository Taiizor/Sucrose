//! System data for web wallpapers (the Network group included): one provider per payload group of the legacy app, each returning the group as a JSON
//! object with the legacy keys and value types (docs/legacy/services.md section 1.2). The service's data hub calls a
//! provider only while a running page needs its group (D-24, D-008). Per-OS code lives inside the providers behind
//! `cfg`; what an OS cannot give is [`SysInfoError::Unsupported`], never a faked value (D-002).

// D-039: this crate is a platform-provider crate like sucrose-platform (D-011): the providers call OS APIs, and each
// unsafe block carries a SAFETY comment, which clippy enforces. `sucrose-core` stays free of OS code.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

mod audio;
mod date;
mod graphic;
#[cfg(target_os = "macos")]
mod mac_registry;
#[cfg(target_os = "macos")]
mod mac_sysctl;
mod media;
mod memory;
mod network;
mod power;
mod process_watch;
mod processor;
mod storage;
pub mod storage_units;
pub mod visualizer;
mod wmi_info;

use serde_json::Value;

pub use audio::{AudioCapture, audio_capture_left, audio_silent_with, audio_unavailable, audio_unavailable_with};
#[cfg(target_os = "macos")]
pub use audio::{DEVICE_UID_PREFIX, ProcessSound, process_sound};
pub use date::date_snapshot;
pub use graphic::{GraphicSampler, GraphicTarget, graphic_unavailable, resolve_adapter, vendor_name};
pub use media::{MediaSession, THUMBNAIL_TEXT_MAX, media_unavailable};
pub use memory::{memory_snapshot, memory_unavailable};
pub use network::{
    HOSTS, NetworkReading, PING_EVERY, PING_TIMEOUT_MS, PingBackend, PingReading, PingSend, Pinger,
    SAMPLER_FINDS_ADAPTER, ThroughputSampler, adapters, fallback, host_address, network_snapshot, network_unavailable,
    resolve_network_adapter, split_multi_sz, status_name,
};
#[cfg(target_os = "macos")]
pub use network::{IcmpBackend, adapter_counters};
pub use power::{
    BatteryRow, PowerPlan, PowerSources, PowerStatus, battery_snapshot, battery_unavailable, energy_saver_state,
    power_status, read_power_sources,
};
pub use process_watch::ProcessWatch;
pub use processor::{ProcessorSampler, processor_unavailable};
pub use storage::{DiskThroughput, DriveRow, StorageReadings, StorageSampler, storage_snapshot, storage_unavailable};
pub use wmi_info::{
    DeviceLists, bios_snapshot, bios_unavailable, device_lists, motherboard_snapshot, motherboard_unavailable,
};

/// A single-precision figure as a JSON number. The legacy payload holds C# `float` values, which Newtonsoft writes as the
/// shortest text that reads back as the same float (`12.345678`, not the `f64` expansion of it); a figure that is not
/// finite becomes 0, because JSON has no such number.
pub(crate) fn float(value: f32) -> Value {
    let shortest: f64 = value.to_string().parse().unwrap_or(0.0);
    Value::from(if shortest.is_finite() { shortest } else { 0.0 })
}

/// The port of this Mac, asked for once: every call of `mach_host_self` adds a reference to it.
#[cfg(target_os = "macos")]
pub(crate) fn mach_host() -> libc::host_t {
    static HOST: std::sync::LazyLock<libc::host_t> = std::sync::LazyLock::new(|| {
        // SAFETY: no preconditions; it gives this task a send right to its host.
        unsafe { mach2::mach_init::mach_host_self() }
    });

    *HOST
}

/// One line of a passing macOS test in the log of CI: straight to the handle of stderr, because the harness keeps what a
/// passing test prints and the step "Test" runs without `--nocapture`.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn report(line: std::fmt::Arguments<'_>) {
    use std::io::Write as _;

    writeln!(std::io::stderr(), "{line}").expect("stderr is writable");
}

/// Why a group of system data could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SysInfoError {
    /// This OS (or this build) has no provider for the data.
    #[error("{0} is not available on this OS")]
    Unsupported(&'static str),
    /// The OS refused the call.
    #[error("{call} failed: {message}")]
    Os {
        /// The OS call that failed.
        call: &'static str,
        /// What the OS said.
        message: String,
    },
}
