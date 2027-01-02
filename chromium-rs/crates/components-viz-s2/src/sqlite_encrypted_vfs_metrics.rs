// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sqlite_encrypted_vfs/sqlite_encrypted_vfs_metrics.{h,cc}`.
//!
//! The `UmaHistogram*` calls are recorded into a [`Histograms`], which the
//! caller passes in.

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `sqlite_encrypted_vfs::DatabaseAction`: lifecycle operations on an
/// `EncryptedDatabase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DatabaseAction {
    Open,
    Delete,
}

/// `sqlite_encrypted_vfs::KeyAction`: key management operations performed by
/// `DatabaseKeyManager`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Create,
    Load,
    Reseal,
    Delete,
}

/// `DatabaseActionToString`.
pub fn database_action_to_string(action: DatabaseAction) -> &'static str {
    match action {
        DatabaseAction::Open => "Open",
        DatabaseAction::Delete => "Delete",
    }
}

/// `KeyActionToString`.
pub fn key_action_to_string(action: KeyAction) -> &'static str {
    match action {
        KeyAction::Create => "Create",
        KeyAction::Load => "Load",
        KeyAction::Reseal => "Reseal",
        KeyAction::Delete => "Delete",
    }
}

/// `GetDatabaseActionHistogramName`.
pub fn get_database_action_histogram_name(action: DatabaseAction) -> String {
    format!(
        "Sql.EncryptedVfs.Database.{}",
        database_action_to_string(action)
    )
}

/// `GetDatabaseActionTimeHistogramName`.
pub fn get_database_action_time_histogram_name(action: DatabaseAction) -> String {
    format!("{}.Time", get_database_action_histogram_name(action))
}

/// `GetKeyActionHistogramName`.
pub fn get_key_action_histogram_name(action: KeyAction) -> String {
    format!("Sql.EncryptedVfs.Key.{}", key_action_to_string(action))
}

/// `GetKeyActionTimeHistogramName`.
pub fn get_key_action_time_histogram_name(action: KeyAction) -> String {
    format!("{}.Time", get_key_action_histogram_name(action))
}

/// `RecordDatabaseAction`: a boolean for the outcome, and the time taken.
/// `base::UmaHistogramTimes` records milliseconds.
pub fn record_database_action(
    histograms: &Histograms,
    action: DatabaseAction,
    success: bool,
    elapsed: TimeDelta,
) {
    histograms.record(
        &get_database_action_histogram_name(action),
        i64::from(success),
    );
    histograms.record(
        &get_database_action_time_histogram_name(action),
        elapsed.in_millis(),
    );
}

/// `RecordKeyAction`: a boolean for the outcome, and the time taken.
/// `base::UmaHistogramTimes` records milliseconds.
pub fn record_key_action(
    histograms: &Histograms,
    action: KeyAction,
    success: bool,
    elapsed: TimeDelta,
) {
    histograms.record(&get_key_action_histogram_name(action), i64::from(success));
    histograms.record(
        &get_key_action_time_histogram_name(action),
        elapsed.in_millis(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(database_action_to_string(DatabaseAction::Open), "Open");
        assert_eq!(key_action_to_string(KeyAction::Reseal), "Reseal");
        assert_eq!(
            get_database_action_histogram_name(DatabaseAction::Delete),
            "Sql.EncryptedVfs.Database.Delete"
        );
        assert_eq!(
            get_database_action_time_histogram_name(DatabaseAction::Open),
            "Sql.EncryptedVfs.Database.Open.Time"
        );
        assert_eq!(
            get_key_action_histogram_name(KeyAction::Create),
            "Sql.EncryptedVfs.Key.Create"
        );
        assert_eq!(
            get_key_action_time_histogram_name(KeyAction::Load),
            "Sql.EncryptedVfs.Key.Load.Time"
        );
    }

    #[test]
    fn records_outcome_and_time() {
        let histograms = Histograms::default();
        record_database_action(
            &histograms,
            DatabaseAction::Open,
            true,
            TimeDelta::from_millis(42),
        );
        record_key_action(
            &histograms,
            KeyAction::Load,
            false,
            TimeDelta::from_millis(7),
        );
        assert_eq!(
            histograms.samples("Sql.EncryptedVfs.Database.Open"),
            vec![1]
        );
        assert_eq!(
            histograms.samples("Sql.EncryptedVfs.Database.Open.Time"),
            vec![42]
        );
        assert_eq!(histograms.samples("Sql.EncryptedVfs.Key.Load"), vec![0]);
        assert_eq!(
            histograms.samples("Sql.EncryptedVfs.Key.Load.Time"),
            vec![7]
        );
    }
}
