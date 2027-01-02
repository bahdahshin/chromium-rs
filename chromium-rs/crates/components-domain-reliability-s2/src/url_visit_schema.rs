// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/visited_url_ranking/public/url_visit_schema.{h,cc}.

/// `FieldSchema`: a field of `URLVisitAggregate` used by a model, with its
/// signal and its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldSchema {
    /// The enum and index value associated with the given field.
    pub signal: UrlVisitAggregateRankingModelInputSignals,
    /// The name associated with the given field.
    pub name: &'static str,
}

/// `URLVisitAggregateRankingModelInputSignals`. The variants are the C++ names without `k`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UrlVisitAggregateRankingModelInputSignals {
    TimeSinceLastModifiedSec = 0,
    TimeSinceLastActiveSec = 1,
    TimeActiveForTimePeriodSec = 2,
    NumTimesActive = 3,
    LocalTabCount = 4,
    SessionTabCount = 5,
    VisitCount = 6,
    IsBookmarked = 7,
    IsPinned = 8,
    IsInTabGroup = 9,
    IsInCluster = 10,
    HasUrlKeyedImage = 11,
    HasAppId = 12,
    Platform = 13,
    SeenCountLastDay = 14,
    ActivatedCountLastDay = 15,
    DismissedCountLastDay = 16,
    SeenCountLast7Days = 17,
    ActivatedCountLast7Days = 18,
    DismissedCountLast7Days = 19,
    SeenCountLast30Days = 20,
    ActivatedCountLast30Days = 21,
    DismissedCountLast30Days = 22,
    SameTimeGroupVisitCount = 23,
    SameDayGroupVisitCount = 24,
    TabRecentForegroundCount = 25,
    IsTabOpenedByUser = 26,
    AndroidTabLaunchType = 27,
    AndroidTabLaunchPackageName = 28,
    TabParentId = 29,
    TimeSinceTabCreationSec = 30,
    TabGroupSyncId = 31,
    TabId = 32,
    TabUrlOriginHash = 33,
    TabUkmSourceId = 34,
    IsTabSelected = 35,
    TabIndex = 36,
    IsLastTab = 37,
}

/// `kTabResumptionNumInputs`.
pub const K_TAB_RESUMPTION_NUM_INPUTS: usize = 25;
/// `kSuggestionsNumInputs`.
pub const K_SUGGESTIONS_NUM_INPUTS: usize = 15;

