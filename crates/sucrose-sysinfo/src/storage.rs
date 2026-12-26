//! The Storage group (WAPI-03): the logical drives and the disk throughput in the legacy payload shape
//! (`GetStorageInfo`). On Windows they come from `Win32_LogicalDisk` and the PDH `LogicalDisk` and `PhysicalDisk`
//! counters. On macOS the drives are the volumes a person sees in the Finder, listed by `getfsstat` without opening one,
//! and the throughput is what the `IOBlockStorageDriver` of each disk counted; macOS counts per disk and not per volume,
//! so its logical list holds the total alone. The sampler is made by the caller when a page wants the group and lets go
//! of what it holds when dropped (D-24).

use serde_json::{Value, json};

use crate::{SysInfoError, float, storage_units};

/// One `Win32_LogicalDisk` instance with the fields the legacy `StorageSensor` carries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DriveRow {
    /// The size in bytes.
    pub size: i64,
    /// The drive letter with its colon; on macOS where the volume is mounted.
    pub name: String,
    /// The caption.
    pub caption: String,
    /// The `DriveType` number.
    pub drive_type: i64,
    /// The `MediaType` number.
    pub media_type: i64,
    /// The volume is compressed.
    pub compressed: bool,
    /// The free space in bytes.
    pub free_space: i64,
    /// The file system name.
    pub file_system: String,
    /// The volume label.
    pub volume_name: String,
    /// The description.
    pub description: String,
    /// The volume supports disk quotas.
    pub supports_disk_quotas: bool,
    /// The volume serial number; on macOS the volume's UUID.
    pub volume_serial_number: String,
    /// The longest file name component the file system allows.
    pub maximum_component_length: i64,
    /// The file system supports file based compression.
    pub supports_file_based_compression: bool,
}

/// The read and write rate of one disk instance, in bytes per second.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DiskThroughput {
    /// The PDH instance name; on macOS the BSD name of the disk.
    pub name: String,
    /// The bytes read per second.
    pub read: f32,
    /// The bytes written per second.
    pub write: f32,
}

/// What one reading of the Storage group is made of.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StorageReadings {
    /// The logical drives, as the last WMI read gave them.
    pub drives: Vec<DriveRow>,
    /// The `LogicalDisk` instances.
    pub logical: Vec<DiskThroughput>,
    /// The `PhysicalDisk` instances.
    pub physical: Vec<DiskThroughput>,
}

/// A size as the legacy group writes it: the unit object and the number text with its unit name.
fn sized(bytes: f64) -> (Value, String) {
    let storage = storage_units::auto(bytes);
    (storage.json(), storage_units::format(&storage))
}

/// The `Drivers` entry of `drive`: the 21 keys in the declaration order of the legacy `StorageSensor`. `UsedSpace` is the
/// size minus the free space.
fn drive_payload(drive: &DriveRow) -> Value {
    let used = drive.size - drive.free_space;
    // The sizes stay far below 2^53 on any real volume; the unit conversion is floating point in the legacy code too.
    #[allow(clippy::cast_precision_loss)]
    let (size, free, used_space) = (
        sized(drive.size as f64),
        sized(drive.free_space as f64),
        sized(used as f64),
    );
    json!({
        "Size": drive.size,
        "Name": drive.name,
        "Caption": drive.caption,
        "DriveType": drive.drive_type,
        "MediaType": drive.media_type,
        "SizeData": size.0,
        "Compressed": drive.compressed,
        "FreeSpace": drive.free_space,
        "UsedSpace": used,
        "FileSystem": drive.file_system,
        "VolumeName": drive.volume_name,
        "Description": drive.description,
        "FreeSpaceData": free.0,
        "UsedSpaceData": used_space.0,
        "FormatSizeData": size.1,
        "SupportsDiskQuotas": drive.supports_disk_quotas,
        "VolumeSerialNumber": drive.volume_serial_number,
        "FormatFreeSpaceData": free.1,
        "FormatUsedSpaceData": used_space.1,
        "MaximumComponentLength": drive.maximum_component_length,
        "SupportsFileBasedCompression": drive.supports_file_based_compression
    })
}

/// The `LogicalDrivers` or `PhysicalDrivers` entry of one disk instance: the 7 keys of the legacy `DriverSensor`.
fn disk_payload(disk: &DiskThroughput) -> Value {
    let read = sized(f64::from(disk.read));
    let write = sized(f64::from(disk.write));
    json!({
        "Name": disk.name,
        "Read": float(disk.read),
        "Write": float(disk.write),
        "ReadData": read.0,
        "WriteData": write.0,
        "FormatReadData": read.1,
        "FormatWriteData": write.1
    })
}

