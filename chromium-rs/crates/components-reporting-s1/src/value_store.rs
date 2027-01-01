// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/value_store/value_store.h` and `.cc`.
//!
//! `ValueStore` is an interface, so it is a trait. The C++ overloads become
//! methods with suffixes: `get` takes one key, `get_multiple` takes keys and
//! `get_all` takes none, and likewise for `get_bytes_in_use`, `set`, `remove`.
//!
//! Differences from the C++:
//! - `ReadResult::PassSettings` and `PassStatus` take the value out of the
//!   result and leave the default value, as a moved-from object would.
//! - A `Status` message is a `String`: these are messages for logs.

use chromium_base::value::{Dict, Value};

use crate::value_store_change::ValueStoreChangeList;

/// `value_store::ValueStore::StatusCode`. The discriminants are the values of
/// the C++ enum, which are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum StatusCode {
    #[default]
    Ok = 0,
    /// The failure was due to some kind of database corruption. Depending on
    /// what is corrupted, part of the database may be recoverable.
    Corruption = 1,
    /// The failure was due to the store being read-only (for example, policy).
    ReadOnly = 2,
    /// The failure was due to the store running out of space.
    QuotaExceeded = 3,
    /// Any other error.
    OtherError = 4,
}

/// `STATUS_CODE_MAX`: the number of status codes.
pub const STATUS_CODE_MAX: usize = 5;

/// `value_store::ValueStore::BackingStoreRestoreStatus`. The discriminants are
/// the values of the C++ enum, which are persisted to logs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum BackingStoreRestoreStatus {
    /// No restore attempted.
    #[default]
    RestoreNone = 0,
    /// Corrupted backing store successfully deleted.
    DbRestoreDeleteSuccess = 1,
    /// Corrupted backing store cannot be deleted.
    DbRestoreDeleteFailure = 2,
    /// Corrupted backing store successfully repaired.
    DbRestoreRepairSuccess = 3,
    /// Corrupted value successfully deleted.
    ValueRestoreDeleteSuccess = 4,
    /// Corrupted value cannot be deleted.
    ValueRestoreDeleteFailure = 5,
}

/// `RESTORE_STATUS_MAX`: the number of restore statuses.
pub const RESTORE_STATUS_MAX: usize = 6;

/// `ValueStore::WriteOptions`: the options of a write. It is a set of the
/// values of [`write_options`].
pub type WriteOptions = i32;

/// `ValueStore::WriteOptionsValues`.
pub mod write_options {
    use super::WriteOptions;

    /// Callers should usually use this.
    pub const DEFAULTS: WriteOptions = 0;
    /// Ignore any quota restrictions.
    pub const IGNORE_QUOTA: WriteOptions = 1 << 1;
    /// Do not generate the changes of a `WriteResult`.
    pub const NO_GENERATE_CHANGES: WriteOptions = 1 << 2;
}

/// `ValueStore::Status`: the status, or error, of an operation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The status code.
    pub code: StatusCode,
    pub restore_status: BackingStoreRestoreStatus,
    /// The message of the status, if there is an error.
    pub message: String,
}

impl Status {
    /// Creates a status without a restore status.
    pub fn new(code: StatusCode, message: impl Into<String>) -> Self {
        Self::with_restore_status(code, BackingStoreRestoreStatus::RestoreNone, message)
    }

    /// Creates a status with a restore status.
    pub fn with_restore_status(
        code: StatusCode,
        restore_status: BackingStoreRestoreStatus,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            restore_status,
            message: message.into(),
        }
    }

    /// Returns true if the operation succeeded.
    pub fn ok(&self) -> bool {
        self.code == StatusCode::Ok
    }

    /// Returns true if the failure was due to corruption.
    pub fn is_corrupted(&self) -> bool {
        self.code == StatusCode::Corruption
    }

    /// Merges `status` into this one. Its code, restore status or message is
    /// used only where this status has the default value.
    pub fn merge(&mut self, status: &Status) {
        if self.code == StatusCode::Ok {
            self.code = status.code;
        }
        if self.message.is_empty() && !status.message.is_empty() {
            self.message = status.message.clone();
        }
        if self.restore_status == BackingStoreRestoreStatus::RestoreNone {
            self.restore_status = status.restore_status;
        }
    }
}

