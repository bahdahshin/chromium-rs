// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/background/offliner_policy.h`.
//!
//! The C++ class takes its numbers from constants and from the constructor.
//! The numbers and the rules are the same here.

/// `kMaxStartedTries`.
pub const MAX_STARTED_TRIES: i32 = 5;
/// `kMaxCompletedTries`.
pub const MAX_COMPLETED_TRIES: i32 = 3;
/// `kRequestExpirationTimeInSeconds`: one week.
pub const REQUEST_EXPIRATION_TIME_IN_SECONDS: i32 = 60 * 60 * 24 * 7;
/// `kDozeModeBackgroundServiceWindowSeconds`.
pub const DOZE_MODE_BACKGROUND_SERVICE_WINDOW_SECONDS: i32 = 60 * 3;
/// `kDefaultBackgroundProcessingTimeBudgetSeconds`.
pub const DEFAULT_BACKGROUND_PROCESSING_TIME_BUDGET_SECONDS: i32 =
    DOZE_MODE_BACKGROUND_SERVICE_WINDOW_SECONDS - 10;
/// `kSinglePageTimeLimitWhenBackgroundScheduledSeconds`.
pub const SINGLE_PAGE_TIME_LIMIT_WHEN_BACKGROUND_SCHEDULED_SECONDS: i32 =
    DOZE_MODE_BACKGROUND_SERVICE_WINDOW_SECONDS - 10;
/// `kSinglePageTimeLimitForImmediateLoadSeconds`.
pub const SINGLE_PAGE_TIME_LIMIT_FOR_IMMEDIATE_LOAD_SECONDS: i32 = 60 * 4 + 50;
/// `kImmediateLoadProcessingTimeBudgetSeconds`.
pub const IMMEDIATE_LOAD_PROCESSING_TIME_BUDGET_SECONDS: i32 =
    SINGLE_PAGE_TIME_LIMIT_FOR_IMMEDIATE_LOAD_SECONDS * 5;

/// `OfflinerPolicy`: the rules for choosing and retrying requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfflinerPolicy {
    prefer_untried_requests: bool,
    prefer_earlier_requests: bool,
    retry_count_is_more_important_than_recency: bool,
    max_started_tries: i32,
    max_completed_tries: i32,
    background_scheduled_processing_time_budget: i32,
}

impl Default for OfflinerPolicy {
    fn default() -> Self {
        Self {
            prefer_untried_requests: true,
            prefer_earlier_requests: true,
            retry_count_is_more_important_than_recency: true,
            max_started_tries: MAX_STARTED_TRIES,
            max_completed_tries: MAX_COMPLETED_TRIES,
            background_scheduled_processing_time_budget:
                DEFAULT_BACKGROUND_PROCESSING_TIME_BUDGET_SECONDS,
        }
    }
}

impl OfflinerPolicy {
    /// The constructor for unit tests, with every value given.
    pub fn new(
        prefer_untried: bool,
        prefer_earlier: bool,
        prefer_retry_count: bool,
        max_started_tries: i32,
        max_completed_tries: i32,
        background_processing_time_budget: i32,
    ) -> Self {
        Self {
            prefer_untried_requests: prefer_untried,
            prefer_earlier_requests: prefer_earlier,
            retry_count_is_more_important_than_recency: prefer_retry_count,
            max_started_tries,
            max_completed_tries,
            background_scheduled_processing_time_budget: background_processing_time_budget,
        }
    }

    /// Returns true if we should prefer retrying lesser tried requests.
    pub fn should_prefer_untried_requests(&self) -> bool {
        self.prefer_untried_requests
    }

    /// Returns true if we should prefer older requests of equal number of
    /// tries.
    pub fn should_prefer_earlier_requests(&self) -> bool {
        self.prefer_earlier_requests
    }

    /// Returns true if retry count is considered more important than recency
    /// in picking which request to try next.
    pub fn retry_count_is_more_important_than_recency(&self) -> bool {
        self.retry_count_is_more_important_than_recency
    }

    /// The max number of times we will start a request.
    pub fn get_max_started_tries(&self) -> i32 {
        self.max_started_tries
    }

    /// The max number of times we will retry a request when the attempt
    /// completed, but failed.
    pub fn get_max_completed_tries(&self) -> i32 {
        self.max_completed_tries
    }

    /// Whether the device must be charging (not on battery).
    pub fn power_required(&self, user_requested: bool) -> bool {
        !user_requested
    }

    /// Whether the network must be unmetered.
    pub fn unmetered_network_required(&self, user_requested: bool) -> bool {
        !user_requested
    }

    /// The battery percentage needed. Zero for user requested pages.
    pub fn battery_percentage_required(&self, user_requested: bool) -> i32 {
        if user_requested {
            return 0;
        }
        // This is so low because we require the device to be plugged in and
        // charging. If we decide to allow non-user requested pages when not
        // plugged in, we should raise this somewhat higher.
        25
    }

    /// How many seconds to keep trying new pages for, before we give up, and
    /// return to the scheduler.
    pub fn get_processing_time_budget_when_background_scheduled_in_seconds(&self) -> i32 {
        self.background_scheduled_processing_time_budget
    }

    /// How many seconds to keep trying new pages for, before we give up, when
    /// processing started immediately (without scheduler).
    pub fn get_processing_time_budget_for_immediate_load_in_seconds(&self) -> i32 {
        IMMEDIATE_LOAD_PROCESSING_TIME_BUDGET_SECONDS
    }

    /// How long do we allow a page to load before giving up on it when
    /// background loading was scheduled.
    pub fn get_single_page_time_limit_when_background_scheduled_in_seconds(&self) -> i32 {
        SINGLE_PAGE_TIME_LIMIT_WHEN_BACKGROUND_SCHEDULED_SECONDS
    }

    /// How long do we allow a page to load before giving up on it when
    /// immediately background loading.
    pub fn get_single_page_time_limit_for_immediate_load_in_seconds(&self) -> i32 {
        SINGLE_PAGE_TIME_LIMIT_FOR_IMMEDIATE_LOAD_SECONDS
    }

    /// How long we allow requests to remain in the system before giving up.
    pub fn get_request_expiration_time_in_seconds(&self) -> i32 {
        REQUEST_EXPIRATION_TIME_IN_SECONDS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let policy = OfflinerPolicy::default();
        assert!(policy.should_prefer_untried_requests());
        assert_eq!(policy.get_max_started_tries(), 5);
        assert_eq!(policy.get_max_completed_tries(), 3);
        assert_eq!(
            policy.get_processing_time_budget_when_background_scheduled_in_seconds(),
            170
        );
        assert_eq!(
            policy.get_processing_time_budget_for_immediate_load_in_seconds(),
            1450
        );
        assert_eq!(policy.get_request_expiration_time_in_seconds(), 604_800);
        assert_eq!(policy.battery_percentage_required(false), 25);
        assert_eq!(policy.battery_percentage_required(true), 0);
        assert!(!policy.power_required(true));
        assert!(policy.power_required(false));
    }
}
