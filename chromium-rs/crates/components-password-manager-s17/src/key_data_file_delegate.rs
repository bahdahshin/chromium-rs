// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/lib/key_data_file_delegate.{h,cc}`.
//!
//! The C++ class keeps the keys in a `PersistentProto<KeyDataProto>`, which
//! reads and writes a file. The file handling is in `components-metrics-s3`,
//! where the proto is behind a `RefCell` guard, so it cannot lend the
//! `&KeyProto` that [`StorageDelegate::get_key`] returns. The class therefore
//! takes the calls it makes on the proto as the trait [`KeyDataStore`]. The
//! proto stays owned by the store, and the store lends it.
//!
//! The C++ `PersistentProto` calls its read and write callbacks itself. Here
//! the caller that drives the store passes their results to [`KeyDataFileDelegate::on_read`]
//! and [`KeyDataFileDelegate::on_write`].

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use chromium_base::token::Random;
use chromium_proto::components::metrics::structured::lib::proto::key::{KeyDataProto, KeyProto};
use components_metrics_s3::structured::key_data::StorageDelegate;
use components_metrics_s3::structured::key_util::generate_new_key;
use components_metrics_s3::structured::persistent_proto_internal::{ReadStatus, WriteStatus};
use components_metrics_s6::structured::lib::histogram_util::{
    log_internal_error, StructuredMetricsError,
};

/// The calls that [`KeyDataFileDelegate`] makes on its `PersistentProto`.
pub trait KeyDataStore {
    /// `PersistentProto::get()`: the keys. The proto is always there, as the C++
    /// dereferences it without a check.
    fn proto(&self) -> &KeyDataProto;

    /// `PersistentProto::get()` with a mutable reference.
    fn proto_mut(&mut self) -> &mut KeyDataProto;

    /// `PersistentProto::QueueWrite()`: the proto is written to its file.
    fn queue_write(&mut self);

    /// `PersistentProto::Purge()`: the proto is cleared and its file is deleted.
    fn purge(&mut self);

    /// `PersistentProto::StartWriteForTesting()`: the proto is written now.
    fn start_write_for_testing(&mut self);
}

/// The number of whole days in `delta`, as `TimeDelta::InDays()`. The result is
/// saturated to the range of `int`.
fn in_days(delta: TimeDelta) -> i64 {
    delta
        .in_days()
        .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
}

/// File-backed `KeyData::StorageDelegate`.
pub struct KeyDataFileDelegate<S: KeyDataStore> {
    /// Whether the store has been read from disk.
    is_initialized: bool,
    /// Run once, when the keys have been loaded. `None` after it has run.
    on_initialized_callback: Option<Box<dyn FnOnce()>>,
    /// The keys, in a file.
    proto: S,
    /// The random numbers for new keys.
    random: Rc<dyn Random>,
    /// Where the internal errors are recorded.
    histograms: Histograms,
}

impl<S: KeyDataStore> KeyDataFileDelegate<S> {
    /// `KeyDataFileDelegate(path, save_delay, on_initialized_callback)`. The
    /// store has been created for the file; `on_read` must be called once it
    /// has been read.
    pub fn new(
        proto: S,
        random: Rc<dyn Random>,
        histograms: Histograms,
        on_initialized_callback: Box<dyn FnOnce()>,
    ) -> Self {
        Self {
            is_initialized: false,
            on_initialized_callback: Some(on_initialized_callback),
            proto,
            random,
            histograms,
        }
    }

    /// `KeyDataFileDelegate::OnRead`: the read of the file is done. Errors are
    /// recorded, and then the initialized callback runs.
    pub fn on_read(&mut self, status: ReadStatus) {
        self.is_initialized = true;
        match status {
            ReadStatus::Ok | ReadStatus::Missing => {}
            ReadStatus::ReadError => {
                log_internal_error(&self.histograms, StructuredMetricsError::KeyReadError);
            }
            ReadStatus::ParseError => {
                log_internal_error(&self.histograms, StructuredMetricsError::KeyParseError);
            }
        }
        if let Some(callback) = self.on_initialized_callback.take() {
            callback();
        }
    }

    /// `KeyDataFileDelegate::OnWrite`: a write of the file is done.
    pub fn on_write(&mut self, status: WriteStatus) {
        match status {
            WriteStatus::Ok => {}
            WriteStatus::WriteError => {
                log_internal_error(&self.histograms, StructuredMetricsError::KeyWriteError);
            }
            WriteStatus::SerializationError => {
                log_internal_error(
                    &self.histograms,
                    StructuredMetricsError::KeySerializationError,
                );
            }
        }
    }

    /// `KeyDataFileDelegate::WriteNowForTesting`: writes the keys to the file
    /// now.
    pub fn write_now_for_testing(&mut self) {
        self.proto.start_write_for_testing();
    }
}

impl<S: KeyDataStore> StorageDelegate for KeyDataFileDelegate<S> {
    /// `IsReady()`.
    fn is_ready(&self) -> bool {
        self.is_initialized
    }

    /// `GetKey(project_name_hash)`: the key of the project, if there is one.
    fn get_key(&self, project_name_hash: u64) -> Option<&KeyProto> {
        self.proto.proto().keys.get(&project_name_hash)
    }

    /// `UpsertKey`: a new key is generated for the project, with its last
    /// rotation and rotation period in days, and the keys are queued to be
    /// written.
    fn upsert_key(
        &mut self,
        project_name_hash: u64,
        last_key_rotation: TimeDelta,
        key_rotation_period: TimeDelta,
    ) {
        let key = self
            .proto
            .proto_mut()
            .keys
            .entry(project_name_hash)
            .or_default();
        key.key = Some(generate_new_key(self.random.as_ref()));
        key.last_rotation = Some(in_days(last_key_rotation));
        key.rotation_period = Some(in_days(key_rotation_period));
        self.proto.queue_write();
    }

    /// `Purge()`.
    fn purge(&mut self) {
        self.proto.purge();
    }
}

#[cfg(test)]
mod tests;
