// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/storage/storage_configuration.h` and `.cc`.
//!
//! Differences from the C++:
//! - `base::FilePath` is `std::path::PathBuf`, and `FilePath::StringType` is
//!   `std::ffi::OsString`, which holds the same bytes on Linux.
//! - The `set_*` methods take the value and return it, so that a chain can
//!   start from a new value, as the C++ chains start from temporaries.
//! - `ProduceQueuesOptions` is an ordinary method. The C++ makes it virtual so
//!   that tests can override it; Rust tests build their own list instead.
//! - The `scoped_refptr` of the resources are `Arc`s.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chromium_base::time::TimeDelta;
use chromium_proto::components::reporting::proto::synced::record_constants::Priority;

use crate::resource_manager::ResourceManager;

/// `StorageOptions::QueuesOptionsList`: the queues with their priorities, in
/// the order from logically lowest to highest.
pub type QueuesOptionsList = Vec<(Priority, QueueOptions)>;

const MIB: u64 = 1024 * 1024;

// Parameters of the individual queues.
const SECURITY_QUEUE_SUBDIR: &str = "Security";
const SECURITY_QUEUE_PREFIX: &str = "P_Security";
const IMMEDIATE_QUEUE_SUBDIR: &str = "Immediate";
const IMMEDIATE_QUEUE_PREFIX: &str = "P_Immediate";
const FAST_BATCH_QUEUE_SUBDIR: &str = "FastBatch";
const FAST_BATCH_QUEUE_PREFIX: &str = "P_FastBatch";
const FAST_BATCH_UPLOAD_PERIOD: TimeDelta = TimeDelta::from_secs(1);
const SLOW_BATCH_QUEUE_SUBDIR: &str = "SlowBatch";
const SLOW_BATCH_QUEUE_PREFIX: &str = "P_SlowBatch";
const SLOW_BATCH_UPLOAD_PERIOD: TimeDelta = TimeDelta::from_secs(20);
const BACKGROUND_QUEUE_SUBDIR: &str = "Background";
const BACKGROUND_QUEUE_PREFIX: &str = "P_Background";
const BACKGROUND_QUEUE_UPLOAD_PERIOD: TimeDelta = TimeDelta::from_minutes(1);
const MANUAL_QUEUE_SUBDIR: &str = "Manual";
const MANUAL_QUEUE_PREFIX: &str = "P_Manual";
const MANUAL_UPLOAD_PERIOD: TimeDelta = TimeDelta::MAX;
const MANUAL_LACROS_QUEUE_SUBDIR: &str = "ManualLacros";
const MANUAL_LACROS_QUEUE_PREFIX: &str = "P_ManualLacros";

/// Failed upload retry delay: if an upload fails and there are no more
/// incoming events, the collected events are uploaded again after that long.
const FAILED_UPLOAD_RETRY_DELAY: TimeDelta = TimeDelta::from_secs(3);

/// `reporting::StorageOptions`: the options of a storage, and its resources.
#[derive(Clone)]
pub struct StorageOptions {
    // Subdirectory of the location assigned for this storage.
    directory: PathBuf,
    // Public key for signature verification when the encryption key is
    // delivered to the storage.
    signature_verification_public_key: String,
    // Maximum record size.
    max_record_size: usize,
    // Resources management.
    memory_resource: Arc<ResourceManager>,
    disk_space_resource: Arc<ResourceManager>,
}

impl StorageOptions {
    /// `StorageOptions::kSecurityUploadPeriod`.
    pub const SECURITY_UPLOAD_PERIOD: TimeDelta = TimeDelta::from_secs(2);

    /// Creates the options with the defaults: 4 MiB of memory, 64 MiB of disk
    /// space and records of at most 1 MiB.
    pub fn new() -> Self {
        Self {
            directory: PathBuf::new(),
            signature_verification_public_key: String::new(),
            max_record_size: MIB as usize,
            memory_resource: ResourceManager::new(4 * MIB),
            disk_space_resource: ResourceManager::new(64 * MIB),
        }
    }

