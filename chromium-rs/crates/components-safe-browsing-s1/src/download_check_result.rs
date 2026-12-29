// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Result of a download check.
//!
//! Port of `components/safe_browsing/core/browser/download/download_check_result.h` and `.cc`.

/// The result of checking a download.
///
/// The discriminants match the C++ enum. `UNKNOWN` is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DownloadCheckResult {
    Unknown = 0,
    Safe = 1,
    Dangerous = 2,
    Uncommon = 3,
    DangerousHost = 4,
    PotentiallyUnwanted = 5,
    AllowlistedByPolicy = 6,
    AsyncScanning = 7,
    BlockedPasswordProtected = 8,
    BlockedTooLarge = 9,
    SensitiveContentWarning = 10,
    SensitiveContentBlock = 11,
    DeepScannedSafe = 12,
    PromptForScanning = 13,
    // Deprecated: BLOCKED_UNSUPPORTED_FILE_TYPE = 14.
    DangerousAccountCompromise = 15,
    DeepScannedFailed = 16,
    PromptForLocalPasswordScanning = 17,
    AsyncLocalPasswordScanning = 18,
    BlockedScanFailed = 19,
    ImmediateDeepScan = 20,
    ForceSaveToGdrive = 21,
    ForceSaveToOnedrive = 22,
}

impl DownloadCheckResult {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ForceSaveToOnedrive;
}

/// Returns the name of `result`, as in the C++ `DownloadCheckResultToString`.
pub fn download_check_result_to_string(result: DownloadCheckResult) -> &'static str {
    match result {
        DownloadCheckResult::Unknown => "UNKNOWN",
        DownloadCheckResult::Safe => "SAFE",
        DownloadCheckResult::Dangerous => "DANGEROUS",
        DownloadCheckResult::Uncommon => "UNCOMMON",
        DownloadCheckResult::DangerousHost => "DANGEROUS_HOST",
        DownloadCheckResult::PotentiallyUnwanted => "POTENTIALLY_UNWANTED",
        DownloadCheckResult::AllowlistedByPolicy => "ALLOWLISTED_BY_POLICY",
        DownloadCheckResult::AsyncScanning => "ASYNC_SCANNING",
        DownloadCheckResult::AsyncLocalPasswordScanning => "ASYNC_LOCAL_PASSWORD_SCANNING",
        DownloadCheckResult::BlockedPasswordProtected => "BLOCKED_PASSWORD_PROTECTED",
        DownloadCheckResult::BlockedTooLarge => "BLOCKED_TOO_LARGE",
        DownloadCheckResult::SensitiveContentWarning => "SENSITIVE_CONTENT_WARNING",
        DownloadCheckResult::SensitiveContentBlock => "SENSITIVE_CONTENT_BLOCK",
        DownloadCheckResult::DeepScannedSafe => "DEEP_SCANNED_SAFE",
        DownloadCheckResult::PromptForScanning => "PROMPT_FOR_SCANNING",
        DownloadCheckResult::DangerousAccountCompromise => "DANGEROUS_ACCOUNT_COMPROMISE",
        DownloadCheckResult::DeepScannedFailed => "DEEP_SCANNED_FAILED",
        DownloadCheckResult::PromptForLocalPasswordScanning => "PROMPT_FOR_LOCAL_PASSWORD_SCANNING",
        DownloadCheckResult::BlockedScanFailed => "BLOCKED_SCAN_FAILED",
        DownloadCheckResult::ImmediateDeepScan => "IMMEDIATE_DEEP_SCAN",
        DownloadCheckResult::ForceSaveToGdrive => "FORCE_SAVE_TO_GDRIVE",
        DownloadCheckResult::ForceSaveToOnedrive => "FORCE_SAVE_TO_ONEDRIVE",
    }
}
