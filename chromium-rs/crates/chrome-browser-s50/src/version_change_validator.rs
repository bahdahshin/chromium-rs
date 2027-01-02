// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/isolated_web_apps/update/version_change_validator.cc`.

use components_critical_actions_s1::iwa_version::IwaVersion;

/// C++ `web_app::VersionChangeValidationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VersionChangeValidationResult {
    SameVersionUpdateDisallowed,
    DowngradeDisallowed,
    Allowed,
}

/// C++ `web_app::ValidateVersionChangeFeasibility`.
pub fn validate_version_change_feasibility(
    expected_version: &IwaVersion,
    installed_version: &IwaVersion,
    allow_downgrades: bool,
    same_version_update_allowed_by_key_rotation: bool,
) -> VersionChangeValidationResult {
    if expected_version < installed_version && !allow_downgrades {
        return VersionChangeValidationResult::DowngradeDisallowed;
    }
    if expected_version == installed_version && !same_version_update_allowed_by_key_rotation {
        return VersionChangeValidationResult::SameVersionUpdateDisallowed;
    }
    VersionChangeValidationResult::Allowed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> IwaVersion {
        IwaVersion::create_from_string(text).expect("valid test version")
    }

    #[test]
    fn downgrade_is_disallowed_unless_allowed() {
        let installed = version("2.0.0");
        let expected = version("1.0.0");
        assert_eq!(
            validate_version_change_feasibility(&expected, &installed, false, false),
            VersionChangeValidationResult::DowngradeDisallowed
        );
        assert_eq!(
            validate_version_change_feasibility(&expected, &installed, true, false),
            VersionChangeValidationResult::Allowed
        );
    }

    #[test]
    fn same_version_needs_key_rotation() {
        let installed = version("1.2");
        let expected = version("1.2.0");
        assert_eq!(
            validate_version_change_feasibility(&expected, &installed, false, false),
            VersionChangeValidationResult::SameVersionUpdateDisallowed
        );
        assert_eq!(
            validate_version_change_feasibility(&expected, &installed, false, true),
            VersionChangeValidationResult::Allowed
        );
    }

    #[test]
    fn upgrade_is_allowed() {
        let installed = version("1.0.0");
        let expected = version("1.0.1");
        assert_eq!(
            validate_version_change_feasibility(&expected, &installed, false, false),
            VersionChangeValidationResult::Allowed
        );
    }
}
