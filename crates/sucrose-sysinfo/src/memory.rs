//! The Memory group: the physical memory and the page file as the legacy `GetMemoryInfo` writes them, from
//! `GlobalMemoryStatusEx` on Windows and from the kernel's counters on macOS. The figures are single-precision numbers
//! like the C# `float` ones, memory in GiB and the loads in percent.
//!
//! On macOS the memory in use is what apps hold (internal pages minus purgeable ones), what is wired and what the
//! compressor occupies. macOS has no commit limit like Windows, so the virtual figures are the installed memory plus the
//! swap file that exists at the moment of the reading (06-CONTEXT D-64 (9)).

use serde_json::{Value, json};

use crate::{SysInfoError, float};

const GIB: f32 = (1024u32 * 1024 * 1024) as f32;

/// The physical and the virtual memory in bytes, as `GlobalMemoryStatusEx` reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(crate) struct MemoryStatus {
    pub total_physical: u64,
    pub available_physical: u64,
    pub total_page_file: u64,
    pub available_page_file: u64,
}

/// What a Mac's kernel reports: the installed memory and the swap file in bytes, and the page counts of
/// `host_statistics64`.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MacMemory {
    pub memsize: u64,
    pub page_size: u64,
    pub internal: u64,
    pub purgeable: u64,
    pub wired: u64,
    pub compressed: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

#[cfg(any(target_os = "macos", test))]
impl MacMemory {
    /// The status as the Windows reader gives it. Counts that do not fit each other (more purgeable than internal pages,
    /// more pages than memory) give 0, never a negative figure.
    pub(crate) fn status(&self) -> MemoryStatus {
        let pages = self
            .internal
            .saturating_sub(self.purgeable)
            .saturating_add(self.wired)
            .saturating_add(self.compressed);
        let available = self.memsize.saturating_sub(pages.saturating_mul(self.page_size));
        MemoryStatus {
            total_physical: self.memsize,
            available_physical: available,
            total_page_file: self.memsize.saturating_add(self.swap_total),
            available_page_file: available.saturating_add(self.swap_free),
        }
    }
}

/// The percentage of `total` in use, as the legacy `100.0f - (100.0f * available / total)`; 0 when the OS reports no total
/// (the C# formula gives NaN there, which is not a JSON number).
fn load(total: u64, available: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    100.0 - (100.0 * available as f32 / total as f32)
}

fn gib(bytes: u64) -> f32 {
    bytes as f32 / GIB
}

/// The legacy object of `status`: the keys in the order of `Data.cs`.
pub(crate) fn snapshot(status: &MemoryStatus) -> Value {
    json!({
        "Name": "Total Memory",
        "State": true,
        "MemoryLoad": float(load(status.total_physical, status.available_physical)),
        "MemoryUsed": float(gib(status.total_physical.saturating_sub(status.available_physical))),
        "VirtualName": "Virtual Memory",
        "MemoryAvailable": float(gib(status.available_physical)),
        "VirtualMemoryLoad": float(load(status.total_page_file, status.available_page_file)),
        "VirtualMemoryUsed": float(gib(status.total_page_file.saturating_sub(status.available_page_file))),
        "VirtualMemoryAvailable": float(gib(status.available_page_file))
    })
}

/// The Memory group of the legacy default, which a page sees while the memory cannot be read: `State` false, empty names,
/// zero figures.
#[must_use]
pub fn memory_unavailable() -> Value {
    json!({
        "Name": "",
        "State": false,
        "MemoryLoad": float(0.0),
        "MemoryUsed": float(0.0),
        "VirtualName": "",
        "MemoryAvailable": float(0.0),
        "VirtualMemoryLoad": float(0.0),
        "VirtualMemoryUsed": float(0.0),
        "VirtualMemoryAvailable": float(0.0)
    })
}

#[cfg(windows)]
fn read() -> Result<MemoryStatus, SysInfoError> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `status` is a valid, exclusively borrowed MEMORYSTATUSEX whose `dwLength` is set, which is all the call
    // requires.
    unsafe { GlobalMemoryStatusEx(&mut status) }.map_err(|error| SysInfoError::Os {
        call: "GlobalMemoryStatusEx",
        message: error.to_string(),
    })?;
    Ok(MemoryStatus {
        total_physical: status.ullTotalPhys,
        available_physical: status.ullAvailPhys,
        total_page_file: status.ullTotalPageFile,
        available_page_file: status.ullAvailPageFile,
    })
}

