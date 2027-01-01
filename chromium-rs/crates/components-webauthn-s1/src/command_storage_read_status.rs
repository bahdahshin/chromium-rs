// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sessions/core/command_storage_read_status.h`.

/// `sessions::CommandStorageReadStatus`. The values are recorded in histograms,
/// so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum CommandStorageReadStatus {
    Unknown = 0,
    /// The file was read successfully.
    Success = 1,
    /// No file exists for the last session (not an error).
    NoFile = 2,
    FileInvalid = 3,
    FileEmpty = 4,
    InvalidHeader = 5,
    InvalidCommand = 6,
    UnsupportedVersion = 7,
    /// OSCrypt lacked permission to decrypt.
    DecryptionUnavailable = 8,
}

impl CommandStorageReadStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DecryptionUnavailable;
}

/// `IsCommandStorageReadError`: every status except success and no file.
pub const fn is_command_storage_read_error(status: CommandStorageReadStatus) -> bool {
    !matches!(
        status,
        CommandStorageReadStatus::Success | CommandStorageReadStatus::NoFile
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_success_and_no_file_are_not_errors() {
        assert!(!is_command_storage_read_error(
            CommandStorageReadStatus::Success
        ));
        assert!(!is_command_storage_read_error(
            CommandStorageReadStatus::NoFile
        ));
        for status in [
            CommandStorageReadStatus::Unknown,
            CommandStorageReadStatus::FileInvalid,
            CommandStorageReadStatus::FileEmpty,
            CommandStorageReadStatus::InvalidHeader,
            CommandStorageReadStatus::InvalidCommand,
            CommandStorageReadStatus::UnsupportedVersion,
            CommandStorageReadStatus::DecryptionUnavailable,
        ] {
            assert!(is_command_storage_read_error(status), "{status:?}");
        }
    }

    #[test]
    fn values_match_cc() {
        assert_eq!(CommandStorageReadStatus::Success as i32, 1);
        assert_eq!(CommandStorageReadStatus::NoFile as i32, 2);
        assert_eq!(CommandStorageReadStatus::FileInvalid as i32, 3);
        assert_eq!(CommandStorageReadStatus::FileEmpty as i32, 4);
        assert_eq!(CommandStorageReadStatus::InvalidHeader as i32, 5);
        assert_eq!(CommandStorageReadStatus::InvalidCommand as i32, 6);
        assert_eq!(CommandStorageReadStatus::UnsupportedVersion as i32, 7);
        assert_eq!(CommandStorageReadStatus::DecryptionUnavailable as i32, 8);
        assert_eq!(
            CommandStorageReadStatus::MAX_VALUE,
            CommandStorageReadStatus::DecryptionUnavailable
        );
    }
}
