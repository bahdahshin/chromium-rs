// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/history/core/browser/download_types.{h,cc}`.
//!
//! The enums of `download_constants.h` are in [`crate::download_constants`].
//! The conversions to and from the integers stored in the download database
//! are here. The C++ `NOTREACHED()` cases return `None`, see the crate notes.

use std::fmt;

pub use crate::download_constants::{DownloadDangerType, DownloadState};

/// `DownloadInterruptReason`: the values have no meaning for the history
/// component.
pub type DownloadInterruptReason = i32;

/// `DownloadId`: the id of a row in the download database. The value is
/// controlled by the embedder, except for [`K_INVALID_DOWNLOAD_ID`].
pub type DownloadId = u32;

/// `kInvalidDownloadId`.
pub const K_INVALID_DOWNLOAD_ID: DownloadId = 0;

/// `IntToDownloadState`. Returns `None` for the values that C++ rejects with
/// `NOTREACHED()`: `INVALID`, `BUG_140687`, and the values that are not
/// `DownloadState` at all.
pub fn int_to_download_state(state: i32) -> Option<DownloadState> {
    match state {
        0 => Some(DownloadState::InProgress),
        1 => Some(DownloadState::Complete),
        2 => Some(DownloadState::Cancelled),
        4 => Some(DownloadState::Interrupted),
        _ => None,
    }
}

/// `DownloadStateToInt`. `DCHECK`s that the state is not `INVALID`.
pub fn download_state_to_int(state: DownloadState) -> i32 {
    debug_assert_ne!(state, DownloadState::Invalid);
    state.to_int()
}

impl fmt::Display for DownloadState {
    /// `operator<<(std::ostream&, DownloadState)`. As in C++, `INVALID` prints
    /// the name of `COMPLETE`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            DownloadState::Invalid => "COMPLETE",
            DownloadState::InProgress => "IN_PROGRESS",
            DownloadState::Complete => "COMPLETE",
            DownloadState::Cancelled => "CANCELLED",
            DownloadState::Bug140687 => "BUG_140687",
            DownloadState::Interrupted => "INTERRUPTED",
        };
        write!(f, "history::DownloadState::{name}")
    }
}

/// `IntToDownloadDangerType`. Returns `None` for `INVALID` (-1) and for the
/// values that are not `DownloadDangerType`, which C++ rejects with
/// `NOTREACHED()`.
pub fn int_to_download_danger_type(danger_type: i32) -> Option<DownloadDangerType> {
    use DownloadDangerType::*;
    const ALL: [DownloadDangerType; 26] = [
        NotDangerous,
        DangerousFile,
        DangerousUrl,
        DangerousContent,
        MaybeDangerousContent,
        UncommonContent,
        UserValidated,
        DangerousHost,
        PotentiallyUnwanted,
        AllowlistedByPolicy,
        AsyncScanning,
        BlockedPasswordProtected,
        BlockedTooLarge,
        SensitiveContentWarning,
        SensitiveContentBlock,
        DeepScannedSafe,
        DeepScannedOpenedDangerous,
        PromptForScanning,
        BlockedUnsupportedFiletype,
        DangerousAccountCompromise,
        DeepScannedFailed,
        PromptForLocalPasswordScanning,
        AsyncLocalPasswordScanning,
        BlockedScanFailed,
        ForcedSaveToGdrive,
        ForcedSaveToOnedrive,
    ];
    let index = usize::try_from(danger_type).ok()?;
    ALL.get(index).copied()
}

/// `DownloadDangerTypeToInt`. `DCHECK`s that the type is not `INVALID`.
pub fn download_danger_type_to_int(danger_type: DownloadDangerType) -> i32 {
    debug_assert_ne!(danger_type, DownloadDangerType::Invalid);
    danger_type.to_int()
}

