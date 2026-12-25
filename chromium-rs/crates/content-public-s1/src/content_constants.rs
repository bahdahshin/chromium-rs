// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/common/content_constants.{h,cc}`.
//!
//! The C++ branding flag is not set in this port, so `kStatsFilename` has the
//! Chromium value. The Android constant `kAndroidMinimumTabletWidthDp` is not
//! ported.

/// `kBrowserPluginMimeType`.
pub const BROWSER_PLUGIN_MIME_TYPE: &str = "application/browser-plugin";

/// `kMaxURLDisplayChars`.
pub const MAX_URL_DISPLAY_CHARS: usize = 32 * 1024;

/// `kStatsFilename`, with the non-branded (Chromium) value.
pub const STATS_FILENAME: &str = "ChromiumStats2";

/// `kStatsMaxThreads`.
pub const STATS_MAX_THREADS: i32 = 32;

/// `kStatsMaxCounters`.
pub const STATS_MAX_COUNTERS: i32 = 3000;

/// `kHistogramSynchronizerReservedSequenceNumber`.
pub const HISTOGRAM_SYNCHRONIZER_RESERVED_SEQUENCE_NUMBER: i32 = 0;

/// `kDefaultDetachableCancelDelayMs`.
pub const DEFAULT_DETACHABLE_CANCEL_DELAY_MS: i32 = 30000;

/// `kInvalidChildProcessUniqueId`.
pub const INVALID_CHILD_PROCESS_UNIQUE_ID: i32 = -1;

/// `kDevToolsActivePortFileName`. The file path character type is `char` on
/// Linux.
pub const DEV_TOOLS_ACTIVE_PORT_FILE_NAME: &str = "DevToolsActivePort";

/// `GetCorsExemptRequestedWithHeaderName`: `X-Requested-With`.
pub fn get_cors_exempt_requested_with_header_name() -> String {
    ["X", "Requested", "With"].join("-")
}

/// `kOomScoreBump`.
const OOM_SCORE_BUMP: i32 = 100;

/// `kLowestRendererOomScore` (Linux and ChromeOS).
pub const LOWEST_RENDERER_OOM_SCORE: i32 = 300;
/// `kHighestRendererOomScore` (Linux and ChromeOS).
pub const HIGHEST_RENDERER_OOM_SCORE: i32 = 1000;
/// `kZygoteOomScore` (Linux and ChromeOS).
pub const ZYGOTE_OOM_SCORE: i32 = 0;
/// `kMiscOomScore` (Linux and ChromeOS).
pub const MISC_OOM_SCORE: i32 = LOWEST_RENDERER_OOM_SCORE - OOM_SCORE_BUMP;
/// `kPluginOomScore` (Linux and ChromeOS).
pub const PLUGIN_OOM_SCORE: i32 = MISC_OOM_SCORE - OOM_SCORE_BUMP;

const _: () = assert!(MISC_OOM_SCORE > 0, "kMiscOomScore should be greater than 0");
const _: () = assert!(
    PLUGIN_OOM_SCORE > 0,
    "kPluginOomScore should be greater than 0"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cors_exempt_header_name() {
        assert_eq!(
            get_cors_exempt_requested_with_header_name(),
            "X-Requested-With"
        );
    }

    #[test]
    fn oom_scores_follow_the_bumps() {
        assert_eq!(MISC_OOM_SCORE, 200);
        assert_eq!(PLUGIN_OOM_SCORE, 100);
        assert_eq!(MAX_URL_DISPLAY_CHARS, 32768);
        assert_eq!(STATS_FILENAME, "ChromiumStats2");
    }
}
