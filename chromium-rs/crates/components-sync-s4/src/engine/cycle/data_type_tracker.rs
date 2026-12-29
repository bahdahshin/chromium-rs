// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/data_type_tracker.h` and `.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers;
use components_sync_base_2::{data_type_histogram_value, DataType};
use components_sync_s1::base::features::{
    SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT, SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT_FACTOR,
};
use components_sync_s3::engine::polling_constants::DEFAULT_POLL_INTERVAL;

use super::commit_quota::CommitQuota;
use crate::clock::SystemClock;
use crate::time_util::mul_f64;

const MIN_LOCAL_CHANGE_NUDGE_DELAY: TimeDelta = TimeDelta::from_millis(50);
const MEDIUM_LOCAL_CHANGE_NUDGE_DELAY: TimeDelta = TimeDelta::from_millis(200);
const BIG_LOCAL_CHANGE_NUDGE_DELAY: TimeDelta = TimeDelta::from_millis(2000);
const VERY_BIG_LOCAL_CHANGE_NUDGE_DELAY: TimeDelta = DEFAULT_POLL_INTERVAL;
const DEFAULT_LOCAL_CHANGE_NUDGE_DELAY_FOR_SESSIONS: TimeDelta = TimeDelta::from_secs(15);
const DEFAULT_LOCAL_CHANGE_NUDGE_DELAY_FOR_SAVED_TAB_GROUP: TimeDelta = TimeDelta::from_secs(11);
const REMOTE_INVALIDATION_DELAY: TimeDelta = TimeDelta::from_millis(250);
const DEPLETED_QUOTA_NUDGE_DELAY_FOR_EXTENSION_TYPES: TimeDelta = TimeDelta::from_secs(100);
const REFILL_INTERVAL_FOR_EXTENSION_TYPES: TimeDelta = TimeDelta::from_secs(100);
const INITIAL_TOKENS_FOR_EXTENSION_TYPES: i32 = 100;

/// The nudge delay of a data type. `UNSPECIFIED` has no delay in C++, where
/// `NOTREACHED()` is reached. It gets the medium delay here.
fn get_default_local_change_nudge_delay(data_type: DataType) -> TimeDelta {
    match data_type {
        DataType::Autofill | DataType::UserEvents => VERY_BIG_LOCAL_CHANGE_NUDGE_DELAY,
        DataType::Sessions | DataType::History | DataType::Cookies => {
            DEFAULT_LOCAL_CHANGE_NUDGE_DELAY_FOR_SESSIONS
        }
        DataType::SavedTabGroup => DEFAULT_LOCAL_CHANGE_NUDGE_DELAY_FOR_SAVED_TAB_GROUP,
        DataType::Bookmarks | DataType::Preferences | DataType::ProductComparison => {
            BIG_LOCAL_CHANGE_NUDGE_DELAY
        }
        DataType::OutgoingPasswordSharingInvitation
        | DataType::SendTabToSelf
        | DataType::SharingMessage => MIN_LOCAL_CHANGE_NUDGE_DELAY,
        // The C++ lists every other type here.
        _ => MEDIUM_LOCAL_CHANGE_NUDGE_DELAY,
    }
}

/// Whether the types of the chrome extension APIs can get commits from
/// extensions. `UNSPECIFIED` gives false here.
fn can_get_commits_from_extensions(data_type: DataType) -> bool {
    matches!(
        data_type,
        DataType::Bookmarks
            | DataType::ExtensionSettings // chrome.storage.sync API.
            | DataType::AppSettings // chrome.storage.sync API.
            | DataType::HistoryDeleteDirectives // chrome.history and chrome.browsingData.
            | DataType::WebauthnCredential
    )
}

/// The blocking mode of a `WaitInterval`. `Unknown` is the mode without an
/// interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockingMode {
    Unknown,
    ExponentialBackoff,
    Throttled,
    ExponentialBackoffRetrying,
}

/// A time for which a data type is blocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaitInterval {
    pub mode: BlockingMode,
    pub length: TimeDelta,
}

impl WaitInterval {
    pub fn new(mode: BlockingMode, length: TimeDelta) -> Self {
        Self { mode, length }
    }
}

/// Tracks the sync state of one data type, which is shared by sync cycles.
///
/// The clock is a parameter, so that tests can move it. The C++ reads
/// `base::TimeTicks::Now()`.
#[derive(Debug)]
pub struct DataTypeTracker<C: Clock + Clone = SystemClock> {
    data_type: DataType,
    local_nudge_count: i32,
    local_refresh_request_count: i32,
    initial_sync_required: bool,
    sync_required_to_resolve_conflict: bool,
    has_pending_invalidations: bool,
    unblock_time: TimeTicks,
    wait_interval: Option<WaitInterval>,
    local_change_nudge_delay: TimeDelta,
    quota: Option<CommitQuota<C>>,
    depleted_quota_nudge_delay: TimeDelta,
    clock: C,
}