// Names of the signals (kSignal... and kPlatformInputId in the C++ file).
pub const K_SIGNAL_TIME_SINCE_MODIFIED_SEC: &str = "time_since_last_modified_sec";
pub const K_SIGNAL_TIME_SINCE_LAST_ACTIVE_SEC: &str = "time_since_last_active_sec";
pub const K_SIGNAL_TIME_ACTIVE_FOR_TIME_PERIOD_SEC: &str = "time_active_for_time_period_sec";
pub const K_SIGNAL_LOCAL_TAB_COUNT: &str = "local_tab_count";
pub const K_SIGNAL_SESSION_TAB_COUNT: &str = "session_tab_count";
pub const K_SIGNAL_VISIT_COUNT: &str = "visit_count";
pub const K_SIGNAL_NUM_TIMES_ACTIVE: &str = "num_times_active";
pub const K_SIGNAL_IS_BOOKMARKED: &str = "is_bookmarked";
pub const K_SIGNAL_IS_PINNED: &str = "is_pinned";
pub const K_SIGNAL_IS_IN_TAB_GROUP: &str = "is_in_tab_group";
pub const K_SIGNAL_IS_IN_CLUSTER: &str = "is_in_cluster";
pub const K_SIGNAL_HAS_URL_KEYED_IMAGE: &str = "has_url_keyed_image";
pub const K_SIGNAL_HAS_APP_ID: &str = "has_app_id";
pub const K_PLATFORM_INPUT_ID: &str = "platform_type";
pub const K_SIGNAL_SEEN_COUNT_LAST_DAY: &str = "seen_count_last_day";
pub const K_SIGNAL_ACTIVATED_COUNT_LAST_DAY: &str = "activated_count_last_day";
pub const K_SIGNAL_DISMISSED_COUNT_LAST_DAY: &str = "dismissed_count_last_day";
pub const K_SIGNAL_SEEN_COUNT_LAST7_DAYS: &str = "seen_count_last_7_days";
pub const K_SIGNAL_ACTIVATED_COUNT_LAST7_DAYS: &str = "activated_count_last_7_days";
pub const K_SIGNAL_DISMISSED_COUNT_LAST7_DAYS: &str = "dismissed_count_last_7_days";
pub const K_SIGNAL_SEEN_COUNT_LAST30_DAYS: &str = "seen_count_last_30_days";
pub const K_SIGNAL_ACTIVATED_COUNT_LAST30_DAYS: &str = "activated_count_last_30_days";
pub const K_SIGNAL_DISMISSED_COUNT_LAST30_DAYS: &str = "dismissed_count_last_30_days";
pub const K_SIGNAL_SAME_TIME_GROUP_VISIT_COUNT: &str = "same_time_group_visit_count";
pub const K_SIGNAL_SAME_DAY_GROUP_VISIT_COUNT: &str = "same_day_group_visit_count";
pub const K_SIGNAL_TAB_RECENT_FOREGROUND_COUNT: &str = "tab_recent_foreground_count";
pub const K_SIGNAL_IS_TAB_OPENED_BY_USER: &str = "is_tab_opened_by_user";
pub const K_SIGNAL_ANDROID_TAB_LAUNCH_TYPE: &str = "android_tab_launch_type";
pub const K_SIGNAL_ANDROID_TAB_LAUNCH_PACKAGE_NAME: &str = "android_tab_launch_package_name";
pub const K_SIGNAL_TAB_PARENT_ID: &str = "tab_parent_id";
pub const K_SIGNAL_TIME_SINCE_TAB_CREATION_SEC: &str = "time_since_tab_creation_sec";
pub const K_SIGNAL_TAB_GROUP_SYNC_ID: &str = "tab_group_sync_id";
pub const K_SIGNAL_TAB_ID: &str = "tab_id";
pub const K_SIGNAL_TAB_URL_ORIGIN_HASH: &str = "tab_url_origin_hash";
pub const K_SIGNAL_TAB_UKM_SOURCE_ID: &str = "tab_ukm_source_id";
pub const K_SIGNAL_IS_TAB_SELECTED: &str = "is_tab_selected";
pub const K_SIGNAL_TAB_INDEX: &str = "tab_index";
pub const K_SIGNAL_IS_LAST_TAB: &str = "is_last_tab";

/// `kURLVisitAggregateSchema`: the fields of `URLVisitAggregate` that the
/// tab resumption model uses.
pub static K_URL_VISIT_AGGREGATE_SCHEMA: [FieldSchema; K_TAB_RESUMPTION_NUM_INPUTS] = [
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeSinceLastModifiedSec,
        name: K_SIGNAL_TIME_SINCE_MODIFIED_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeSinceLastActiveSec,
        name: K_SIGNAL_TIME_SINCE_LAST_ACTIVE_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeActiveForTimePeriodSec,
        name: K_SIGNAL_TIME_ACTIVE_FOR_TIME_PERIOD_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::NumTimesActive,
        name: K_SIGNAL_NUM_TIMES_ACTIVE,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::LocalTabCount,
        name: K_SIGNAL_LOCAL_TAB_COUNT,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SessionTabCount,
        name: K_SIGNAL_SESSION_TAB_COUNT,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::VisitCount,
        name: K_SIGNAL_VISIT_COUNT,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsBookmarked,
        name: K_SIGNAL_IS_BOOKMARKED,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsPinned,
        name: K_SIGNAL_IS_PINNED,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsInTabGroup,
        name: K_SIGNAL_IS_IN_TAB_GROUP,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsInCluster,
        name: K_SIGNAL_IS_IN_CLUSTER,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::HasUrlKeyedImage,
        name: K_SIGNAL_HAS_URL_KEYED_IMAGE,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::HasAppId,
        name: K_SIGNAL_HAS_APP_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::Platform,
        name: K_PLATFORM_INPUT_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SeenCountLastDay,
        name: K_SIGNAL_SEEN_COUNT_LAST_DAY,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::ActivatedCountLastDay,
        name: K_SIGNAL_ACTIVATED_COUNT_LAST_DAY,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::DismissedCountLastDay,
        name: K_SIGNAL_DISMISSED_COUNT_LAST_DAY,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SeenCountLast7Days,
        name: K_SIGNAL_SEEN_COUNT_LAST7_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::ActivatedCountLast7Days,
        name: K_SIGNAL_ACTIVATED_COUNT_LAST7_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::DismissedCountLast7Days,
        name: K_SIGNAL_DISMISSED_COUNT_LAST7_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SeenCountLast30Days,
        name: K_SIGNAL_SEEN_COUNT_LAST30_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::ActivatedCountLast30Days,
        name: K_SIGNAL_ACTIVATED_COUNT_LAST30_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::DismissedCountLast30Days,
        name: K_SIGNAL_DISMISSED_COUNT_LAST30_DAYS,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SameTimeGroupVisitCount,
        name: K_SIGNAL_SAME_TIME_GROUP_VISIT_COUNT,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::SameDayGroupVisitCount,
        name: K_SIGNAL_SAME_DAY_GROUP_VISIT_COUNT,
    },
];