#[cfg(target_os = "macos")]
fn read() -> Result<MemoryStatus, SysInfoError> {
    use std::{
        mem::{MaybeUninit, offset_of},
        sync::LazyLock,
    };

    use mach2::{kern_return::KERN_SUCCESS, mach_init::mach_host_self, vm_page_size::vm_kernel_page_size};

    use crate::mac_sysctl;

    /// The port of this Mac, asked for once: every call of `mach_host_self` adds a reference to it.
    static HOST: LazyLock<libc::host_t> = LazyLock::new(|| {
        // SAFETY: no preconditions; it gives this task a send right to its host.
        unsafe { mach_host_self() }
    });

    let failed = |call, message: String| SysInfoError::Os { call, message };
    let memsize = mac_sysctl::number(c"hw.memsize")
        .ok_or_else(|| failed("sysctlbyname", "hw.memsize gives no number".to_owned()))?;
    // The counts are in the kernel's pages. Under Rosetta the pages of the process are four times smaller.
    // SAFETY: a variable of the system library that is set before the program runs and never written again.
    let page_size = unsafe { vm_kernel_page_size } as u64;

    let mut statistics = MaybeUninit::<libc::vm_statistics64>::zeroed();
    let mut count = libc::HOST_VM_INFO64_COUNT;
    // SAFETY: HOST is this task's host port, `statistics` has room for the `count` integers the call is told of, and both
    // out pointers are valid.
    let status =
        unsafe { libc::host_statistics64(*HOST, libc::HOST_VM_INFO64, statistics.as_mut_ptr().cast(), &mut count) };
    if status != KERN_SUCCESS {
        return Err(failed("host_statistics64", format!("kernel status {status}")));
    }
    // The kernel writes the fields of the revision it knows and says how many integers that were. The last one read
    // here, `internal_page_count`, ends where `total_uncompressed_pages_in_compressor` begins.
    let needed =
        offset_of!(libc::vm_statistics64, total_uncompressed_pages_in_compressor) / size_of::<libc::integer_t>();
    if (count as usize) < needed {
        return Err(failed(
            "host_statistics64",
            format!("only {count} of {needed} integers"),
        ));
    }
    // SAFETY: the structure holds integers only, so the zeroed memory the kernel wrote into is a value of it.
    let statistics = unsafe { statistics.assume_init() };
    // SAFETY: `xsw_usage` holds integers only.
    let swap: libc::xsw_usage = unsafe { mac_sysctl::value(&[libc::CTL_VM, libc::VM_SWAPUSAGE]) }
        .ok_or_else(|| failed("sysctl", "vm.swapusage gives no reading".to_owned()))?;

    Ok(MacMemory {
        memsize,
        page_size,
        internal: u64::from(statistics.internal_page_count),
        purgeable: u64::from(statistics.purgeable_count),
        wired: u64::from(statistics.wire_count),
        compressed: u64::from(statistics.compressor_page_count),
        swap_total: swap.xsu_total,
        swap_free: swap.xsu_avail,
    }
    .status())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn read() -> Result<MemoryStatus, SysInfoError> {
    Err(SysInfoError::Unsupported("the memory status"))
}

/// The Memory group for the memory as it is now.
///
/// # Errors
/// [`SysInfoError::Os`] when the OS refuses the call, [`SysInfoError::Unsupported`] on an OS without a provider.
pub fn memory_snapshot() -> Result<Value, SysInfoError> {
    Ok(snapshot(&read()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: MemoryStatus = MemoryStatus {
        total_physical: 16 * 1024 * 1024 * 1024,
        available_physical: 4 * 1024 * 1024 * 1024,
        total_page_file: 20 * 1024 * 1024 * 1024,
        available_page_file: 15 * 1024 * 1024 * 1024,
    };

    #[test]
    fn the_figures_follow_the_legacy_formulas() {
        let value = snapshot(&STATUS);

        assert_eq!(value["MemoryLoad"].as_f64(), Some(75.0));
        assert_eq!(value["MemoryUsed"].as_f64(), Some(12.0));
        assert_eq!(value["MemoryAvailable"].as_f64(), Some(4.0));
        assert_eq!(value["VirtualMemoryLoad"].as_f64(), Some(25.0));
        assert_eq!(value["VirtualMemoryUsed"].as_f64(), Some(5.0));
        assert_eq!(value["VirtualMemoryAvailable"].as_f64(), Some(15.0));
        assert_eq!(value["State"], true);
    }

    const GIB_BYTES: u64 = 1024 * 1024 * 1024;
    const PAGE: u64 = 16 * 1024;

    /// A Mac with 16 GiB, pages of 16 KiB and no swap file.
    const MAC: MacMemory = MacMemory {
        memsize: 16 * GIB_BYTES,
        page_size: PAGE,
        internal: 400_000,
        purgeable: 10_000,
        wired: 100_000,
        compressed: 50_000,
        swap_total: 0,
        swap_free: 0,
    };

    #[test]
    fn the_used_memory_of_a_mac_is_app_wired_and_compressed() {
        let status = MAC.status();

        assert_eq!(status.total_physical, 16 * GIB_BYTES);
        assert_eq!(
            status.available_physical,
            16 * GIB_BYTES - (400_000 - 10_000 + 100_000 + 50_000) * PAGE
        );

        // More purgeable than internal pages leaves no app memory, never a negative amount of it.
        let purged = MacMemory {
            internal: 1_000,
            purgeable: 4_000,
            ..MAC
        };
        assert_eq!(
            purged.status().available_physical,
            16 * GIB_BYTES - (100_000 + 50_000) * PAGE
        );

        // Counts beyond the installed memory leave nothing available.
        let full = MacMemory {
            wired: u64::from(u32::MAX),
            ..MAC
        };
        assert_eq!(full.status().available_physical, 0);
    }

    #[test]
    fn a_mac_without_swap_reports_its_memory_as_virtual() {
        let none = MAC.status();

        assert_eq!(none.total_page_file, 16 * GIB_BYTES);
        assert_eq!(none.available_page_file, none.available_physical);
        assert_eq!(
            snapshot(&none)["VirtualMemoryLoad"],
            snapshot(&none)["MemoryLoad"],
            "nothing is divided by the missing swap file"
        );

        let swapping = MacMemory {
            swap_total: 2 * GIB_BYTES,
            swap_free: GIB_BYTES,
            ..MAC
        }
        .status();
        assert_eq!(swapping.total_page_file, none.total_page_file + 2 * GIB_BYTES);
        assert_eq!(swapping.available_page_file, none.available_page_file + GIB_BYTES);
    }

    /// The same formula over what Apple's own tool prints right after the reading.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_memory_agrees_with_vm_stat() {
        let status = read().expect("the memory of this Mac reads");
        let output = std::process::Command::new("/usr/bin/vm_stat")
            .output()
            .expect("vm_stat runs");
        let text = String::from_utf8(output.stdout).expect("vm_stat prints text");
        // `Pages wired down:   63647.` under a header that names the page size.
        let count = |label: &str| -> u64 {
            text.lines()
                .find_map(|line| line.strip_prefix(label)?.strip_prefix(':'))
                .and_then(|rest| rest.trim().trim_end_matches('.').parse().ok())
                .unwrap_or_else(|| panic!("vm_stat prints {label}: {text}"))
        };
        let page_size = text
            .split_once("page size of ")
            .and_then(|(_, rest)| rest.split_once(' '))
            .and_then(|(bytes, _)| bytes.parse().ok())
            .unwrap_or_else(|| panic!("vm_stat names its page size: {text}"));
        let tool = MacMemory {
            memsize: status.total_physical,
            page_size,
            internal: count("Anonymous pages"),
            purgeable: count("Pages purgeable"),
            wired: count("Pages wired down"),
            compressed: count("Pages occupied by compressor"),
            swap_total: 0,
            swap_free: 0,
        }
        .status();

        let used = status.total_physical - status.available_physical;
        let expected = tool.total_physical - tool.available_physical;
        let in_gib = |bytes: u64| bytes as f32 / GIB;
        crate::report(format_args!(
            "macos system: memory used={:.2} load={:.1} vm_stat={:.2}",
            in_gib(used),
            load(status.total_physical, status.available_physical),
            in_gib(expected),
        ));
        assert!(expected > 0, "vm_stat counts used pages: {text}");
        assert!(
            used.abs_diff(expected) <= expected / 10,
            "the used bytes {used} are within 10 % of {expected}, what vm_stat's counts give"
        );
    }

    #[test]
    fn a_missing_total_gives_a_zero_load_not_a_non_number() {
        let status = MemoryStatus {
            total_page_file: 0,
            available_page_file: 0,
            ..STATUS
        };

        assert_eq!(snapshot(&status)["VirtualMemoryLoad"].as_f64(), Some(0.0));
    }
}
