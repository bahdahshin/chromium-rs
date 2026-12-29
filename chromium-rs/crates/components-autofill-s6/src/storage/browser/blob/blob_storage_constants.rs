// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/blob/blob_storage_constants.h` and `.cc`.
//!
//! The port follows the non-Android branch of the header: the values for
//! Android are not ported, as this crate covers Linux and ChromeOS.
//!
//! The C++ reads the limits from the process command line, and dies when a
//! value cannot be parsed. [`BlobStorageLimits::from_command_line`] takes the
//! command line as an argument, and returns an error where the C++ would fail.

use chromium_base::command_line::CommandLine;
use chromium_base::strings::string_to_int;

/// `kDefaultIPCMemorySize`.
pub const K_DEFAULT_IPC_MEMORY_SIZE: usize = 250 * 1024;
/// `kDefaultSharedMemorySize`.
pub const K_DEFAULT_SHARED_MEMORY_SIZE: usize = 10 * 1024 * 1024;
/// `kDefaultMaxBlobInMemorySpace`.
pub const K_DEFAULT_MAX_BLOB_IN_MEMORY_SPACE: usize = 500 * 1024 * 1024;
/// `kDefaultMaxBlobDiskSpace`.
pub const K_DEFAULT_MAX_BLOB_DISK_SPACE: u64 = 0;
/// `kDefaultMaxPageFileSize`.
pub const K_DEFAULT_MAX_PAGE_FILE_SIZE: u64 = 100 * 1024 * 1024;
/// `kDefaultMinPageFileSize`, for the non-Android branch.
pub const K_DEFAULT_MIN_PAGE_FILE_SIZE: u64 = 5 * 1024 * 1024;
/// `kDefaultMaxBlobInMemorySpaceUnderPressureRatio`, for the non-Android branch.
pub const K_DEFAULT_MAX_BLOB_IN_MEMORY_SPACE_UNDER_PRESSURE_RATIO: f32 = 0.002;

/// `kBlobFileTransportByFileTriggerSwitch`.
pub const K_BLOB_FILE_TRANSPORT_BY_FILE_TRIGGER_SWITCH: &str = "blob-transport-by-file-trigger";
/// `kBlobFileTransportMinFileSizeSwitch`.
const K_BLOB_FILE_TRANSPORT_MIN_FILE_SIZE_SWITCH: &str = "blob-transport-file-min-size";
/// `kBlobFileTransportMaxFileSizeSwitch`.
const K_BLOB_FILE_TRANSPORT_MAX_FILE_SIZE_SWITCH: &str = "blob-transport-file-max-size";
/// `kBlobSharedMemoryTransportMaxSizeSwitch`.
const K_BLOB_SHARED_MEMORY_TRANSPORT_MAX_SIZE_SWITCH: &str =
    "blob-transport-shared-memory-max-size";

/// `BlobStorageLimits`: the limits of the blob storage.
#[derive(Clone, Debug, PartialEq)]
pub struct BlobStorageLimits {
    /// The maximum amount of memory that can be sent in an IPC.
    pub max_ipc_memory_size: usize,
    /// The maximum size of a shared memory handle. It can be overridden with the
    /// "blob-transport-shared-memory-max-size" switch.
    pub max_shared_memory_size: usize,
    /// The maximum size of a bytes BlobDataItem. Only used for mojo based blob
    /// transportation.
    pub max_bytes_data_item_size: usize,
    /// The maximum amount of memory that can be used to store blobs.
    pub max_blob_in_memory_space: usize,
    /// The ratio applied to `max_blob_in_memory_space` to reduce memory usage under
    /// memory pressure.
    pub max_blob_in_memory_space_under_pressure_ratio: f32,
    /// The maximum amount of disk space that can be used.
    pub desired_max_disk_space: u64,
    /// The maximum disk space, which changes with the free space on the device.
    pub effective_max_disk_space: u64,
    /// The minimum file size used when paging blob items to disk. Items are
    /// combined until they reach at least this size.
    pub min_page_file_size: u64,
    /// The maximum file size that can be created.
    pub max_file_size: u64,
    /// The minimum size for transporting a blob with the file strategy. It is
    /// usually set with the "blob-transport-by-file-trigger" switch.
    pub override_file_transport_min_size: u64,
}

