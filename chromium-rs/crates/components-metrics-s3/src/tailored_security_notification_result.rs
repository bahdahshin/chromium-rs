// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/safe_browsing/core/browser/tailored_security_service/
//! tailored_security_notification_result.h`.

/// The result of trying to show a notification to the user when the state of
/// the account tailored security bit changes. The values are persisted to logs,
/// so they must not be renumbered and must not be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum TailoredSecurityNotificationResult {
    UnknownResult = 0,
    Shown = 1,
    // All other results are the reason for not being shown.
    // 2 was kAccountNotConsented: deprecated, now history sync opt-in.
    EnhancedProtectionAlreadyEnabled = 3,
    NoWebContentsAvailable = 4,
    SafeBrowsingControlledByPolicy = 5,
    NoBrowserAvailable = 6,
    NoBrowserWindowAvailable = 7,
    // 8 was kPreferencesNotSynced: deprecated, now history sync opt-in.
    HistoryNotSynced = 9,
}

/// `TailoredSecurityNotificationResult::kMaxValue`.
pub const TAILORED_SECURITY_NOTIFICATION_RESULT_MAX_VALUE: TailoredSecurityNotificationResult =
    TailoredSecurityNotificationResult::HistoryNotSynced;
