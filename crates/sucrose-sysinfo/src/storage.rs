//! The Storage group (WAPI-03): the logical drives from `Win32_LogicalDisk` and the disk throughput from the PDH
//! `LogicalDisk` and `PhysicalDisk` counters, in the legacy payload shape (`GetStorageInfo`). The sampler is made by the
//! caller when a page wants the group and closes its counters when dropped (D-24).

use serde_json::{Value, json};

use crate::{SysInfoError, float, storage_units};

/// One `Win32_LogicalDisk` instance with the fields the legacy `StorageSensor` carries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DriveRow {
    /// The size in bytes.
    pub size: i64,
    /// The drive letter with its colon.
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
    /// The volume serial number.
    pub volume_serial_number: String,
    /// The longest file name component the file system allows.
    pub maximum_component_length: i64,
    /// The file system supports file based compression.
    pub supports_file_based_compression: bool,
}

/// The read and write rate of one disk instance, in bytes per second.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DiskThroughput {
    /// The PDH instance name.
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
#[cfg_attr(not(windows), allow(dead_code))]
#[allow(clippy::cast_possible_truncation)]
fn rate(value: f64) -> f32 {
    value.max(0.0) as f32
}

/// How long the drive list of `Win32_LogicalDisk` is kept before WMI is asked again (the legacy peak time, 10 s).
#[cfg(windows)]
const DRIVES_EVERY: std::time::Duration = std::time::Duration::from_secs(10);

/// The WMI read of the logical drives.
#[cfg(windows)]
mod drives {
    use wmi::{Variant, WMIConnection};

    use super::DriveRow;
    use crate::{SysInfoError, wmi_info::query::Instance};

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
        let failed = |call: &'static str, error: &wmi::WMIError| SysInfoError::Os {
            call,
            message: error.to_string(),
        };
        let connection = WMIConnection::new().map_err(|error| failed("WMI connect", &error))?;
        let rows: Vec<Instance> = connection
            .raw_query(
                "SELECT Size, DriveType, MediaType, FreeSpace, Name, Caption, FileSystem, VolumeName, Description, \
                 MaximumComponentLength, Compressed, VolumeSerialNumber, SupportsDiskQuotas, SupportsFileBasedCompression \
                 FROM Win32_LogicalDisk",
            )
            .map_err(|error| failed("WMI query", &error))?;
        let text = |row: &Instance, key: &str| crate::wmi_info::query::text(row, key);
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

/// Reads the Storage group (not available on this OS).
#[cfg(not(windows))]
pub struct StorageSampler;

#[cfg(not(windows))]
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
    fn an_instance_without_a_write_rate_and_a_negative_rate_read_zero() {
        let paired = pair(vec![("D:".to_owned(), -4.0)], &[]);

        assert_eq!(paired[0].read.to_bits(), 0.0_f32.to_bits());
        assert_eq!(paired[0].write.to_bits(), 0.0_f32.to_bits());
    }
}
