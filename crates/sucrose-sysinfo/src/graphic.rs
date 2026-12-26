//! The Graphic group: the legacy `GetGraphicInfo` object, and the load of one graphics adapter that the Graphic rule
//! reads, clamped to a percentage, with the running minimum and maximum the legacy code keeps. On Windows the load is
//! the PDH counter `GPU Engine\Utilization Percentage`, summed over the 3D engines of the adapter (the instances whose
//! name ends in `engtype_3D` and contains the adapter's LUID); the instance list is read again on every sample, so a
//! process that starts using the GPU is counted. On macOS it is what the adapter's driver reports for the whole device
//! in the `PerformanceStatistics` of its IOKit accelerator, so it is not the 3D engines alone, and a driver that
//! reports none gives no load.

use serde_json::{Value, json};

use crate::{SysInfoError, float};

/// The vendor id of Apple's GPUs.
const VENDOR_APPLE: u32 = 0x106B;
/// The PCI vendor id of AMD.
const VENDOR_AMD: u32 = 0x1002;
/// The PCI vendor id of Intel.
const VENDOR_INTEL: u32 = 0x8086;
/// The PCI vendor id of NVIDIA.
const VENDOR_NVIDIA: u32 = 0x10DE;
/// The PCI vendor id of Microsoft, which the software renderer (WARP, Basic Render Driver) reports.
pub const VENDOR_MICROSOFT: u32 = 0x1414;

/// The suffix of a GPU Engine instance that belongs to a 3D engine.
#[cfg(any(windows, test))]
const ENGINE_3D: &str = "engtype_3d";

/// A graphics adapter as the load and the payload need it: what the OS calls it, the LUID in the form PDH uses in its
/// instance names and the PCI vendor id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphicTarget {
    /// The adapter's description, as stored in `GraphicAdapter`.
    pub name: String,
    /// The LUID in the PDH form (`0x00000000_0x0000A1B2`).
    pub luid: String,
    /// The PCI vendor id.
    pub vendor_id: u32,
}

/// The `Manufacturer` text of a vendor id: AMD, Apple, Intel, NVIDIA, Microsoft, else Unknown.
#[must_use]
pub fn vendor_name(vendor_id: u32) -> &'static str {
    match vendor_id {
        VENDOR_AMD => "AMD",
        VENDOR_APPLE => "Apple",
        VENDOR_INTEL => "Intel",
        VENDOR_NVIDIA => "NVIDIA",
        VENDOR_MICROSOFT => "Microsoft",
        _ => "Unknown",
    }
}

/// The adapter that is measured: the stored one when the machine has an adapter of that name, else the first adapter
/// that is not Microsoft's software renderer (the legacy auto-fill, which saves the choice). The flag is true when the
/// stored name was empty or unknown, so the choice has to be saved. `None` when there is no adapter to measure.
#[must_use]
pub fn resolve_adapter(stored: &str, adapters: &[GraphicTarget]) -> Option<(GraphicTarget, bool)> {
    if let Some(found) = adapters.iter().find(|adapter| adapter.name == stored) {
        return Some((found.clone(), false));
    }
    adapters
        .iter()
        .find(|adapter| adapter.vendor_id != VENDOR_MICROSOFT)
        .map(|adapter| (adapter.clone(), true))
}

/// Whether `instance` is a 3D engine instance of the adapter with `luid` (both compared ignoring ASCII case).
#[cfg(any(windows, test))]
fn is_3d_of(instance: &str, luid: &str) -> bool {
    let instance = instance.to_ascii_lowercase();
    instance.ends_with(ENGINE_3D) && instance.contains(&luid.to_ascii_lowercase())
}

/// The load of the adapter with `luid`: the sum of the values of its 3D engine instances, clamped to 0..=100.
/// Instances of other adapters and of other engine types do not count; no matching instance is a load of 0.
#[cfg(any(windows, test))]
pub(crate) fn summed_load<S: AsRef<str>>(instances: impl IntoIterator<Item = (S, f64)>, luid: &str) -> f32 {
    let total: f64 = instances
        .into_iter()
        .filter(|(name, value)| value.is_finite() && is_3d_of(name.as_ref(), luid))
        .map(|(_, value)| value)
        .sum();
    (total as f32).clamp(0.0, 100.0)
}

