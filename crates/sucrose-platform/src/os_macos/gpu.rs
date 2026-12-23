//! The Mac's GPUs as Metal lists them (D-16). The devices are read, described and released inside one call: no device
//! object is kept.

use std::sync::OnceLock;

use objc2::{rc::autoreleasepool, runtime::ProtocolObject};
use objc2_metal::{MTLCopyAllDevices, MTLCreateSystemDefaultDevice, MTLDevice};

use crate::{
    GpuAdapter, GpuPreference, GpuPreferenceChange, PlatformError,
    gpu_mac::{Device, adapter_of, has_two_built_in_gpus},
};

/// Why a Mac without two built-in GPUs has no GPU preference, as the service logs it.
pub(super) const NO_CHOICE_REASON: &str = "one GPU";

fn describe(device: &ProtocolObject<dyn MTLDevice>) -> Device {
    Device {
        name: device.name().to_string(),
        registry_id: device.registryID(),
        memory_bytes: device.recommendedMaxWorkingSetSize(),
        low_power: device.isLowPower(),
        removable: device.isRemovable(),
        headless: device.isHeadless(),
    }
}

fn devices() -> Vec<Device> {
    autoreleasepool(|_| {
        let listed = MTLCopyAllDevices();
        (0..listed.count())
            .map(|index| describe(&listed.objectAtIndex(index)))
            .collect()
    })
}

pub(super) fn gpu_adapters() -> Vec<GpuAdapter> {
    devices().iter().map(adapter_of).collect()
}

pub(super) fn default_gpu_adapter() -> Option<GpuAdapter> {
    autoreleasepool(|_| MTLCreateSystemDefaultDevice().map(|device| adapter_of(&describe(&device))))
}

/// Whether there is a GPU to choose. Read once: the capabilities are asked for often, and built-in GPUs do not change.
/// No Mac with Apple silicon has two built-in GPUs, so Metal is not asked there: the service reads the capabilities at
/// every start, and listing the devices loads Metal and the GPU's driver.
pub(super) fn has_gpu_choice() -> bool {
    if cfg!(target_arch = "aarch64") {
        return false;
    }
    static CHOICE: OnceLock<bool> = OnceLock::new();
    *CHOICE.get_or_init(|| {
        let devices = devices();
        for device in &devices {
            tracing::debug!(
                name = %device.name,
                low_power = device.low_power,
                removable = device.removable,
                headless = device.headless,
                "Metal device"
            );
        }
        has_two_built_in_gpus(&devices)
    })
}

/// There is nothing to write on macOS: an app whose Info.plist does not allow automatic graphics switching stays on the
/// discrete GPU, so high performance is already so, and the other preferences are the system's to decide.
pub(super) fn set_gpu_preference(preference: GpuPreference) -> Result<GpuPreferenceChange, PlatformError> {
    if !has_gpu_choice() {
        return Err(PlatformError::Unsupported("GPU preference"));
    }
    match preference {
        GpuPreference::HighPerformance => Ok(GpuPreferenceChange::Unchanged),
        GpuPreference::Default | GpuPreference::PowerSaving => Err(PlatformError::Failed {
            context: "GPU preference",
            message: "macOS decides which GPU an app uses".to_owned(),
        }),
    }
}
