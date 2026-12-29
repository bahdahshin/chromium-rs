// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/common/safe_browsing_settings_metrics.h`
//! and `.cc`.

use std::cell::RefCell;

thread_local! {
    static USER_ACTIONS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The user actions that this thread has recorded, in order. Stands in for the
/// `base::UserMetricsAction` observers that a test would install.
pub fn user_actions() -> Vec<String> {
    USER_ACTIONS.with(|actions| actions.borrow().clone())
}

/// Forgets the user actions of this thread.
#[cfg(test)]
pub fn reset_user_actions_for_test() {
    USER_ACTIONS.with(|actions| actions.borrow_mut().clear());
}

/// `base::RecordAction(base::UserMetricsAction(name))`.
fn record_action(name: &str) {
    USER_ACTIONS.with(|actions| actions.borrow_mut().push(name.to_owned()));
}

/// Enum representing possible entry point to access the Safe Browsing settings
/// page. They are used to construct the suffix of
/// "SafeBrowsing.Settings.UserAction" histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SettingsAccessPoint {
    Default = 0,
    /// From Settings > Privacy and security.
    ParentSettings = 1,
    /// From Settings > Safety check.
    SafetyCheck = 2,
    /// From PromoSlinger on Surface Explorer on Android.
    SurfaceExplorerPromoSlinger = 3,
    /// From security interstitial.
    SecurityInterstitial = 4,
    /// From UX shown due to the Tailored Security setting changing.
    TailoredSecurity = 5,
    /// From Tips Notifications bottom sheet promo.
    TipsNotificationsPromo = 6,
}

impl SettingsAccessPoint {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: SettingsAccessPoint = SettingsAccessPoint::TipsNotificationsPromo;
}

/// Enum representing actions taken by users visiting the Safe Browsing settings
/// page. They are used for logging histograms, entries must not be removed or
/// reordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum UserAction {
    /// The page is shown to the user.
    Showed = 0,
    /// The user clicks the enhanced protection button.
    EnhancedProtectionClicked = 1,
    /// The user clicks the standard protection button.
    StandardProtectionClicked = 2,
    /// The user clicks the disable Safe Browsing button.
    DisableSafeBrowsingClicked = 3,
    /// The user clicks the expand arrow of enhanced protection.
    EnhancedProtectionExpandArrowClicked = 4,
    /// The user clicks the expand arrow of standard protection.
    StandardProtectionExpandArrowClicked = 5,
    /// The user clicks the confirmed button on the disable Safe Browsing dialog.
    DisableSafeBrowsingDialogConfirmed = 6,
    /// The user clicks the denied button on the disable Safe Browsing dialog.
    DisableSafeBrowsingDialogDenied = 7,
}

impl UserAction {
    /// The C++ `kMaxValue`.
    pub const MAX_VALUE: UserAction = UserAction::DisableSafeBrowsingDialogDenied;
}

/// Records the user action when the user navigates to the Enhanced Protection
/// page.
pub fn log_show_enhanced_protection_action() {
    record_action("Options_ShowSafeBrowsingEnhancedProtection");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_show_enhanced_protection_action_records_the_action() {
        reset_user_actions_for_test();
        log_show_enhanced_protection_action();
        assert_eq!(
            user_actions(),
            vec!["Options_ShowSafeBrowsingEnhancedProtection".to_owned()]
        );
    }

    #[test]
    fn enum_values_match_the_cpp_numbers() {
        assert_eq!(SettingsAccessPoint::Default as i32, 0);
        assert_eq!(SettingsAccessPoint::TipsNotificationsPromo as i32, 6);
        assert_eq!(SettingsAccessPoint::MAX_VALUE as i32, 6);
        assert_eq!(UserAction::Showed as i32, 0);
        assert_eq!(UserAction::DisableSafeBrowsingDialogDenied as i32, 7);
        assert_eq!(UserAction::MAX_VALUE as i32, 7);
    }
}