impl DataTypeTracker<SystemClock> {
    /// Creates the tracker of `data_type`, which reads the system clock.
    pub fn new(data_type: DataType) -> Self {
        Self::with_clock(data_type, SystemClock)
    }
}

impl<C: Clock + Clone> DataTypeTracker<C> {
    /// Creates the tracker of `data_type`, which reads `clock`.
    pub fn with_clock(data_type: DataType, clock: C) -> Self {
        let local_change_nudge_delay = get_default_local_change_nudge_delay(data_type);
        debug_assert!(local_change_nudge_delay >= MIN_LOCAL_CHANGE_NUDGE_DELAY);
        let quota = can_get_commits_from_extensions(data_type).then(|| {
            CommitQuota::with_clock(
                INITIAL_TOKENS_FOR_EXTENSION_TYPES,
                REFILL_INTERVAL_FOR_EXTENSION_TYPES,
                clock.clone(),
            )
        });
        Self {
            data_type,
            local_nudge_count: 0,
            local_refresh_request_count: 0,
            initial_sync_required: false,
            sync_required_to_resolve_conflict: false,
            has_pending_invalidations: false,
            unblock_time: TimeTicks::default(),
            wait_interval: None,
            local_change_nudge_delay,
            quota,
            depleted_quota_nudge_delay: DEPLETED_QUOTA_NUDGE_DELAY_FOR_EXTENSION_TYPES,
            clock,
        }
    }

    pub fn record_local_change(&mut self) {
        self.local_nudge_count = self.local_nudge_count.saturating_add(1);
    }

    pub fn record_local_refresh_request(&mut self) {
        self.local_refresh_request_count = self.local_refresh_request_count.saturating_add(1);
    }

    pub fn record_initial_sync_required(&mut self) {
        self.initial_sync_required = true;
    }

    pub fn record_commit_conflict(&mut self) {
        self.sync_required_to_resolve_conflict = true;
    }

    pub fn record_successful_commit_message(&mut self, histograms: &Histograms) {
        if let Some(quota) = self.quota.as_mut() {
            quota.consume_token();
            if !quota.has_tokens_available() {
                histograms.record(
                    "Sync.DataTypeCommitMessageHasDepletedQuota",
                    i64::from(data_type_histogram_value(self.data_type) as i32),
                );
            }
        }
    }

    pub fn record_successful_sync_cycle_if_not_blocked(&mut self) {
        if self.is_blocked() {
            return;
        }
        self.unblock_time = TimeTicks::default();
        self.wait_interval = None;
        self.local_nudge_count = 0;
        self.local_refresh_request_count = 0;
        self.initial_sync_required = false;
        self.sync_required_to_resolve_conflict = false;
    }

    pub fn record_initial_sync_done(&mut self) {
        if self.is_blocked() {
            return;
        }
        self.initial_sync_required = false;
    }

    pub fn is_sync_required(&self) -> bool {
        !self.is_blocked() && (self.has_local_change_pending() || self.is_get_updates_required())
    }

    pub fn is_get_updates_required(&self) -> bool {
        !self.is_blocked()
            && (self.has_refresh_request_pending()
                || self.has_pending_invalidation()
                || self.is_initial_sync_required()
                || self.is_sync_required_to_resolve_conflict())
    }

    pub fn has_local_change_pending(&self) -> bool {
        self.local_nudge_count > 0
    }

    pub fn has_refresh_request_pending(&self) -> bool {
        self.local_refresh_request_count > 0
    }

    pub fn has_pending_invalidation(&self) -> bool {
        self.has_pending_invalidations
    }

    pub fn is_initial_sync_required(&self) -> bool {
        self.initial_sync_required
    }

    pub fn is_sync_required_to_resolve_conflict(&self) -> bool {
        self.sync_required_to_resolve_conflict
    }

    pub fn fill_get_updates_triggers_message(&self, msg: &mut GetUpdateTriggers) {
        msg.local_modification_nudges = Some(i64::from(self.local_nudge_count));
        msg.datatype_refresh_nudges = Some(i64::from(self.local_refresh_request_count));
        msg.initial_sync_in_progress = Some(self.initial_sync_required);
        msg.sync_for_resolve_conflict_in_progress = Some(self.sync_required_to_resolve_conflict);
    }

