// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/trusted_vault_histograms.h` and `.cc`.

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use components_sync_s1::base::time::proto_time_to_time;

use crate::engine::sync_status::SyncStatus;

/// `RecordTrustedVaultHistogramBooleanWithMigrationSuffix`: records `sample` in
/// `histogram_name`. Then, if the trusted vault migration happened recently, it
/// also records it in the histogram with the suffix for each period that the
/// migration is within: 180, 90, 28, 7 and 3 days, and 1 day.
///
/// The C++ `base::Time::Now()` is `clock.now()` here.
pub fn record_trusted_vault_histogram_boolean_with_migration_suffix(
    histograms: &Histograms,
    clock: &dyn Clock,
    histogram_name: &str,
    sample: bool,
    sync_status: &SyncStatus,
) {
    histograms.record(histogram_name, i64::from(sample));

    // If the proto field is unset, the migration time is the Unix epoch, and
    // the sample is ignored later.
    let migration_time = proto_time_to_time(sync_status.trusted_vault_debug_info.migration_time());
    let time_delta_since_migration = clock.now() - migration_time;
    if time_delta_since_migration < TimeDelta::from_micros(0) {
        return;
    }

    let periods = [
        (180, ".MigratedLast180Days"),
        (90, ".MigratedLast90Days"),
        (28, ".MigratedLast28Days"),
        (7, ".MigratedLast7Days"),
        (3, ".MigratedLast3Days"),
        (1, ".MigratedLastDay"),
    ];
    for (days, suffix) in periods {
        if time_delta_since_migration < TimeDelta::from_days(days) {
            histograms.record(&format!("{histogram_name}{suffix}"), i64::from(sample));
        }
    }
}
