//! What Sucrose makes of the Mac's GPU list, without any OS call, so the tests run on every build host: whether there
//! is a GPU to choose (D-16) and how a Metal device is shown as a [`GpuAdapter`].

use crate::GpuAdapter;

/// What Metal says about one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    /// The device's name, for example the GPU model.
    pub(crate) name: String,
    /// The id of the device's entry in the IOKit registry.
    pub(crate) registry_id: u64,
    /// The recommended largest working set in bytes.
    pub(crate) memory_bytes: u64,
    /// The power saving GPU of a Mac that has two.
    pub(crate) low_power: bool,
    /// An external GPU.
    pub(crate) removable: bool,
    /// No display is attached to it now.
    pub(crate) headless: bool,
}

/// Whether the Mac has a low power GPU and another GPU built in (an Intel Mac with two GPUs, D-16). An external GPU does
/// not count; a GPU that drives no display now does.
pub(crate) fn has_two_built_in_gpus(devices: &[Device]) -> bool {
    let built_in = || devices.iter().filter(|device| !device.removable);
    built_in().any(|device| device.low_power) && built_in().any(|device| !device.low_power)
}

/// The PCI vendor id of the device name, 0 when the name says nothing: Metal gives no id.
pub(crate) fn vendor_of(name: &str) -> u32 {
    if name.contains("Apple") {
        0x106B
    } else if name.contains("Intel") {
        0x8086
    } else if name.contains("AMD") || name.contains("Radeon") {
        0x1002
    } else if name.contains("NVIDIA") {
        0x10DE
    } else {
        0
    }
}

/// The adapter a device is listed as: the registry id stands where Windows has the LUID, in the same text form.
pub(crate) fn adapter_of(device: &Device) -> GpuAdapter {
    GpuAdapter {
        name: device.name.clone(),
        luid: format!(
            "0x{:08X}_0x{:08X}",
            (device.registry_id >> 32) as u32,
            device.registry_id as u32
        ),
        dedicated_video_memory_mb: device.memory_bytes / (1024 * 1024),
        vendor_id: vendor_of(&device.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(name: &str, low_power: bool, removable: bool) -> Device {
        Device {
            name: name.to_owned(),
            registry_id: 0x1_0000_0A1B,
            memory_bytes: 1536 * 1024 * 1024,
            low_power,
            removable,
            headless: false,
        }
    }

    #[test]
    fn an_integrated_and_a_discrete_gpu_make_a_choice() {
        let integrated = Device {
            headless: true,
            ..device("Intel UHD Graphics 630", true, false)
        };
        assert!(integrated.headless, "a GPU that drives no display still counts");
        let discrete = device("AMD Radeon Pro 5500M", false, false);
        assert!(has_two_built_in_gpus(&[integrated.clone(), discrete.clone()]));
        assert!(has_two_built_in_gpus(&[discrete, integrated]));
    }

    #[test]
    fn an_apple_silicon_gpu_makes_none() {
        assert!(!has_two_built_in_gpus(&[]));
        assert!(!has_two_built_in_gpus(&[device("Apple M2", false, false)]));
        assert!(!has_two_built_in_gpus(&[device(
            "Intel Iris Plus Graphics",
            true,
            false
        )]));
        // Two GPUs of which neither saves power leave nothing to choose by the three preferences.
        let pro = device("AMD FirePro D500", false, false);
        assert!(!has_two_built_in_gpus(&[pro.clone(), pro]));
    }

    #[test]
    fn an_external_gpu_makes_none() {
        let integrated = device("Intel Iris Plus Graphics", true, false);
        let external = device("AMD Radeon RX 580", false, true);
        assert!(!has_two_built_in_gpus(&[integrated, external]));
    }

    #[test]
    fn vendors_are_read_from_the_device_name() {
        for (name, vendor) in [
            ("Apple M2 Pro", 0x106B),
            ("Apple Paravirtual device", 0x106B),
            ("Intel(R) UHD Graphics 630", 0x8086),
            ("AMD Radeon Pro 560X", 0x1002),
            ("Radeon RX 580", 0x1002),
            ("NVIDIA GeForce GT 750M", 0x10DE),
            ("Example Graphics", 0),
        ] {
            assert_eq!(vendor_of(name), vendor, "{name}");
        }
        let adapter = adapter_of(&device("AMD Radeon Pro 560X", false, false));
        assert_eq!(
            adapter,
            GpuAdapter {
                name: "AMD Radeon Pro 560X".to_owned(),
                luid: "0x00000001_0x00000A1B".to_owned(),
                dedicated_video_memory_mb: 1536,
                vendor_id: 0x1002,
            }
        );
    }
}
