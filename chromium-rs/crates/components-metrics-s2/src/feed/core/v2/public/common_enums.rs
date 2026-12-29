// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/common_enums.{h,cc}`.
//!
//! The enums are used by both iOS and Android in C++, and their values are
//! persisted to logs, so they are never renumbered. The C++ names are kept in
//! the `Display` output of [`FeedUserActionType`], which is what the C++
//! `operator<<` prints.

use std::fmt;

/// `feed::FeedSignInUI`: values of the `ContentSuggestions.Feed.FeedSignInUI`
/// histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FeedSignInUI {
    // kShowSyncHalfSheet = 0 (deprecated).
    /// A sign-in only flow is shown from the Feed.
    ShowSignInOnlyFlow = 1,
    /// A service disabled toast is shown from the Feed.
    ShowSignInDisableToast = 2,
}

impl FeedSignInUI {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ShowSignInDisableToast;
}

/// `feed::FeedEngagementType`: values of the `ContentSuggestions.Feed.EngagementType`
/// histogram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FeedEngagementType {
    FeedEngaged = 0,
    FeedEngagedSimple = 1,
    FeedInteracted = 2,
    /// Deprecated. The C++ has no comment on this value.
    DeprecatedFeedScrolled = 3,
    FeedScrolled = 4,
    GoodVisit = 5,
}

impl FeedEngagementType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GoodVisit;
}

/// `feed::FeedUserActionType`: values of the `ContentSuggestions.Feed.UserActions`
/// histogram. Most have a `UserMetricsAction` too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FeedUserActionType {
    /// The user tapped on a card, which opens the article in the same tab.
    TappedOnCard = 0,
    /// DEPRECATED: never reported.
    ShownCardDeprecated = 1,
    TappedSendFeedback = 2,
    TappedLearnMore = 3,
    TappedHideStory = 4,
    TappedNotInterestedIn = 5,
    TappedManageInterests = 6,
    TappedDownload = 7,
    TappedOpenInNewTab = 8,
    OpenedContextMenu = 9,
    /// Reported whenever the feed is visible.
    OpenedFeedSurface = 10,
    TappedOpenInNewIncognitoTab = 11,
    /// An ephemeral change, such as hide story or not interested in.
    EphemeralChange = 12,
    /// An ephemeral change undone, such as the 'undo' snackbar.
    EphemeralChangeRejected = 13,
    TappedTurnOn = 14,
    TappedTurnOff = 15,
    TappedManageActivity = 16,
    /// iOS only.
    AddedToReadLater = 17,
    ClosedContextMenu = 18,
    /// An ephemeral change committed, such as dismissing the 'undo' snackbar.
    EphemeralChangeCommited = 19,
    /// iOS only.
    OpenedDialog = 20,
    /// iOS only.
    ClosedDialog = 21,
    /// iOS only.
    ShowSnackbar = 22,
    /// iOS only.
    OpenedNativeActionSheet = 23,
    /// iOS only.
    OpenedNativeContextMenu = 24,
    /// iOS only.
    ClosedNativeContextMenu = 25,
    /// iOS only.
    OpenedNativePulldownMenu = 26,
    /// iOS only.
    ClosedNativePulldownMenu = 27,
    TappedManageReactions = 28,
    Share = 29,
    TappedManageFollowing = 30,
    TappedFollowOnManagementSurface = 31,
    TappedUnfollowOnManagementSurface = 32,
    TappedFollowOnFollowAccelerator = 33,
    TappedFollowTryAgainOnSnackbar = 34,
    TappedRefollowAfterUnfollowOnSnackbar = 35,
    TappedUnfollowTryAgainOnSnackbar = 36,
    // 37 and 38 were removed with the feed header toggle.
    TappedDiscoverFeedPreview = 39,
    OpenedAutoplaySettings = 40,
    TappedAddToReadingList = 41,
    TappedManage = 42,
    TappedManageHidden = 43,
    /// The "Follow" button on the main menu (Android), or the "Follow" option of
    /// the context menu (iOS). Its name is `kTappedFollow`.
    TappedFollowButton = 44,
    // 45 and 46 were removed with the feed header toggle.
    /// The "Unfollow" option of the context menu. Its name is `kTappedUnfollow`.
    TappedUnfollowButton = 47,
    // 48 to 51 are deprecated snackbar actions.
    TappedGoToFeedOnSnackbar = 52,
    // 53 was the Crow button and 54 to 57 were the first follow actions on iOS.
    TappedOpenInNewTabInGroup = 58,
    FollowingFeedSelectedGroupByPublisher = 59,
    FollowingFeedSelectedSortByLatest = 60,
    // 61 was removed with the feed header toggle.
    TappedFollowOnRecommendationFollowAccelerator = 62,
    TappedRefreshFollowingFeedOnSnackbar = 63,
    // 64 and 65 were the sign-in promote UI actions on iOS, now deprecated.
    /// The user started a manual refresh that was not a swipe.
    NonSwipeManualRefresh = 66,
}

