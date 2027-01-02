// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/health/health_module_delegate_impl.{h,cc}`.
//!
//! Differences from the C++:
//! - The `HealthModuleFiles` is used only to read the history at `Init`, and
//!   it is dropped after that. The C++ keeps it, but nothing reads it after
//!   `Init`: `DoPostHealthRecord` keeps the records in memory. Keeping it would
//!   also keep the `Histograms`, which is not `Send`.
//! - The `storage_used_` counter of the C++ is incremented and never read, so
//!   it is not kept.
//! - The "is initialized" check of `DoPostHealthRecord` reads the flag that
//!   this type sets at a successful `Init`, which is the same flag as the one of
//!   the base class.

use std::path::PathBuf;

use chromium_base::metrics::Histograms;
use chromium_proto::components::reporting::proto::synced::health::{
    ERPHealthData, HealthDataHistory,
};
use chromium_proto::wire::Message;
use components_reporting_s1::status::{error, Status};
use components_reporting_s2::health_module_delegate::{
    HealthCallback, HealthModuleDelegateImpl as DelegateImpl,
};
use components_services_s5::health_module_files::HealthModuleFiles;

/// The overhead of one element of a repeated message field, in bytes.
const K_REPEATED_PTR_FIELD_OVERHEAD: usize = 2;

/// The base name of the history files.
const K_HISTORY_FILE_BASENAME: &str = "health_info_";

/// The default size of the history storage.
const K_NAX_HISTORY_STORAGE: usize = 100 * 1024;

/// `reporting::HealthModuleDelegateImpl`.
pub struct HealthModuleDelegateImpl {
    directory: PathBuf,
    file_base_name: String,
    max_history_storage: usize,
    data_in_memory: ERPHealthData,
    initialized: bool,
}

impl HealthModuleDelegateImpl {
    /// Creates the delegate for the history files in `directory`, with the
    /// default storage size and base name.
    pub fn new_default(directory: PathBuf) -> Self {
        Self::new(directory, K_NAX_HISTORY_STORAGE, K_HISTORY_FILE_BASENAME)
    }

    /// `HealthModuleDelegateImpl(directory, max_history_storage, file_base_name)`.
    pub fn new(directory: PathBuf, max_history_storage: usize, file_base_name: &str) -> Self {
        Self {
            directory,
            file_base_name: file_base_name.to_owned(),
            max_history_storage,
            data_in_memory: ERPHealthData::default(),
            initialized: false,
        }
    }
}

impl DelegateImpl for HealthModuleDelegateImpl {
    fn do_init(&mut self) -> Status {
        let max_storage = u32::try_from(self.max_history_storage).unwrap_or(u32::MAX);
        let histograms = Histograms::default();
        let Some(files) = HealthModuleFiles::create(
            &self.directory,
            &self.file_base_name,
            max_storage,
            &histograms,
        ) else {
            return Status::new(error::FAILED_PRECONDITION, "Could not create history files");
        };
        files.populate_history(&mut self.data_in_memory);
        self.initialized = true;
        Status::default()
    }

    fn do_get_erp_health_data(&self, cb: HealthCallback) {
        cb(self.data_in_memory.clone());
    }

    fn do_post_health_record(&mut self, record: HealthDataHistory) {
        let record_space = record.encode().len();
        if record_space > self.max_history_storage {
            // Health record exceeded max storage.
            return;
        }
        if !self.initialized {
            return;
        }
        let history_space = self.data_in_memory.encode().len();
        if history_space + record_space > self.max_history_storage {
            let mut removable_space = 0usize;
            let mut index_removed = 0usize;
            // Find out how many elements must be deleted to make room.
            while index_removed < self.data_in_memory.history.len() {
                removable_space += self.data_in_memory.history[index_removed].encode().len()
                    + K_REPEATED_PTR_FIELD_OVERHEAD;
                if history_space + record_space - removable_space <= self.max_history_storage {
                    break;
                }
                index_removed += 1;
            }
            let to_delete = (index_removed + 1).min(self.data_in_memory.history.len());
            self.data_in_memory.history.drain(0..to_delete);
        }
        self.data_in_memory.history.push(record);
    }
}