/// `ValueStore::ReadResult`: the result of a read, such as `get`.
#[derive(Debug, Default, PartialEq)]
pub struct ReadResult {
    settings: Dict,
    status: Status,
}

impl ReadResult {
    /// Creates a result with the settings that were read.
    pub fn new(settings: Dict, status: Status) -> Self {
        Self { settings, status }
    }

    /// Creates a result that has only a status, such as an error.
    pub fn from_status(status: Status) -> Self {
        Self {
            settings: Dict::new(),
            status,
        }
    }

    /// Returns the settings read from the storage. This is the root object: the
    /// value of the key "foo" is `settings["foo"]`.
    ///
    /// Only call this if there is no error.
    pub fn settings(&mut self) -> &mut Dict {
        &mut self.settings
    }

    /// Takes the settings out of the result.
    pub fn pass_settings(&mut self) -> Dict {
        std::mem::take(&mut self.settings)
    }

    /// Takes the status out of the result.
    pub fn pass_status(&mut self) -> Status {
        std::mem::take(&mut self.status)
    }

    /// Returns the status.
    pub fn status(&self) -> &Status {
        &self.status
    }
}

/// `ValueStore::WriteResult`: the result of a write, such as `set`, `remove`
/// or `clear`.
#[derive(Debug, Default, PartialEq)]
pub struct WriteResult {
    changes: ValueStoreChangeList,
    status: Status,
}

impl WriteResult {
    /// Creates a result with the changes that the write made.
    pub fn new(changes: ValueStoreChangeList, status: Status) -> Self {
        Self { changes, status }
    }

    /// Creates a result that has only a status, such as an error.
    pub fn from_status(status: Status) -> Self {
        Self {
            changes: Vec::new(),
            status,
        }
    }

    /// Returns the changes to the settings that the write made. They are not
    /// there if the write had `NO_GENERATE_CHANGES`.
    ///
    /// Only call this if there is no error.
    pub fn changes(&self) -> &ValueStoreChangeList {
        &self.changes
    }

    /// Takes the changes out of the result.
    pub fn pass_changes(&mut self) -> ValueStoreChangeList {
        std::mem::take(&mut self.changes)
    }

    /// Returns the status.
    pub fn status(&self) -> &Status {
        &self.status
    }
}

/// `value_store::ValueStore`: a storage area for values.
pub trait ValueStore {
    /// Returns the space used by the value of `key`, in bytes.
    fn get_bytes_in_use_key(&mut self, key: &str) -> usize;

    /// Returns the space used by the values of `keys`, in bytes.
    fn get_bytes_in_use_keys(&mut self, keys: &[String]) -> usize;

    /// Returns the space used by this storage area, in bytes.
    fn get_bytes_in_use_all(&mut self) -> usize;

    /// Returns all keys of the storage.
    fn get_keys(&mut self) -> ReadResult;

    /// Returns the value of `key`.
    fn get(&mut self, key: &str) -> ReadResult;

    /// Returns the values of `keys`.
    fn get_multiple(&mut self, keys: &[String]) -> ReadResult;

    /// Returns all values of the storage.
    fn get_all(&mut self) -> ReadResult;

    /// Sets `key` to `value`.
    fn set(&mut self, options: WriteOptions, key: &str, value: &Value) -> WriteResult;

    /// Sets each key of `values` to its value.
    fn set_multiple(&mut self, options: WriteOptions, values: &Dict) -> WriteResult;

    /// Removes `key`.
    fn remove(&mut self, key: &str) -> WriteResult;

    /// Removes each key of `keys`.
    fn remove_multiple(&mut self, keys: &[String]) -> WriteResult;

    /// Removes every value.
    fn clear(&mut self) -> WriteResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_defaults_to_ok_without_message() {
        let status = Status::default();
        assert!(status.ok());
        assert!(!status.is_corrupted());
        assert_eq!(status.code, StatusCode::Ok);
        assert_eq!(
            status.restore_status,
            BackingStoreRestoreStatus::RestoreNone
        );
        assert!(status.message.is_empty());
    }

