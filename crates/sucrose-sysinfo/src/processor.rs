//! The Processor group: the legacy `GetProcessorInfo` object. The static fields (name, core and thread counts) come from
//! WMI once on Windows and from `sysctl` on macOS. The load of the whole processor and of each logical processor comes
//! from the PDH counter `Processor\% Processor Time`, on macOS from the tick counters of `host_processor_info`, read once
//! a second, with the running minimum and maximum the legacy code keeps. The legacy counter type and number and the names
//! `Core #n` are the same on both.

use serde_json::{Value, json};

use crate::{SysInfoError, float, wmi_info::ProcessorInfo};

/// The legacy `Type` of every core entry: `PerformanceCounterType.Timer100NsInverse`, the type of the processor time
/// counter, which Newtonsoft writes as its number.
const COUNTER_TYPE: i64 = 557_909_248;
/// The text .NET gives that counter type (`$"{CounterType}"`).
const COUNTER_TYPE_TEXT: &str = "Timer100NsInverse";

/// Keeps the figures between samples and writes the legacy object. The load values are fed in; where they come from is
/// the sampler's business.
#[derive(Debug, Clone)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct Tracker {
    info: ProcessorInfo,
    /// Whether the static fields were read, which is all the legacy `State` means.
    state: bool,
    count: usize,
    counter_type: &'static str,
    now: f32,
    max: f32,
    min: f32,
    /// The latest load of each core by its index, for a core whose counter gives nothing this time.
    last_cores: Vec<(usize, f32)>,
    cores: Vec<Value>,
    cores_now: f32,
    cores_max: f32,
    cores_min: f32,
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
impl Tracker {
    /// The legacy initial figures: nothing sampled, the minimums at 100.
    pub(crate) fn new(info: Option<ProcessorInfo>, count: usize) -> Self {
        Self {
            state: info.is_some(),
            info: info.unwrap_or_default(),
            count,
            counter_type: "",
            now: 0.0,
            max: 0.0,
            min: 100.0,
            last_cores: Vec::new(),
            cores: Vec::new(),
            cores_now: 0.0,
            cores_max: 0.0,
            cores_min: 100.0,
        }
    }

    pub(crate) fn now(&self) -> f32 {
        self.now
    }

    /// The latest load of core `index`, 0 before the first sample.
    pub(crate) fn last_core(&self, index: usize) -> f32 {
        self.last_cores
            .iter()
            .find(|(core, _)| *core == index)
            .map_or(0.0, |(_, load)| *load)
    }

    /// Takes one sample: the load of the whole processor and of each core (index, load), in percent.
    ///
    /// The figures follow the legacy code, quirks included: `Max`/`Min` are the running extremes of `Now`; `CoresNow` is the
    /// highest core; `CoresMax`/`CoresMin` are updated inside the per-core loop with the highest load seen so far in it,
    /// so `CoresMin` follows the first cores rather than the lowest one.
    pub(crate) fn record(&mut self, now: f32, cores: &[(usize, f32)]) {
        self.counter_type = COUNTER_TYPE_TEXT;
        self.now = now.clamp(0.0, 100.0);
        self.max = self.now.max(self.max).clamp(0.0, 100.0);
        self.min = self.now.min(self.min).clamp(0.0, 100.0);

        self.cores_now = 0.0;
        let loads: Vec<(usize, f32)> = cores
            .iter()
            .map(|(index, load)| (*index, load.clamp(0.0, 100.0)))
            .collect();
        for (_, load) in &loads {
            self.cores_now = load.max(self.cores_now).clamp(0.0, 100.0);
            self.cores_max = self.cores_now.max(self.cores_max).clamp(0.0, 100.0);
            self.cores_min = self.cores_now.min(self.cores_min).clamp(0.0, 100.0);
        }
        // `UpdateExtremes` of the legacy code: the highest and the lowest entries are flagged.
        let highest = loads.iter().map(|(_, load)| *load).fold(f32::MIN, f32::max);
        let lowest = loads.iter().map(|(_, load)| *load).fold(f32::MAX, f32::min);
        self.cores = loads
            .iter()
            .map(|(index, load)| {
                json!({
                    "Index": index,
                    "IsMax": *load >= highest,
                    "IsMin": *load <= lowest,
                    "Now": float(*load),
                    "Name": format!("Core #{index}"),
                    "TypeText": COUNTER_TYPE_TEXT,
                    "Type": COUNTER_TYPE
                })
            })
            .collect();
        self.last_cores = loads;
    }

