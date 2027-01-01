// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/privacy_guide/privacy_guide.h`: the metrics enums.
//! The obsolete entries that the C++ lists in comments are not in the enums.

/// `privacy_guide_metrics::PrivacyGuideSettingsStates`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrivacyGuideSettingsStates {
    MsbbOnToOn = 0,
    MsbbOnToOff = 1,
    MsbbOffToOn = 2,
    MsbbOffToOff = 3,
    Block3PIncognitoTo3PIncognito = 4,
    Block3PIncognitoTo3P = 5,
    Block3PTo3PIncognito = 6,
    Block3PTo3P = 7,
    HistorySyncOnToOn = 8,
    HistorySyncOnToOff = 9,
    HistorySyncOffToOn = 10,
    HistorySyncOffToOff = 11,
    SafeBrowsingEnhancedToEnhanced = 12,
    SafeBrowsingEnhancedToStandard = 13,
    SafeBrowsingStandardToEnhanced = 14,
    SafeBrowsingStandardToStandard = 15,
    SearchSuggestionsOnToOn = 16,
    SearchSuggestionsOnToOff = 17,
    SearchSuggestionsOffToOn = 18,
    SearchSuggestionsOffToOff = 19,
}

impl PrivacyGuideSettingsStates {
    /// `kMaxValue`.
    pub const MAX_VALUE: PrivacyGuideSettingsStates =
        PrivacyGuideSettingsStates::SearchSuggestionsOffToOff;
}

/// `privacy_guide_metrics::PrivacyGuideInteractions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrivacyGuideInteractions {
    WelcomeNextButton = 0,
    MsbbNextButton = 1,
    HistorySyncNextButton = 2,
    SafeBrowsingNextButton = 3,
    CookiesNextButton = 4,
    CompletionNextButton = 5,
    SettingsLinkRowEntry = 6,
    PromoEntry = 7,
    SwaaCompletionLink = 8,
    SearchSuggestionsNextButton = 10,
    AiSettingsCompletionLink = 13,
}

impl PrivacyGuideInteractions {
    /// `kMaxValue`.
    pub const MAX_VALUE: PrivacyGuideInteractions =
        PrivacyGuideInteractions::AiSettingsCompletionLink;
}

/// `privacy_guide_metrics::PrivacyGuideStepsEligibleAndReached`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum PrivacyGuideStepsEligibleAndReached {
    MsbbEligible = 0,
    MsbbReached = 1,
    HistorySyncEligible = 2,
    HistorySyncReached = 3,
    SafeBrowsingEligible = 4,
    SafeBrowsingReached = 5,
    CookiesEligible = 6,
    CookiesReached = 7,
    CompletionEligible = 8,
    CompletionReached = 9,
    SearchSuggestionsEligible = 10,
    SearchSuggestionsReached = 11,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn max_values_and_numbers() {
        assert_eq!(PrivacyGuideSettingsStates::MAX_VALUE as i32, 19);
        assert_eq!(PrivacyGuideInteractions::MAX_VALUE as i32, 13);
        assert_eq!(
            PrivacyGuideInteractions::SearchSuggestionsNextButton as i32,
            10
        );
        assert_eq!(
            PrivacyGuideStepsEligibleAndReached::SearchSuggestionsReached as i32,
            11
        );
    }
}