impl BlobStorageLimits {
    /// The limits with the default values, before any switch is applied.
    pub fn with_default_values() -> Self {
        Self {
            max_ipc_memory_size: K_DEFAULT_IPC_MEMORY_SIZE,
            max_shared_memory_size: K_DEFAULT_SHARED_MEMORY_SIZE,
            max_bytes_data_item_size: K_DEFAULT_SHARED_MEMORY_SIZE,
            max_blob_in_memory_space: K_DEFAULT_MAX_BLOB_IN_MEMORY_SPACE,
            max_blob_in_memory_space_under_pressure_ratio:
                K_DEFAULT_MAX_BLOB_IN_MEMORY_SPACE_UNDER_PRESSURE_RATIO,
            desired_max_disk_space: K_DEFAULT_MAX_BLOB_DISK_SPACE,
            effective_max_disk_space: K_DEFAULT_MAX_BLOB_DISK_SPACE,
            min_page_file_size: K_DEFAULT_MIN_PAGE_FILE_SIZE,
            max_file_size: K_DEFAULT_MAX_PAGE_FILE_SIZE,
            override_file_transport_min_size: 0,
        }
    }

    /// `BlobStorageLimits()`: the default limits, changed by the switches of
    /// `command_line`. Fails with the name and value of a switch that cannot be
    /// parsed, or when the result is not valid (the C++ CHECKs both).
    pub fn from_command_line(command_line: &CommandLine) -> Result<Self, String> {
        let mut limits = Self::with_default_values();
        if command_line.has_switch(K_BLOB_FILE_TRANSPORT_BY_FILE_TRIGGER_SWITCH) {
            let value = command_line.switch_value(K_BLOB_FILE_TRANSPORT_BY_FILE_TRIGGER_SWITCH);
            limits.override_file_transport_min_size = parse_switch(value, string_to_int::<u64>)?;
        }
        if command_line.has_switch(K_BLOB_SHARED_MEMORY_TRANSPORT_MAX_SIZE_SWITCH) {
            let value = command_line.switch_value(K_BLOB_SHARED_MEMORY_TRANSPORT_MAX_SIZE_SWITCH);
            limits.max_shared_memory_size = parse_switch(value, string_to_int::<usize>)?;
        }
        if command_line.has_switch(K_BLOB_FILE_TRANSPORT_MIN_FILE_SIZE_SWITCH) {
            let value = command_line.switch_value(K_BLOB_FILE_TRANSPORT_MIN_FILE_SIZE_SWITCH);
            limits.min_page_file_size = parse_switch(value, string_to_int::<u64>)?;
        }
        if command_line.has_switch(K_BLOB_FILE_TRANSPORT_MAX_FILE_SIZE_SWITCH) {
            let value = command_line.switch_value(K_BLOB_FILE_TRANSPORT_MAX_FILE_SIZE_SWITCH);
            limits.max_file_size = parse_switch(value, string_to_int::<u64>)?;
        }
        if !limits.is_valid() {
            return Err("blob storage limits are not valid".to_owned());
        }
        Ok(limits)
    }

    /// `IsValid()`: whether the current configuration is valid.
    pub fn is_valid(&self) -> bool {
        self.max_ipc_memory_size <= self.max_bytes_data_item_size
            && self.max_shared_memory_size <= self.max_bytes_data_item_size
            && self.min_page_file_size <= self.max_file_size
            && self.min_page_file_size <= self.max_blob_in_memory_space as u64
            && self.effective_max_disk_space <= self.desired_max_disk_space
    }

    /// `memory_limit_before_paging()`: the memory that can be used before items
    /// are paged to disk.
    pub fn memory_limit_before_paging(&self) -> usize {
        let limit = self.max_blob_in_memory_space as u64;
        if limit > self.min_page_file_size {
            // The result is smaller than `limit`, which is a usize.
            (limit - self.min_page_file_size) as usize
        } else {
            0
        }
    }

    /// `min_available_external_disk_space()`: if the disk space goes below this,
    /// no more disk quota is allocated. The product wraps on overflow, as the
    /// unsigned C++ arithmetic does.
    pub fn min_available_external_disk_space(&self) -> u64 {
        2u64.wrapping_mul(self.memory_limit_before_paging() as u64)
    }

    /// `IsDiskSpaceConstrained()`.
    pub fn is_disk_space_constrained(&self) -> bool {
        self.desired_max_disk_space != self.effective_max_disk_space
    }
}

/// Parses the value of a switch with `parse`. The error names the switch value,
/// as the C++ CHECK message does.
fn parse_switch<T>(value: &str, parse: impl Fn(&str) -> Option<T>) -> Result<T, String> {
    parse(value).ok_or_else(|| format!("Unable to parse {value}"))
}