    /// The legacy object: the keys in the order of `Data.cs`.
    pub(crate) fn payload(&self) -> Value {
        json!({
            "Max": float(self.max),
            "Min": float(self.min),
            "Now": float(self.now),
            "Core": self.info.cores,
            "Name": self.info.name,
            "Type": self.counter_type,
            "Cores": self.cores,
            "State": self.state,
            "Thread": self.info.threads,
            "CoresMax": float(self.cores_max),
            "CoresMin": float(self.cores_min),
            "CoresNow": float(self.cores_now),
            "ProcessorCount": self.count
        })
    }
}

/// The ticks of one logical processor as macOS counts them: user, system, idle and nice.
#[cfg(any(target_os = "macos", test))]
type Ticks = [u32; 4];

/// The ticks of one processor between two readings; `None` when a counter stepped back.
///
/// The counters are 32 bits wide and start at 0 again, so each difference is taken by wrapping, and one of half that range
/// or more (248 days of ticks) is a step back. macOS reads a processor's idle time and the time stamp of its idle phase one
/// after the other without a lock (`recount_processor_usage` in XNU's osfmk/kern/recount.c): a processor that wakes up in
/// between is reported without the phase the reading before had counted.
#[cfg(any(target_os = "macos", test))]
fn ticks_between(before: &Ticks, after: &Ticks) -> Option<Ticks> {
    let ticks: Ticks = std::array::from_fn(|state| after[state].wrapping_sub(before[state]));
    ticks.iter().all(|count| *count < 1 << 31).then_some(ticks)
}

/// The load in percent of the processors counted in `before` and `after`, two readings of their ticks: the busy ticks over
/// all ticks between them. A processor whose counter stepped back is left out. `None` when no counter moved.
#[cfg(any(target_os = "macos", test))]
fn load(before: &[Ticks], after: &[Ticks]) -> Option<f32> {
    let (mut busy, mut all) = (0_u64, 0_u64);
    for ticks in before
        .iter()
        .zip(after)
        .filter_map(|(before, after)| ticks_between(before, after))
    {
        let [user, system, idle, nice] = ticks.map(u64::from);
        busy += user + system + nice;
        all += user + system + idle + nice;
    }
    (all > 0).then(|| (busy as f64 * 100.0 / all as f64) as f32)
}

/// The reading the next one is compared with: `after`, but still `before` for a processor whose counter stepped back. The
/// next reading has the missing idle phase again, and compared with `after` it would count that whole phase as one second.
#[cfg(any(target_os = "macos", test))]
fn newest(before: &[Ticks], mut after: Vec<Ticks>) -> Vec<Ticks> {
    for (before, after) in before.iter().zip(&mut after) {
        if ticks_between(before, after).is_none() {
            *after = *before;
        }
    }
    after
}

#[cfg(any(target_os = "macos", test))]
impl Tracker {
    /// Takes one sample from two readings of every core's ticks. A core without new ticks, or with a counter that stepped
    /// back, keeps its last load, and so does the whole processor when no core has new ones.
    pub(crate) fn record_ticks(&mut self, before: &[Ticks], after: &[Ticks]) {
        let cores: Vec<(usize, f32)> = before
            .iter()
            .zip(after)
            .enumerate()
            .map(|(index, (before, after))| {
                let core = load(std::slice::from_ref(before), std::slice::from_ref(after));
                (index, core.unwrap_or_else(|| self.last_core(index)))
            })
            .collect();
        let now = load(before, after).unwrap_or_else(|| self.now());
        self.record(now, &cores);
    }
}

/// The Processor group of the legacy default, which a page sees while the counters cannot be read: `State` false, empty
/// text, nothing sampled, the minimums at 100.
#[must_use]
pub fn processor_unavailable() -> Value {
    Tracker::new(None, 0).payload()
}

#[cfg(windows)]
pub(crate) mod pdh {
    //! A small safe layer over the PDH query API: one query, counters added by their English path (so the names do not
    //! depend on the display language, as the .NET `PerformanceCounter` names do not), closed on drop.

