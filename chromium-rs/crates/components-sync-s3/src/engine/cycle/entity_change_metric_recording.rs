// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/entity_change_metric_recording.h` and `.cc`.

use chromium_base::metrics::Histograms;
use components_sync_base_2::data_type::{data_type_to_histogram_suffix, DataType};

const ENTITY_CHANGE_HISTOGRAM_PREFIX: &str = "Sync.DataTypeEntityChange.";

/// `DataTypeEntityChange`: the kinds of change that are recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DataTypeEntityChange {
    LocalDeletion = 0,
    LocalCreation = 1,
    LocalUpdate = 2,
    RemoteDeletion = 3,
    RemoteNonInitialUpdate = 4,
    RemoteInitialUpdate = 5,
}

/// `kMaxValue` of [`DataTypeEntityChange`].
pub const DATA_TYPE_ENTITY_CHANGE_MAX_VALUE: DataTypeEntityChange =
    DataTypeEntityChange::RemoteInitialUpdate;

/// `RecordEntityChangeMetrics`: records `change` in the histogram of `data_type`.
pub fn record_entity_change_metrics(
    histograms: &Histograms,
    data_type: DataType,
    change: DataTypeEntityChange,
) {
    histograms.record(
        &get_entity_change_histogram_name_for_test(data_type),
        change as i64,
    );
}

/// `GetEntityChangeHistogramNameForTest`.
pub fn get_entity_change_histogram_name_for_test(data_type: DataType) -> String {
    format!(
        "{ENTITY_CHANGE_HISTOGRAM_PREFIX}{}",
        data_type_to_histogram_suffix(data_type)
    )
}
