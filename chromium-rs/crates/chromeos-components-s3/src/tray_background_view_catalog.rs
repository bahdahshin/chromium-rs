// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/constants/tray_background_view_catalog.h`.

/// Usages of shelf pods (TrayBackgroundView).
///
/// The values are persisted to logs. Entries must not be renumbered, and the
/// numeric values must never be reused. A deprecated entry is named with a
/// `Deprecated` suffix (the C++ `_DEPRECATED`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrayBackgroundViewCatalogName {
    TestCatalogName = 0,
    UnifiedSystem = 1,
    DateTray = 2,
    NotificationCenter = 3,
    Overview = 4,
    ImeMenu = 5,
    HoldingSpace = 6,
    ScreenCaptureStopRecording = 7,
    ProjectorAnnotation = 8,
    DictationStatusArea = 9,
    DictationAccesibilityWindow = 10,
    SelectToSpeakStatusArea = 11,
    SelectToSpeakAccessibilityWindow = 12,
    Eche = 13,
    MediaPlayer = 14,
    Palette = 15,
    PhoneHub = 16,
    LogoutButton = 17,
    StatusAreaOverflowButton = 18,
    VirtualKeyboardStatusArea = 19,
    VirtualKeyboardAccessibilityWindow = 20,
    /// Deprecated. Kept so that the number 21 is not reused.
    WmModeDeprecated = 21,
    VideoConferenceTray = 22,
    FocusMode = 23,
    PodsOverflow = 24,
    MouseKeysStatusArea = 25,
    ChromeCustom = 26,
}

impl TrayBackgroundViewCatalogName {
    /// `kMaxValue`: the last entry.
    pub const MAX_VALUE: Self = Self::ChromeCustom;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_persisted_numbers() {
        assert_eq!(TrayBackgroundViewCatalogName::TestCatalogName as i32, 0);
        assert_eq!(TrayBackgroundViewCatalogName::UnifiedSystem as i32, 1);
        assert_eq!(TrayBackgroundViewCatalogName::WmModeDeprecated as i32, 21);
        assert_eq!(
            TrayBackgroundViewCatalogName::VideoConferenceTray as i32,
            22
        );
        assert_eq!(TrayBackgroundViewCatalogName::ChromeCustom as i32, 26);
    }

    #[test]
    fn max_value_is_the_last_entry() {
        assert_eq!(
            TrayBackgroundViewCatalogName::MAX_VALUE,
            TrayBackgroundViewCatalogName::ChromeCustom
        );
        assert!(TrayBackgroundViewCatalogName::MAX_VALUE >= TrayBackgroundViewCatalogName::Palette);
    }
}