    use windows::{
        Win32::System::Performance::{
            PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_ITEM_W,
            PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
            PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhGetFormattedCounterValue, PdhOpenQueryW,
        },
        core::{HSTRING, PCWSTR},
    };

    use crate::SysInfoError;

    /// `ERROR_SUCCESS` as the PDH functions return it.
    const SUCCESS: u32 = 0;

    fn failed(call: &'static str, status: u32) -> SysInfoError {
        SysInfoError::Os {
            call,
            message: format!("PDH status {status:#010x}"),
        }
    }

    /// An open PDH query; the counters added to it die with it.
    pub(crate) struct Query(PDH_HQUERY);

    // SAFETY: a PDH query handle is not tied to the thread that opened it; it only must not be used by two threads at
    // once, and `Query` is not `Sync` and every use takes `&self` or `&mut` of its single owner.
    unsafe impl Send for Query {}

    /// A counter of a [`Query`]; valid while that query is open.
    #[derive(Clone, Copy)]
    pub(crate) struct Counter(PDH_HCOUNTER);

    // SAFETY: a counter handle is an opaque id of the query it was added to; it is only used through that query, which
    // is itself used by one thread at a time (see `Query`).
    unsafe impl Send for Counter {}

    impl Query {
        pub(crate) fn open() -> Result<Self, SysInfoError> {
            let mut handle = PDH_HQUERY::default();
            // SAFETY: a null data source means the live counters; `handle` is a valid out pointer for the call.
            let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut handle) };
            if status == SUCCESS {
                Ok(Self(handle))
            } else {
                Err(failed("PdhOpenQuery", status))
            }
        }

        pub(crate) fn add(&self, path: &str) -> Result<Counter, SysInfoError> {
            let mut counter = PDH_HCOUNTER::default();
            let path = HSTRING::from(path);
            // SAFETY: `self.0` is an open query, `path` is a NUL-terminated wide string that outlives the call and
            // `counter` is a valid out pointer.
            let status = unsafe { PdhAddEnglishCounterW(self.0, &path, 0, &mut counter) };
            if status == SUCCESS {
                Ok(Counter(counter))
            } else {
                Err(failed("PdhAddEnglishCounter", status))
            }
        }

        /// Takes a sample of every counter of the query. Rate counters need two samples before they give a value.
        pub(crate) fn collect(&self) -> Result<(), SysInfoError> {
            // SAFETY: `self.0` is an open query.
            let status = unsafe { PdhCollectQueryData(self.0) };
            if status == SUCCESS {
                Ok(())
            } else {
                Err(failed("PdhCollectQueryData", status))
            }
        }

        /// The value of `counter` between the last two samples, `None` when PDH has no valid value for it.
        pub(crate) fn value(&self, counter: Counter) -> Option<f64> {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            // SAFETY: `counter` belongs to this open query and `value` is a valid out pointer.
            let status = unsafe { PdhGetFormattedCounterValue(counter.0, PDH_FMT_DOUBLE, None, &mut value) };
            if status != SUCCESS || !matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA) {
                return None;
            }
            // SAFETY: the call succeeded with PDH_FMT_DOUBLE, so the double member is the one that was written.
            Some(unsafe { value.Anonymous.doubleValue })
        }

        /// Every instance of a wildcard `counter` with its value between the last two samples, the instances PDH has a
        /// valid value for. PDH expands the wildcard again on each collection, so an instance that appeared since the last
        /// one is in the list. `None` when PDH gives no list.
        pub(crate) fn array(&self, counter: Counter) -> Option<Vec<(String, f64)>> {
            // The size can grow between the sizing call and the reading call (a new instance), so the pair is retried.
            for _ in 0..3 {
                let mut size = 0_u32;
                let mut count = 0_u32;
                // SAFETY: `counter` belongs to this open query; a null buffer with a zero size asks for the needed size.
                let status =
                    unsafe { PdhGetFormattedCounterArrayW(counter.0, PDH_FMT_DOUBLE, &mut size, &mut count, None) };
                if status == SUCCESS {
                    return Some(Vec::new());
                }
                if status != PDH_MORE_DATA {
                    return None;
                }
                // The items hold doubles, so the buffer is made of 8-byte words to be aligned for them.
                let mut buffer = vec![0_u64; (size as usize).div_ceil(8)];
                let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                // SAFETY: `buffer` is at least `size` bytes, 8-byte aligned, and lives past the call; `size` and
                // `count` are valid out pointers.
                let status = unsafe {
                    PdhGetFormattedCounterArrayW(counter.0, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items))
                };
                if status == PDH_MORE_DATA {
                    continue;
                }
                if status != SUCCESS {
                    return None;
                }
                // SAFETY: the call succeeded, so the buffer starts with `count` initialized items.
                let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
                return Some(
                    items
                        .iter()
                        .filter(|item| matches!(item.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
                        .filter_map(|item| {
                            // SAFETY: the name is a NUL-terminated wide string inside `buffer`, which is alive here.
                            let name = unsafe { item.szName.to_string() }.ok()?;
                            // SAFETY: the call succeeded with PDH_FMT_DOUBLE, so the double member was written.
                            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                            Some((name, value))
                        })
                        .collect(),
                );
            }
            None
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open query that nothing uses after this; closing it releases its counters. The
            // status is ignored: nothing can be done about a failing close.
            let _ = unsafe { PdhCloseQuery(self.0) };
        }
    }
}

