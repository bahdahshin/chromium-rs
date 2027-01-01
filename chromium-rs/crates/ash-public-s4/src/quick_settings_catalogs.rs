// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The catalogs of the Quick Settings buttons, features and sliders, from
//! `ash/constants/quick_settings_catalogs.h`.
//!
//! The values are recorded in histograms (`QsButtonCatalogName`,
//! `QsFeatureCatalogName` and `QsSliderCatalogName` in enums.xml). They must not
//! be renumbered or removed. A deprecated name keeps its value, with a
//! `Deprecated` suffix.

/// A catalog that registers all the buttons on the Quick Settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QsButtonCatalogName {
    Unknown = 0,
    SignOutButton = 1,
    LockButton = 2,
    PowerButton = 3,
    SettingsButton = 4,
    DateViewButton = 5,
    BatteryButton = 6,
    ManagedButton = 7,
    /// To be deprecated.
    AvatarButton = 8,
    CollapseButtonDeprecated = 9,
    FeedBackButton = 10,
    VersionButton = 11,
    PowerOffMenuButton = 12,
    PowerRestartMenuButton = 13,
    PowerSignoutMenuButton = 14,
    PowerLockMenuButton = 15,
    SupervisedButton = 16,
    EolNoticeButton = 17,
    PowerEmailMenuButton = 18,
    ExtendedUpdatesNoticeButton = 19,
}

/// The largest value of [`QsButtonCatalogName`] (`kMaxValue`).
pub const QS_BUTTON_CATALOG_NAME_MAX_VALUE: QsButtonCatalogName =
    QsButtonCatalogName::ExtendedUpdatesNoticeButton;

/// A catalog that registers all the features on the Quick Settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QsFeatureCatalogName {
    Unknown = 0,
    Network = 1,
    Bluetooth = 2,
    Accessibility = 3,
    QuietMode = 4,
    RotationLock = 5,
    PrivacyScreen = 6,
    CaptureMode = 7,
    NearbyShare = 8,
    NightLight = 9,
    Cast = 10,
    Vpn = 11,
    Ime = 12,
    Locale = 13,
    DarkMode = 14,
    ShelfPartyDeprecated = 15,
    Autozoom = 16,
    Hotspot = 17,
    FocusMode = 18,
}

/// The largest value of [`QsFeatureCatalogName`] (`kMaxValue`).
pub const QS_FEATURE_CATALOG_NAME_MAX_VALUE: QsFeatureCatalogName = QsFeatureCatalogName::FocusMode;

/// A catalog that registers all the sliders on the Quick Settings page, and the
/// slider bubble, which is a separate bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QsSliderCatalogName {
    Unknown = 0,
    Volume = 1,
    Brightness = 2,
    MicGain = 3,
    KeyboardBrightness = 4,
}

/// The largest value of [`QsSliderCatalogName`] (`kMaxValue`).
pub const QS_SLIDER_CATALOG_NAME_MAX_VALUE: QsSliderCatalogName =
    QsSliderCatalogName::KeyboardBrightness;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_histogram_enums() {
        assert_eq!(QsButtonCatalogName::SignOutButton as i32, 1);
        assert_eq!(QsButtonCatalogName::CollapseButtonDeprecated as i32, 9);
        assert_eq!(QsButtonCatalogName::ExtendedUpdatesNoticeButton as i32, 19);
        assert_eq!(QsFeatureCatalogName::Network as i32, 1);
        assert_eq!(QsFeatureCatalogName::ShelfPartyDeprecated as i32, 15);
        assert_eq!(QsFeatureCatalogName::FocusMode as i32, 18);
        assert_eq!(QsSliderCatalogName::Volume as i32, 1);
        assert_eq!(QsSliderCatalogName::KeyboardBrightness as i32, 4);
    }

    #[test]
    fn max_values() {
        assert_eq!(
            QS_BUTTON_CATALOG_NAME_MAX_VALUE,
            QsButtonCatalogName::ExtendedUpdatesNoticeButton
        );
        assert_eq!(
            QS_FEATURE_CATALOG_NAME_MAX_VALUE,
            QsFeatureCatalogName::FocusMode
        );
        assert_eq!(
            QS_SLIDER_CATALOG_NAME_MAX_VALUE,
            QsSliderCatalogName::KeyboardBrightness
        );
    }
}
