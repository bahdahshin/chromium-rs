// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/signal_database.h`.

use chromium_base::time::Time;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::database::ukm_types::UmaMetricEntry;

/// `SignalDatabase::SuccessCallback`: receives whether the operation succeeded.
pub type SuccessCallback = Box<dyn FnOnce(bool)>;

/// `SignalDatabase::Sample`: a time and a value.
pub type Sample = (Time, i32);

/// `SignalDatabase::DbEntry`.
pub type DbEntry = UmaMetricEntry;

/// `SignalDatabase::EntriesCallback`: receives the entries.
pub type EntriesCallback = Box<dyn FnOnce(Vec<DbEntry>)>;

/// `SignalDatabase`: stores histogram signals and user action events. The
/// signal samples are bucketed by day, lazily, for storage and retrieval. A
/// periodic job compacts and deletes old entries.
pub trait SignalDatabase {
    /// Initializes the database. It must run before the other methods.
    fn initialize(&mut self, callback: SuccessCallback);

    /// Writes a UMA sample. Sample times are converted to the delta from UTC
    /// midnight, for compact storage.
    fn write_sample(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        value: Option<i32>,
        callback: SuccessCallback,
    );

    /// Returns the signals collected between two times, both ends included. The
    /// entries come in `callback`.
    fn get_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        start_time: Time,
        end_time: Time,
        callback: EntriesCallback,
    );

    /// Returns all the entries of the database, or `None` when there are none
    /// loaded. Entries that were deleted may still be cached in memory, so the
    /// caller filters them by time.
    fn get_all_samples(&mut self) -> Option<&[DbEntry]>;

    /// Deletes the entries whose end time is earlier than `end_time`.
    fn delete_samples(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        end_time: Time,
        callback: SuccessCallback,
    );

    /// Compacts the signals collected on the day of `time`. Do not run it on the
    /// current day, which races with reads and writes. It is meant for the
    /// previous day, from a background job. The database works without it.
    fn compact_samples_for_day(
        &mut self,
        signal_type: SignalType,
        name_hash: u64,
        time: Time,
        callback: SuccessCallback,
    );
}