/// The Storage group of `readings`: the keys of the legacy `GetStorageInfo`. `State` is true once a drive was read, as the
/// legacy WMI task sets it.
#[must_use]
pub fn storage_snapshot(readings: &StorageReadings) -> Value {
    json!({
        "State": !readings.drives.is_empty(),
        "Drivers": readings.drives.iter().map(drive_payload).collect::<Vec<_>>(),
        "LogicalDrivers": readings.logical.iter().map(disk_payload).collect::<Vec<_>>(),
        "PhysicalDrivers": readings.physical.iter().map(disk_payload).collect::<Vec<_>>()
    })
}

/// The Storage group of the legacy default, which a page sees before anything was read: `State` false and three empty lists.
#[must_use]
pub fn storage_unavailable() -> Value {
    storage_snapshot(&StorageReadings::default())
}

/// Pairs the read and write rates of one wildcard counter by instance name, in the order of the read counter. An instance
/// that has a read rate but no write rate reads 0 for the write.
#[cfg_attr(not(windows), allow(dead_code))]
fn pair(reads: Vec<(String, f64)>, writes: &[(String, f64)]) -> Vec<DiskThroughput> {
    reads
        .into_iter()
        .map(|(name, read)| {
            let write = writes
                .iter()
                .find(|(other, _)| *other == name)
                .map_or(0.0, |(_, write)| *write);
            DiskThroughput {
                name,
                read: rate(read),
                write: rate(write),
            }
        })
        .collect()
}

/// A rate as a single-precision figure; a counter that went below zero reads 0.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
#[allow(clippy::cast_possible_truncation)]
fn rate(value: f64) -> f32 {
    value.max(0.0) as f32
}

/// The mount flags of XNU's `bsd/sys/mount.h` the drive rows of a Mac come from. They stand here because the part that
/// reads them is built on every OS for its tests, where libc is no dependency.
#[cfg(any(target_os = "macos", test))]
const MNT_LOCAL: u32 = 0x0000_1000;
/// The volume is on an external device or on a virtual one (`vfs_init_io_attributes` in XNU's vfs_subr.c), a disk that cannot
/// be taken out of its drive included; libc has no constant for it.
#[cfg(any(target_os = "macos", test))]
const MNT_REMOVABLE: u32 = 0x0000_0200;
/// The volume is not shown to a person.
#[cfg(any(target_os = "macos", test))]
const MNT_DONTBROWSE: u32 = 0x0010_0000;
#[cfg(target_os = "macos")]
const _: () = assert!(MNT_LOCAL == libc::MNT_LOCAL as u32 && MNT_DONTBROWSE == libc::MNT_DONTBROWSE as u32);

/// One mounted volume of a Mac as `getfsstat` and, for a local one, Foundation tell it. It holds the volume's serial
/// number, so it is never printed.
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Default)]
struct MacVolume {
    /// Where it is mounted.
    mount: String,
    /// The name of its file system.
    file_system: String,
    /// The mount flags.
    flags: u32,
    /// Its size in blocks.
    blocks: u64,
    /// The size of a block in bytes.
    block_size: u64,
    /// The free bytes.
    available: u64,
    /// Whether its medium can be taken out of the drive; `None` when Foundation did not say.
    removable: Option<bool>,
    /// The volume's name.
    name: String,
    /// The volume's UUID.
    uuid: String,
    /// The longest file name it allows.
    name_max: i64,
}

#[cfg(any(target_os = "macos", test))]
impl MacVolume {
    /// The drive row of the volume; `None` for one macOS does not show.
    fn row(&self) -> Option<DriveRow> {
        if self.flags & MNT_DONTBROWSE != 0 {
            return None;
        }
        // As on Windows an external disk with a fixed medium is a local fixed disk: what counts is the medium, not where the
        // disk is. The descriptions are the ones Windows words for these drive types.
        let (drive_type, media_type, description) = if self.flags & MNT_LOCAL == 0 {
            (4, 12, "Network Connection")
        } else if self.removable.unwrap_or(self.flags & MNT_REMOVABLE != 0) {
            (2, 11, "Removable Disk")
        } else {
            (3, 12, "Local Fixed Disk")
        };
        let bytes = |value: u64| i64::try_from(value).unwrap_or(i64::MAX);
        let size = bytes(self.blocks.saturating_mul(self.block_size));
        Some(DriveRow {
            size,
            name: self.mount.clone(),
            caption: self.mount.clone(),
            drive_type,
            media_type,
            // macOS tells none of the three per volume: they stay at the legacy value for not known.
            compressed: false,
            free_space: bytes(self.available).min(size),
            file_system: self.file_system.clone(),
            volume_name: self.name.clone(),
            description: description.to_owned(),
            supports_disk_quotas: false,
            volume_serial_number: self.uuid.clone(),
            maximum_component_length: self.name_max,
            supports_file_based_compression: false,
        })
    }
}