/// The registry id in the LUID text of an adapter as macOS lists it: the id of the Metal device in the PDH form, high
/// part first (`os_macos/gpu.rs` and `gpu_mac.rs` of sucrose-platform). `None` for any other text.
#[cfg(any(target_os = "macos", test))]
fn registry_id(luid: &str) -> Option<u64> {
    let half = |text: &str| {
        let digits = text.strip_prefix("0x")?;
        // Checked here because `from_str_radix` also takes a sign.
        let eight = digits.len() == 8 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
        eight.then(|| u32::from_str_radix(digits, 16).ok()).flatten()
    };
    let (high, low) = luid.split_once('_')?;
    Some(u64::from(half(high)?) << 32 | u64::from(half(low)?))
}

/// The names a macOS GPU driver publishes its load under, in `PerformanceStatistics`, the first one there is taken:
/// Stats (exelban/stats, `Modules/GPU/reader.swift`) reads "Device Utilization %" and then "GPU Activity(%)" (older AMD
/// and Intel drivers), fastfetch (`detection/gpu/gpu_apple.c`) the first, and sysinfo (`unix/apple/gpu.rs`) the first and
/// then "Device Utilization". Apple documents none of them.
#[cfg(any(target_os = "macos", test))]
const UTILIZATION_KEYS: [&str; 3] = ["Device Utilization %", "Device Utilization", "GPU Activity(%)"];

/// The load among the numbers a driver publishes in `PerformanceStatistics`, which `number` reads by name.
#[cfg(any(target_os = "macos", test))]
fn utilization(number: &dyn Fn(&str) -> Option<i64>) -> Option<f32> {
    let percent = UTILIZATION_KEYS.iter().find_map(|key| number(key))?;
    // 0 to 100 is held exactly by a single-precision number.
    Some(percent.clamp(0, 100) as f32)
}

/// Keeps the figures between samples and writes the legacy object.
#[derive(Debug, Clone)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct Tracker {
    name: String,
    manufacturer: &'static str,
    state: bool,
    now: f32,
    max: f32,
    min: f32,
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
impl Tracker {
    /// The legacy initial figures: nothing sampled, the minimum at 100, the name and manufacturer of the adapter when it
    /// is known.
    pub(crate) fn new(target: Option<&GraphicTarget>) -> Self {
        Self {
            name: target.map(|target| target.name.clone()).unwrap_or_default(),
            manufacturer: target.map_or("", |target| vendor_name(target.vendor_id)),
            state: false,
            now: 0.0,
            max: 0.0,
            min: 100.0,
        }
    }

    /// Takes one sample: `State` becomes true, `Max` and `Min` follow the running extremes of `Now`.
    pub(crate) fn record(&mut self, now: f32) {
        self.state = true;
        self.now = now.clamp(0.0, 100.0);
        self.max = self.now.max(self.max).clamp(0.0, 100.0);
        self.min = self.now.min(self.min).clamp(0.0, 100.0);
    }

    /// Takes a reading that may have failed: without a load the figures go back to the initial ones and `State` to false,
    /// so that a page is not shown the last load of a GPU that is gone.
    #[cfg(any(target_os = "macos", test))]
    fn record_or_reset(&mut self, load: Option<f32>) {
        match load {
            Some(load) => self.record(load),
            None => {
                *self = Self {
                    name: std::mem::take(&mut self.name),
                    manufacturer: self.manufacturer,
                    ..Self::new(None)
                }
            }
        }
    }

    /// The legacy object: the keys in the order of `Data.cs`.
    pub(crate) fn payload(&self) -> Value {
        json!({
            "Max": float(self.max),
            "Min": float(self.min),
            "Now": float(self.now),
            "Name": self.name,
            "State": self.state,
            "Manufacturer": self.manufacturer
        })
    }
}

/// The Graphic group of the legacy default, which a page sees while the counters cannot be read: `State` false, empty
/// text, nothing sampled, the minimum at 100.
#[must_use]
pub fn graphic_unavailable() -> Value {
    Tracker::new(None).payload()
}

/// Reads the load of one graphics adapter. It opens a PDH query and keeps the running figures, so it exists only while an
/// armed rule or a page needs the load (D-24) and closes its query when dropped.
#[cfg(windows)]
pub struct GraphicSampler {
    target: GraphicTarget,
    query: crate::processor::pdh::Query,
    counter: crate::processor::pdh::Counter,
    tracker: Tracker,
    /// When the query last collected; rate counters give nothing useful for two collections a few milliseconds apart.
    collected: std::time::Instant,
    last: f32,
    /// How many 3D engine instances of the adapter the last reading counted.
    instances: usize,
}

