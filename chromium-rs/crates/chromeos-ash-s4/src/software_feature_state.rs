// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/software_feature_state.h` and `.cc`.

use std::fmt;

/// State of a multi-device feature. The numbers are stored persistently and
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SoftwareFeatureState {
    /// Not supported by the device, for example because the hardware lacks it.
    NotSupported = 0,
    /// Supported by the device, which has not enabled the feature.
    Supported = 1,
    /// Supported by the device, which has enabled the feature.
    Enabled = 2,
}

impl fmt::Display for SoftwareFeatureState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            SoftwareFeatureState::NotSupported => "[not supported]",
            SoftwareFeatureState::Supported => "[supported]",
            SoftwareFeatureState::Enabled => "[enabled]",
        };
        f.write_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_text_and_values() {
        assert_eq!(
            SoftwareFeatureState::NotSupported.to_string(),
            "[not supported]"
        );
        assert_eq!(SoftwareFeatureState::Supported.to_string(), "[supported]");
        assert_eq!(SoftwareFeatureState::Enabled.to_string(), "[enabled]");
        assert_eq!(SoftwareFeatureState::Enabled as i32, 2);
    }
}