/// The free bytes of a volume of a Mac: the capacity Foundation gives for important usage, which counts what macOS can
/// purge, as the Finder does. macOS answers 0 to that on a file system without purgeable space, such as exFAT: then the
/// plain capacity (`plain`). Without either, what the kernel last knew to be free for this user, which can be as old as the
/// mount: `MNT_NOWAIT` asks no file system.
#[cfg(any(target_os = "macos", test))]
fn free_bytes(important: Option<i64>, plain: Option<i64>, blocks_available: u64, block_size: u64) -> u64 {
    let bytes = |capacity: Option<i64>| capacity.and_then(|bytes| u64::try_from(bytes).ok());
    bytes(important)
        .filter(|bytes| *bytes > 0)
        .or_else(|| bytes(plain))
        .unwrap_or_else(|| blocks_available.saturating_mul(block_size))
}

/// What one disk of a Mac has read and written since it started.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct DiskCount {
    /// Its BSD name.
    name: String,
    /// The bytes read.
    read: u64,
    /// The bytes written.
    written: u64,
    /// It is a mounted disk image: a file on another disk.
    image: bool,
}

/// The shortest time a rate is measured over, in seconds: over less, one write that ends in between looks like gigabytes
/// a second.
#[cfg(any(target_os = "macos", test))]
const SHORTEST_RATE: f64 = 0.1;

/// The read and write rates of a Mac's disks between two readings of their counters, with their sum. A mounted disk image
/// is a disk of its own in the list, but not in the sum: its traffic is also the traffic of the disk its file is on.
#[cfg(any(target_os = "macos", test))]
fn rates(before: &[DiskCount], after: &[DiskCount], seconds: f64) -> Vec<DiskThroughput> {
    let per_second = |now: u64, then: u64| {
        if seconds >= SHORTEST_RATE {
            rate(now.saturating_sub(then) as f64 / seconds)
        } else {
            0.0
        }
    };
    let mut total = DiskThroughput {
        name: TOTAL.to_owned(),
        read: 0.0,
        write: 0.0,
    };
    let mut disks = Vec::new();
    for now in after {
        let Some(then) = before.iter().find(|other| other.name == now.name) else {
            continue;
        };
        let disk = DiskThroughput {
            name: now.name.clone(),
            read: per_second(now.read, then.read),
            write: per_second(now.written, then.written),
        };
        if !now.image {
            total.read += disk.read;
            total.write += disk.write;
        }
        disks.push(disk);
    }
    if !disks.is_empty() {
        disks.push(total);
    }
    disks
}

/// The reading of a Mac's disk counters that the next rates are measured from.
#[cfg(any(target_os = "macos", test))]
struct Counted {
    disks: Vec<DiskCount>,
    at: std::time::Instant,
}

#[cfg(any(target_os = "macos", test))]
impl Counted {
    /// The rates since this reading, whose place `disks`, read at `now`, takes. A reading too soon for a rate leaves the
    /// older one in place, so what was read and written until then is in the next rates.
    fn next(&mut self, disks: Vec<DiskCount>, now: std::time::Instant) -> Vec<DiskThroughput> {
        let seconds = now.saturating_duration_since(self.at).as_secs_f64();
        let rates = rates(&self.disks, &disks, seconds);
        if seconds >= SHORTEST_RATE {
            *self = Self { disks, at: now };
        }
        rates
    }
}

/// The name PDH gives the sum of its instances, which the Mac's lists use too.
#[cfg(any(target_os = "macos", test))]
const TOTAL: &str = "_Total";

/// How long the drive list is kept before the OS is asked again (the legacy peak time, 10 s).
#[cfg(any(windows, target_os = "macos"))]
const DRIVES_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// The WMI read of the logical drives.
#[cfg(windows)]
mod drives {
    use wmi::Variant;

    use super::DriveRow;
    use crate::{
        SysInfoError,
        wmi_info::query::{self, Instance},
    };

    /// A whole-number property, 0 when WMI gives none. WMI hands 64-bit numbers over as text, so a text is parsed.
    fn whole(instance: &Instance, key: &str) -> i64 {
        match instance.get(key) {
            Some(Variant::String(text)) => text
                .trim()
                .parse::<u64>()
                .map_or(0, |value| i64::try_from(value).unwrap_or(i64::MAX)),
            Some(Variant::UI1(value)) => i64::from(*value),
            Some(Variant::UI2(value)) => i64::from(*value),
            Some(Variant::UI4(value)) => i64::from(*value),
            Some(Variant::UI8(value)) => i64::try_from(*value).unwrap_or(i64::MAX),
            Some(Variant::I1(value)) => i64::from(*value),
            Some(Variant::I2(value)) => i64::from(*value),
            Some(Variant::I4(value)) => i64::from(*value),
            Some(Variant::I8(value)) => *value,
            _ => 0,
        }
        .max(0)
    }