#[cfg(windows)]
impl GraphicSampler {
    /// The shortest time between two real readings.
    const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

    /// Opens the wildcard counter of every GPU engine and takes the first collection, which only primes the rate counters.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH cannot open the query or does not know the GPU Engine counter (a machine without
    /// WDDM 2 drivers).
    pub fn new(luid: &str, name: &str, vendor_id: u32) -> Result<Self, SysInfoError> {
        let query = crate::processor::pdh::Query::open()?;
        let counter = query.add(r"\GPU Engine(*)\Utilization Percentage")?;
        query.collect()?;
        let target = GraphicTarget {
            name: name.to_owned(),
            luid: luid.to_owned(),
            vendor_id,
        };
        Ok(Self {
            tracker: Tracker::new(Some(&target)),
            target,
            query,
            counter,
            collected: std::time::Instant::now(),
            last: 0.0,
            instances: 0,
        })
    }

    /// The adapter this sampler measures.
    #[must_use]
    pub fn target(&self) -> &GraphicTarget {
        &self.target
    }

    /// How many 3D engine instances of the adapter the last reading counted.
    #[must_use]
    pub fn instances(&self) -> usize {
        self.instances
    }

    /// The load of the adapter in percent, 0..=100. Called again within a quarter of a second it returns the last one.
    /// The instances of the counter are read again by every collection, so a process that began using the GPU since the
    /// last reading is counted.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH cannot collect or gives no instance list.
    pub fn load(&mut self) -> Result<f32, SysInfoError> {
        if self.collected.elapsed() < Self::MIN_INTERVAL {
            return Ok(self.last);
        }
        self.query.collect()?;
        self.collected = std::time::Instant::now();
        let Some(values) = self.query.array(self.counter) else {
            return Err(SysInfoError::Os {
                call: "PdhGetFormattedCounterArray",
                message: "no instance list".to_owned(),
            });
        };
        self.instances = values
            .iter()
            .filter(|(name, _)| is_3d_of(name, &self.target.luid))
            .count();
        self.last = summed_load(values, &self.target.luid);
        Ok(self.last)
    }

    /// Takes a reading and returns the group. A reading that fails keeps the figures it has.
    pub fn sample(&mut self) -> Value {
        if let Ok(load) = self.load() {
            self.tracker.record(load);
        }
        self.tracker.payload()
    }
}

/// Reads the load of one graphics adapter. It holds the adapter's IOKit accelerator and the running figures, so it
/// exists only while an armed rule or a page needs the load (D-24) and releases the accelerator when dropped.
#[cfg(target_os = "macos")]
pub struct GraphicSampler {
    target: GraphicTarget,
    accelerator: crate::mac_registry::Entry,
    tracker: Tracker,
}

#[cfg(target_os = "macos")]
impl GraphicSampler {
    /// Takes the accelerator of the adapter: the `IOAccelerator` service whose registry entry id is the one in `luid`
    /// (the Metal device's registry id), else the only accelerator there is.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when no accelerator has the id and there is not exactly one.
    pub fn new(luid: &str, name: &str, vendor_id: u32) -> Result<Self, SysInfoError> {
        let mut accelerators = crate::mac_registry::services(c"IOAccelerator");
        let found =
            registry_id(luid).and_then(|wanted| accelerators.iter().position(|entry| entry.id() == Some(wanted)));
        let index = match found {
            Some(index) => index,
            None if accelerators.len() == 1 => 0,
            None => {
                return Err(SysInfoError::Os {
                    call: "IOServiceGetMatchingServices",
                    message: "no accelerator matches the adapter".to_owned(),
                });
            }
        };
        let target = GraphicTarget {
            name: name.to_owned(),
            luid: luid.to_owned(),
            vendor_id,
        };
        Ok(Self {
            tracker: Tracker::new(Some(&target)),
            target,
            accelerator: accelerators.swap_remove(index),
        })
    }

    /// The adapter this sampler measures.
    #[must_use]
    pub fn target(&self) -> &GraphicTarget {
        &self.target
    }

    /// How many sources the load is read from: the one accelerator.
    #[must_use]
    pub fn instances(&self) -> usize {
        1
    }

