// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/engine/cycle/nudge_tracker.h` and `.cc`.

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_base_2::{DataType, DataTypeSet};

use super::data_type_tracker::{BlockingMode, DataTypeTracker};
use crate::clock::SystemClock;

/// The delay of a local refresh request.
const LOCAL_REFRESH_DELAY: TimeDelta = TimeDelta::from_millis(500);

/// Tracks the nudges of all data types: the local changes, refresh requests,
/// invalidations and the throttling and backoff of each type.
///
/// Where the C++ reads a type's tracker with a `CHECK`, the Rust code asserts
/// the same, and the functions that take a type list skip the types that have
/// no tracker. The C++ `const` functions that refill an extension type's quota
/// take `&mut self` here.
#[derive(Debug)]
pub struct NudgeTracker<C: Clock + Clone = SystemClock> {
    type_trackers: BTreeMap<DataType, DataTypeTracker<C>>,
    invalidations_enabled: bool,
    invalidations_out_of_sync: bool,
}

impl NudgeTracker<SystemClock> {
    /// Creates a tracker for all real data types, which reads the system clock.
    pub fn new() -> Self {
        Self::with_clock(SystemClock)
    }
}

impl Default for NudgeTracker<SystemClock> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: Clock + Clone> NudgeTracker<C> {
    /// Creates a tracker for all real data types, which reads `clock`.
    pub fn with_clock(clock: C) -> Self {
        let type_trackers = DataTypeSet::all()
            .iter()
            .map(|data_type| {
                (
                    data_type,
                    DataTypeTracker::with_clock(data_type, clock.clone()),
                )
            })
            .collect();
        Self {
            type_trackers,
            invalidations_enabled: false,
            invalidations_out_of_sync: true,
        }
    }

    /// The tracker of `data_type`. The C++ `CHECK`s that it exists.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not a real data type.
    fn tracker(&self, data_type: DataType) -> &DataTypeTracker<C> {
        match self.type_trackers.get(&data_type) {
            Some(tracker) => tracker,
            None => panic!("no tracker for {data_type}"),
        }
    }

    pub fn is_sync_required(&self, types: DataTypeSet) -> bool {
        types
            .iter()
            .any(|data_type| self.tracker(data_type).is_sync_required())
    }

    pub fn is_get_updates_required(&self, types: DataTypeSet) -> bool {
        if self.invalidations_out_of_sync {
            return true;
        }
        types
            .iter()
            .any(|data_type| self.tracker(data_type).is_get_updates_required())
    }

    pub fn record_successful_commit_message(
        &mut self,
        types: DataTypeSet,
        histograms: &Histograms,
    ) {
        for data_type in types.iter() {
            self.tracker_mut(data_type)
                .record_successful_commit_message(histograms);
        }
    }

    pub fn record_successful_sync_cycle_if_not_blocked(&mut self, types: DataTypeSet) {
        self.invalidations_out_of_sync = !self.invalidations_enabled;
        for data_type in types.iter() {
            self.tracker_mut(data_type)
                .record_successful_sync_cycle_if_not_blocked();
        }
    }

    pub fn record_initial_sync_done(&mut self, types: DataTypeSet) {
        for data_type in types.iter() {
            self.tracker_mut(data_type).record_initial_sync_done();
        }
    }

    /// Records a local change of `data_type`. Returns the delay of the nudge.
    ///
    /// For a type without a tracker the C++ DCHECK fails. Here nothing is
    /// recorded and the delay is zero.
    pub fn record_local_change(
        &mut self,
        data_type: DataType,
        is_single_client: bool,
        features: &FeatureList,
        histograms: &Histograms,
    ) -> TimeDelta {
        let Some(tracker) = self.type_trackers.get_mut(&data_type) else {
            return TimeDelta::ZERO;
        };
        tracker.record_local_change();
        tracker.get_local_change_nudge_delay(is_single_client, features, histograms)
    }

    pub fn record_local_refresh_request(&mut self, types: DataTypeSet) -> TimeDelta {
        for data_type in types.iter() {
            self.tracker_mut(data_type).record_local_refresh_request();
        }
        LOCAL_REFRESH_DELAY
    }

    pub fn get_remote_invalidation_delay(&mut self, data_type: DataType) -> TimeDelta {
        self.tracker_mut(data_type).get_remote_invalidation_delay()
    }

    pub fn record_initial_sync_required(&mut self, data_type: DataType) {
        self.tracker_mut(data_type).record_initial_sync_required();
    }

    pub fn record_commit_conflict(&mut self, data_type: DataType) {
        self.tracker_mut(data_type).record_commit_conflict();
    }

    pub fn on_invalidations_enabled(&mut self) {
        self.invalidations_enabled = true;
    }

    pub fn on_invalidations_disabled(&mut self) {
        self.invalidations_enabled = false;
        self.invalidations_out_of_sync = true;
    }

    /// Throttles each of `types`. Types without a tracker are skipped.
    pub fn set_types_throttled_until(
        &mut self,
        types: DataTypeSet,
        length: TimeDelta,
        now: TimeTicks,
    ) {
        for data_type in types.iter() {
            if let Some(tracker) = self.type_trackers.get_mut(&data_type) {
                tracker.throttle_type(length, now);
            }
        }
    }

