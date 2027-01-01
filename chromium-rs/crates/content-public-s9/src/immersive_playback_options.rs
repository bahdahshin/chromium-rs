// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/immersive_playback_options.h`: plain data
//! types for immersive video playback. The enums keep the C++ values.

/// `content::ImmersiveStereoMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImmersiveStereoMode {
    Mono = 0,
    MultiviewLeftPrimary = 1,
    MultiviewRightPrimary = 2,
    SideBySide = 3,
    TopBottom = 4,
}

/// `content::ImmersiveProjectionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImmersiveProjectionType {
    Quad = 0,
    Sphere = 1,
    Hemisphere = 2,
    Custom = 3,
}

/// `content::ImmersiveOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImmersiveOptions {
    pub stereo_mode: ImmersiveStereoMode,
    pub projection_type: ImmersiveProjectionType,
    pub is_recommended: bool,
}

impl ImmersiveOptions {
    /// Creates options with `is_recommended` false, as the C++ default does.
    pub fn new(stereo_mode: ImmersiveStereoMode, projection_type: ImmersiveProjectionType) -> Self {
        Self {
            stereo_mode,
            projection_type,
            is_recommended: false,
        }
    }
}

/// `content::ImmersivePlaybackConfirmationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImmersivePlaybackConfirmationStatus {
    Confirmed = 0,
    Declined = 1,
    Canceled = 2,
    Failed = 3,
}

/// `content::ImmersivePlaybackConfirmationResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImmersivePlaybackConfirmationResult {
    pub status: ImmersivePlaybackConfirmationStatus,
    pub options: Option<ImmersiveOptions>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_match_cpp() {
        assert_eq!(ImmersiveStereoMode::Mono as i32, 0);
        assert_eq!(ImmersiveStereoMode::TopBottom as i32, 4);
        assert_eq!(ImmersiveProjectionType::Quad as i32, 0);
        assert_eq!(ImmersiveProjectionType::Custom as i32, 3);
        assert_eq!(ImmersivePlaybackConfirmationStatus::Confirmed as i32, 0);
        assert_eq!(ImmersivePlaybackConfirmationStatus::Failed as i32, 3);
    }

    #[test]
    fn options_default_is_not_recommended() {
        let options = ImmersiveOptions::new(
            ImmersiveStereoMode::SideBySide,
            ImmersiveProjectionType::Sphere,
        );
        assert!(!options.is_recommended);
        assert_eq!(options.stereo_mode, ImmersiveStereoMode::SideBySide);
        assert_eq!(options.projection_type, ImmersiveProjectionType::Sphere);
    }
}