/// Reads the processor load. It opens PDH counters and keeps the running figures, so it exists only while a page needs
/// the Processor group (D-24) and closes its query when dropped.
#[cfg(windows)]
pub struct ProcessorSampler {
    query: pdh::Query,
    total: pdh::Counter,
    cores: Vec<(usize, pdh::Counter)>,
    tracker: Tracker,
    /// When the query last collected; rate counters give nothing useful for two collections a few milliseconds apart.
    collected: std::time::Instant,
    /// Why the static fields (WMI) are missing, until a caller has taken it with [`ProcessorSampler::info_error`].
    info_error: Option<SysInfoError>,
}

#[cfg(windows)]
impl ProcessorSampler {
    /// The shortest time between two real samples.
    const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

    /// Opens the counters (the whole processor and one per logical processor), takes the first sample and reads the
    /// static fields from WMI. A core whose counter PDH does not know (a machine with more than 64 logical processors
    /// names its instances differently) is left out of `Cores`; the group stays usable.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH cannot open the query or does not know the counter of the whole processor. A WMI
    /// failure is not an error here: the group then carries `State` false, see [`ProcessorSampler::info_error`].
    pub fn new() -> Result<Self, SysInfoError> {
        let count = std::thread::available_parallelism().map_or(0, std::num::NonZeroUsize::get);
        let query = pdh::Query::open()?;
        let total = query.add(r"\Processor(_Total)\% Processor Time")?;
        let cores: Vec<(usize, pdh::Counter)> = (0..count)
            .filter_map(|index| {
                query
                    .add(&format!(r"\Processor({index})\% Processor Time"))
                    .ok()
                    .map(|counter| (index, counter))
            })
            .collect();
        // The first collection only primes the rate counters, as the first `NextValue()` of the legacy code does.
        query.collect()?;
        let collected = std::time::Instant::now();
        let (info, info_error) = match crate::wmi_info::processor_info() {
            Ok(info) => (Some(info), None),
            Err(error) => (None, Some(error)),
        };
        Ok(Self {
            query,
            total,
            cores,
            tracker: Tracker::new(info, count),
            collected,
            info_error,
        })
    }

    /// The reason the static fields could not be read, once; `None` when they were read or it was taken already.
    pub fn info_error(&mut self) -> Option<SysInfoError> {
        self.info_error.take()
    }

    /// The load of the whole processor at the last sample in percent, 0 before the first one that PDH gave a value for.
    /// The Processor rule reads this instead of the whole group.
    #[must_use]
    pub fn now(&self) -> f32 {
        self.tracker.now()
    }

    /// Takes a sample and returns the group. Called again within a quarter of a second, or when PDH gives no value, it
    /// keeps the figures it has.
    pub fn sample(&mut self) -> Value {
        if self.collected.elapsed() >= Self::MIN_INTERVAL && self.query.collect().is_ok() {
            self.collected = std::time::Instant::now();
            let now = self
                .query
                .value(self.total)
                .map_or_else(|| self.tracker.now(), |load| load as f32);
            let cores: Vec<(usize, f32)> = self
                .cores
                .iter()
                .map(|(index, counter)| {
                    let load = self
                        .query
                        .value(*counter)
                        .map_or_else(|| self.tracker.last_core(*index), |load| load as f32);
                    (*index, load)
                })
                .collect();
            self.tracker.record(now, &cores);
        }
        self.tracker.payload()
    }
}

