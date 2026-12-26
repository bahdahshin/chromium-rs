// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/internal/database/ukm_types.h` and
//! `ukm_types.cc`.
//!
//! The `base::IdType` aliases are newtypes with the same invalid value (zero)
//! as the default. Their tags only keep the kinds apart, so each kind has its
//! own type here.

use std::collections::{BTreeMap, BTreeSet};

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;

use crate::public::types::processed_value::Tensor;

/// Max number of days to keep UKM metrics stored in database.
pub const NUM_DAYS_TO_KEEP_UKM: TimeDelta = TimeDelta::from_days(30);

/// `base::IdTypeU64<UkmEventHashTag>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UkmEventHash(u64);

impl UkmEventHash {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u64) -> Self {
        UkmEventHash(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u64 {
        self.0
    }
}

/// `base::IdTypeU64<UkmMetricHashTag>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UkmMetricHash(u64);

impl UkmMetricHash {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u64) -> Self {
        UkmMetricHash(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u64 {
        self.0
    }
}

/// `base::IdType64<UrlIdTag>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UrlId(i64);

impl UrlId {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i64) -> Self {
        UrlId(value)
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> i64 {
        self.0
    }
}

/// `UkmEventsToMetricsMap`.
pub type UkmEventsToMetricsMap = BTreeMap<UkmEventHash, BTreeSet<UkmMetricHash>>;

/// Represents an UMA metric or user action entry from the signal database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UmaMetricEntry {
    pub r#type: SignalType,
    /// Hash of the histogram or user action.
    pub name_hash: u64,
    /// Sample recorded time.
    pub time: Time,
    /// Sample value, always 0 for user actions.
    pub value: i32,
}

/// `CleanupItem` is used to store signals for cleanup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CleanupItem {
    /// Name of the signal to be cleaned up.
    pub name_hash: u64,
    /// Event hash for the signal.
    pub event_hash: u64,
    /// Type of signal.
    pub signal_type: SignalType,
    /// Indicates the time when the signal was last cleaned up.
    pub timestamp: Time,
}

impl CleanupItem {
    /// `CleanupItem::kNonUkmEventHash`: the event hash for non UKM signals.
    pub const NON_UKM_EVENT_HASH: u64 = 0;

    /// `CleanupItem::CleanupItem(name_hash, event_hash, signal_type, timestamp)`.
    pub fn new(name_hash: u64, event_hash: u64, signal_type: SignalType, timestamp: Time) -> Self {
        CleanupItem {
            name_hash,
            event_hash,
            signal_type,
            timestamp,
        }
    }

    /// `CleanupItem::IsUma`. A value that is not in `SignalType` is not UMA.
    pub fn is_uma(&self) -> bool {
        matches!(
            self.signal_type,
            SignalType::USER_ACTION | SignalType::HISTOGRAM_ENUM | SignalType::HISTOGRAM_VALUE
        )
    }
}

/// `processing::FeatureIndex`.
pub type FeatureIndex = i32;

/// `processing::IndexedTensors`.
pub type IndexedTensors = BTreeMap<FeatureIndex, Tensor>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_uma_for_each_signal_type() {
        let time = Time::default();
        let item = |signal_type| CleanupItem::new(1, 2, signal_type, time);
        assert!(item(SignalType::USER_ACTION).is_uma());
        assert!(item(SignalType::HISTOGRAM_ENUM).is_uma());
        assert!(item(SignalType::HISTOGRAM_VALUE).is_uma());
        assert!(!item(SignalType::UNKNOWN_SIGNAL_TYPE).is_uma());
        assert!(!item(SignalType::UKM_EVENT).is_uma());
    }

    #[test]
    fn cleanup_items_compare_all_fields() {
        let time = Time::from_time_t(100);
        let a = CleanupItem::new(1, 2, SignalType::UKM_EVENT, time);
        assert_eq!(a, CleanupItem::new(1, 2, SignalType::UKM_EVENT, time));
        assert_ne!(a, CleanupItem::new(1, 3, SignalType::UKM_EVENT, time));
        assert_ne!(
            a,
            CleanupItem::new(1, 2, SignalType::UKM_EVENT, Time::default())
        );
    }

    #[test]
    fn default_cleanup_item_is_zeroed() {
        let item = CleanupItem::default();
        assert_eq!(item.name_hash, 0);
        assert_eq!(item.event_hash, CleanupItem::NON_UKM_EVENT_HASH);
        assert_eq!(item.signal_type, SignalType::UNKNOWN_SIGNAL_TYPE);
    }

    #[test]
    fn ids_keep_their_values() {
        assert_eq!(UkmEventHash::from_unsafe_value(9).get_unsafe_value(), 9);
        assert_eq!(UkmMetricHash::from_unsafe_value(8).get_unsafe_value(), 8);
        assert_eq!(UrlId::from_unsafe_value(-7).get_unsafe_value(), -7);
        assert_eq!(NUM_DAYS_TO_KEEP_UKM, TimeDelta::from_days(30));
    }
}
