// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/enums.h` and `enums.cc`: the enum values of
//! the feed that are persisted to logs, and their printed names.
//!
//! `operator<<` in C++ prints the enumerator name only in a build without
//! `NDEBUG` and the number otherwise. This port always prints the name, which is
//! the debug build behaviour.

use std::fmt;

/// `feed::LoadType`. How the stream content loading is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoadType {
    /// Loads the stream model into memory. If successful, this directly forces a
    /// model load in `FeedStream()` before completing the task.
    InitialLoad = 0,
    /// Loads additional content from the network when the model is already loaded.
    LoadMore = 1,
    /// Refreshes the stored stream data from the network, on the background. This
    /// will fail if the model is already loaded.
    BackgroundRefresh = 2,
    /// Refreshes the stored stream data from the network, per the user request.
    /// The stored stream data and the loaded model will not be affected if the
    /// network request fails.
    ManualRefresh = 3,
    /// Same as `BackgroundRefresh` but specifically scheduled based on user
    /// interaction with the feed.
    FeedCloseBackgroundRefresh = 4,
}

/// `feed::NetworkRequestType`. One value for each network API method used by the feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NetworkRequestType {
    FeedQuery = 0,
    UploadActions = 1,
    NextPage = 2,
    QueryInteractiveFeed = 8,
    QueryBackgroundFeed = 9,
    QueryNextPage = 10,
}

impl NetworkRequestType {
    /// The C++ enumerator name, as printed by `operator<<` in a debug build.
    pub fn cpp_name(self) -> &'static str {
        match self {
            NetworkRequestType::FeedQuery => "kFeedQuery",
            NetworkRequestType::UploadActions => "kUploadActions",
            NetworkRequestType::NextPage => "kNextPage",
            NetworkRequestType::QueryInteractiveFeed => "kQueryInteractiveFeed",
            NetworkRequestType::QueryBackgroundFeed => "kQueryBackgroundFeed",
            NetworkRequestType::QueryNextPage => "kQueryNextPage",
        }
    }
}

impl fmt::Display for NetworkRequestType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cpp_name())
    }
}

/// `feed::LoadStreamStatus`. Persisted to logs. This must be kept in sync with FeedLoadStreamStatus in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LoadStreamStatus {
    NoStatus = 0,
    LoadedFromStore = 1,
    LoadedFromNetwork = 2,
    LoadedStaleDataFromStoreDueToNetworkFailure = 21,
    DataInStoreIsStale = 8,
    DataInStoreIsStaleTimestampInFuture = 9,
    DataInStoreStaleMissedLastRefresh = 20,
    FailedWithStoreError = 3,
    NoStreamDataInStore = 4,
    ModelAlreadyLoaded = 5,
    NoResponseBody = 6,
    ProtoTranslationFailed = 7,
    CannotLoadFromNetworkSupressedForHistoryDeleteDeprecated = 10,
    CannotLoadFromNetworkOffline = 11,
    CannotLoadFromNetworkThrottled = 12,
    LoadNotAllowedEulaNotAccepted = 13,
    LoadNotAllowedArticlesListHidden = 14,
    CannotParseNetworkResponseBody = 15,
    LoadMoreModelIsNotLoaded = 16,
    LoadNotAllowedDisabledByEnterprisePolicy = 17,
    NetworkFetchFailed = 18,
    CannotLoadMoreNoNextPageToken = 19,
    DataInStoreIsExpired = 22,
    DataInStoreIsForAnotherUser = 23,
    AbortWithPendingClearAll = 24,
    AlreadyHaveUnreadContent = 25,
    NotAWebFeedSubscriberDeprecated = 26,
    AccountTokenFetchFailedWrongAccount = 27,
    AccountTokenFetchTimedOut = 28,
    NetworkFetchTimedOut = 29,
    LoadNotAllowedDisabled = 30,
    LoadNotAllowedDisabledByDse = 31,
    NoCardReceived = 32,
}