/// `BlobStatus`: the state of a blob being built. The values are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum BlobStatus {
    /// The construction arguments are invalid. This is considered a bad IPC.
    ErrInvalidConstructionArguments = 0,
    /// There is not enough memory for the blob.
    ErrOutOfMemory = 1,
    /// A file could not be created or written to, such as on a full disk.
    ErrFileWriteFailed = 2,
    /// The renderer was destroyed while data was in transit.
    ErrSourceDiedInTransit = 3,
    /// The renderer destructed the blob before it was done transferring, and there
    /// were no outstanding references to keep the blob alive.
    ErrBlobDereferencedWhileBuilding = 4,
    /// A blob that was referenced during construction is broken, or a browser-side
    /// builder tries to build a blob with a blob reference that is not finished.
    ErrReferencedBlobBroken = 5,
    /// A file that was referenced during construction is not accessible to the
    /// renderer trying to create the blob.
    ErrReferencedFileUnavailable = 6,
    /// The blob has finished.
    Done = 200,
    /// Waiting for memory or file quota for the to-be transported data.
    PendingQuota = 201,
    /// Waiting for data to be transported (quota has been granted).
    PendingTransport = 202,
    /// Waiting for any operations involving dependent blobs after transport data
    /// has been populated.
    PendingReferencedBlobs = 203,
    /// Waiting for construction to begin.
    PendingConstruction = 204,
}

/// `BlobStatusCallback`.
pub type BlobStatusCallback = Box<dyn FnOnce(BlobStatus)>;

/// `BlobURLValidityCheckBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlobURLValidityCheckBehavior {
    #[default]
    Default,
    /// Where the storage key may not be opaque when it should be, Blob URLs with
    /// opaque origins can be registered and revoked.
    AllowOpaqueOriginStorageKeyMismatch,
}

/// `IPCBlobItemRequestStrategy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IPCBlobItemRequestStrategy {
    #[default]
    Unknown,
    Ipc,
    SharedMemory,
    File,
}

/// `BlobStatusIsError`: whether `status` is one of the error cases.
pub fn blob_status_is_error(status: BlobStatus) -> bool {
    (status as i32) <= (BlobStatus::ErrReferencedFileUnavailable as i32)
}

/// `BlobStatusIsPending`: whether `status` is one of the pending cases.
pub fn blob_status_is_pending(status: BlobStatus) -> bool {
    let status = status as i32;
    status >= BlobStatus::PendingQuota as i32 && status <= BlobStatus::PendingConstruction as i32
}

/// `BlobStatusIsBadIPC`: whether `status` is a bad IPC, which is a bad
/// construction argument.
pub fn blob_status_is_bad_ipc(status: BlobStatus) -> bool {
    status == BlobStatus::ErrInvalidConstructionArguments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits_are_valid() {
        let limits = BlobStorageLimits::with_default_values();
        assert!(limits.is_valid());
        assert_eq!(
            limits.memory_limit_before_paging(),
            K_DEFAULT_MAX_BLOB_IN_MEMORY_SPACE - K_DEFAULT_MIN_PAGE_FILE_SIZE as usize
        );
        assert!(!limits.is_disk_space_constrained());
    }

    #[test]
    fn memory_limit_before_paging_is_zero_when_paging_is_larger() {
        let mut limits = BlobStorageLimits::with_default_values();
        limits.max_blob_in_memory_space = 10;
        assert_eq!(limits.memory_limit_before_paging(), 0);
        assert_eq!(limits.min_available_external_disk_space(), 0);
    }

    #[test]
    fn invalid_when_effective_disk_space_is_above_desired() {
        let mut limits = BlobStorageLimits::with_default_values();
        limits.desired_max_disk_space = 1;
        limits.effective_max_disk_space = 2;
        assert!(!limits.is_valid());
        assert!(limits.is_disk_space_constrained());
    }

    #[test]
    fn status_classification() {
        assert!(blob_status_is_error(BlobStatus::ErrOutOfMemory));
        assert!(!blob_status_is_error(BlobStatus::Done));
        assert!(blob_status_is_pending(BlobStatus::PendingQuota));
        assert!(blob_status_is_pending(BlobStatus::PendingConstruction));
        assert!(!blob_status_is_pending(BlobStatus::Done));
        assert!(blob_status_is_bad_ipc(
            BlobStatus::ErrInvalidConstructionArguments
        ));
        assert!(!blob_status_is_bad_ipc(BlobStatus::ErrOutOfMemory));
    }

    #[test]
    fn from_command_line_reads_switches() {
        let command_line = CommandLine::from_argv([
            "chrome",
            "--blob-transport-file-min-size=1000",
            "--blob-transport-file-max-size=5000",
        ]);
        let limits = BlobStorageLimits::from_command_line(&command_line);
        assert_eq!(limits.as_ref().map(|l| l.min_page_file_size), Ok(1000));
        assert_eq!(limits.as_ref().map(|l| l.max_file_size), Ok(5000));
    }

    #[test]
    fn from_command_line_rejects_bad_value() {
        let command_line = CommandLine::from_argv(["chrome", "--blob-transport-file-min-size=x"]);
        assert_eq!(
            BlobStorageLimits::from_command_line(&command_line),
            Err("Unable to parse x".to_owned())
        );
    }
}
