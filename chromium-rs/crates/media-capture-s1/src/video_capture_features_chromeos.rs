// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/video_capture_features_chromeos.cc`.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::Feature;

/// `media::switches`.
pub mod switches {
    /// `kForceControlFaceAe`.
    pub const FORCE_CONTROL_FACE_AE: &str = "force-control-face-ae";
    /// `kAutoFramingOverride`.
    pub const AUTO_FRAMING_OVERRIDE: &str = "auto-framing-override";
    /// `kAutoFramingForceEnabled`.
    pub const AUTO_FRAMING_FORCE_ENABLED: &str = "force-enabled";
    /// `kAutoFramingForceDisabled`.
    pub const AUTO_FRAMING_FORCE_DISABLED: &str = "force-disabled";
}

/// `media::features`.
pub mod features {
    use super::Feature;

    /// `kDisableCameraFrameRotationAtSource`, disabled by default.
    pub const DISABLE_CAMERA_FRAME_ROTATION_AT_SOURCE: Feature = Feature {
        name: "DisableCameraFrameRotationAtSource",
        enabled_by_default: false,
    };
}

/// `ShouldEnableAutoFraming`. Auto framing is on unless the command line
/// forces it off with `--auto-framing-override=force-disabled`. The command
/// line is passed in, since this port has no process-wide one.
pub fn should_enable_auto_framing(command_line: &CommandLine) -> bool {
    // The C++ code says the flag should move to base::Feature.
    let value = command_line.switch_value(switches::AUTO_FRAMING_OVERRIDE);
    value != switches::AUTO_FRAMING_FORCE_DISABLED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(switches::FORCE_CONTROL_FACE_AE, "force-control-face-ae");
        assert_eq!(switches::AUTO_FRAMING_OVERRIDE, "auto-framing-override");
        assert_eq!(switches::AUTO_FRAMING_FORCE_ENABLED, "force-enabled");
        assert_eq!(switches::AUTO_FRAMING_FORCE_DISABLED, "force-disabled");
    }

    #[test]
    fn rotation_feature_is_disabled_by_default() {
        let feature = &features::DISABLE_CAMERA_FRAME_ROTATION_AT_SOURCE;
        assert_eq!(feature.name, "DisableCameraFrameRotationAtSource");
        assert!(!feature.enabled_by_default);
        assert!(!chromium_base::feature::FeatureList::default().is_enabled(feature));
    }

    #[test]
    fn auto_framing_is_enabled_without_the_switch() {
        let command_line = CommandLine::from_argv(["chrome"]);
        assert!(should_enable_auto_framing(&command_line));
    }

    #[test]
    fn auto_framing_is_enabled_by_force_enabled_and_other_values() {
        let command_line =
            CommandLine::from_argv(["chrome", "--auto-framing-override=force-enabled"]);
        assert!(should_enable_auto_framing(&command_line));
        let command_line = CommandLine::from_argv(["chrome", "--auto-framing-override=other"]);
        assert!(should_enable_auto_framing(&command_line));
    }

    #[test]
    fn auto_framing_is_disabled_by_force_disabled() {
        let command_line =
            CommandLine::from_argv(["chrome", "--auto-framing-override=force-disabled"]);
        assert!(!should_enable_auto_framing(&command_line));
    }
}