    /// Sets the directory of the storage.
    pub fn set_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.directory = directory.into();
        self
    }

    /// Generates the queues with their priorities, ordered from logically
    /// lowest to highest. The order is not that of the `Priority` values.
    pub fn produce_queues_options(&self) -> QueuesOptionsList {
        vec![
            (
                Priority::MANUAL_BATCH_LACROS,
                QueueOptions::new(self)
                    .set_subdirectory(MANUAL_LACROS_QUEUE_SUBDIR)
                    .set_file_prefix(MANUAL_LACROS_QUEUE_PREFIX)
                    .set_upload_period(MANUAL_UPLOAD_PERIOD)
                    .set_upload_retry_delay(FAILED_UPLOAD_RETRY_DELAY),
            ),
            (
                Priority::MANUAL_BATCH,
                QueueOptions::new(self)
                    .set_subdirectory(MANUAL_QUEUE_SUBDIR)
                    .set_file_prefix(MANUAL_QUEUE_PREFIX)
                    .set_upload_period(MANUAL_UPLOAD_PERIOD)
                    .set_upload_retry_delay(FAILED_UPLOAD_RETRY_DELAY),
            ),
            (
                Priority::BACKGROUND_BATCH,
                QueueOptions::new(self)
                    .set_subdirectory(BACKGROUND_QUEUE_SUBDIR)
                    .set_file_prefix(BACKGROUND_QUEUE_PREFIX)
                    .set_upload_period(BACKGROUND_QUEUE_UPLOAD_PERIOD),
            ),
            (
                Priority::SLOW_BATCH,
                QueueOptions::new(self)
                    .set_subdirectory(SLOW_BATCH_QUEUE_SUBDIR)
                    .set_file_prefix(SLOW_BATCH_QUEUE_PREFIX)
                    .set_upload_period(SLOW_BATCH_UPLOAD_PERIOD),
            ),
            (
                Priority::FAST_BATCH,
                QueueOptions::new(self)
                    .set_subdirectory(FAST_BATCH_QUEUE_SUBDIR)
                    .set_file_prefix(FAST_BATCH_QUEUE_PREFIX)
                    .set_upload_period(FAST_BATCH_UPLOAD_PERIOD),
            ),
            (
                Priority::IMMEDIATE,
                QueueOptions::new(self)
                    .set_subdirectory(IMMEDIATE_QUEUE_SUBDIR)
                    .set_file_prefix(IMMEDIATE_QUEUE_PREFIX)
                    .set_upload_retry_delay(FAILED_UPLOAD_RETRY_DELAY),
            ),
            (
                Priority::SECURITY,
                QueueOptions::new(self)
                    .set_subdirectory(SECURITY_QUEUE_SUBDIR)
                    .set_file_prefix(SECURITY_QUEUE_PREFIX)
                    .set_upload_period(Self::SECURITY_UPLOAD_PERIOD),
            ),
        ]
    }

    /// Sets the public key that verifies the signature of the encryption key.
    pub fn set_signature_verification_public_key(
        mut self,
        signature_verification_public_key: impl Into<String>,
    ) -> Self {
        self.signature_verification_public_key = signature_verification_public_key.into();
        self
    }

    /// Sets the maximum record size.
    pub fn set_max_record_size(mut self, max_record_size: usize) -> Self {
        self.max_record_size = max_record_size;
        self
    }

    /// Sets the total size of the files, with a new disk space resource.
    pub fn set_max_total_files_size(mut self, max_total_files_size: u64) -> Self {
        self.disk_space_resource = ResourceManager::new(max_total_files_size);
        self
    }

    /// Sets the total size of the memory, with a new memory resource.
    pub fn set_max_total_memory_size(mut self, max_total_memory_size: u64) -> Self {
        self.memory_resource = ResourceManager::new(max_total_memory_size);
        self
    }

    /// Returns the directory of the storage.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Returns the public key of the signature verification.
    pub fn signature_verification_public_key(&self) -> &str {
        &self.signature_verification_public_key
    }

    /// Returns the maximum record size.
    pub fn max_record_size(&self) -> usize {
        self.max_record_size
    }

    /// Returns the total size of the files.
    pub fn max_total_files_size(&self) -> u64 {
        self.disk_space_resource.get_total()
    }

    /// Returns the total size of the memory.
    pub fn max_total_memory_size(&self) -> u64 {
        self.memory_resource.get_total()
    }

    /// Returns the resource of the disk space.
    pub fn disk_space_resource(&self) -> Arc<ResourceManager> {
        Arc::clone(&self.disk_space_resource)
    }

    /// Returns the resource of the memory.
    pub fn memory_resource(&self) -> Arc<ResourceManager> {
        Arc::clone(&self.memory_resource)
    }
}

