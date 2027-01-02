// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/search/ntp_user_data_types.h`. The enums only; the
//! values are recorded in histograms, so they keep the C++ numbers.

/// `BackgroundCustomization`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundCustomization {
    Available = 0,
    UnavailableFeature = 1,
    UnavailableTheme = 2,
    UnavailableSearchProvider = 3,
}

impl BackgroundCustomization {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnavailableSearchProvider;
}

/// `ShortcutCustomization`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutCustomization {
    Available = 0,
    UnavailableFeature = 1,
    UnavailableSearchProvider = 2,
}

impl ShortcutCustomization {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UnavailableSearchProvider;
}

/// `CustomizedFeature`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizedFeature {
    Background = 0,
    Shortcut = 1,
}

impl CustomizedFeature {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Shortcut;
}

/// `CustomizedShortcutSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizedShortcutSettings {
    MostVisited = 0,
    CustomLinks = 1,
    Hidden = 2,
    EnterpriseShortcuts = 3,
    EnterpriseShortcutsAndMostVisited = 4,
    EnterpriseShortcutsAndCustomLinks = 5,
}

impl CustomizedShortcutSettings {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::EnterpriseShortcutsAndCustomLinks;
}

/// `CustomizeChromeBackgroundAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizeChromeBackgroundAction {
    SelectCollection = 0,
    SelectImage = 1,
    Cancel = 2,
    Done = 3,
}

impl CustomizeChromeBackgroundAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Done;
}

/// `CustomizeLocalImageBackgroundAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizeLocalImageBackgroundAction {
    Cancel = 0,
    Done = 1,
}

impl CustomizeLocalImageBackgroundAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Done;
}

/// `CustomizeShortcutAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomizeShortcutAction {
    Remove = 0,
    Cancel = 1,
    Done = 2,
    Undo = 3,
    RestoreAll = 4,
    Add = 5,
    Update = 6,
    ToggleType = 7,
    ToggleVisibility = 8,
    PersonalShortcutToggleVisibility = 9,
    EnterpriseShortcutToggleVisibility = 10,
    EnterpriseShortcutRemove = 11,
    EnterpriseShortcutUndo = 12,
    EnterpriseShortcutRestoreAll = 13,
    EnterpriseShortcutUpdate = 14,
    AutoRemove = 15,
    AutoRemoveUndo = 16,
}

impl CustomizeShortcutAction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AutoRemoveUndo;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_maxima() {
        assert_eq!(BackgroundCustomization::UnavailableSearchProvider as i32, 3);
        assert_eq!(ShortcutCustomization::UnavailableSearchProvider as i32, 2);
        assert_eq!(CustomizedFeature::Shortcut as i32, 1);
        assert_eq!(
            CustomizedShortcutSettings::EnterpriseShortcutsAndCustomLinks as i32,
            5
        );
        assert_eq!(CustomizeChromeBackgroundAction::Done as i32, 3);
        assert_eq!(CustomizeLocalImageBackgroundAction::Done as i32, 1);
        assert_eq!(CustomizeShortcutAction::EnterpriseShortcutUpdate as i32, 14);
        assert_eq!(CustomizeShortcutAction::MAX_VALUE as i32, 16);
    }
}
