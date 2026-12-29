// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/tips_manager/signal_constants.h`.
//!
//! The C++ names are in the namespace `segmentation_platform::tips_manager::signals`.
//! The two sets are `base::MakeFixedFlatSet`, which the Rust port keeps as
//! slices: the membership test is `contains`.

/// `signals::kAddressBarPositionChoiceScreenDisplayed`.
pub const ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED: &str =
    "AddressBarPositionChoiceScreenDisplayed";
/// `signals::kLensUsed`.
pub const LENS_USED: &str = "LensUsed";
/// `signals::kOpenedShoppingWebsite`.
pub const OPENED_SHOPPING_WEBSITE: &str = "OpenedShoppingWebsite";
/// `signals::kOpenedWebsiteInAnotherLanguage`.
pub const OPENED_WEBSITE_IN_ANOTHER_LANGUAGE: &str = "OpenedWebsiteInAnotherLanguage";
/// `signals::kSavedPasswords`.
pub const SAVED_PASSWORDS: &str = "SavedPasswords";
/// `signals::kUsedGoogleTranslation`.
pub const USED_GOOGLE_TRANSLATION: &str = "UsedGoogleTranslation";
/// `signals::kUsedPasswordAutofill`.
pub const USED_PASSWORD_AUTOFILL: &str = "UsedPasswordAutofill";
/// `signals::kNTPBackgroundSelected`.
pub const NTP_BACKGROUND_SELECTED: &str = "NTPBackgroundSelected";
/// `signals::kTipsNotificationOptInPromptReceived`.
pub const TIPS_NOTIFICATION_OPT_IN_PROMPT_RECEIVED: &str = "TipsNotificationOptInPromptReceived";
/// `signals::kNTPCustomized`.
pub const NTP_CUSTOMIZED: &str = "NTPCustomized";
/// `signals::kGeminiUsed`.
pub const GEMINI_USED: &str = "GeminiUsed";
/// `signals::kAIModeUsed`.
pub const AI_MODE_USED: &str = "AIModeUsed";

/// `signals::kProfileSignalNames`.
pub const PROFILE_SIGNAL_NAMES: [&str; 10] = [
    LENS_USED,
    OPENED_SHOPPING_WEBSITE,
    OPENED_WEBSITE_IN_ANOTHER_LANGUAGE,
    SAVED_PASSWORDS,
    USED_GOOGLE_TRANSLATION,
    USED_PASSWORD_AUTOFILL,
    NTP_BACKGROUND_SELECTED,
    NTP_CUSTOMIZED,
    GEMINI_USED,
    AI_MODE_USED,
];

/// `signals::kLocalSignalNames`.
pub const LOCAL_SIGNAL_NAMES: [&str; 2] = [
    ADDRESS_BAR_POSITION_CHOICE_SCREEN_DISPLAYED,
    TIPS_NOTIFICATION_OPT_IN_PROMPT_RECEIVED,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_and_local_signal_names_are_disjoint() {
        for name in PROFILE_SIGNAL_NAMES {
            assert!(!LOCAL_SIGNAL_NAMES.contains(&name));
        }
    }

    #[test]
    fn signal_names_are_the_cpp_strings() {
        assert_eq!(GEMINI_USED, "GeminiUsed");
        assert!(PROFILE_SIGNAL_NAMES.contains(&"NTPCustomized"));
        assert!(LOCAL_SIGNAL_NAMES.contains(&"TipsNotificationOptInPromptReceived"));
    }
}