impl Default for StorageOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// `reporting::QueueOptions`: the options of one queue of a storage. It holds
/// a copy of the storage options it is based on.
#[derive(Clone)]
pub struct QueueOptions {
    // Whole storage options, which these queue options are based on.
    storage_options: StorageOptions,
    // Subdirectory of the storage location assigned to this queue.
    directory: PathBuf,
    // Prefix of the data files assigned to this queue.
    file_prefix: OsString,
    // Time period the data is uploaded with. Zero means that the data is
    // uploaded right after a new record is stored. Infinity means that the
    // flush is called from time to time.
    upload_period: TimeDelta,
    // Retry delay for a failed upload. Zero means that it is not retried.
    upload_retry_delay: TimeDelta,
    // Whether the queue can shed records.
    can_shed_records: bool,
    // Cut-off file size of an individual queue. When a file exceeds it, a new
    // file is created for further records.
    max_single_file_size: u64,
}

impl QueueOptions {
    /// Creates the options of a queue based on `storage_options`.
    pub fn new(storage_options: &StorageOptions) -> Self {
        Self {
            storage_options: storage_options.clone(),
            directory: PathBuf::new(),
            file_prefix: OsString::new(),
            upload_period: TimeDelta::ZERO,
            upload_retry_delay: TimeDelta::ZERO,
            can_shed_records: true,
            max_single_file_size: 2 * MIB,
        }
    }

    /// Sets the subdirectory of the queue, under the directory of the storage.
    pub fn set_subdirectory(mut self, subdirectory: impl AsRef<OsStr>) -> Self {
        self.directory = self.storage_options.directory().join(subdirectory.as_ref());
        self
    }

    /// Sets the prefix of the data files of the queue.
    pub fn set_file_prefix(mut self, file_prefix: impl Into<OsString>) -> Self {
        self.file_prefix = file_prefix.into();
        self
    }

    /// Sets the upload period.
    pub fn set_upload_period(mut self, upload_period: TimeDelta) -> Self {
        self.upload_period = upload_period;
        self
    }

    /// Sets the retry delay of a failed upload.
    pub fn set_upload_retry_delay(mut self, upload_retry_delay: TimeDelta) -> Self {
        self.upload_retry_delay = upload_retry_delay;
        self
    }

    /// Sets the cut-off size of a file.
    pub fn set_max_single_file_size(mut self, max_single_file_size: u64) -> Self {
        self.max_single_file_size = max_single_file_size;
        self
    }

    /// Sets whether the queue can shed records.
    pub fn set_can_shed_records(mut self, can_shed_records: bool) -> Self {
        self.can_shed_records = can_shed_records;
        self
    }

    /// Returns the directory of the queue.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    /// Returns the prefix of the data files.
    pub fn file_prefix(&self) -> &OsStr {
        &self.file_prefix
    }

    /// Returns the maximum record size of the storage.
    pub fn max_record_size(&self) -> usize {
        self.storage_options.max_record_size()
    }

    /// Returns the total size of the files of the storage.
    pub fn max_total_files_size(&self) -> u64 {
        self.storage_options.max_total_files_size()
    }

    /// Returns the total size of the memory of the storage.
    pub fn max_total_memory_size(&self) -> u64 {
        self.storage_options.max_total_memory_size()
    }

    /// Returns the cut-off size of a file.
    pub fn max_single_file_size(&self) -> u64 {
        self.max_single_file_size
    }

