// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/input_method/editor_metrics_enums.h`.
//!
//! The enums are the values of the histograms. The numbers are persisted to
//! logs, so they are kept and not reused. The numbers of the C++ enums are the
//! discriminants here, and the gaps in [`EditorStates`] are the retired values.

/// The tone of an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorTone {
    Unset = 0,
    Rephrase = 1,
    Emojify = 2,
    Shorten = 3,
    Elaborate = 4,
    Formalize = 5,
    FreeformRewrite = 6,
    Unknown = 7,
    Proofread = 8,
}

impl EditorTone {
    /// The last tone.
    pub const MAX_VALUE: Self = Self::Proofread;
}

/// The critical states of the editor. They match `IMEEditorCriticalStates` in
/// enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorCriticalStates {
    /// The native card UI is shown to a user, whatever the contents of the card.
    ShowUi = 0,
    /// A request is sent to the server.
    RequestTriggered = 1,
    /// A text suggestion is inserted into a text field.
    TextInserted = 2,
}

/// The states of the editor. They match `IMEEditorStates` in enums.xml. The
/// values 10 to 12 and 20 are retired and not reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorStates {
    /// A user right clicks on an eligible text field, and the feature is
    /// enabled.
    NativeUiShowOpportunity = 0,
    /// The native UI menu is shown.
    NativeUiShown = 1,
    /// The first request to the server of the session from the views UI.
    /// Refines are not counted here.
    NativeRequest = 2,
    /// A response page is dismissed, by a click elsewhere or by the close
    /// button.
    Dismiss = 3,
    /// Each refine request, and each edit of the prompt at the top of the WebUI.
    RefineRequest = 4,
    /// Responses are shown to the user.
    SuccessResponse = 5,
    /// An error is shown to the user.
    ErrorResponse = 6,
    /// The thumbs up button is clicked.
    ThumbsUp = 7,
    /// The thumbs down button is clicked.
    ThumbsDown = 8,
    /// A response is inserted or replaced in the text field.
    Insert = 9,
    /// A user returns to the previous suggestions in the WebUI.
    ReturnToPreviousSuggestions = 13,
    /// A user clicks the WebUI close button.
    ClickCloseButton = 14,
    /// The first request to the server of the session from the WebUI.
    WebUiRequest = 15,
    /// A user clicks to approve the consent.
    ApproveConsent = 16,
    /// A user clicks to decline the consent.
    DeclineConsent = 17,
    /// The feature is blocked.
    Blocked = 18,
    /// The feature is blocked because the user is in an unsupported country.
    BlockedByUnsupportedRegion = 19,
    /// The feature is blocked because the consent status does not satisfy.
    BlockedByConsent = 21,
    /// The feature is blocked because the setting toggle is off.
    BlockedBySetting = 22,
    /// The feature is blocked because the text is too long.
    BlockedByTextLength = 23,
    /// The feature is blocked because the focused text input is in a url of the
    /// url denylist.
    BlockedByUrl = 24,
    /// The feature is blocked because the focused text input is in an app of the
    /// app denylist.
    BlockedByApp = 25,
    /// The feature is blocked because the active input method is not supported.
    BlockedByInputMethod = 26,
    /// The feature is blocked because the active input type is not allowed.
    BlockedByInputType = 27,
    /// The feature is blocked because the app type is not supported.
    BlockedByAppType = 28,
    /// The feature is blocked because the form factor is not supported.
    BlockedByInvalidFormFactor = 29,
    /// The feature is blocked because the user is not connected to the internet.
    BlockedByNetworkStatus = 30,
    /// The server returns an unknown error.
    ErrorUnknown = 31,
    /// The server returns an invalid argument error.
    ErrorInvalidArgument = 32,
    /// The server returns a resource exhausted error.
    ErrorResourceExhausted = 33,
    /// The server returns a backend failure error.
    ErrorBackendFailure = 34,
    /// The server returns an internet connection error.
    ErrorNoInternetConnection = 35,
    /// The server returns an unsupported language error.
    ErrorUnsupportedLanguage = 36,
    /// The server returns a blocked output error.
    ErrorBlockedOutputs = 37,
    /// The server returns a restricted region error.
    ErrorRestrictedRegion = 38,
    /// The native promo card is shown.
    PromoCardImpression = 39,
    /// A user clicks "Dismiss" on the promo card.
    PromoCardExplicitDismissal = 40,
    /// The WebUI consent screen is shown.
    ConsentScreenImpression = 41,
    /// A text insertion is requested.
    TextInsertionRequested = 42,
    /// Text is queued for insertion.
    TextQueuedForInsertion = 43,
    /// Any request is made.
    Request = 44,
    /// The feature is blocked because the user does not have the capability
    /// (age, account type) to use it.
    BlockedByUnsupportedCapability = 45,
    /// The feature is blocked because the capability is not fetched or
    /// determined yet.
    BlockedByUnknownCapability = 46,
    /// The feature is blocked by a policy.
    BlockedByPolicy = 47,
    /// The feature is blocked because the current selection is invalid, for
    /// example a selection whose UTF conversion fails.
    BlockedByInvalidSelection = 48,
}

impl EditorStates {
    /// The last state.
    pub const MAX_VALUE: Self = Self::BlockedByInvalidSelection;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tone_max_is_proofread() {
        assert_eq!(EditorTone::MAX_VALUE, EditorTone::Proofread);
        assert_eq!(EditorTone::Unset as i32, 0);
        assert_eq!(EditorTone::Proofread as i32, 8);
    }

    #[test]
    fn critical_states_are_numbered_from_zero() {
        assert_eq!(EditorCriticalStates::ShowUi as i32, 0);
        assert_eq!(EditorCriticalStates::RequestTriggered as i32, 1);
        assert_eq!(EditorCriticalStates::TextInserted as i32, 2);
    }

    #[test]
    fn states_skip_retired_values() {
        assert_eq!(EditorStates::Insert as i32, 9);
        assert_eq!(EditorStates::ReturnToPreviousSuggestions as i32, 13);
        assert_eq!(EditorStates::BlockedByUnsupportedRegion as i32, 19);
        assert_eq!(EditorStates::BlockedByConsent as i32, 21);
        assert_eq!(EditorStates::MAX_VALUE as i32, 48);
    }
}