impl FeedUserActionType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NonSwipeManualRefresh;

    /// The C++ name of the value, as `operator<<` prints it.
    pub fn name(self) -> &'static str {
        match self {
            Self::TappedOnCard => "kTappedOnCard",
            Self::ShownCardDeprecated => "kShownCard_DEPRECATED",
            Self::TappedSendFeedback => "kTappedSendFeedback",
            Self::TappedLearnMore => "kTappedLearnMore",
            Self::TappedHideStory => "kTappedHideStory",
            Self::TappedNotInterestedIn => "kTappedNotInterestedIn",
            Self::TappedManageInterests => "kTappedManageInterests",
            Self::TappedDownload => "kTappedDownload",
            Self::TappedOpenInNewTab => "kTappedOpenInNewTab",
            Self::OpenedContextMenu => "kOpenedContextMenu",
            Self::OpenedFeedSurface => "kOpenedFeedSurface",
            Self::TappedOpenInNewIncognitoTab => "kTappedOpenInNewIncognitoTab",
            Self::EphemeralChange => "kEphemeralChange",
            Self::EphemeralChangeRejected => "kEphemeralChangeRejected",
            Self::TappedTurnOn => "kTappedTurnOn",
            Self::TappedTurnOff => "kTappedTurnOff",
            Self::TappedManageActivity => "kTappedManageActivity",
            Self::AddedToReadLater => "kAddedToReadLater",
            Self::ClosedContextMenu => "kClosedContextMenu",
            Self::EphemeralChangeCommited => "kEphemeralChangeCommited",
            Self::OpenedDialog => "kOpenedDialog",
            Self::ClosedDialog => "kClosedDialog",
            Self::ShowSnackbar => "kShowSnackbar",
            Self::OpenedNativeActionSheet => "kOpenedNativeActionSheet",
            Self::OpenedNativeContextMenu => "kOpenedNativeContextMenu",
            Self::ClosedNativeContextMenu => "kClosedNativeContextMenu",
            Self::OpenedNativePulldownMenu => "kOpenedNativePulldownMenu",
            Self::ClosedNativePulldownMenu => "kClosedNativePulldownMenu",
            Self::TappedManageReactions => "kTappedManageReactions",
            Self::Share => "kShare",
            Self::TappedManageFollowing => "kTappedManageFollowing",
            Self::TappedFollowOnManagementSurface => "kTappedFollowOnManagementSurface",
            Self::TappedUnfollowOnManagementSurface => "kTappedUnfollowOnManagementSurface",
            Self::TappedFollowOnFollowAccelerator => "kTappedFollowOnFollowAccelerator",
            Self::TappedFollowTryAgainOnSnackbar => "kTappedFollowTryAgainOnSnackbar",
            Self::TappedRefollowAfterUnfollowOnSnackbar => "kTappedRefollowAfterUnfollowOnSnackbar",
            Self::TappedUnfollowTryAgainOnSnackbar => "kTappedUnfollowTryAgainOnSnackbar",
            Self::TappedDiscoverFeedPreview => "kTappedDiscoverFeedPreview",
            Self::OpenedAutoplaySettings => "kOpenedAutoplaySettings",
            Self::TappedAddToReadingList => "kTappedAddToReadingList",
            Self::TappedManage => "kTappedManage",
            Self::TappedManageHidden => "kTappedManageHidden",
            Self::TappedFollowButton => "kTappedFollow",
            Self::TappedUnfollowButton => "kTappedUnfollow",
            Self::TappedGoToFeedOnSnackbar => "kTappedGoToFeedOnSnackbar",
            Self::TappedOpenInNewTabInGroup => "kTappedOpenInNewTabInGroup",
            Self::FollowingFeedSelectedGroupByPublisher => "kFollowingFeedSelectedGroupByPublisher",
            Self::FollowingFeedSelectedSortByLatest => "kFollowingFeedSelectedSortByLatest",
            Self::TappedFollowOnRecommendationFollowAccelerator => {
                "kTappedFollowOnRecommendationFollowAccelerator"
            }
            Self::TappedRefreshFollowingFeedOnSnackbar => "kTappedRefreshFollowingFeedOnSnackbar",
            Self::NonSwipeManualRefresh => "kNonSwipeManualRefresh",
        }
    }
}

/// `operator<<(std::ostream&, FeedUserActionType)`: for testing and debugging.
impl fmt::Display for FeedUserActionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// `feed::FeedSyncPromo`: the values that the C++ comments describe for the
/// sync promo of the feed. The C++ header names no histogram for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum FeedSyncPromo {
    /// A signed-out user tapped the sync promo, and the sync flow is shown.
    ShowSyncFlow = 0,
    /// A signed-out user tapped the sync promo, and a disabled toast is shown.
    ShowDisableToast = 1,
}

impl FeedSyncPromo {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ShowDisableToast;
}