    #[test]
    fn status_codes_have_the_cpp_values() {
        assert_eq!(StatusCode::Ok as i32, 0);
        assert_eq!(StatusCode::Corruption as i32, 1);
        assert_eq!(StatusCode::ReadOnly as i32, 2);
        assert_eq!(StatusCode::QuotaExceeded as i32, 3);
        assert_eq!(StatusCode::OtherError as i32, 4);
        assert_eq!(STATUS_CODE_MAX, 5);
        assert_eq!(
            BackingStoreRestoreStatus::ValueRestoreDeleteFailure as i32,
            5
        );
        assert_eq!(RESTORE_STATUS_MAX, 6);
    }

    #[test]
    fn corruption_is_reported() {
        let status = Status::new(StatusCode::Corruption, "bad");
        assert!(!status.ok());
        assert!(status.is_corrupted());
        assert_eq!(status.message, "bad");
        assert_eq!(
            status.restore_status,
            BackingStoreRestoreStatus::RestoreNone
        );
    }

    #[test]
    fn write_options_are_bits() {
        assert_eq!(write_options::DEFAULTS, 0);
        assert_eq!(write_options::IGNORE_QUOTA, 2);
        assert_eq!(write_options::NO_GENERATE_CHANGES, 4);
        assert_eq!(
            write_options::IGNORE_QUOTA | write_options::NO_GENERATE_CHANGES,
            6
        );
    }

    #[test]
    fn merge_uses_the_other_status_only_where_this_one_has_defaults() {
        let mut status = Status::default();
        status.merge(&Status::with_restore_status(
            StatusCode::ReadOnly,
            BackingStoreRestoreStatus::DbRestoreRepairSuccess,
            "read only",
        ));
        assert_eq!(status.code, StatusCode::ReadOnly);
        assert_eq!(
            status.restore_status,
            BackingStoreRestoreStatus::DbRestoreRepairSuccess
        );
        assert_eq!(status.message, "read only");

        // A status that is already set keeps its code, restore status and message.
        status.merge(&Status::with_restore_status(
            StatusCode::Corruption,
            BackingStoreRestoreStatus::DbRestoreDeleteFailure,
            "corrupt",
        ));
        assert_eq!(status.code, StatusCode::ReadOnly);
        assert_eq!(
            status.restore_status,
            BackingStoreRestoreStatus::DbRestoreRepairSuccess
        );
        assert_eq!(status.message, "read only");
    }

    #[test]
    fn merge_fills_the_message_only_when_it_is_empty() {
        let mut status = Status::new(StatusCode::Ok, "");
        status.merge(&Status::new(StatusCode::OtherError, "first"));
        status.merge(&Status::new(StatusCode::OtherError, "second"));
        assert_eq!(status.message, "first");
        assert_eq!(status.code, StatusCode::OtherError);
    }

    #[test]
    fn read_result_passes_its_parts_out() {
        let mut settings = Dict::new();
        settings.insert("foo".to_string(), Value::from("bar"));
        let mut result = ReadResult::new(settings.clone(), Status::default());
        assert_eq!(*result.settings(), settings);
        assert!(result.status().ok());
        assert_eq!(result.pass_settings(), settings);
        assert!(result.settings().is_empty());
        assert_eq!(result.pass_status(), Status::default());
        assert_eq!(result.status(), &Status::default());
    }

    #[test]
    fn read_result_from_status_has_no_settings() {
        let mut result = ReadResult::from_status(Status::new(StatusCode::OtherError, "failed"));
        assert!(result.settings().is_empty());
        assert!(!result.status().ok());
        assert_eq!(result.pass_status().message, "failed");
    }

    #[test]
    fn write_result_passes_its_changes_out() {
        let changes = vec![crate::value_store_change::ValueStoreChange::new(
            "foo",
            None,
            Some(Value::from("bar")),
        )];
        let mut result = WriteResult::new(changes.clone(), Status::default());
        assert_eq!(result.changes(), &changes);
        assert_eq!(result.pass_changes(), changes);
        assert!(result.changes().is_empty());
        assert!(result.status().ok());
    }

    #[test]
    fn write_result_from_status_has_no_changes() {
        let result = WriteResult::from_status(Status::new(StatusCode::ReadOnly, "read only"));
        assert!(result.changes().is_empty());
        assert_eq!(result.status().code, StatusCode::ReadOnly);
    }
}
