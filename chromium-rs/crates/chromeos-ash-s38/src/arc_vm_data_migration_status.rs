// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/experiences/arc/session/arc_vm_data_migration_status.h` and `.cc`.

use std::fmt;

pub const ARC_VM_DATA_MIGRATION_STATUS_ON_ARC_STARTED_HISTOGRAM_NAME: &str =
    "Arc.VmDataMigration.MigrationStatusOnArcStarted";
pub const ARC_VM_DATA_MIGRATION_FINISH_REASON_HISTOGRAM_NAME: &str =
    "Arc.VmDataMigration.MigrationFinishReason";

/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused. Please keep in sync with
/// "ArcVmDataMigrationStatus" in tools/metrics/histograms/enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ArcVmDataMigrationStatus {
    /// The user has not been notified of the /data migration.
    Unnotified = 0,
    /// The user has been notified of the availability of the /data migration
    /// via a notification.
    Notified = 1,
    /// The user has confirmed the migration. The actual migration will be
    /// triggered after a Chrome restart.
    Confirmed = 2,
    /// The migration has been started and will be resumed upon the next login.
    Started = 3,
    /// The migration has been completed and not needed anymore.
    Finished = 4,
}

impl ArcVmDataMigrationStatus {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::Finished;
}

impl fmt::Display for ArcVmDataMigrationStatus {
    /// Writes the name of the status, as `operator<<` does in C++.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Unnotified => "Unnotified",
            Self::Notified => "Notified",
            Self::Confirmed => "Confirmed",
            Self::Started => "Started",
            Self::Finished => "Finished",
        };
        f.write_str(name)
    }
}

/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused. Please keep in sync with
/// "ArcVmDataMigrationFinishReason" in tools/metrics/histograms/enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ArcVmDataMigrationFinishReason {
    /// There is no /data to migrate, so virtio-blk can be just enabled.
    NoDataToMigrate = 0,
    /// Migration finishes successfully.
    MigrationSuccess = 1,
    /// Migration fails, resulting in enabling virtio-blk on wiped /data.
    MigrationFailure = 2,
}

impl ArcVmDataMigrationFinishReason {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::MigrationFailure;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ArcVmDataMigrationStrategy {
    /// The user should not be prompted to go through /data migration.
    DoNotPrompt = 0,
    /// The user should be prompted to go through /data migration via a
    /// notification.
    Prompt = 1,
}

impl ArcVmDataMigrationStrategy {
    /// `kMaxValue`, the last value.
    pub const MAX_VALUE: Self = Self::Prompt;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_stream_output() {
        assert_eq!(
            ArcVmDataMigrationStatus::Unnotified.to_string(),
            "Unnotified"
        );
        assert_eq!(ArcVmDataMigrationStatus::Notified.to_string(), "Notified");
        assert_eq!(ArcVmDataMigrationStatus::Confirmed.to_string(), "Confirmed");
        assert_eq!(ArcVmDataMigrationStatus::Started.to_string(), "Started");
        assert_eq!(ArcVmDataMigrationStatus::Finished.to_string(), "Finished");
    }

    #[test]
    fn max_values_and_numbers() {
        assert_eq!(ArcVmDataMigrationStatus::MAX_VALUE as i32, 4);
        assert_eq!(ArcVmDataMigrationFinishReason::MAX_VALUE as i32, 2);
        assert_eq!(ArcVmDataMigrationStrategy::MAX_VALUE as i32, 1);
        assert_eq!(ArcVmDataMigrationStrategy::DoNotPrompt as i32, 0);
    }
}
