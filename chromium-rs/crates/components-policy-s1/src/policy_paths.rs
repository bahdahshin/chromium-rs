// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Paths of the policy files.
//!
//! Ports `components/policy/core/common/policy_paths.h` and `.cc`.

/// The branding of the browser build. The C++ chooses the policy directory at
/// build time, with the `GOOGLE_CHROME_BRANDING` and
/// `GOOGLE_CHROME_FOR_TESTING_BRANDING` flags. Here it is a parameter, so that
/// each value can be tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branding {
    /// Chromium builds, the default when no branding flag is set.
    Chromium,
    /// Google Chrome builds.
    GoogleChrome,
    /// Chrome for Testing builds.
    GoogleChromeForTesting,
}

/// Directory for system-wide read-only policy files, for Chromium builds.
pub const POLICY_PATH_CHROMIUM: &str = "/etc/chromium/policies";

/// Directory for system-wide read-only policy files, for Google Chrome builds.
pub const POLICY_PATH_GOOGLE_CHROME: &str = "/etc/opt/chrome/policies";

/// Directory for system-wide read-only policy files, for Chrome for Testing
/// builds.
pub const POLICY_PATH_GOOGLE_CHROME_FOR_TESTING: &str = "/etc/opt/chrome_for_testing/policies";

/// Directory for system-wide read-only policy files that allow sys-admins to set
/// policies for the browser. The value is the one for Chromium builds. Use
/// [`policy_path`] for the value of another branding.
pub const POLICY_PATH: &str = POLICY_PATH_CHROMIUM;

/// Returns the directory of the policy files for `branding`, the value of the
/// C++ `kPolicyPath`.
pub fn policy_path(branding: Branding) -> &'static str {
    match branding {
        Branding::Chromium => POLICY_PATH_CHROMIUM,
        Branding::GoogleChrome => POLICY_PATH_GOOGLE_CHROME,
        Branding::GoogleChromeForTesting => POLICY_PATH_GOOGLE_CHROME_FOR_TESTING,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_path_for_each_branding() {
        assert_eq!("/etc/chromium/policies", policy_path(Branding::Chromium));
        assert_eq!(
            "/etc/opt/chrome/policies",
            policy_path(Branding::GoogleChrome)
        );
        assert_eq!(
            "/etc/opt/chrome_for_testing/policies",
            policy_path(Branding::GoogleChromeForTesting)
        );
    }

    #[test]
    fn policy_path_default_is_chromium() {
        assert_eq!(policy_path(Branding::Chromium), POLICY_PATH);
    }
}