impl LoadStreamStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: LoadStreamStatus = LoadStreamStatus::NoCardReceived;

    /// The C++ enumerator name, as printed by `operator<<` in a debug build.
    pub fn cpp_name(self) -> &'static str {
        match self {
            LoadStreamStatus::NoStatus => "kNoStatus",
            LoadStreamStatus::LoadedFromStore => "kLoadedFromStore",
            LoadStreamStatus::LoadedFromNetwork => "kLoadedFromNetwork",
            LoadStreamStatus::LoadedStaleDataFromStoreDueToNetworkFailure => {
                "kLoadedStaleDataFromStoreDueToNetworkFailure"
            }
            LoadStreamStatus::DataInStoreIsStale => "kDataInStoreIsStale",
            LoadStreamStatus::DataInStoreIsStaleTimestampInFuture => {
                "kDataInStoreIsStaleTimestampInFuture"
            }
            LoadStreamStatus::DataInStoreStaleMissedLastRefresh => {
                "kDataInStoreStaleMissedLastRefresh"
            }
            LoadStreamStatus::FailedWithStoreError => "kFailedWithStoreError",
            LoadStreamStatus::NoStreamDataInStore => "kNoStreamDataInStore",
            LoadStreamStatus::ModelAlreadyLoaded => "kModelAlreadyLoaded",
            LoadStreamStatus::NoResponseBody => "kNoResponseBody",
            LoadStreamStatus::ProtoTranslationFailed => "kProtoTranslationFailed",
            LoadStreamStatus::CannotLoadFromNetworkSupressedForHistoryDeleteDeprecated => {
                "kCannotLoadFromNetworkSupressedForHistoryDelete_DEPRECATED"
            }
            LoadStreamStatus::CannotLoadFromNetworkOffline => "kCannotLoadFromNetworkOffline",
            LoadStreamStatus::CannotLoadFromNetworkThrottled => "kCannotLoadFromNetworkThrottled",
            LoadStreamStatus::LoadNotAllowedEulaNotAccepted => "kLoadNotAllowedEulaNotAccepted",
            LoadStreamStatus::LoadNotAllowedArticlesListHidden => {
                "kLoadNotAllowedArticlesListHidden"
            }
            LoadStreamStatus::CannotParseNetworkResponseBody => "kCannotParseNetworkResponseBody",
            LoadStreamStatus::LoadMoreModelIsNotLoaded => "kLoadMoreModelIsNotLoaded",
            LoadStreamStatus::LoadNotAllowedDisabledByEnterprisePolicy => {
                "kLoadNotAllowedDisabledByEnterprisePolicy"
            }
            LoadStreamStatus::NetworkFetchFailed => "kNetworkFetchFailed",
            LoadStreamStatus::CannotLoadMoreNoNextPageToken => "kCannotLoadMoreNoNextPageToken",
            LoadStreamStatus::DataInStoreIsExpired => "kDataInStoreIsExpired",
            LoadStreamStatus::DataInStoreIsForAnotherUser => "kDataInStoreIsForAnotherUser",
            LoadStreamStatus::AbortWithPendingClearAll => "kAbortWithPendingClearAll",
            LoadStreamStatus::AlreadyHaveUnreadContent => "kAlreadyHaveUnreadContent",
            LoadStreamStatus::NotAWebFeedSubscriberDeprecated => {
                "kNotAWebFeedSubscriber_DEPRECATED"
            }
            LoadStreamStatus::AccountTokenFetchFailedWrongAccount => {
                "kAccountTokenFetchFailedWrongAccount"
            }
            LoadStreamStatus::AccountTokenFetchTimedOut => "kAccountTokenFetchTimedOut",
            LoadStreamStatus::NetworkFetchTimedOut => "kNetworkFetchTimedOut",
            LoadStreamStatus::LoadNotAllowedDisabled => "kLoadNotAllowedDisabled",
            LoadStreamStatus::LoadNotAllowedDisabledByDse => "kLoadNotAllowedDisabledByDse",
            LoadStreamStatus::NoCardReceived => "kNoCardReceived",
        }
    }
}