impl fmt::Display for DownloadDangerType {
    /// `operator<<(std::ostream&, DownloadDangerType)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            DownloadDangerType::Invalid => "INVALID",
            DownloadDangerType::NotDangerous => "NOT_DANGEROUS",
            DownloadDangerType::DangerousFile => "DANGEROUS_FILE",
            DownloadDangerType::DangerousUrl => "DANGEROUS_URL",
            DownloadDangerType::DangerousContent => "DANGEROUS_CONTENT",
            DownloadDangerType::MaybeDangerousContent => "MAYBE_DANGEROUS_CONTENT",
            DownloadDangerType::UncommonContent => "UNCOMMON_CONTENT",
            DownloadDangerType::UserValidated => "USER_VALIDATED",
            DownloadDangerType::DangerousHost => "DANGEROUS_HOST",
            DownloadDangerType::PotentiallyUnwanted => "POTENTIALLY_UNWANTED",
            DownloadDangerType::AllowlistedByPolicy => "ALLOWLISTED_BY_POLICY",
            DownloadDangerType::AsyncScanning => "ASYNC_SCANNING",
            DownloadDangerType::BlockedPasswordProtected => "BLOCKED_PASSWORD_PROTECTED",
            DownloadDangerType::BlockedTooLarge => "BLOCKED_TOO_LARGE",
            DownloadDangerType::SensitiveContentWarning => "SENSITIVE_CONTENT_WARNING",
            DownloadDangerType::SensitiveContentBlock => "SENSITIVE_CONTENT_BLOCK",
            DownloadDangerType::DeepScannedSafe => "DEEP_SCANNED_SAFE",
            DownloadDangerType::DeepScannedOpenedDangerous => "DEEP_SCANNED_OPENED_DANGEROUS",
            DownloadDangerType::PromptForScanning => "PROMPT_FOR_SCANNING",
            DownloadDangerType::BlockedUnsupportedFiletype => "BLOCKED_UNSUPPORTED_FILETYPE",
            DownloadDangerType::DangerousAccountCompromise => "DANGEROUS_ACCOUNT_COMPROMISE",
            DownloadDangerType::DeepScannedFailed => "DEEP_SCANNED_FAILED",
            DownloadDangerType::PromptForLocalPasswordScanning => {
                "PROMPT_FOR_LOCAL_PASSWORD_SCANNING"
            }
            DownloadDangerType::AsyncLocalPasswordScanning => "ASYNC_LOCAL_PASSWORD_SCANNING",
            DownloadDangerType::BlockedScanFailed => "BLOCKED_SCAN_FAILED",
            DownloadDangerType::ForcedSaveToGdrive => "FORCED_SAVE_TO_GDRIVE",
            DownloadDangerType::ForcedSaveToOnedrive => "FORCED_SAVE_TO_ONEDRIVE",
        };
        write!(f, "history::DownloadDangerType::{name}")
    }
}

/// `IntToDownloadInterruptReason`.
pub fn int_to_download_interrupt_reason(interrupt_reason: i32) -> DownloadInterruptReason {
    interrupt_reason
}

/// `DownloadInterruptReasonToInt`.
pub fn download_interrupt_reason_to_int(interrupt_reason: DownloadInterruptReason) -> i32 {
    interrupt_reason
}

/// `ConvertIntToDownloadId`. Returns `None` when `id` is not positive. A value
/// above `u32::MAX` is truncated, as `static_cast<DownloadId>` does in C++.
pub fn convert_int_to_download_id(id: i64) -> Option<DownloadId> {
    if id <= i64::from(K_INVALID_DOWNLOAD_ID) {
        return None;
    }
    Some(id as DownloadId)
}

/// `DownloadIdToInt`. `DCHECK`s that the id is not the invalid id.
pub fn download_id_to_int(id: DownloadId) -> i64 {
    debug_assert_ne!(id, K_INVALID_DOWNLOAD_ID);
    i64::from(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_state_round_trip() {
        assert_eq!(int_to_download_state(0), Some(DownloadState::InProgress));
        assert_eq!(int_to_download_state(4), Some(DownloadState::Interrupted));
        assert_eq!(int_to_download_state(3), None);
        assert_eq!(int_to_download_state(-1), None);
        assert_eq!(download_state_to_int(DownloadState::Cancelled), 2);
    }

    #[test]
    fn download_danger_type_range() {
        assert_eq!(
            int_to_download_danger_type(0),
            Some(DownloadDangerType::NotDangerous)
        );
        assert_eq!(
            int_to_download_danger_type(25),
            Some(DownloadDangerType::ForcedSaveToOnedrive)
        );
        assert_eq!(int_to_download_danger_type(26), None);
        assert_eq!(int_to_download_danger_type(-1), None);
    }

    #[test]
    fn download_id_conversion() {
        assert_eq!(convert_int_to_download_id(0), None);
        assert_eq!(convert_int_to_download_id(-5), None);
        assert_eq!(convert_int_to_download_id(7), Some(7));
        assert_eq!(download_id_to_int(7), 7);
        assert_eq!(K_INVALID_DOWNLOAD_ID, 0);
    }

    #[test]
    fn display_names() {
        assert_eq!(
            DownloadState::Interrupted.to_string(),
            "history::DownloadState::INTERRUPTED"
        );
        assert_eq!(
            DownloadDangerType::PromptForLocalPasswordScanning.to_string(),
            "history::DownloadDangerType::PROMPT_FOR_LOCAL_PASSWORD_SCANNING"
        );
        assert_eq!(
            DownloadState::Invalid.to_string(),
            "history::DownloadState::COMPLETE"
        );
    }
}