    pub fn set_type_backed_off(&mut self, data_type: DataType, length: TimeDelta, now: TimeTicks) {
        self.tracker_mut(data_type).back_off_type(length, now);
    }

    pub fn update_type_throttling_and_backoff_state(&mut self) {
        for tracker in self.type_trackers.values_mut() {
            tracker.update_throttle_or_backoff_state();
        }
    }

    pub fn set_has_pending_invalidations(&mut self, data_type: DataType, has_invalidation: bool) {
        self.tracker_mut(data_type)
            .set_has_pending_invalidations(has_invalidation);
    }

    /// The time until the next blocked type is unblocked. The C++ DCHECKs that a
    /// type is blocked. Without one this gives `TimeDelta::MAX`.
    pub fn get_time_until_next_unblock(&self) -> TimeDelta {
        self.type_trackers
            .values()
            .filter(|tracker| tracker.is_blocked())
            .map(|tracker| tracker.get_time_until_unblock())
            .fold(TimeDelta::MAX, |least, delay| least.min(delay))
    }

    /// The length of the last backoff interval of `data_type`.
    ///
    /// # Panics
    ///
    /// Panics if `data_type` is not a real data type.
    pub fn get_type_last_backoff_interval(&self, data_type: DataType) -> TimeDelta {
        self.tracker(data_type).get_last_backoff_interval()
    }

    pub fn is_any_type_blocked(&self) -> bool {
        self.type_trackers
            .values()
            .any(|tracker| tracker.is_blocked())
    }

    /// Whether `data_type` is blocked. A type without a tracker is not blocked.
    pub fn is_type_blocked(&self, data_type: DataType) -> bool {
        self.type_trackers
            .get(&data_type)
            .is_some_and(|tracker| tracker.is_blocked())
    }

    /// The blocking mode of `data_type`. A type without a tracker is
    /// `BlockingMode::Unknown`.
    pub fn get_type_blocking_mode(&self, data_type: DataType) -> BlockingMode {
        self.type_trackers
            .get(&data_type)
            .map_or(BlockingMode::Unknown, |tracker| tracker.get_blocking_mode())
    }

    fn types_where(&self, predicate: impl Fn(&DataTypeTracker<C>) -> bool) -> DataTypeSet {
        self.type_trackers
            .iter()
            .filter(|(_, tracker)| predicate(tracker))
            .map(|(data_type, _)| *data_type)
            .collect()
    }

    pub fn get_blocked_types(&self) -> DataTypeSet {
        self.types_where(|tracker| tracker.is_blocked())
    }

    pub fn get_nudged_types(&self) -> DataTypeSet {
        self.types_where(|tracker| tracker.has_local_change_pending())
    }

    pub fn get_notified_types(&self) -> DataTypeSet {
        self.types_where(|tracker| tracker.has_pending_invalidation())
    }

    pub fn get_refresh_requested_types(&self) -> DataTypeSet {
        self.types_where(|tracker| tracker.has_refresh_request_pending())
    }

    /// The origin of the next GetUpdates: `GU_TRIGGER` if any unblocked type has
    /// a reason to sync, else `UNKNOWN_ORIGIN`.
    pub fn get_origin(&self) -> SyncEnums_GetUpdatesOrigin {
        let has_trigger = self.type_trackers.values().any(|tracker| {
            !tracker.is_blocked()
                && (tracker.has_pending_invalidation()
                    || tracker.has_refresh_request_pending()
                    || tracker.has_local_change_pending()
                    || tracker.is_initial_sync_required())
        });
        if has_trigger {
            SyncEnums_GetUpdatesOrigin::GU_TRIGGER
        } else {
            SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN
        }
    }

    /// Fills `msg` for `data_type`. A type without a tracker only gets the
    /// `invalidations_out_of_sync` field.
    pub fn fill_proto_message(&self, data_type: DataType, msg: &mut GetUpdateTriggers) {
        msg.invalidations_out_of_sync = Some(self.invalidations_out_of_sync);
        if let Some(tracker) = self.type_trackers.get(&data_type) {
            tracker.fill_get_updates_triggers_message(msg);
        }
    }

    pub fn update_local_change_delay(&mut self, data_type: DataType, delay: TimeDelta) {
        if let Some(tracker) = self.type_trackers.get_mut(&data_type) {
            tracker.update_local_change_nudge_delay(delay);
        }
    }

    pub fn set_local_change_delay_ignoring_min_for_test(
        &mut self,
        data_type: DataType,
        delay: TimeDelta,
    ) {
        if let Some(tracker) = self.type_trackers.get_mut(&data_type) {
            tracker.set_local_change_nudge_delay_ignoring_min_for_test(delay);
        }
    }

    pub fn set_quota_params_for_extension_types(
        &mut self,
        max_tokens: Option<i32>,
        refill_interval: Option<TimeDelta>,
        depleted_quota_nudge_delay: Option<TimeDelta>,
    ) {
        for tracker in self.type_trackers.values_mut() {
            tracker.set_quota_params_if_extension_type(
                max_tokens,
                refill_interval,
                depleted_quota_nudge_delay,
            );
        }
    }

    fn tracker_mut(&mut self, data_type: DataType) -> &mut DataTypeTracker<C> {
        match self.type_trackers.get_mut(&data_type) {
            Some(tracker) => tracker,
            None => panic!("no tracker for {data_type}"),
        }
    }
}

#[cfg(test)]
mod tests;