impl fmt::Display for LoadStreamStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cpp_name())
    }
}

/// `feed::UploadActionsStatus`. Keep this in sync with FeedUploadActionsStatus in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UploadActionsStatus {
    NoStatus = 0,
    NoPendingActions = 1,
    FailedToStorePendingAction = 2,
    StoredPendingAction = 3,
    UpdatedConsistencyToken = 4,
    FinishedWithoutUpdatingConsistencyToken = 5,
    AbortUploadForSignedOutUser = 6,
    AbortUploadBecauseDisabled = 7,
    AbortUploadForWrongUser = 8,
    AbortUploadActionsWithPendingClearAll = 9,
}

impl UploadActionsStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: UploadActionsStatus =
        UploadActionsStatus::AbortUploadActionsWithPendingClearAll;

    /// The C++ enumerator name, as printed by `operator<<` in a debug build.
    pub fn cpp_name(self) -> &'static str {
        match self {
            UploadActionsStatus::NoStatus => "kNoStatus",
            UploadActionsStatus::NoPendingActions => "kNoPendingActions",
            UploadActionsStatus::FailedToStorePendingAction => "kFailedToStorePendingAction",
            UploadActionsStatus::StoredPendingAction => "kStoredPendingAction",
            UploadActionsStatus::UpdatedConsistencyToken => "kUpdatedConsistencyToken",
            UploadActionsStatus::FinishedWithoutUpdatingConsistencyToken => {
                "kFinishedWithoutUpdatingConsistencyToken"
            }
            UploadActionsStatus::AbortUploadForSignedOutUser => "kAbortUploadForSignedOutUser",
            UploadActionsStatus::AbortUploadBecauseDisabled => "kAbortUploadBecauseDisabled",
            UploadActionsStatus::AbortUploadForWrongUser => "kAbortUploadForWrongUser",
            UploadActionsStatus::AbortUploadActionsWithPendingClearAll => {
                "kAbortUploadActionsWithPendingClearAll"
            }
        }
    }
}

impl fmt::Display for UploadActionsStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cpp_name())
    }
}

/// `feed::UploadActionsBatchStatus`. Keep this in sync with FeedUploadActionsBatchStatus in enums.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UploadActionsBatchStatus {
    NoStatus = 0,
    FailedToUpdateStore = 1,
    FailedToUpload = 2,
    FailedToRemoveUploadedActions = 3,
    ExhaustedUploadQuota = 4,
    AllActionsWereStale = 5,
    SuccessfullyUploadedBatch = 6,
}

impl UploadActionsBatchStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: UploadActionsBatchStatus =
        UploadActionsBatchStatus::SuccessfullyUploadedBatch;

    /// The C++ enumerator name, as printed by `operator<<` in a debug build.
    pub fn cpp_name(self) -> &'static str {
        match self {
            UploadActionsBatchStatus::NoStatus => "kNoStatus",
            UploadActionsBatchStatus::FailedToUpdateStore => "kFailedToUpdateStore",
            UploadActionsBatchStatus::FailedToUpload => "kFailedToUpload",
            UploadActionsBatchStatus::FailedToRemoveUploadedActions => {
                "kFailedToRemoveUploadedActions"
            }
            UploadActionsBatchStatus::ExhaustedUploadQuota => "kExhaustedUploadQuota",
            UploadActionsBatchStatus::AllActionsWereStale => "kAllActionsWereStale",
            UploadActionsBatchStatus::SuccessfullyUploadedBatch => "kSuccessfullyUploadedBatch",
        }
    }
}

impl fmt::Display for UploadActionsBatchStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.cpp_name())
    }
}