    fn flag(instance: &Instance, key: &str) -> bool {
        matches!(instance.get(key), Some(Variant::Bool(true)))
    }

    /// Every `Win32_LogicalDisk` instance.
    pub(super) fn read() -> Result<Vec<DriveRow>, SysInfoError> {
        let rows = query::rows(
            "SELECT Size, DriveType, MediaType, FreeSpace, Name, Caption, FileSystem, VolumeName, Description, \
             MaximumComponentLength, Compressed, VolumeSerialNumber, SupportsDiskQuotas, SupportsFileBasedCompression \
             FROM Win32_LogicalDisk",
        )?;
        let text = |row: &Instance, key: &str| query::text(row, key);
        Ok(rows
            .iter()
            .map(|row| DriveRow {
                size: whole(row, "Size"),
                name: text(row, "Name"),
                caption: text(row, "Caption"),
                drive_type: whole(row, "DriveType"),
                media_type: whole(row, "MediaType"),
                compressed: flag(row, "Compressed"),
                free_space: whole(row, "FreeSpace"),
                file_system: text(row, "FileSystem"),
                volume_name: text(row, "VolumeName"),
                description: text(row, "Description"),
                supports_disk_quotas: flag(row, "SupportsDiskQuotas"),
                volume_serial_number: text(row, "VolumeSerialNumber"),
                maximum_component_length: whole(row, "MaximumComponentLength"),
                supports_file_based_compression: flag(row, "SupportsFileBasedCompression"),
            })
            .collect())
    }
}

/// Reads the Storage group: the PDH disk counters (opened when the sampler is made, read once a second by the caller) and
/// the drive list (asked from WMI at most every 10 s). It exists only while a page needs the group (D-24).
#[cfg(windows)]
pub struct StorageSampler {
    query: crate::processor::pdh::Query,
    /// The read and write counters of the `LogicalDisk` instances, `None` when PDH has no such counters.
    logical: Option<(crate::processor::pdh::Counter, crate::processor::pdh::Counter)>,
    /// The read and write counters of the `PhysicalDisk` instances.
    physical: Option<(crate::processor::pdh::Counter, crate::processor::pdh::Counter)>,
    /// The drives of the last good WMI read and when it was made.
    drives: Vec<DriveRow>,
    drives_at: Option<std::time::Instant>,
    /// The failure of the last WMI read, kept until [`StorageSampler::take_drives_error`] hands it over.
    drives_error: Option<SysInfoError>,
}

#[cfg(windows)]
impl StorageSampler {
    /// Opens the counters and takes the first collection, which only primes the rate counters.
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH has neither the `LogicalDisk` nor the `PhysicalDisk` counters or cannot collect.
    pub fn new() -> Result<Self, SysInfoError> {
        let query = crate::processor::pdh::Query::open()?;
        let both = |object: &str| {
            let read = query.add(&format!(r"\{object}(*)\Disk Read Bytes/sec")).ok()?;
            let write = query.add(&format!(r"\{object}(*)\Disk Write Bytes/sec")).ok()?;
            Some((read, write))
        };
        let logical = both("LogicalDisk");
        let physical = both("PhysicalDisk");
        if logical.is_none() && physical.is_none() {
            return Err(SysInfoError::Os {
                call: "StorageSampler",
                message: "PDH has no disk counters".to_owned(),
            });
        }
        query.collect()?;
        Ok(Self {
            query,
            logical,
            physical,
            drives: Vec::new(),
            drives_at: None,
            drives_error: None,
        })
    }

    /// The reading now: the disk rates between the last two collections and the drive list (read again when it is older
    /// than 10 s; a failed read keeps the last good list).
    ///
    /// # Errors
    /// [`SysInfoError::Os`] when PDH cannot collect.
    pub fn read(&mut self) -> Result<StorageReadings, SysInfoError> {
        self.query.collect()?;
        if self.drives_at.is_none_or(|at| at.elapsed() >= DRIVES_EVERY) {
            self.drives_at = Some(std::time::Instant::now());
            match drives::read() {
                Ok(rows) => self.drives = rows,
                Err(error) => self.drives_error = Some(error),
            }
        }
        let disks = |counters: Option<(crate::processor::pdh::Counter, crate::processor::pdh::Counter)>| {
            counters
                .and_then(|(read, write)| {
                    let reads = self.query.array(read)?;
                    let writes = self.query.array(write).unwrap_or_default();
                    Some(pair(reads, &writes))
                })
                .unwrap_or_default()
        };
        Ok(StorageReadings {
            drives: self.drives.clone(),
            logical: disks(self.logical),
            physical: disks(self.physical),
        })
    }

