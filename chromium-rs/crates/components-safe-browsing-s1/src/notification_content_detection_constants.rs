// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants for notification content detection.
//!
//! Port of
//! `components/safe_browsing/content/browser/notification_content_detection/notification_content_detection_constants.cc`.

/// Label of a suspicious verdict.
pub const SUSPICIOUS_VERDICT_LABEL: &str = "suspicious";
/// Histogram for the latency of the allowlist check.
pub const ALLOWLIST_CHECK_LATENCY_HISTOGRAM: &str =
    "SafeBrowsing.NotificationContentDetection.AllowlistCheckLatency";
/// Histogram for the suspicious score.
pub const SUSPICIOUS_SCORE_HISTOGRAM: &str =
    "SafeBrowsing.NotificationContentDetection.SuspiciousScore";
/// Key for the flag that the user allowlisted the origin.
pub const IS_ALLOWLISTED_BY_USER_KEY: &str = "is-allowlisted-by-user";
/// Key for the list of suspicious notification ids.
pub const SUSPICIOUS_NOTIFICATION_IDS_KEY: &str = "suspicious-notification-ids";
/// Key for the flag that shows the original notification.
pub const SUSPICIOUS_NOTIFICATION_SHOW_ORIGINAL_KEY: &str = "suspicious-notification-show-original";
/// Key of the metadata dictionary for notification content detection.
pub const NOTIFICATION_CONTENT_DETECTION_METADATA_DICTIONARY_KEY: &str = "content-detection";
/// Key for the suspicious score in the metadata.
pub const METADATA_SUSPICIOUS_SCORE_KEY: &str = "suspicious-score";
/// Key for whether the origin is on the global cache list.
pub const METADATA_IS_ORIGIN_ON_GLOBAL_CACHE_LIST_KEY: &str = "is-origin-on-global-cache-list";
/// Key for whether the origin is allowlisted by the user.
pub const METADATA_IS_ORIGIN_ALLOWLISTED_BY_USER_KEY: &str = "is-origin-allowlisted-by-user";