/// `feed::UserSettingsOnStart`. Last known state of user settings which affect Feed content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UserSettingsOnStart {
    FeedNotEnabledByPolicy = 0,
    FeedNotVisibleSignedOut = 1,
    FeedNotVisibleSignedIn = 2,
    SignedOut = 3,
    SignedInWaaOnDpOn = 4,
    SignedInWaaOnDpOff = 5,
    SignedInWaaOffDpOn = 6,
    SignedInWaaOffDpOff = 7,
    SignedInNoRecentData = 8,
    FeedNotEnabled = 9,
    FeedNotEnabledByDse = 10,
}

impl UserSettingsOnStart {
    /// `kMaxValue`.
    pub const MAX_VALUE: UserSettingsOnStart = UserSettingsOnStart::FeedNotEnabledByDse;
}

/// `feed::ToString(UserSettingsOnStart)`.
pub fn user_settings_on_start_to_string(value: UserSettingsOnStart) -> &'static str {
    match value {
        UserSettingsOnStart::FeedNotEnabledByPolicy => "FeedNotEnabledByPolicy",
        UserSettingsOnStart::FeedNotVisibleSignedOut => "FeedNotVisibleSignedOut",
        UserSettingsOnStart::FeedNotVisibleSignedIn => "FeedNotVisibleSignedIn",
        UserSettingsOnStart::SignedOut => "SignedOut",
        UserSettingsOnStart::SignedInWaaOnDpOn => "SignedInWaaOnDpOn",
        UserSettingsOnStart::SignedInWaaOnDpOff => "SignedInWaaOnDpOff",
        UserSettingsOnStart::SignedInWaaOffDpOn => "SignedInWaaOffDpOn",
        UserSettingsOnStart::SignedInWaaOffDpOff => "SignedInWaaOffDpOff",
        UserSettingsOnStart::SignedInNoRecentData => "SignedInNoRecentData",
        UserSettingsOnStart::FeedNotEnabled => "FeedNotEnabled",
        UserSettingsOnStart::FeedNotEnabledByDse => "FeedNotEnabledByDse",
    }
}

impl fmt::Display for UserSettingsOnStart {
    /// `operator<<` prints the name from `ToString`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(user_settings_on_start_to_string(*self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_request_type_names_and_numbers() {
        assert_eq!("kFeedQuery", NetworkRequestType::FeedQuery.to_string());
        assert_eq!(10, NetworkRequestType::QueryNextPage as i32);
        assert_eq!(2, NetworkRequestType::NextPage as i32);
    }

    #[test]
    fn load_stream_status_max_value_and_names() {
        assert_eq!(
            LoadStreamStatus::NoCardReceived,
            LoadStreamStatus::MAX_VALUE
        );
        assert_eq!(32, LoadStreamStatus::MAX_VALUE as i32);
        assert_eq!(
            "kCannotLoadFromNetworkSupressedForHistoryDelete_DEPRECATED",
            LoadStreamStatus::CannotLoadFromNetworkSupressedForHistoryDeleteDeprecated.to_string()
        );
        assert_eq!(
            "kLoadedStaleDataFromStoreDueToNetworkFailure",
            LoadStreamStatus::LoadedStaleDataFromStoreDueToNetworkFailure.to_string()
        );
    }

    #[test]
    fn upload_actions_max_values() {
        assert_eq!(9, UploadActionsStatus::MAX_VALUE as i32);
        assert_eq!(6, UploadActionsBatchStatus::MAX_VALUE as i32);
    }

    #[test]
    fn user_settings_on_start_strings() {
        assert_eq!(
            "SignedOut",
            user_settings_on_start_to_string(UserSettingsOnStart::SignedOut)
        );
        assert_eq!(
            "FeedNotEnabledByDse",
            user_settings_on_start_to_string(UserSettingsOnStart::MAX_VALUE)
        );
        assert_eq!(
            "SignedInWaaOffDpOn",
            UserSettingsOnStart::SignedInWaaOffDpOn.to_string()
        );
        assert_eq!(6, UserSettingsOnStart::SignedInWaaOffDpOn as i32);
    }
}
