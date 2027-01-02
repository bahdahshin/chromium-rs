// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/glic/suggestions/contextual_cueing_enums.h`.
//!
//! The whole file is ported. It has only enums. The C++ `kMaxValue` entries
//! are the associated constant `MAX_VALUE` of each enum, and each value keeps
//! the number of the C++ enum, since these values are written to logs.

/// `glic::NudgeDecision`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NudgeDecision {
    Unknown = 0,
    /// A nudge was available for the page.
    Success = 1,
    /// The server had no data for the page.
    ServerDataUnavailable = 2,
    /// The server had data for the page, but it was malformed.
    ServerDataMalformed = 3,
    /// The server had data for the page, but the client conditions did not
    /// evaluate to true.
    ClientConditionsUnmet = 4,
    /// The page was eligible for the nudge, but not enough page loads have been
    /// navigated to since the last nudge shown to the user.
    NotEnoughPageLoadsSinceLastNudge = 5,
    /// The page was eligible for the nudge, but not enough time has elapsed
    /// since the last nudge was dismissed.
    NotEnoughTimeSinceLastNudgeDismissed = 6,
    /// The page was eligible for the nudge, but too many nudges have been shown
    /// to the user recently.
    TooManyNudgesShownToTheUser = 7,
    /// The page was eligible for the nudge, but too many nudges have been shown
    /// to the user recently for the domain.
    TooManyNudgesShownToTheUserForDomain = 8,
    /// The page was eligible for the nudge, but the user was currently being
    /// presented the IPH.
    NudgeNotShownIph = 9,
    /// The page was eligible for the nudge, but the user already has the feature
    /// window open.
    NudgeNotShownWindowShowing = 10,
    /// User closes the tab/window as a nudge decision is being computed.
    NudgeDecisionInterrupted = 11,
    /// The page was eligible for the nudge, but not enough time has elapsed
    /// since the last nudge was shown to the user.
    NotEnoughTimeSinceLastNudgeShown = 12,
    /// User closes the tab/window as a nudge decision is being computed.
    NudgeNotShownWindowCallToActionUi = 13,
    /// The page was eligible for the nudge, but the user already has the feature
    /// side panel open in the tab.
    NudgeNotShownSidePanelForTabShowing = 14,
    /// The page was eligible for the nudge, but the browser actor is active on
    /// the tab.
    NudgeNotShownActorActiveOnTab = 15,
    /// The page was eligible for the nudge, but the contextual tasks side panel
    /// is open for the tab.
    NudgeNotShownContextualTasksSidePanelForTabShowing = 16,
    /// The page was eligible for the nudge, but the contextual cueing v2 is
    /// enabled.
    NudgeNotShownContextualCueingV2 = 17,
}

impl NudgeDecision {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NudgeNotShownContextualCueingV2;
}

/// `glic::GlicAutoOpenResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GlicAutoOpenResult {
    Success = 0,
    PreventedFromSplitView = 1,
    PreventedFromVerticalTabs = 2,
    PreventedFromExistingSidePanelOpen = 3,
    FailedUnknown = 4,
    ObsoletePreventedFromWindowTooNarrow = 5,
    PreventedFromButtonNotVisible = 6,
    ObsoletePreventedFromPdfPageCountBelowThreshold = 7,
    PreventedFromCooldown = 8,
}

impl GlicAutoOpenResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PreventedFromCooldown;
}

/// `glic::RecentPagesSuggestionsResult`: the outcome of a zero state
/// suggestions request based on recent pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum RecentPagesSuggestionsResult {
    NoRecentPages = 0,
    ModelError = 1,
    NoSuggestion = 2,
    SuggestionReturned = 3,
    Cancelled = 4,
    Filtered = 5,
}

impl RecentPagesSuggestionsResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Filtered;
}

/// `glic::ZeroStateSuggestionsInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ZeroStateSuggestionsInteraction {
    Shown = 0,
    SuggestionClicked = 1,
    TypedPrompt = 2,
    OtherPrompt = 3,
    ClosedWithoutInteraction = 4,
    ClosedBeforeSuggestionsLoaded = 5,
}

impl ZeroStateSuggestionsInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ClosedBeforeSuggestionsLoaded;
}

/// `glic::NudgeInteraction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NudgeInteraction {
    Unknown = 0,
    /// The server sent data and we successfully showed the nudge.
    Shown = 1,
    /// The server sent data, but for a different web context so we did not
    /// nudge.
    NudgeNotShownWebContents = 2,
    /// The user clicked on a shown nudge.
    Clicked = 3,
    /// The user dismissed the nudge with the close button.
    Dismissed = 4,
    /// The nudge was dismissed by the tab changing.
    IgnoredTabChange = 5,
    /// The nudge was dismissed by the navigation changing.
    IgnoredNavigation = 6,
    /// The server sent data, but another call to action was present in the
    /// browser.
    NudgeNotShownWindowCallToActionUi = 7,
    /// The nudge was dismissed by the contextual tasks side panel being opened.
    IgnoredOpenedContextualTasksSidePanel = 8,
    /// The nudge was dismissed by an interaction with the context menu in the
    /// omnibox.
    IgnoredOmniboxContextMenuInteraction = 9,
}

impl NudgeInteraction {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::IgnoredOmniboxContextMenuInteraction;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_the_histogram_enums() {
        assert_eq!(NudgeDecision::Unknown as i32, 0);
        assert_eq!(NudgeDecision::Success as i32, 1);
        assert_eq!(NudgeDecision::NudgeNotShownContextualCueingV2 as i32, 17);
        assert_eq!(
            NudgeDecision::MAX_VALUE,
            NudgeDecision::NudgeNotShownContextualCueingV2
        );
        assert_eq!(GlicAutoOpenResult::Success as i32, 0);
        assert_eq!(GlicAutoOpenResult::PreventedFromCooldown as i32, 8);
        assert_eq!(GlicAutoOpenResult::MAX_VALUE as i32, 8);
        assert_eq!(RecentPagesSuggestionsResult::Cancelled as i32, 4);
        assert_eq!(RecentPagesSuggestionsResult::MAX_VALUE as i32, 5);
        assert_eq!(ZeroStateSuggestionsInteraction::TypedPrompt as i32, 2);
        assert_eq!(ZeroStateSuggestionsInteraction::MAX_VALUE as i32, 5);
        assert_eq!(NudgeInteraction::Clicked as i32, 3);
        assert_eq!(NudgeInteraction::MAX_VALUE as i32, 9);
    }
}