    /// Returns the upload period.
    pub fn upload_period(&self) -> TimeDelta {
        self.upload_period
    }

    /// Returns the retry delay of a failed upload.
    pub fn upload_retry_delay(&self) -> TimeDelta {
        self.upload_retry_delay
    }

    /// Returns whether the queue can shed records.
    pub fn can_shed_records(&self) -> bool {
        self.can_shed_records
    }

    /// Returns the resource of the disk space.
    pub fn disk_space_resource(&self) -> Arc<ResourceManager> {
        self.storage_options.disk_space_resource()
    }

    /// Returns the resource of the memory.
    pub fn memory_resource(&self) -> Arc<ResourceManager> {
        self.storage_options.memory_resource()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_cpp() {
        let options = StorageOptions::new();
        assert_eq!(options.max_record_size(), MIB as usize);
        assert_eq!(options.max_total_memory_size(), 4 * MIB);
        assert_eq!(options.max_total_files_size(), 64 * MIB);
        assert_eq!(options.directory(), Path::new(""));
        assert_eq!(options.signature_verification_public_key(), "");
        assert_eq!(
            StorageOptions::SECURITY_UPLOAD_PERIOD,
            TimeDelta::from_secs(2)
        );
    }

    #[test]
    fn queue_options_defaults_match_the_cpp() {
        let queue = QueueOptions::new(&StorageOptions::new());
        assert!(queue.directory().as_os_str().is_empty());
        assert!(queue.file_prefix().is_empty());
        assert_eq!(queue.upload_period(), TimeDelta::ZERO);
        assert_eq!(queue.upload_retry_delay(), TimeDelta::ZERO);
        assert!(queue.can_shed_records());
        assert_eq!(queue.max_single_file_size(), 2 * MIB);
    }

    #[test]
    fn queues_are_listed_in_order_with_their_parameters() {
        let options = StorageOptions::new().set_directory("/var/reporting");
        let queues = options.produce_queues_options();
        let priorities: Vec<i32> = queues.iter().map(|(priority, _)| priority.0).collect();
        assert_eq!(priorities, vec![7, 5, 4, 3, 2, 1, 6]);

        let (priority, security) = &queues[6];
        assert_eq!(*priority, Priority::SECURITY);
        assert_eq!(security.directory(), Path::new("/var/reporting/Security"));
        assert_eq!(security.file_prefix(), OsStr::new("P_Security"));
        assert_eq!(security.upload_period(), TimeDelta::from_secs(2));
        assert_eq!(security.upload_retry_delay(), TimeDelta::ZERO);

        let (priority, immediate) = &queues[5];
        assert_eq!(*priority, Priority::IMMEDIATE);
        assert_eq!(immediate.directory(), Path::new("/var/reporting/Immediate"));
        assert_eq!(immediate.file_prefix(), OsStr::new("P_Immediate"));
        assert_eq!(immediate.upload_period(), TimeDelta::ZERO);
        assert_eq!(immediate.upload_retry_delay(), TimeDelta::from_secs(3));

        let (priority, manual) = &queues[1];
        assert_eq!(*priority, Priority::MANUAL_BATCH);
        assert_eq!(manual.upload_period(), TimeDelta::MAX);
        assert_eq!(manual.upload_retry_delay(), TimeDelta::from_secs(3));

        let (priority, background) = &queues[2];
        assert_eq!(*priority, Priority::BACKGROUND_BATCH);
        assert_eq!(background.upload_period(), TimeDelta::from_minutes(1));
        assert_eq!(background.file_prefix(), OsStr::new("P_Background"));
    }

    #[test]
    fn queues_share_the_resources_of_their_storage() {
        let options = StorageOptions::new().set_max_total_files_size(10);
        let queue = QueueOptions::new(&options);
        assert!(Arc::ptr_eq(
            &queue.disk_space_resource(),
            &options.disk_space_resource()
        ));
        assert_eq!(queue.max_total_files_size(), 10);
        assert_eq!(queue.max_record_size(), MIB as usize);
    }
}
