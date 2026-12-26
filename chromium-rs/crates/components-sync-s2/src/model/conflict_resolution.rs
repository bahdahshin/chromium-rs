// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/model/conflict_resolution.h` and `.cc`.

use chromium_base::metrics::Histograms;
use components_sync_base_2::{data_type_to_histogram_suffix, DataType};

/// `ConflictResolution`: how a data conflict was resolved. We either use the
/// local client data and update the server, or use the remote server data and
/// update the client. The values are persisted to logs, and are never renumbered
/// or reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ConflictResolution {
    ChangesMatch = 0,
    UseLocal = 1,
    UseRemote = 2,
    IgnoreLocalNoOpUpdate = 3,
    IgnoreRemoteNoOpUpdate = 4,
}

impl ConflictResolution {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IgnoreRemoteNoOpUpdate;
}

/// `RecordDataTypeEntityConflictResolution`: records the conflict resolution
/// into `Sync.DataTypeEntityConflictResolution.<data type suffix>`.
pub fn record_data_type_entity_conflict_resolution(
    histograms: &Histograms,
    data_type: DataType,
    resolution_type: ConflictResolution,
) {
    histograms.record(
        &format!(
            "Sync.DataTypeEntityConflictResolution.{}",
            data_type_to_histogram_suffix(data_type)
        ),
        i64::from(resolution_type as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_under_the_data_type_name() {
        let histograms = Histograms::default();
        record_data_type_entity_conflict_resolution(
            &histograms,
            DataType::Bookmarks,
            ConflictResolution::UseRemote,
        );
        let name = format!(
            "Sync.DataTypeEntityConflictResolution.{}",
            data_type_to_histogram_suffix(DataType::Bookmarks)
        );
        assert_eq!(histograms.samples(&name), vec![2]);
    }

    #[test]
    fn values_match_the_histogram_enum() {
        assert_eq!(ConflictResolution::ChangesMatch as i32, 0);
        assert_eq!(ConflictResolution::MAX_VALUE as i32, 4);
    }
}
