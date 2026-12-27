// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/download_constants.h`.
//!
//! The values are saved to disk in the download database. They must not change.

/// `history::DownloadState`: the state of a download row.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadState {
    Invalid = -1,
    InProgress = 0,
    Complete = 1,
    Cancelled = 2,
    Bug140687 = 3,
    Interrupted = 4,
}

impl DownloadState {
    /// The integer that is stored in the database for this state.
    pub const fn to_int(self) -> i32 {
        self as i32
    }
}

/// `history::DownloadDangerType`: whether and how a download is dangerous.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DownloadDangerType {
    Invalid = -1,
    NotDangerous = 0,
    DangerousFile = 1,
    DangerousUrl = 2,
    DangerousContent = 3,
    MaybeDangerousContent = 4,
    UncommonContent = 5,
    UserValidated = 6,
    DangerousHost = 7,
    PotentiallyUnwanted = 8,
    AllowlistedByPolicy = 9,
    AsyncScanning = 10,
    BlockedPasswordProtected = 11,
    BlockedTooLarge = 12,
    SensitiveContentWarning = 13,
    SensitiveContentBlock = 14,
    DeepScannedSafe = 15,
    DeepScannedOpenedDangerous = 16,
    PromptForScanning = 17,
    BlockedUnsupportedFiletype = 18,
    DangerousAccountCompromise = 19,
    DeepScannedFailed = 20,
    PromptForLocalPasswordScanning = 21,
    AsyncLocalPasswordScanning = 22,
    BlockedScanFailed = 23,
    ForcedSaveToGdrive = 24,
    ForcedSaveToOnedrive = 25,
}

impl DownloadDangerType {
    /// The integer that is stored in the database for this type.
    pub const fn to_int(self) -> i32 {
        self as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_values_do_not_change() {
        assert_eq!(DownloadState::Invalid.to_int(), -1);
        assert_eq!(DownloadState::Bug140687.to_int(), 3);
        assert_eq!(DownloadDangerType::Invalid.to_int(), -1);
        assert_eq!(DownloadDangerType::ForcedSaveToOnedrive.to_int(), 25);
    }
}
