// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/usage_stats_permissions.h` and
//! `usage_stats_permissions_linux.cc`.
//!
//! On Linux, no app can enable usage stats, so both functions return false.
//! The macOS and Windows versions are not ported.

use crate::external_constants::EventLoggingPermissionProvider;
use crate::updater_scope::UpdaterScope;

/// `AnyAppEnablesUsageStats(scope)`, on Linux: always false.
pub fn any_app_enables_usage_stats(_scope: UpdaterScope) -> bool {
    false
}

/// `RemoteEventLoggingAllowed(scope, installed_app_ids, provider)`, on Linux:
/// always false.
pub fn remote_event_logging_allowed(
    _scope: UpdaterScope,
    _installed_app_ids: &[String],
    _event_logging_permission_provider: Option<EventLoggingPermissionProvider>,
) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_always_false() {
        let scope = UpdaterScope::User;
        let provider = EventLoggingPermissionProvider {
            app_id: "UsageStatsTestPermissionProvider".to_string(),
        };
        assert!(!any_app_enables_usage_stats(scope));
        assert!(!remote_event_logging_allowed(scope, &[], Some(provider)));
    }
}
