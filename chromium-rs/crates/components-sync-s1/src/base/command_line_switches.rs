// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/base/command_line_switches.h` and `.cc`.

use chromium_base::command_line::CommandLine;

/// Disables syncing browser data to a Google Account.
pub const DISABLE_SYNC: &str = "disable-sync";

/// Allows overriding the deferred init fallback timeout.
pub const SYNC_DEFERRED_STARTUP_TIMEOUT_SECONDS: &str = "sync-deferred-startup-timeout-seconds";

/// Controls whether the initial state of the "Capture Specifics" flag on
/// chrome://sync-internals is enabled.
pub const SYNC_INCLUDE_SPECIFICS_IN_PROTOCOL_LOG: &str = "sync-include-specifics";

/// Controls the number of ProtocolEvents that are buffered, and thus can be
/// displayed on newly-opened chrome://sync-internals tabs.
pub const SYNC_PROTOCOL_LOG_BUFFER_SIZE: &str = "sync-protocol-log-buffer-size";

/// Overrides the default server used for profile sync.
pub const SYNC_SERVICE_URL: &str = "sync-url";

/// This flag causes sync to retry very quickly when it encounters an error, as
/// the first step towards exponential backoff.
pub const SYNC_SHORT_INITIAL_RETRY_OVERRIDE: &str = "sync-short-initial-retry-override";

/// This flag significantly shortens the delay between nudge cycles. Its primary
/// purpose is to speed up integration tests.
pub const SYNC_SHORT_NUDGE_DELAY_FOR_TEST: &str = "sync-short-nudge-delay-for-test";

/// `IsSyncAllowedByFlag`: whether sync is allowed by the command line. The
/// caller passes the command line of the process, which the C++ reads from
/// `base::CommandLine::ForCurrentProcess()`.
pub fn is_sync_allowed_by_flag(command_line: &CommandLine) -> bool {
    !command_line.has_switch(DISABLE_SYNC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disable_sync_switch_turns_sync_off() {
        assert!(is_sync_allowed_by_flag(&CommandLine::from_argv(["chrome"])));
        assert!(!is_sync_allowed_by_flag(&CommandLine::from_argv([
            "chrome",
            "--disable-sync"
        ])));
    }
}
