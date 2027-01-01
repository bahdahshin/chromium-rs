// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/suggestion_enums.h`.
//!
//! The numbers are the values of the C++ enums, which are recorded in UMA.
//! Removed entries keep their numbers and are not listed here.

/// `AssistiveType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistiveType {
    GenericAction = 0,
    Emoji = 5,
    AssistiveAutocorrect = 6,
    AutocorrectWindowShown = 10,
    AutocorrectUnderlined = 11,
    AutocorrectReverted = 12,
    MultiWordPrediction = 13,
    MultiWordCompletion = 14,
    LongpressDiacritics = 15,
    LongpressControlV = 16,
}

impl AssistiveType {
    /// `AssistiveType::kMaxValue`.
    pub const MAX_VALUE: AssistiveType = AssistiveType::LongpressControlV;
}

/// `SuggestionStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionStatus {
    NotHandled = 0,
    Accept = 1,
    Dismiss = 2,
    Browsing = 3,
    OpenSettings = 4,
}

/// `DisabledReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledReason {
    None = 0,
    FeatureFlagOff = 1,
    EnterpriseSettingsOff = 2,
    UserSettingsOff = 3,
    UrlOrAppNotAllowed = 4,
}

impl DisabledReason {
    /// `DisabledReason::kMaxValue`.
    pub const MAX_VALUE: DisabledReason = DisabledReason::UrlOrAppNotAllowed;
}

/// `AssistiveTextInputState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssistiveTextInputState {
    None = 0,
    FeatureBlockedByDenylist = 1,
    FeatureBlockedByPreference = 2,
    UnsupportedClient = 3,
    UnsupportedLanguage = 4,
    FeatureEnabled = 5,
}

impl AssistiveTextInputState {
    /// `AssistiveTextInputState::kMaxValue`.
    pub const MAX_VALUE: AssistiveTextInputState = AssistiveTextInputState::FeatureEnabled;
}

/// `MultiWordSuggestionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiWordSuggestionType {
    Unknown = 0,
    Prediction = 1,
    Completion = 2,
}

impl MultiWordSuggestionType {
    /// `MultiWordSuggestionType::kMaxValue`.
    pub const MAX_VALUE: MultiWordSuggestionType = MultiWordSuggestionType::Completion;
}

/// `MultiWordSuggestionState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultiWordSuggestionState {
    Other = 0,
    Valid = 1,
    StaleAndUserEditedText = 2,
    StaleAndUserDeletedText = 3,
    StaleAndUserAddedMatchingText = 4,
    StaleAndUserAddedDifferentText = 5,
}

impl MultiWordSuggestionState {
    /// `MultiWordSuggestionState::kMaxValue`.
    pub const MAX_VALUE: MultiWordSuggestionState =
        MultiWordSuggestionState::StaleAndUserAddedDifferentText;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_maximums() {
        assert_eq!(AssistiveType::Emoji as i32, 5);
        assert_eq!(AssistiveType::MAX_VALUE as i32, 16);
        assert_eq!(SuggestionStatus::OpenSettings as i32, 4);
        assert_eq!(DisabledReason::MAX_VALUE as i32, 4);
        assert_eq!(AssistiveTextInputState::MAX_VALUE as i32, 5);
        assert_eq!(MultiWordSuggestionType::MAX_VALUE as i32, 2);
        assert_eq!(MultiWordSuggestionState::MAX_VALUE as i32, 5);
    }
}
