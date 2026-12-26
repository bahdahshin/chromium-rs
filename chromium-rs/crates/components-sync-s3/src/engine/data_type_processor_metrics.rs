// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/data_type_processor_metrics.h` and `.cc`.
//!
//! Each function takes the clock and the histograms that the C++ reads from
//! `base::Time::Now()` and the global `UmaHistogram*` functions. The
//! [`Histograms`] stand-in records the sample only, so the bucket ranges and
//! bucket counts that the C++ passes to `UmaHistogramCustomTimes` are not kept.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_sync_base_2::data_type::{
    data_type_histogram_value, data_type_to_histogram_suffix, DataType,
};
use components_sync_s1::base::sync_mode::SyncMode;

/// `LogDataTypeConfigurationTime`: records how long the configuration of
/// `data_type` took, in milliseconds.
pub fn log_data_type_configuration_time(
    histograms: &Histograms,
    clock: &dyn Clock,
    data_type: DataType,
    mode: SyncMode,
    configuration_start_time: Time,
) {
    let configuration_duration = clock.now() - configuration_start_time;
    let mode_name = if mode == SyncMode::TransportOnly {
        "Ephemeral"
    } else {
        "Persistent"
    };
    histograms.record(
        &format!(
            "Sync.DataTypeConfigurationTime.{mode_name}.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        configuration_duration.in_millis(),
    );
}

/// `LogNonReflectionUpdateFreshnessToUma`: records how old an update is, with
/// the overall histogram and the one of `data_type`.
pub fn log_non_reflection_update_freshness_to_uma(
    histograms: &Histograms,
    clock: &dyn Clock,
    data_type: DataType,
    remote_modification_time: Time,
) {
    let freshness: TimeDelta = clock.now() - remote_modification_time;
    histograms.record(
        "Sync.NonReflectionUpdateFreshnessPossiblySkewed2",
        freshness.in_millis(),
    );
    histograms.record(
        &format!(
            "Sync.NonReflectionUpdateFreshnessPossiblySkewed2.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        freshness.in_millis(),
    );
}

/// `LogClearMetadataWhileStoppedHistogram`: records that the metadata of
/// `data_type` was cleared while the type was stopped. `is_delayed_call` picks
/// the histogram that counts the delayed clears.
pub fn log_clear_metadata_while_stopped_histogram(
    histograms: &Histograms,
    data_type: DataType,
    is_delayed_call: bool,
) {
    let value = data_type_histogram_value(data_type) as i64;
    histograms.record("Sync.ClearMetadataWhileStopped", value);
    let histogram_name = if is_delayed_call {
        "Sync.ClearMetadataWhileStopped.DelayedClear"
    } else {
        "Sync.ClearMetadataWhileStopped.ImmediateClear"
    };
    histograms.record(histogram_name, value);
}
