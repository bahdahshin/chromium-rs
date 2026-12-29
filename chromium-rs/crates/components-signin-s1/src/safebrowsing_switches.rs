// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//! `components/safe_browsing/core/common/safebrowsing_switches.h` and `.cc`.

pub const MARK_AS_PHISHING: &str = "mark_as_phishing";
pub const MARK_AS_MALWARE: &str = "mark_as_malware";
pub const MARK_AS_UWS: &str = "mark_as_uws";
pub const MARK_AS_HIGH_CONFIDENCE_ALLOWLISTED: &str = "mark_as_allowlisted_for_real_time";
pub const ARTIFICIAL_CACHED_URL_REAL_TIME_VERDICT_FLAG: &str = "mark_as_real_time_phishing";
pub const ARTIFICIAL_CACHED_V5_SEARCH_HASHES_VERDICT_FLAG: &str =
    "mark_as_v5_search_hashes_phishing";
pub const ARTIFICIAL_CACHED_ENTERPRISE_BLOCKED_VERDICT_FLAG: &str = "mark_as_enterprise_blocked";
pub const ARTIFICIAL_CACHED_ENTERPRISE_WARNED_VERDICT_FLAG: &str = "mark_as_enterprise_warned";
pub const SKIP_HIGH_CONFIDENCE_ALLOWLIST: &str = "safe-browsing-skip-high-confidence-allowlist";
pub const URL_FILTERING_ENDPOINT_FLAG: &str = "url-filtering-endpoint";
pub const SB_FAST_INITIAL_LISTS_UPDATE: &str = "safebrowsing-fast-initial-lists-update";
pub const CSD_DEBUG_FEATURE_DIRECTORY_FLAG: &str = "csd-debug-feature-directory";
pub const SKIP_CSD_ALLOWLIST_ON_PRECLASSIFICATION: &str = "safe-browsing-skip-csd-allowlist";
pub const OVERRIDE_CSD_MODEL_FLAG: &str = "csd-model-override-path";
pub const ARTIFICIAL_CACHED_PHISH_GUARD_VERDICT_FLAG: &str = "mark_as_phish_guard_phishing";
pub const MARK_AS_PASSWORD_PROTECTION_ALLOWLISTED: &str = "mark_as_allowlisted_for_phish_guard";
pub const WP_MAX_FILE_OPENING_THREADS: &str = "wp-max-file-opening-threads";
pub const CLOUD_BINARY_UPLOAD_SERVICE_URL_FLAG: &str = "binary-upload-service-url";
pub const SB_MANUAL_DOWNLOAD_BLOCKLIST: &str = "safebrowsing-manual-download-blacklist";
pub const SB_ENABLE_ENHANCED_PROTECTION: &str = "safebrowsing-enable-enhanced-protection";
pub const FORCE_TREAT_USER_AS_ADVANCED_PROTECTION: &str =
    "safe-browsing-treat-user-as-advanced-protection";
pub const SAFE_BROWSING_NO_PROTECTION_DURATION_SECONDS: &str =
    "safe-browsing-no-protection-duration-seconds";
