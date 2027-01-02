// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/storage/storage_module_interface.h` and
//! `.cc`.

use chromium_proto::components::reporting::proto::synced::record::Record;
use chromium_proto::components::reporting::proto::synced::record_constants::Priority;
use components_reporting_s1::status::Status;

/// `StorageModuleInterface::EnqueueCallback`.
pub type EnqueueCallback = Box<dyn FnOnce(Status)>;

/// `StorageModuleInterface::FlushCallback`.
pub type FlushCallback = Box<dyn FnOnce(Status)>;

/// `StorageModuleInterface`: the storage that records are added to. It is
/// shared, as the C++ class is reference counted, so its methods take
/// `&self`: an implementation keeps its state in a cell.
pub trait StorageModuleInterface {
    /// Adds `record` (taking ownership) to the storage according to the
    /// `priority`. On completion, `callback` is called.
    fn add_record(&self, priority: Priority, record: Record, callback: EnqueueCallback);

    /// Initiates upload of collected records according to the priority.
    /// Called usually for a queue with an infinite or very large upload period.
    /// Multiple `flush` calls can safely run in parallel. Returns error if
    /// cannot start upload.
    fn flush(&self, priority: Priority, callback: FlushCallback);
}