/// `kSuggestionsPredictionSchema`: the fields for URL grouping computation.
pub static K_SUGGESTIONS_PREDICTION_SCHEMA: [FieldSchema; K_SUGGESTIONS_NUM_INPUTS] = [
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeSinceLastModifiedSec,
        name: K_SIGNAL_TIME_SINCE_MODIFIED_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeSinceLastActiveSec,
        name: K_SIGNAL_TIME_SINCE_LAST_ACTIVE_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabRecentForegroundCount,
        name: K_SIGNAL_TAB_RECENT_FOREGROUND_COUNT,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsTabOpenedByUser,
        name: K_SIGNAL_IS_TAB_OPENED_BY_USER,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::AndroidTabLaunchType,
        name: K_SIGNAL_ANDROID_TAB_LAUNCH_TYPE,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::AndroidTabLaunchPackageName,
        name: K_SIGNAL_ANDROID_TAB_LAUNCH_PACKAGE_NAME,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabParentId,
        name: K_SIGNAL_TAB_PARENT_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TimeSinceTabCreationSec,
        name: K_SIGNAL_TIME_SINCE_TAB_CREATION_SEC,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabGroupSyncId,
        name: K_SIGNAL_TAB_GROUP_SYNC_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabId,
        name: K_SIGNAL_TAB_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabUrlOriginHash,
        name: K_SIGNAL_TAB_URL_ORIGIN_HASH,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabUkmSourceId,
        name: K_SIGNAL_TAB_UKM_SOURCE_ID,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsTabSelected,
        name: K_SIGNAL_IS_TAB_SELECTED,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::TabIndex,
        name: K_SIGNAL_TAB_INDEX,
    },
    FieldSchema {
        signal: UrlVisitAggregateRankingModelInputSignals::IsLastTab,
        name: K_SIGNAL_IS_LAST_TAB,
    },
];

/// `GetNameForInput`: the name of `signal` in `kSuggestionsPredictionSchema`,
/// or `None` if the signal is not in it.
pub fn get_name_for_input(
    signal: UrlVisitAggregateRankingModelInputSignals,
) -> Option<&'static str> {
    K_SUGGESTIONS_PREDICTION_SCHEMA
        .iter()
        .find(|field| field.signal == signal)
        .map(|field| field.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values() {
        assert_eq!(
            UrlVisitAggregateRankingModelInputSignals::TimeSinceLastModifiedSec as i32,
            0
        );
        assert_eq!(
            UrlVisitAggregateRankingModelInputSignals::VisitCount as i32,
            6
        );
        assert_eq!(
            UrlVisitAggregateRankingModelInputSignals::IsLastTab as i32,
            37
        );
    }

    #[test]
    fn schema_sizes() {
        assert_eq!(K_URL_VISIT_AGGREGATE_SCHEMA.len(), 25);
        assert_eq!(K_SUGGESTIONS_PREDICTION_SCHEMA.len(), 15);
    }

    #[test]
    fn names_for_input() {
        assert_eq!(
            get_name_for_input(UrlVisitAggregateRankingModelInputSignals::TabId),
            Some("tab_id")
        );
        assert_eq!(
            get_name_for_input(UrlVisitAggregateRankingModelInputSignals::IsLastTab),
            Some("is_last_tab")
        );
        assert_eq!(
            get_name_for_input(
                UrlVisitAggregateRankingModelInputSignals::TimeActiveForTimePeriodSec
            ),
            None
        );
    }
}