/// The ticks of every logical processor as they are now.
#[cfg(target_os = "macos")]
fn read_ticks() -> Result<Vec<Ticks>, SysInfoError> {
    use mach2::{kern_return::KERN_SUCCESS, traps::mach_task_self};

    /// The array `host_processor_info` gave this task, given back when dropped.
    struct KernelArray {
        address: libc::processor_info_array_t,
        integers: libc::mach_msg_type_number_t,
    }

    impl Drop for KernelArray {
        fn drop(&mut self) {
            let size = self.integers as libc::vm_size_t * size_of::<libc::integer_t>();
            // SAFETY: `address` is an allocation of `size` bytes that the kernel made in this task for this value, and
            // nothing borrows it any more. A status is ignored: nothing can be done about a failing release.
            let _ = unsafe { libc::vm_deallocate(mach_task_self(), self.address as libc::vm_address_t, size) };
        }
    }

    let failed = |message: String| SysInfoError::Os {
        call: "host_processor_info",
        message,
    };
    let mut processors: libc::natural_t = 0;
    let mut address: libc::processor_info_array_t = std::ptr::null_mut();
    let mut integers: libc::mach_msg_type_number_t = 0;
    // SAFETY: the host port of this task and three valid out pointers.
    let status = unsafe {
        libc::host_processor_info(
            crate::mach_host(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut processors,
            &mut address,
            &mut integers,
        )
    };
    if status != KERN_SUCCESS || address.is_null() {
        return Err(failed(format!("kernel status {status}")));
    }
    // From here on the array is given back on every path.
    let array = KernelArray { address, integers };
    let needed = processors as usize * size_of::<Ticks>() / size_of::<u32>();
    if processors == 0 || (array.integers as usize) < needed {
        return Err(failed(format!(
            "{} integers for {processors} processors",
            array.integers
        )));
    }
    // SAFETY: the kernel wrote `integers` integers at `address`, at least `needed` of them, and they stay until `array`
    // is dropped, after the copy below. An unsigned tick counter has the size and alignment of `integer_t`.
    let words = unsafe { std::slice::from_raw_parts(array.address.cast::<u32>(), needed) };
    Ok(words.as_chunks().0.to_vec())
}

/// The name and the core and thread counts of this Mac's processor.
#[cfg(target_os = "macos")]
fn mac_info() -> Result<ProcessorInfo, SysInfoError> {
    use crate::mac_sysctl;

    let missing = |name| SysInfoError::Os {
        call: "sysctlbyname",
        message: format!("{name} gives no reading"),
    };
    Ok(ProcessorInfo {
        name: mac_sysctl::text(c"machdep.cpu.brand_string").ok_or_else(|| missing("machdep.cpu.brand_string"))?,
        cores: mac_sysctl::number(c"hw.physicalcpu").ok_or_else(|| missing("hw.physicalcpu"))?,
        threads: mac_sysctl::number(c"hw.logicalcpu").ok_or_else(|| missing("hw.logicalcpu"))?,
    })
}

/// Reads the processor load. It keeps the ticks of the last reading and the running figures, so it exists only while a
/// page or a rule needs the processor (D-24).
#[cfg(target_os = "macos")]
pub struct ProcessorSampler {
    ticks: Vec<Ticks>,
    tracker: Tracker,
    /// When the ticks were last read.
    collected: std::time::Instant,
    /// Why the static fields are missing, until a caller has taken it with [`ProcessorSampler::info_error`].
    info_error: Option<SysInfoError>,
}

#[cfg(target_os = "macos")]
impl ProcessorSampler {
    /// The shortest time between two real samples.
    const MIN_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

    /// Takes the first reading of the ticks and reads the static fields.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when the kernel gives no ticks. A `sysctl` that gives no static field is not an error here:
    /// the group then carries `State` false, see [`ProcessorSampler::info_error`].
    pub fn new() -> Result<Self, SysInfoError> {
        let ticks = read_ticks()?;
        let collected = std::time::Instant::now();
        let (info, info_error) = match mac_info() {
            Ok(info) => (Some(info), None),
            Err(error) => (None, Some(error)),
        };
        let count = info
            .as_ref()
            .and_then(|info| usize::try_from(info.threads).ok())
            .unwrap_or(ticks.len());
        Ok(Self {
            ticks,
            tracker: Tracker::new(info, count),
            collected,
            info_error,
        })
    }

    /// The reason the static fields could not be read, once; `None` when they were read or it was taken already.
    pub fn info_error(&mut self) -> Option<SysInfoError> {
        self.info_error.take()
    }

    /// The load of the whole processor at the last sample in percent, 0 before the first one. The Processor rule reads
    /// this instead of the whole group.
    #[must_use]
    pub fn now(&self) -> f32 {
        self.tracker.now()
    }

    /// Takes a sample and returns the group. Called again within a quarter of a second, or when the kernel gives no
    /// ticks, it keeps the figures it has.
    pub fn sample(&mut self) -> Value {
        if self.collected.elapsed() >= Self::MIN_INTERVAL
            && let Ok(ticks) = read_ticks()
        {
            self.collected = std::time::Instant::now();
            self.tracker.record_ticks(&self.ticks, &ticks);
            self.ticks = newest(&self.ticks, ticks);
        }
        self.tracker.payload()
    }
}

/// Reads the processor load (not available on this OS).
#[cfg(not(any(windows, target_os = "macos")))]
pub struct ProcessorSampler {
    _private: (),
}

#[cfg(not(any(windows, target_os = "macos")))]
impl ProcessorSampler {
    /// Opens the counters.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn new() -> Result<Self, SysInfoError> {
        Err(SysInfoError::Unsupported("the processor counters"))
    }

    /// The reason the static fields could not be read; never set here.
    pub fn info_error(&mut self) -> Option<SysInfoError> {
        None
    }

    /// The load of the whole processor; always 0 here.
    #[must_use]
    pub fn now(&self) -> f32 {
        0.0
    }

    /// The group with the latest figures.
    pub fn sample(&mut self) -> Value {
        processor_unavailable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> ProcessorInfo {
        ProcessorInfo {
            name: "Test CPU".to_owned(),
            cores: 4,
            threads: 8,
        }
    }

    #[test]
    fn the_load_of_a_core_comes_from_its_ticks_also_when_they_wrap() {
        // User 30, system 15 and nice 5 of 100 ticks: the third counter is the idle one.
        let moved = |from: Ticks, by: Ticks| std::array::from_fn(|state| from[state].wrapping_add(by[state]));
        let start: Ticks = [100, 50, 1000, 10];
        assert_eq!(load(&[start], &[moved(start, [30, 15, 50, 5])]), Some(50.0));

        // Each counter is 32 bits wide and starts at 0 again.
        let full: Ticks = [u32::MAX - 9, u32::MAX, u32::MAX - 49, u32::MAX - 1];
        assert_eq!(load(&[full], &[moved(full, [30, 15, 50, 5])]), Some(50.0));

        assert_eq!(load(&[start], &[moved(start, [0, 0, 100, 0])]), Some(0.0));
        assert_eq!(load(&[start], &[moved(start, [100, 0, 0, 0])]), Some(100.0));
        // Several processors are counted together by their ticks, not by their loads.
        assert_eq!(
            load(
                &[start, start],
                &[moved(start, [300, 0, 0, 0]), moved(start, [0, 0, 100, 0])]
            ),
            Some(75.0)
        );
        assert_eq!(load(&[start], &[start]), None);
        assert_eq!(load(&[], &[]), None);
    }

    #[test]
    fn a_core_without_new_ticks_keeps_its_load() {
        let mut tracker = Tracker::new(Some(info()), 2);
        let before: [Ticks; 2] = [[0, 0, 0, 0]; 2];
        let after: [Ticks; 2] = [[60, 0, 40, 0], [10, 10, 80, 0]];
        let loads = |tracker: &Tracker| {
            let value = tracker.payload();
            (
                value["Now"].as_f64(),
                value["Cores"][0]["Now"].as_f64(),
                value["Cores"][1]["Now"].as_f64(),
            )
        };

        tracker.record_ticks(&before, &after);
        assert_eq!(loads(&tracker), (Some(40.0), Some(60.0), Some(20.0)));

        tracker.record_ticks(&after, &after);
        assert_eq!(loads(&tracker), (Some(40.0), Some(60.0), Some(20.0)));

        // One core moved: the other keeps its figure, and the whole is that of the ticks there are.
        let one = [after[0], [110, 10, 80, 0]];
        tracker.record_ticks(&after, &one);
        assert_eq!(loads(&tracker), (Some(100.0), Some(60.0), Some(100.0)));
    }

    #[test]
    fn a_counter_that_steps_back_gives_no_load_and_no_jump_afterwards() {
        // 30 of 100 ticks busy per second. The second reading of the first core lacks 40 s of idle time that the reading
        // before had counted.
        let start: [Ticks; 2] = [[100, 50, 9_000, 0]; 2];
        let back: [Ticks; 2] = [[130, 50, 5_000, 0], [130, 50, 9_070, 0]];
        let later: [Ticks; 2] = [[160, 50, 9_140, 0]; 2];

        assert_eq!(
            load(&start[..1], &back[..1]),
            None,
            "neither a wrap nor busy ticks alone"
        );
        assert_eq!(load(&start, &back), Some(30.0), "the other core still counts");

        let mut tracker = Tracker::new(Some(info()), 2);
        tracker.record(30.0, &[(0, 30.0), (1, 30.0)]);
        tracker.record_ticks(&start, &back);
        let kept = newest(&start, back.to_vec());
        assert_eq!(kept, [start[0], back[1]]);
        tracker.record_ticks(&kept, &later);

        let value = tracker.payload();
        for figure in ["Now", "Min", "Max", "CoresNow", "CoresMin", "CoresMax"] {
            assert_eq!(value[figure].as_f64(), Some(30.0), "{figure}: {value}");
        }
        assert_eq!(value["Cores"][0]["Now"].as_f64(), Some(30.0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_processor_of_this_mac_is_named_and_loaded() {
        let sysctl = |name: &str| {
            let output = std::process::Command::new("/usr/sbin/sysctl")
                .args(["-n", name])
                .output()
                .expect("sysctl runs");
            String::from_utf8(output.stdout)
                .expect("sysctl prints text")
                .trim_end()
                .to_owned()
        };
        let number = |name: &str| sysctl(name).parse::<u64>().expect("sysctl prints a number");

        let mut sampler = ProcessorSampler::new().expect("the ticks of this Mac read");
        assert!(sampler.info_error().is_none(), "the static fields read");
        std::thread::sleep(ProcessorSampler::MIN_INTERVAL * 2);
        let value = sampler.sample();

        let threads = number("hw.logicalcpu");
        assert_eq!(value["State"], true);
        assert_eq!(value["Name"], sysctl("machdep.cpu.brand_string"));
        assert_eq!(value["Core"].as_u64(), Some(number("hw.physicalcpu")));
        assert_eq!(value["Thread"].as_u64(), Some(threads));
        assert_eq!(value["ProcessorCount"].as_u64(), Some(threads));
        let cores = value["Cores"].as_array().expect("Cores is an array");
        assert_eq!(cores.len() as u64, threads, "one entry per logical processor");
        let loads = cores
            .iter()
            .map(|core| core["Now"].as_f64())
            .chain([value["Now"].as_f64(), value["CoresNow"].as_f64()]);
        for load in loads {
            assert!(load.is_some_and(|load| (0.0..=100.0).contains(&load)), "{value}");
        }
        crate::report(format_args!(
            "macos system: processor threads={threads} load={:.1} cores_now={:.1}",
            sampler.now(),
            value["CoresNow"].as_f64().unwrap_or(-1.0),
        ));
    }

    /// The resident size is the whole process's, so the readings are counted in a process of their own, where no other
    /// test's memory comes and goes: this test starts its own binary for itself alone.
    #[cfg(target_os = "macos")]
    #[test]
    fn reading_the_ticks_gives_every_buffer_back() {
        const ALONE: &str = "SUCROSE_TEST_TICKS_ALONE";
        const READINGS: u32 = 4000;

        if std::env::var_os(ALONE).is_none() {
            let output = std::process::Command::new(std::env::current_exe().expect("the test binary"))
                .args([
                    "--exact",
                    "processor::tests::reading_the_ticks_gives_every_buffer_back",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env(ALONE, "1")
                .output()
                .expect("the test binary runs");
            let said = String::from_utf8_lossy(&output.stderr);
            crate::report(format_args!("{}", said.trim_end()));
            assert!(output.status.success(), "the readings in their own process failed");
            // A name that runs nothing ends well too.
            assert!(said.contains("macos system: ticks "), "the readings ran: {said}");
            return;
        }

        let resident = || -> u64 {
            let output = std::process::Command::new("/bin/ps")
                .args(["-o", "rss=", "-p", &std::process::id().to_string()])
                .output()
                .expect("ps runs");
            let text = String::from_utf8(output.stdout).expect("ps prints text");
            text.trim().parse().unwrap_or_else(|_| panic!("ps prints KiB: {text}"))
        };
        let read = |times: u32| {
            for _ in 0..times {
                assert!(!read_ticks().expect("the ticks read").is_empty());
            }
        };

        // What the first readings and the first `ps` cost once is in the first figure.
        read(100);
        resident();
        let before = resident();
        read(READINGS);
        let after = resident();

        crate::report(format_args!(
            "macos system: ticks readings={READINGS} resident_before={before} KiB resident_after={after} KiB"
        ));
        assert!(
            after.saturating_sub(before) < 8 * 1024,
            "the resident size grew from {before} to {after} KiB; a buffer lost per reading would be 15 MiB or more"
        );
    }

    #[test]
    fn the_running_extremes_follow_the_total_load() {
        let mut tracker = Tracker::new(Some(info()), 2);

        tracker.record(40.0, &[(0, 10.0), (1, 70.0)]);
        tracker.record(10.0, &[(0, 5.0), (1, 15.0)]);
        tracker.record(25.0, &[(0, 25.0), (1, 25.0)]);

        let value = tracker.payload();
        assert_eq!(value["Now"].as_f64(), Some(25.0));
        assert_eq!(value["Max"].as_f64(), Some(40.0));
        assert_eq!(value["Min"].as_f64(), Some(10.0));
        assert_eq!(value["State"], true);
        assert_eq!(value["Name"], "Test CPU");
        assert_eq!(value["Core"], 4);
        assert_eq!(value["Thread"], 8);
        assert_eq!(value["Type"], "Timer100NsInverse");
    }

    #[test]
    fn the_cores_flag_the_highest_and_the_lowest_and_the_cores_now_is_the_highest() {
        let mut tracker = Tracker::new(Some(info()), 3);

        tracker.record(30.0, &[(0, 20.0), (1, 90.0), (2, 5.0)]);

        let value = tracker.payload();
        let cores = value["Cores"].as_array().expect("an array");
        assert_eq!(cores.len(), 3);
        assert_eq!(cores[1]["IsMax"], true);
        assert_eq!(cores[1]["IsMin"], false);
        assert_eq!(cores[2]["IsMin"], true);
        assert_eq!(cores[0]["IsMax"], false);
        assert_eq!(cores[2]["Name"], "Core #2");
        assert_eq!(value["CoresNow"].as_f64(), Some(90.0));
    }

    #[test]
    fn the_cores_min_and_max_are_updated_inside_the_core_loop_as_the_legacy_code_does() {
        let mut tracker = Tracker::new(Some(info()), 3);

        tracker.record(30.0, &[(0, 20.0), (1, 90.0), (2, 5.0)]);

        let value = tracker.payload();
        assert_eq!(value["CoresMax"].as_f64(), Some(90.0));
        assert_eq!(
            value["CoresMin"].as_f64(),
            Some(20.0),
            "the running highest after the first core, not the lowest core"
        );
    }

    #[test]
    fn loads_are_clamped_to_a_percentage() {
        let mut tracker = Tracker::new(Some(info()), 1);

        tracker.record(130.0, &[(0, -4.0)]);

        let value = tracker.payload();
        assert_eq!(value["Now"].as_f64(), Some(100.0));
        assert_eq!(value["Cores"][0]["Now"].as_f64(), Some(0.0));
    }

    #[test]
    fn missing_static_fields_give_state_false_and_the_load_keeps_flowing() {
        let mut tracker = Tracker::new(None, 4);

        tracker.record(12.0, &[]);

        let value = tracker.payload();
        assert_eq!(value["State"], false);
        assert_eq!(value["Name"], "");
        assert_eq!(value["Now"].as_f64(), Some(12.0));
        assert_eq!(value["ProcessorCount"], 4);
    }
}