    /// The load of the adapter in percent, 0..=100, as its driver reports it now. The first reading is a load already.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when the GPU is gone, and when its driver publishes no statistics or none of the names a load
    /// has.
    pub fn load(&mut self) -> Result<f32, SysInfoError> {
        let failed = |message: &str| SysInfoError::Os {
            call: "IORegistryEntryCreateCFProperty",
            message: message.to_owned(),
        };
        // An external GPU that was unplugged: its entry would still answer with the last statistics it had.
        if !self.accelerator.is_attached() {
            return Err(failed("the graphics adapter is gone"));
        }
        // Apart from a driver without a load, so that a test can tell the entry of a GPU from another one.
        let statistics = self
            .accelerator
            .dictionary("PerformanceStatistics")
            .ok_or_else(|| failed("the driver publishes no statistics"))?;
        utilization(&|key| statistics.number(key)).ok_or_else(|| failed("the driver reports no utilization"))
    }

    /// Takes a reading and returns the group. A reading that fails, as after an external GPU was unplugged, leaves `State`
    /// false and the figures at their start.
    pub fn sample(&mut self) -> Value {
        let load = self.load().ok();
        self.tracker.record_or_reset(load);
        self.tracker.payload()
    }
}

/// Reads the load of one graphics adapter (not available on this OS).
#[cfg(not(any(windows, target_os = "macos")))]
pub struct GraphicSampler {
    target: GraphicTarget,
}

