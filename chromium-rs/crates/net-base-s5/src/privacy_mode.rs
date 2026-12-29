// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/privacy_mode.h` and `net/base/privacy_mode.cc`.

/// The privacy mode of a request. The values are the same as in C++.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum PrivacyMode {
    #[default]
    Disabled = 0,
    Enabled = 1,
    EnabledWithoutClientCerts = 2,
    EnabledPartitionedStateAllowed = 3,
}

/// Returns the name of `privacy_mode` for debugging output.
pub fn privacy_mode_to_debug_string(privacy_mode: PrivacyMode) -> &'static str {
    match privacy_mode {
        PrivacyMode::Disabled => "disabled",
        PrivacyMode::Enabled => "enabled",
        PrivacyMode::EnabledWithoutClientCerts => "enabled without client certs",
        PrivacyMode::EnabledPartitionedStateAllowed => "enabled partitioned state allowed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_strings() {
        assert_eq!(
            privacy_mode_to_debug_string(PrivacyMode::Disabled),
            "disabled"
        );
        assert_eq!(
            privacy_mode_to_debug_string(PrivacyMode::Enabled),
            "enabled"
        );
        assert_eq!(
            privacy_mode_to_debug_string(PrivacyMode::EnabledWithoutClientCerts),
            "enabled without client certs"
        );
        assert_eq!(
            privacy_mode_to_debug_string(PrivacyMode::EnabledPartitionedStateAllowed),
            "enabled partitioned state allowed"
        );
    }

    #[test]
    fn values_match_cpp() {
        assert_eq!(PrivacyMode::Disabled as i32, 0);
        assert_eq!(PrivacyMode::Enabled as i32, 1);
        assert_eq!(PrivacyMode::EnabledWithoutClientCerts as i32, 2);
        assert_eq!(PrivacyMode::EnabledPartitionedStateAllowed as i32, 3);
    }
}