    pub fn is_blocked(&self) -> bool {
        self.wait_interval.is_some_and(|interval| {
            matches!(
                interval.mode,
                BlockingMode::Throttled | BlockingMode::ExponentialBackoff
            )
        })
    }

    /// The time until the type is unblocked, or zero. The C++ DCHECKs that the
    /// type is blocked.
    pub fn get_time_until_unblock(&self) -> TimeDelta {
        let remaining = self.unblock_time - self.clock.now_ticks();
        if remaining > TimeDelta::ZERO {
            remaining
        } else {
            TimeDelta::ZERO
        }
    }

    /// The length of the last backoff interval. The C++ reaches `NOTREACHED()`
    /// unless the mode is `ExponentialBackoffRetrying`. Here the length is
    /// returned whatever the mode is, or zero without an interval.
    pub fn get_last_backoff_interval(&self) -> TimeDelta {
        self.wait_interval
            .map_or(TimeDelta::ZERO, |interval| interval.length)
    }

    pub fn throttle_type(&mut self, duration: TimeDelta, now: TimeTicks) {
        self.unblock_time = self.unblock_time.max(now + duration);
        self.wait_interval = Some(WaitInterval::new(BlockingMode::Throttled, duration));
    }

    pub fn back_off_type(&mut self, duration: TimeDelta, now: TimeTicks) {
        self.unblock_time = self.unblock_time.max(now + duration);
        self.wait_interval = Some(WaitInterval::new(
            BlockingMode::ExponentialBackoff,
            duration,
        ));
    }

    pub fn update_throttle_or_backoff_state(&mut self) {
        if self.clock.now_ticks() < self.unblock_time {
            return;
        }
        match self.wait_interval.as_mut() {
            Some(interval)
                if matches!(
                    interval.mode,
                    BlockingMode::ExponentialBackoff | BlockingMode::ExponentialBackoffRetrying
                ) =>
            {
                interval.mode = BlockingMode::ExponentialBackoffRetrying;
            }
            _ => {
                self.unblock_time = TimeTicks::default();
                self.wait_interval = None;
            }
        }
    }

    pub fn set_has_pending_invalidations(&mut self, has_pending_invalidations: bool) {
        self.has_pending_invalidations = has_pending_invalidations;
    }

    pub fn update_local_change_nudge_delay(&mut self, delay: TimeDelta) {
        if delay >= MIN_LOCAL_CHANGE_NUDGE_DELAY {
            self.local_change_nudge_delay = delay;
        }
    }

    /// The delay of a local change nudge. The depleted quota delay is used
    /// while the quota of an extension type has no token.
    pub fn get_local_change_nudge_delay(
        &mut self,
        is_single_client: bool,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> TimeDelta {
        if let Some(quota) = self.quota.as_mut() {
            if !quota.has_tokens_available() {
                histograms.record(
                    "Sync.DataTypeCommitWithDepletedQuota",
                    i64::from(data_type_histogram_value(self.data_type) as i32),
                );
                return self.depleted_quota_nudge_delay;
            }
        }
        let mut result = self.local_change_nudge_delay;
        if is_single_client && features.is_enabled(&SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT) {
            let factor = SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT_FACTOR.get(features);
            result = mul_f64(result, factor);
        }
        result
    }

    pub fn get_remote_invalidation_delay(&mut self) -> TimeDelta {
        if let Some(quota) = self.quota.as_mut() {
            if !quota.has_tokens_available() {
                return self.depleted_quota_nudge_delay;
            }
        }
        REMOTE_INVALIDATION_DELAY
    }

    pub fn get_blocking_mode(&self) -> BlockingMode {
        self.wait_interval
            .map_or(BlockingMode::Unknown, |interval| interval.mode)
    }

    /// Sets the local change nudge delay, without the minimum that
    /// `update_local_change_nudge_delay` checks. Only for tests.
    pub fn set_local_change_nudge_delay_ignoring_min_for_test(&mut self, delay: TimeDelta) {
        self.local_change_nudge_delay = delay;
    }

    /// Sets the quota params of an extension type. Does nothing for other types.
    /// A `None` argument keeps the default.
    pub fn set_quota_params_if_extension_type(
        &mut self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
        let Some(quota) = self.quota.as_mut() else {
            return;
        };
        self.depleted_quota_nudge_delay =
            depleted_quota_nudge_delay.unwrap_or(DEPLETED_QUOTA_NUDGE_DELAY_FOR_EXTENSION_TYPES);
        quota.set_params(
            max_tokens.unwrap_or(INITIAL_TOKENS_FOR_EXTENSION_TYPES),
            refill_interval.unwrap_or(REFILL_INTERVAL_FOR_EXTENSION_TYPES),
        );
    }
}
