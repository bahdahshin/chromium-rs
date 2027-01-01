// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/permission_result.h` and `.cc`.

use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;
use components_content_settings_s1::content_settings::PermissionSetting;

/// `content::PermissionStatusSource`: the source or reason for a permission
/// status being returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionStatusSource {
    /// The reason for the status is not specified.
    Unspecified,
    /// Blocked by the permissions kill switch.
    KillSwitch,
    /// Blocked because the user dismissed a permission prompt multiple times.
    MultipleDismissals,
    /// Blocked because the user ignored a permission prompt multiple times.
    MultipleIgnores,
    /// The origin is insecure, so its access to some permissions is restricted,
    /// such as camera and microphone.
    InsecureOrigin,
    /// The feature is blocked in the requesting frame by permissions policy.
    FeaturePolicy,
    /// The virtual URL and the loaded URL are for different origins.
    VirtualUrlDifferentOrigin,
    /// The permission was requested inside a fenced frame, where permissions
    /// are always denied.
    FencedFrame,
    /// Blocked because the prompt was displayed recently.
    RecentDisplay,
    /// The permission is temporarily overridden by an actor operating on the
    /// tab.
    ActorOverride,
    /// The permission is granted based on a heuristic.
    HeuristicGrant,
    /// The status comes from app level settings, which Chrome does not have.
    AppLevelSettings,
}

/// `content::PermissionResult`: the status of a permission, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct PermissionResult {
    /// The status of the permission.
    pub status: PermissionStatus,
    /// The source or reason of the status.
    pub source: PermissionStatusSource,
    /// The fully coalesced (persisted and ephemeral) permission state that
    /// determined the result. Permissions with options use it to decide
    /// whether a request can be downgraded.
    pub retrieved_permission_setting: Option<PermissionSetting>,
}

impl Default for PermissionResult {
    /// `PermissionResult::PermissionResult()`: status `ASK`, source
    /// `UNSPECIFIED`.
    fn default() -> Self {
        PermissionResult {
            status: PermissionStatus::ASK,
            source: PermissionStatusSource::Unspecified,
            retrieved_permission_setting: None,
        }
    }
}

impl PermissionResult {
    /// `PermissionResult::PermissionResult(status, source, setting)`.
    pub fn new(
        permission_status: PermissionStatus,
        permission_status_source: PermissionStatusSource,
        retrieved_permission_data: Option<PermissionSetting>,
    ) -> Self {
        PermissionResult {
            status: permission_status,
            source: permission_status_source,
            retrieved_permission_setting: retrieved_permission_data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_asks_with_unspecified_source() {
        let result = PermissionResult::default();
        assert_eq!(result.status, PermissionStatus::ASK);
        assert_eq!(result.source, PermissionStatusSource::Unspecified);
        assert_eq!(result.retrieved_permission_setting, None);
    }

    #[test]
    fn new_keeps_the_fields() {
        let result = PermissionResult::new(
            PermissionStatus::DENIED,
            PermissionStatusSource::KillSwitch,
            None,
        );
        assert_eq!(result.status, PermissionStatus::DENIED);
        assert_eq!(result.source, PermissionStatusSource::KillSwitch);
        assert_eq!(result.clone(), result);
    }
}