    /// The failure of the last WMI read of the drives, once; the group keeps the drives it had.
    pub fn take_drives_error(&mut self) -> Option<SysInfoError> {
        self.drives_error.take()
    }
}

/// The mounted volumes of a Mac.
#[cfg(target_os = "macos")]
mod volumes {
    use std::ffi::{CString, c_char, c_int};

    use objc2::rc::autoreleasepool;
    use objc2_foundation::{
        NSArray, NSNumber, NSString, NSURL, NSURLVolumeAvailableCapacityForImportantUsageKey,
        NSURLVolumeAvailableCapacityKey, NSURLVolumeIsRemovableKey, NSURLVolumeNameKey, NSURLVolumeUUIDStringKey,
    };

    use super::{DriveRow, MNT_DONTBROWSE, MNT_LOCAL, MacVolume, free_bytes};
    use crate::SysInfoError;

    /// Every volume the Finder shows.
    pub(super) fn read() -> Result<Vec<DriveRow>, SysInfoError> {
        // The data hub calls this from a thread of its own, which has no autorelease pool.
        autoreleasepool(|_| Ok(mounted()?.iter().filter_map(|volume| of(volume).row()).collect()))
    }

    /// Every mounted volume with what the kernel last knew of it (`MNT_NOWAIT`): no file system is asked, so a share that
    /// no longer answers cannot hold the call.
    fn mounted() -> Result<Vec<libc::statfs>, SysInfoError> {
        let failed = || SysInfoError::Os {
            call: "getfsstat",
            message: std::io::Error::last_os_error().to_string(),
        };
        // SAFETY: a null buffer of no bytes asks for the number of mounted volumes only.
        let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
        // Room for two volumes that are mounted between the two calls.
        let room = usize::try_from(count).map_err(|_| failed())? + 2;
        let mut volumes = Vec::<libc::statfs>::with_capacity(room);
        let bytes = c_int::try_from(room * size_of::<libc::statfs>()).map_err(|_| SysInfoError::Os {
            call: "getfsstat",
            message: format!("{room} volumes are too many"),
        })?;
        // SAFETY: `volumes` has room for `room` entries, which are the `bytes` bytes the call is told of.
        let filled = unsafe { libc::getfsstat(volumes.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
        let filled = usize::try_from(filled).map_err(|_| failed())?;
        // SAFETY: the call wrote `filled` entries from the start of the buffer, which fit the room it was told of.
        unsafe { volumes.set_len(filled.min(room)) };
        Ok(volumes)
    }

    /// The volume `statistics` describes. Only a local one that is shown is asked for more: each of those questions can
    /// wait for a share that no longer answers.
    fn of(statistics: &libc::statfs) -> MacVolume {
        let mount = text(&statistics.f_mntonname);
        let flags = statistics.f_flags;
        let asked = flags & MNT_LOCAL != 0 && flags & MNT_DONTBROWSE == 0;
        let told = if asked { resources(&mount) } else { Resources::default() };
        let block_size = u64::from(statistics.f_bsize);
        MacVolume {
            file_system: text(&statistics.f_fstypename),
            flags,
            blocks: statistics.f_blocks,
            block_size,
            available: free_bytes(told.important, told.plain, statistics.f_bavail, block_size),
            removable: told.removable,
            name: told.name,
            uuid: told.uuid,
            name_max: if asked { name_max(&mount) } else { 0 },
            mount,
        }
    }

    /// The text of a fixed field, up to its first NUL.
    fn text(field: &[c_char]) -> String {
        let bytes: Vec<u8> = field
            .iter()
            .take_while(|byte| **byte != 0)
            .flat_map(|byte| byte.to_ne_bytes())
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// What Foundation tells of a volume; empty and `None` for what it does not give.
    #[derive(Default)]
    struct Resources {
        name: String,
        uuid: String,
        /// The capacity for important usage.
        important: Option<i64>,
        /// The capacity without what macOS could purge.
        plain: Option<i64>,
        /// Whether the medium can be taken out of the drive.
        removable: Option<bool>,
    }

    /// What Foundation tells of the volume at `mount`.
    fn resources(mount: &str) -> Resources {
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(mount), true);
        // SAFETY: the five keys are constants of Foundation, there on every macOS Sucrose runs on.
        let (name, uuid, important, plain, removable) = unsafe {
            (
                NSURLVolumeNameKey,
                NSURLVolumeUUIDStringKey,
                NSURLVolumeAvailableCapacityForImportantUsageKey,
                NSURLVolumeAvailableCapacityKey,
                NSURLVolumeIsRemovableKey,
            )
        };
        let keys = NSArray::from_slice(&[name, uuid, important, plain, removable]);
        let Ok(values) = url.resourceValuesForKeys_error(&keys) else {
            return Resources::default();
        };
        let text = |key| {
            values
                .objectForKey(key)
                .and_then(|value| value.downcast::<NSString>().ok())
                .map(|value| value.to_string())
                .unwrap_or_default()
        };
        let number = |key| {
            values
                .objectForKey(key)
                .and_then(|value| value.downcast::<NSNumber>().ok())
        };
        Resources {
            name: text(name),
            uuid: text(uuid),
            important: number(important).map(|bytes| bytes.longLongValue()),
            plain: number(plain).map(|bytes| bytes.longLongValue()),
            removable: number(removable).map(|answer| answer.boolValue()),
        }
    }

    /// The longest file name the volume at `mount` allows, 0 when it says none.
    fn name_max(mount: &str) -> i64 {
        let Ok(path) = CString::new(mount) else {
            return 0;
        };
        // SAFETY: `path` is NUL-terminated and only read.
        let longest = unsafe { libc::pathconf(path.as_ptr(), libc::_PC_NAME_MAX) };
        longest.max(0)
    }
}

/// The counters of every disk of a Mac, sorted by name.
///
/// A mounted disk image names a file as the place of its device, which is Apple's word for it (`kIOPropertyInterconnectFileKey`
/// in IOStorageProtocolCharacteristics.h). A device that says nothing about itself counts as a disk.
#[cfg(target_os = "macos")]
fn disk_counters() -> Vec<DiskCount> {
    objc2::rc::autoreleasepool(|_| {
        let mut disks: Vec<_> = crate::mac_registry::services(c"IOBlockStorageDriver")
            .iter()
            .filter_map(|driver| {
                let statistics = driver.dictionary("Statistics")?;
                let count = |name| u64::try_from(statistics.number(name)?).ok();
                Some(DiskCount {
                    name: driver.child_text(c"IOMedia", "BSD Name")?,
                    read: count("Bytes (Read)")?,
                    written: count("Bytes (Write)")?,
                    image: driver
                        .dictionary_above("Protocol Characteristics")
                        .and_then(|device| device.text("Physical Interconnect Location"))
                        .is_some_and(|place| place == "File"),
                })
            })
            .collect();
        disks.sort();
        disks
    })
}

/// Reads the Storage group of a Mac: the counters of its disks, read once a second by the caller, and the list of its
/// volumes, asked at most every 10 s. It exists only while a page needs the group (D-24).
#[cfg(target_os = "macos")]
pub struct StorageSampler {
    /// The disk counters the next rates are measured from.
    counted: Counted,
    /// The drives of the last good reading and when it was made.
    drives: Vec<DriveRow>,
    drives_at: Option<std::time::Instant>,
    /// The failure of the last reading of the volumes, kept until [`StorageSampler::take_drives_error`] hands it over.
    drives_error: Option<SysInfoError>,
}

#[cfg(target_os = "macos")]
impl StorageSampler {
    /// Takes the first reading of the disk counters, which the first rates are measured from.
    ///
    /// # Errors
    /// None on macOS: a Mac without a counted disk has no rates, and the volumes are listed all the same.
    pub fn new() -> Result<Self, SysInfoError> {
        Ok(Self {
            counted: Counted {
                disks: disk_counters(),
                at: std::time::Instant::now(),
            },
            drives: Vec::new(),
            drives_at: None,
            drives_error: None,
        })
    }

    /// The reading now: the disk rates since the last one and the volume list (read again when it is older than 10 s; a
    /// failed read keeps the last good list).
    ///
    /// # Errors
    /// None on macOS.
    pub fn read(&mut self) -> Result<StorageReadings, SysInfoError> {
        let counters = disk_counters();
        let now = std::time::Instant::now();
        let physical = self.counted.next(counters, now);
        if self.drives_at.is_none_or(|at| at.elapsed() >= DRIVES_EVERY) {
            self.drives_at = Some(now);
            match volumes::read() {
                Ok(rows) => self.drives = rows,
                Err(error) => self.drives_error = Some(error),
            }
        }
        Ok(StorageReadings {
            drives: self.drives.clone(),
            logical: physical.iter().filter(|disk| disk.name == TOTAL).cloned().collect(),
            physical,
        })
    }

    /// The failure of the last reading of the volumes, once; the group keeps the drives it had.
    pub fn take_drives_error(&mut self) -> Option<SysInfoError> {
        self.drives_error.take()
    }
}

/// Reads the Storage group (not available on this OS).
#[cfg(not(any(windows, target_os = "macos")))]
pub struct StorageSampler;

#[cfg(not(any(windows, target_os = "macos")))]
impl StorageSampler {
    /// Opens the counters.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn new() -> Result<Self, SysInfoError> {
        Err(SysInfoError::Unsupported("the disk counters"))
    }

    /// The reading now.
    ///
    /// # Errors
    /// [`SysInfoError::Unsupported`]: there is no provider on this OS.
    pub fn read(&mut self) -> Result<StorageReadings, SysInfoError> {
        Err(SysInfoError::Unsupported("the disk counters"))
    }

    /// The failure of the last read of the drives.
    pub fn take_drives_error(&mut self) -> Option<SysInfoError> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rates_are_paired_by_instance_name_in_the_order_of_the_read_counter() {
        let reads = vec![("C:".to_owned(), 10.0), ("_Total".to_owned(), 30.0)];
        let writes = vec![("_Total".to_owned(), 5.0), ("C:".to_owned(), 2.0)];

        let paired = pair(reads, &writes);

        assert_eq!(paired[0].name, "C:");
        assert!((paired[0].read - 10.0).abs() < f32::EPSILON);
        assert!((paired[0].write - 2.0).abs() < f32::EPSILON);
        assert_eq!(paired[1].name, "_Total");
        assert!((paired[1].write - 5.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_mounted_volume_becomes_a_drive_row() {
        let local = MacVolume {
            mount: "/".to_owned(),
            file_system: "apfs".to_owned(),
            flags: MNT_LOCAL,
            blocks: 1000,
            block_size: 4096,
            available: 1_638_400,
            removable: Some(false),
            name: "Disk".to_owned(),
            uuid: "00000000-0000-0000-0000-000000000000".to_owned(),
            name_max: 255,
        };
        assert_eq!(
            local.row(),
            Some(DriveRow {
                size: 4_096_000,
                name: "/".to_owned(),
                caption: "/".to_owned(),
                drive_type: 3,
                media_type: 12,
                compressed: false,
                free_space: 1_638_400,
                file_system: "apfs".to_owned(),
                volume_name: "Disk".to_owned(),
                description: "Local Fixed Disk".to_owned(),
                supports_disk_quotas: false,
                volume_serial_number: "00000000-0000-0000-0000-000000000000".to_owned(),
                maximum_component_length: 255,
                supports_file_based_compression: false,
            })
        );
        let drive = |flags: u32, removable: Option<bool>| {
            MacVolume {
                mount: "/Volumes/Other".to_owned(),
                flags,
                removable,
                ..local.clone()
            }
            .row()
            .map(|row| (row.drive_type, row.media_type, row.description, row.name, row.caption))
        };
        let other = || "/Volumes/Other".to_owned();
        let removable = Some((2, 11, "Removable Disk".to_owned(), other(), other()));
        let fixed = Some((3, 12, "Local Fixed Disk".to_owned(), other(), other()));
        // macOS sets the flag for every external disk. A USB hard disk is a fixed one, as Windows lists it.
        let external = MNT_LOCAL | MNT_REMOVABLE;
        assert_eq!(drive(external, Some(false)), fixed);
        assert_eq!(drive(external, Some(true)), removable);
        assert_eq!(drive(MNT_LOCAL, Some(true)), removable);
        // The flag is all there is when Foundation does not answer.
        assert_eq!(drive(external, None), removable);
        assert_eq!(drive(MNT_LOCAL, None), fixed);
        assert_eq!(
            drive(0, None),
            Some((4, 12, "Network Connection".to_owned(), other(), other()))
        );
        assert_eq!(drive(MNT_LOCAL | MNT_DONTBROWSE, Some(false)), None);
        assert_eq!(drive(MNT_DONTBROWSE, None), None);

        // More free than the size (purgeable space counted twice) never makes the used space negative.
        let full = MacVolume {
            available: u64::MAX,
            ..local
        };
        assert_eq!(full.row().map(|row| row.free_space), Some(4_096_000));

        // The capacity for important usage is what the Finder shows. macOS gives 0 for it on exFAT, where the plain capacity
        // is right; what the kernel last knew comes last, because it can be as old as the mount.
        assert_eq!(free_bytes(Some(9000), Some(5000), 2, 4096), 9000);
        for important in [None, Some(0), Some(-1)] {
            assert_eq!(free_bytes(important, Some(5000), 2, 4096), 5000, "{important:?}");
            assert_eq!(
                free_bytes(important, Some(0), 2, 4096),
                0,
                "{important:?}: a full volume"
            );
            assert_eq!(free_bytes(important, None, 2, 4096), 8192, "{important:?}");
        }
    }

    /// The counters of disks as `(name, read, written)`, none of them an image.
    fn counters(disks: &[(&str, u64, u64)]) -> Vec<DiskCount> {
        disks
            .iter()
            .map(|(name, read, written)| DiskCount {
                name: (*name).to_owned(),
                read: *read,
                written: *written,
                image: false,
            })
            .collect()
    }

    /// The rates as `(name, read, write)`.
    fn figures(disks: Vec<DiskThroughput>) -> Vec<(String, f32, f32)> {
        disks
            .into_iter()
            .map(|disk| (disk.name, disk.read, disk.write))
            .collect()
    }

    #[test]
    fn disk_counters_give_rates_and_a_total() {
        let before = counters(&[("disk0", 1000, 500), ("disk1", 0, 0)]);

        let after = counters(&[("disk0", 5096, 1524), ("disk1", 200, 100)]);
        assert_eq!(
            figures(rates(&before, &after, 2.0)),
            [
                ("disk0".to_owned(), 2048.0, 512.0),
                ("disk1".to_owned(), 100.0, 50.0),
                ("_Total".to_owned(), 2148.0, 562.0),
            ]
        );

        // A disk that came or went has no rate, and a counter that went back reads 0.
        let changed = counters(&[("disk0", 900, 700), ("disk2", 4096, 4096)]);
        assert_eq!(
            figures(rates(&before, &changed, 2.0)),
            [("disk0".to_owned(), 0.0, 100.0), ("_Total".to_owned(), 0.0, 100.0)]
        );

        // Without a disk in both readings there is no total to make up.
        assert_eq!(rates(&before, &[], 2.0), []);
        assert_eq!(rates(&[], &after, 2.0), []);
        assert_eq!(figures(rates(&before, &after, 0.0))[2], ("_Total".to_owned(), 0.0, 0.0));
    }

    #[test]
    fn a_mounted_disk_image_is_listed_but_not_counted_twice_in_the_total() {
        // The image's file is on disk0, so the 2000 bytes read from the image are among the 3000 of disk0.
        let disks = |read: u64, from_image: u64| {
            let mut disks = counters(&[("disk0", read, 0), ("disk3", from_image, 0)]);
            disks[1].image = true;
            disks
        };

        assert_eq!(
            figures(rates(&disks(0, 0), &disks(3000, 2000), 1.0)),
            [
                ("disk0".to_owned(), 3000.0, 0.0),
                ("disk3".to_owned(), 2000.0, 0.0),
                ("_Total".to_owned(), 3000.0, 0.0),
            ]
        );
    }

    #[test]
    fn a_reading_too_soon_gives_no_rate_and_loses_no_bytes() {
        let start = std::time::Instant::now();
        let after = |milliseconds| start + std::time::Duration::from_millis(milliseconds);
        let mut counted = Counted {
            disks: counters(&[("disk0", 0, 0)]),
            at: start,
        };

        // One write of 1 MiB that ends within the first millisecond is no gigabyte a second.
        let soon = counted.next(counters(&[("disk0", 0, 1_048_576)]), after(1));
        assert_eq!(
            figures(soon),
            [("disk0".to_owned(), 0.0, 0.0), ("_Total".to_owned(), 0.0, 0.0)]
        );
        let first = counted.next(counters(&[("disk0", 0, 1_048_576)]), after(1000));
        assert_eq!(figures(first)[1], ("_Total".to_owned(), 0.0, 1_048_576.0));
        // From then on each rate is measured from the reading before.
        let second = counted.next(counters(&[("disk0", 0, 1_048_676)]), after(2000));
        assert_eq!(figures(second)[1], ("_Total".to_owned(), 0.0, 100.0));
    }

    /// The disk macOS runs from is not taken for an image. The line says how many images there are: macOS mounts some of
    /// its own.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_disk_of_this_mac_is_no_image() {
        let disks = disk_counters();
        let images = disks.iter().filter(|disk| disk.image).count();
        crate::report(format_args!(
            "macos system: disk drivers={} images={images}",
            disks.len()
        ));
        assert!(disks.iter().any(|disk| !disk.image), "{disks:?}");
    }

    #[test]
    fn an_instance_without_a_write_rate_and_a_negative_rate_read_zero() {
        let paired = pair(vec![("D:".to_owned(), -4.0)], &[]);

        assert_eq!(paired[0].read.to_bits(), 0.0_f32.to_bits());
        assert_eq!(paired[0].write.to_bits(), 0.0_f32.to_bits());
    }
}
