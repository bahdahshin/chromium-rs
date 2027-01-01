// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_cueing/contextual_cueing_enums.{h,cc}`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextualCueingDecision {
    Unspecified = 0,
    NoLongerActiveTabAfterCategoryClassification = 1,
    FailedCategoryClassification = 2,
    ModelExecutionUnavailable = 3,
    ModelExecutionFailed = 4,
    ModelExecutionResponseFailedToParse = 5,
    Success = 6,
    MissingAnchoredMessageText = 7,
    UnknownFulfillmentSurface = 8,
    TargetFeatureNotRegistered = 9,
    TargetFeatureNotEligible = 10,
    NoActiveTab = 11,
    NoPageActions = 12,
    NoLongerActiveTabAfterModelExecution = 13,
    FeaturePromoActive = 14,
    HistorySyncOff = 15,
    NotEnoughPageLoadsSinceLastCue = 16,
    NotEnoughTimeSinceLastCue = 17,
    TooManyCuesShownToTheUser = 18,
    TooManyCuesShownToTheUserForOrigin = 19,
    UrlNotEligible = 20,
    NotEnoughTimeSinceLastDismissal = 21,
    SidePanelShowing = 22,
    NoEligibleCueSurfaces = 23,
    InfobarVisible = 24,
    UserOptedOut = 25,
    DisabledByEnterprisePolicy = 26,
    AgeRestrictionEnforced = 27,
    NoCues = 28,
    NotEnoughTimeSinceLastClick = 29,
    AnchoredMessageAlreadyShowing = 30,
    TabInSplitView = 31,
    WebContentsDestroyed = 32,
    NoLongerActiveTabAfterEligibilityCheck = 33,
    UserIneligible = 34,
    SuppressedByUcb = 35,
}

impl ContextualCueingDecision {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SuppressedByUcb;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextualCueingInteraction {
    CueClicked = 0,
    CueDismissed = 1,
    CueEditPrompt = 2,
    CueSuggestionsSettings = 3,
}

impl ContextualCueingInteraction {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::CueSuggestionsSettings;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CueFormFactor {
    Icon = 0,
    Chip = 1,
    AnchoredMessage = 2,
}

impl CueFormFactor {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AnchoredMessage;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UcbSelectionOutcome {
    Selected = 0,
    Suppressed = 1,
    Reexplored = 2,
}

impl UcbSelectionOutcome {
    /// The largest value, C++ `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Reexplored;
}
impl ContextualCueingDecision {
    /// `GetName`: the name of the value, as used in the histograms.
    pub const fn get_name(self) -> &'static str {
        match self {
            Self::Unspecified => "Unspecified",
            Self::NoLongerActiveTabAfterCategoryClassification => {
                "NoLongerActiveTabAfterCategoryClassification"
            }
            Self::FailedCategoryClassification => "FailedCategoryClassification",
            Self::ModelExecutionUnavailable => "ModelExecutionUnavailable",
            Self::ModelExecutionFailed => "ModelExecutionFailed",
            Self::ModelExecutionResponseFailedToParse => "ModelExecutionResponseFailedToParse",
            Self::Success => "Success",
            Self::MissingAnchoredMessageText => "MissingAnchoredMessageText",
            Self::UnknownFulfillmentSurface => "UnknownFulfillmentSurface",
            Self::TargetFeatureNotRegistered => "TargetFeatureNotRegistered",
            Self::TargetFeatureNotEligible => "TargetFeatureNotEligible",
            Self::NoActiveTab => "NoActiveTab",
            Self::NoPageActions => "NoPageActions",
            Self::NoLongerActiveTabAfterModelExecution => "NoLongerActiveTabAfterModelExecution",
            Self::FeaturePromoActive => "FeaturePromoActive",
            Self::HistorySyncOff => "HistorySyncOff",
            Self::NotEnoughPageLoadsSinceLastCue => "NotEnoughPageLoadsSinceLastCue",
            Self::NotEnoughTimeSinceLastCue => "NotEnoughTimeSinceLastCue",
            Self::TooManyCuesShownToTheUser => "TooManyCuesShownToTheUser",
            Self::TooManyCuesShownToTheUserForOrigin => "TooManyCuesShownToTheUserForOrigin",
            Self::UrlNotEligible => "UrlNotEligible",
            Self::NotEnoughTimeSinceLastDismissal => "NotEnoughTimeSinceLastDismissal",
            Self::SidePanelShowing => "SidePanelShowing",
            Self::NoEligibleCueSurfaces => "NoEligibleCueSurfaces",
            Self::InfobarVisible => "InfobarVisible",
            Self::UserOptedOut => "UserOptedOut",
            Self::DisabledByEnterprisePolicy => "DisabledByEnterprisePolicy",
            Self::AgeRestrictionEnforced => "AgeRestrictionEnforced",
            Self::NoCues => "NoCues",
            Self::NotEnoughTimeSinceLastClick => "NotEnoughTimeSinceLastClick",
            Self::AnchoredMessageAlreadyShowing => "AnchoredMessageAlreadyShowing",
            Self::TabInSplitView => "TabInSplitView",
            Self::WebContentsDestroyed => "WebContentsDestroyed",
            Self::NoLongerActiveTabAfterEligibilityCheck => {
                "NoLongerActiveTabAfterEligibilityCheck"
            }
            Self::UserIneligible => "UserIneligible",
            Self::SuppressedByUcb => "SuppressedByUcb",
        }
    }
}

impl ContextualCueingInteraction {
    /// `GetName`: the name of the value, as used in the histograms.
    pub const fn get_name(self) -> &'static str {
        match self {
            Self::CueClicked => "CueClicked",
            Self::CueDismissed => "CueDismissed",
            Self::CueEditPrompt => "CueEditPrompt",
            Self::CueSuggestionsSettings => "CueSuggestionsSettings",
        }
    }
}

impl CueFormFactor {
    /// `GetName`: the name of the value, as used in the histograms.
    pub const fn get_name(self) -> &'static str {
        match self {
            Self::Icon => "Icon",
            Self::Chip => "Chip",
            Self::AnchoredMessage => "AnchoredMessage",
        }
    }
}