#[cfg(not(any(windows, target_os = "macos")))]
impl GraphicSampler {
    /// Opens the counters.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn new(luid: &str, name: &str, vendor_id: u32) -> Result<Self, SysInfoError> {
        let _ = (luid, name, vendor_id);
        Err(SysInfoError::Unsupported("the GPU engine counters"))
    }

    /// The adapter this sampler measures.
    #[must_use]
    pub fn target(&self) -> &GraphicTarget {
        &self.target
    }

    /// How many 3D engine instances were counted; never any here.
    #[must_use]
    pub fn instances(&self) -> usize {
        0
    }

    /// The load of the adapter.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn load(&mut self) -> Result<f32, SysInfoError> {
        Err(SysInfoError::Unsupported("the GPU engine counters"))
    }

    /// The group with the latest figures.
    pub fn sample(&mut self) -> Value {
        graphic_unavailable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LUID: &str = "0x00000000_0x0000A1B2";

    fn target(name: &str, vendor_id: u32) -> GraphicTarget {
        GraphicTarget {
            name: name.to_owned(),
            luid: LUID.to_owned(),
            vendor_id,
        }
    }

    fn instance(luid: &str, engine: &str) -> String {
        format!("pid_4_luid_{luid}_phys_0_eng_0_engtype_{engine}")
    }

    #[test]
    fn graphic_load_sums_the_3d_instances_of_the_adapter() {
        let values = [
            (instance(LUID, "3D"), 10.0),
            (instance(LUID, "3D"), 25.5),
            (instance(LUID, "VideoDecode"), 40.0),
            (instance("0x00000000_0x0000FFFF", "3D"), 30.0),
        ];

        assert_eq!(summed_load(values, LUID), 35.5);
    }

    #[test]
    fn graphic_load_compares_the_luid_and_the_engine_type_ignoring_case() {
        let values = [(instance(&LUID.to_ascii_lowercase(), "3d"), 12.0)];

        assert_eq!(summed_load(values, LUID), 12.0);
    }

    #[test]
    fn graphic_load_is_clamped_and_skips_figures_that_are_not_numbers() {
        let values = [
            (instance(LUID, "3D"), 80.0),
            (instance(LUID, "3D"), 70.0),
            (instance(LUID, "3D"), f64::NAN),
        ];
        assert_eq!(summed_load(values, LUID), 100.0);
        assert_eq!(summed_load([(instance(LUID, "3D"), -5.0)], LUID), 0.0);
    }

    #[test]
    fn graphic_load_of_an_adapter_without_3d_instances_is_zero() {
        assert_eq!(summed_load(Vec::<(String, f64)>::new(), LUID), 0.0);
        assert_eq!(summed_load([(instance(LUID, "Copy"), 50.0)], LUID), 0.0);
    }

    #[test]
    fn graphic_the_stored_adapter_is_kept_when_the_machine_has_it() {
        let adapters = [
            target("Basic Render", VENDOR_MICROSOFT),
            target("Real GPU", VENDOR_NVIDIA),
        ];

        let (chosen, replaced) = resolve_adapter("Basic Render", &adapters).expect("an adapter");

        assert_eq!(chosen.name, "Basic Render");
        assert!(!replaced);
    }

    #[test]
    fn graphic_an_empty_or_unknown_stored_adapter_is_replaced_by_the_first_hardware_adapter() {
        let adapters = [
            target("Basic Render", VENDOR_MICROSOFT),
            target("Real GPU", VENDOR_NVIDIA),
        ];

        for stored in ["", "Gone GPU"] {
            let (chosen, replaced) = resolve_adapter(stored, &adapters).expect("an adapter");
            assert_eq!(chosen.name, "Real GPU", "stored {stored:?}");
            assert!(replaced, "stored {stored:?}");
        }
        assert!(resolve_adapter("", &[]).is_none());
        assert!(resolve_adapter("", &[target("Basic Render", VENDOR_MICROSOFT)]).is_none());
    }

    #[test]
    fn graphic_vendor_ids_name_the_manufacturer() {
        assert_eq!(vendor_name(0x1002), "AMD");
        assert_eq!(vendor_name(0x8086), "Intel");
        assert_eq!(vendor_name(0x10DE), "NVIDIA");
        assert_eq!(vendor_name(0x1414), "Microsoft");
        assert_eq!(vendor_name(0x1234), "Unknown");
    }

    #[test]
    fn graphic_the_payload_keeps_the_legacy_order_and_the_running_extremes() {
        let mut tracker = Tracker::new(Some(&target("Real GPU", VENDOR_NVIDIA)));
        let keys = |value: &Value| {
            value
                .as_object()
                .expect("an object")
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };

        let first = tracker.payload();
        assert_eq!(keys(&first), ["Max", "Min", "Now", "Name", "State", "Manufacturer"]);
        assert_eq!(first["State"], false);
        assert_eq!(first["Min"].as_f64(), Some(100.0));
        assert_eq!(first["Name"], "Real GPU");

        tracker.record(40.0);
        tracker.record(10.0);
        tracker.record(25.0);
        let value = tracker.payload();
        assert_eq!(value["State"], true);
        assert_eq!(value["Now"].as_f64(), Some(25.0));
        assert_eq!(value["Max"].as_f64(), Some(40.0));
        assert_eq!(value["Min"].as_f64(), Some(10.0));
        assert_eq!(value["Manufacturer"], "NVIDIA");
    }

    #[test]
    fn a_gpu_that_is_gone_leaves_no_load_behind() {
        let target = target("Real GPU", VENDOR_AMD);
        let mut tracker = Tracker::new(Some(&target));
        let initial = tracker.payload();

        tracker.record_or_reset(Some(40.0));
        assert_eq!(tracker.payload()["Now"].as_f64(), Some(40.0));
        assert_eq!(tracker.payload()["State"], true);

        tracker.record_or_reset(None);
        assert_eq!(
            tracker.payload(),
            initial,
            "State false, and still the name and the maker"
        );

        tracker.record_or_reset(Some(10.0));
        assert_eq!(tracker.payload()["Max"].as_f64(), Some(10.0));
        assert_eq!(tracker.payload()["State"], true);
    }

    /// The adapter the platform lists and the accelerator the load is read from are the same device: with one GPU in a Mac
    /// the sampler would find it without the id too, and a wrong id would show on a Mac with two.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_registry_id_of_every_adapter_is_that_of_an_accelerator() {
        let accelerators: Vec<Option<u64>> = crate::mac_registry::services(c"IOAccelerator")
            .iter()
            .map(crate::mac_registry::Entry::id)
            .collect();
        let adapters = sucrose_platform::current().gpu_adapters();
        crate::report(format_args!(
            "macos system: graphics adapters={} accelerators={}",
            adapters.len(),
            accelerators.len()
        ));
        for adapter in adapters {
            let id = registry_id(&adapter.luid);
            assert!(id.is_some(), "{}: no registry id in {:?}", adapter.name, adapter.luid);
            assert!(
                accelerators.contains(&id),
                "{}: {id:?} is none of {accelerators:?}",
                adapter.name
            );
        }
    }

    #[test]
    fn the_registry_id_is_read_from_the_luid_text() {
        // The form gpu_mac.rs of sucrose-platform writes: the high and the low half, eight hexadecimal digits each.
        for id in [0_u64, 0x0A1B, 0x1_0000_0A1B, u64::MAX] {
            let text = format!("0x{:08X}_0x{:08X}", (id >> 32) as u32, id as u32);
            assert_eq!(registry_id(&text), Some(id), "{text}");
        }
        for text in [
            "",
            "0x00000000",
            "0x00000000_0x0000A1B",
            "0x00000000_0x0000A1B20",
            "00000000_0000A1B2",
            "0x0000000G_0x0000A1B2",
            "0x+0000001_0x0000A1B2",
            "0x00000000_0x0000A1B2_0x00000000",
        ] {
            assert_eq!(registry_id(text), None, "{text:?}");
        }
    }

    #[test]
    fn the_utilization_is_taken_from_the_first_key_a_driver_has() {
        let load = |statistics: &[(&str, i64)]| {
            utilization(&|key| {
                statistics
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| *value)
            })
        };

        let all = [
            ("GPU Activity(%)", 30),
            ("Device Utilization", 20),
            ("Device Utilization %", 10),
        ];
        assert_eq!(load(&all), Some(10.0));
        assert_eq!(load(&all[..2]), Some(20.0));
        assert_eq!(load(&all[..1]), Some(30.0));
        assert_eq!(load(&[("Device Utilization %", 0)]), Some(0.0), "an idle GPU is read");
        assert_eq!(load(&[("Device Utilization %", 250)]), Some(100.0));
        assert_eq!(load(&[("Device Utilization %", -3)]), Some(0.0));
        assert_eq!(load(&[]), None);
        assert_eq!(load(&[("Renderer Utilization %", 50)]), None, "no other key is a load");
    }

    #[test]
    fn an_apple_gpu_names_its_maker() {
        assert_eq!(vendor_name(0x106B), "Apple");
        let value = Tracker::new(Some(&target("Apple GPU", 0x106B))).payload();
        assert_eq!(value["Manufacturer"], "Apple");
    }

    #[test]
    fn graphic_unavailable_is_the_legacy_default() {
        let value = graphic_unavailable();

        assert_eq!(value["State"], false);
        assert_eq!(value["Name"], "");
        assert_eq!(value["Manufacturer"], "");
        assert_eq!(value["Max"].as_f64(), Some(0.0));
        assert_eq!(value["Min"].as_f64(), Some(100.0));
    }

    /// Whether this machine has an adapter the product measures: the one `resolve_adapter` picks from the adapters the
    /// platform lists, as the service does. Only then must the GPU Engine counters open and list instances; the product
    /// never opens them without one, and a GPU-less machine (a CI runner) may not publish them.
    #[cfg(windows)]
    fn measures_an_adapter() -> bool {
        let adapters: Vec<GraphicTarget> = sucrose_platform::current()
            .gpu_adapters()
            .into_iter()
            .map(|adapter| GraphicTarget {
                name: adapter.name,
                luid: adapter.luid,
                vendor_id: adapter.vendor_id,
            })
            .collect();
        resolve_adapter("", &adapters).is_some()
    }

    #[cfg(windows)]
    #[test]
    fn graphic_a_sampler_reads_a_percentage_for_an_adapter_of_this_machine() {
        let measured = measures_an_adapter();
        // An adapter that does not exist reads 0 and never fails: the counter only lists real instances.
        let mut sampler = match GraphicSampler::new("0x00000000_0x00000000", "Test", 0x10DE) {
            Ok(sampler) => sampler,
            Err(error) => {
                assert!(
                    !measured,
                    "the GPU counters open on a machine with an adapter to measure: {error}"
                );
                assert!(matches!(error, SysInfoError::Os { .. }), "{error:?}");
                return;
            }
        };
        std::thread::sleep(std::time::Duration::from_millis(300));
        match sampler.load() {
            Ok(load) => {
                assert!((0.0..=100.0).contains(&load), "{load}");
                assert_eq!(sampler.sample()["State"], true);
            }
            Err(error) => {
                assert!(
                    !measured,
                    "the GPU counters list instances on a machine with an adapter to measure: {error}"
                );
                assert!(matches!(error, SysInfoError::Os { .. }), "{error:?}");
            }
        }
    }
}
