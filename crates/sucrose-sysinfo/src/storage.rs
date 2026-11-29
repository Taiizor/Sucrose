//! The Storage group (WAPI-03): the logical drives from `Win32_LogicalDisk` and the disk throughput from the PDH
//! `LogicalDisk` and `PhysicalDisk` counters, in the legacy payload shape (`GetStorageInfo`).

use serde_json::{Value, json};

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

/// Reads the Storage group (placeholder until the providers land).
pub struct StorageSampler;

/// The Storage group of `readings`: the keys of the legacy `GetStorageInfo`.
#[must_use]
pub fn storage_snapshot(readings: &StorageReadings) -> Value {
    let _ = readings;
    json!({})
}

/// The Storage group of the legacy default, which a page sees before anything was read: `State` false and three empty lists.
#[must_use]
pub fn storage_unavailable() -> Value {
    json!({})
}
