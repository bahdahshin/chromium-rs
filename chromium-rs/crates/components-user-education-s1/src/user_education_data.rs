// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/user_education/common/user_education_data.{h,cc}`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chromium_base::time::Time;

/// `FeaturePromoClosedReason`: why a promo was ended or its bubble closed.
/// The discriminants are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FeaturePromoClosedReason {
    // Actions within the FeaturePromo.
    /// Promo dismissed by user.
    Dismiss = 0,
    /// Promo snoozed by user.
    Snooze = 1,
    /// Custom action taken by user.
    Action = 2,
    /// Promo was cancelled.
    Cancel = 3,

    // Actions outside the FeaturePromo.
    /// Promo timed out.
    Timeout = 4,
    /// Promo aborted by indirect user action.
    AbortPromo = 5,
    /// Promo closed by indirect user engagement.
    FeatureEngaged = 6,

    // Controller system actions.
    /// Promo aborted to avoid overlap.
    OverrideForUiRegionConflict = 7,
    /// Promo aborted by the demo system.
    OverrideForDemo = 8,
    /// Promo aborted for tests.
    OverrideForTesting = 9,
    /// Promo aborted for higher priority Promo.
    OverrideForPrecedence = 10,

    // Additional ways a promo can be aborted.
    /// `EndPromo()` explicitly called.
    AbortedByFeature = 11,
    /// Anchor element disappeared.
    AbortedByAnchorHidden = 12,
    /// HelpBubble object destroyed.
    AbortedByBubbleDestroyed = 13,
}

impl FeaturePromoClosedReason {
    /// `FeaturePromoClosedReason::kMaxValue`.
    pub const MAX_VALUE: Self = Self::AbortedByBubbleDestroyed;
}

impl fmt::Display for FeaturePromoClosedReason {
    /// `operator<<(std::ostream&, FeaturePromoClosedReason)`: writes the
    /// enumerator name, such as `kDismiss`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Dismiss => "kDismiss",
            Self::Snooze => "kSnooze",
            Self::Action => "kAction",
            Self::Cancel => "kCancel",
            Self::Timeout => "kTimeout",
            Self::AbortPromo => "kAbortPromo",
            Self::FeatureEngaged => "kFeatureEngaged",
            Self::OverrideForUiRegionConflict => "kOverrideForUIRegionConflict",
            Self::OverrideForDemo => "kOverrideForDemo",
            Self::OverrideForTesting => "kOverrideForTesting",
            Self::OverrideForPrecedence => "kOverrideForPrecedence",
            Self::AbortedByFeature => "kAbortedByFeature",
            Self::AbortedByAnchorHidden => "kAbortedByAnchorHidden",
            Self::AbortedByBubbleDestroyed => "kAbortedByBubbleDestroyed",
        };
        f.write_str(name)
    }
}

/// Per-key dismissal information.
#[derive(Clone, Debug, Default, PartialEq, PartialOrd)]
pub struct KeyedFeaturePromoData {
    pub show_count: i32,
    pub last_shown_time: Time,
}

/// `KeyedFeaturePromoDataMap`.
pub type KeyedFeaturePromoDataMap = BTreeMap<String, KeyedFeaturePromoData>;

/// Dismissal and snooze information.
#[derive(Clone, Debug, PartialEq)]
pub struct FeaturePromoData {
    pub is_dismissed: bool,
    pub last_dismissed_by: FeaturePromoClosedReason,
    pub first_show_time: Time,
    pub last_show_time: Time,
    pub last_snooze_time: Time,
    pub snooze_count: i32,
    pub show_count: i32,
    pub promo_index: i32,
    pub shown_for_keys: KeyedFeaturePromoDataMap,
}

impl Default for FeaturePromoData {
    /// The in-class initializers of the C++ struct: not dismissed, and the
    /// last dismissal reason is `kCancel`.
    fn default() -> Self {
        Self {
            is_dismissed: false,
            last_dismissed_by: FeaturePromoClosedReason::Cancel,
            first_show_time: Time::default(),
            last_show_time: Time::default(),
            last_snooze_time: Time::default(),
            snooze_count: 0,
            show_count: 0,
            promo_index: 0,
            shown_for_keys: KeyedFeaturePromoDataMap::new(),
        }
    }
}

/// Data about the current session, which can persist across browser restarts.
#[derive(Clone, Debug, PartialEq)]
pub struct UserEducationSessionData {
    /// The beginning of the most recent session.
    pub start_time: Time,
    /// The last known time the browser was active.
    pub most_recent_active_time: Time,
    /// The (potentially non-monotonic but generally increasing) session
    /// number. A value that is out of order is a cue to reset
    /// session-count-related data. Zero is a null value and is never returned
    /// from a data read.
    pub session_number: i32,
}

impl Default for UserEducationSessionData {
    /// `int session_number = 1;`.
    fn default() -> Self {
        Self {
            start_time: Time::default(),
            most_recent_active_time: Time::default(),
            session_number: 1,
        }
    }
}

/// Data that must be kept across browser restart to support the feature promo
/// policy.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeaturePromoPolicyData {
    /// The time of the last heavyweight promotion the user saw.
    pub last_heavyweight_promo_time: Time,
}

/// Data about the "New" Badge for a particular feature.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NewBadgeData {
    /// The number of times the "New" Badge has been shown.
    pub show_count: i32,
    /// The number of times the promoted entry point has been used.
    pub used_count: i32,
    /// The first time the promoted feature is enabled.
    pub feature_enabled_time: Time,
}

/// Data used by the ProductMessagingController.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductMessagingData {
    /// Notices that were shown this session.
    pub shown_notices: BTreeSet<String>,
}

/// Data pertaining to a single NTP promo.
#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd)]
pub struct NtpPromoData {
    /// Time at which the promo was most recently clicked.
    pub last_clicked: Time,
    /// Time at which the promo was first seen to be complete.
    pub completed: Time,
    /// The session in which this promo was last shown in the top spot.
    pub last_session: i32,
    /// The number of sessions this promo has been shown in the top spot, since
    /// it most recently claimed the top spot.
    pub session_count_in_term: i32,
    /// The number of times this promo has started a run of sessions in the top
    /// spot.
    pub term_count: i32,
    /// Timestamp of when the promo started a run of sessions in the top spot.
    pub term_start_time: Time,
    /// Time at which the promo was dismissed by the user.
    pub dismissed_time: Time,
}

/// `KeyedNtpPromoDataMap`.
pub type KeyedNtpPromoDataMap = BTreeMap<String, NtpPromoData>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_reason_names() {
        assert_eq!(FeaturePromoClosedReason::Dismiss.to_string(), "kDismiss");
        assert_eq!(
            FeaturePromoClosedReason::OverrideForUiRegionConflict.to_string(),
            "kOverrideForUIRegionConflict"
        );
        assert_eq!(
            FeaturePromoClosedReason::AbortedByBubbleDestroyed.to_string(),
            "kAbortedByBubbleDestroyed"
        );
        assert_eq!(
            FeaturePromoClosedReason::MAX_VALUE,
            FeaturePromoClosedReason::AbortedByBubbleDestroyed
        );
        assert_eq!(
            FeaturePromoClosedReason::AbortedByBubbleDestroyed as i32,
            13
        );
    }

    #[test]
    fn feature_promo_data_defaults() {
        let data = FeaturePromoData::default();
        assert!(!data.is_dismissed);
        assert_eq!(data.last_dismissed_by, FeaturePromoClosedReason::Cancel);
        assert_eq!(data.snooze_count, 0);
        assert_eq!(data.show_count, 0);
        assert_eq!(data.promo_index, 0);
        assert!(data.shown_for_keys.is_empty());
        assert!(data.first_show_time.is_null());
    }

    #[test]
    fn session_number_defaults_to_one() {
        let data = UserEducationSessionData::default();
        assert_eq!(data.session_number, 1);
        assert!(data.start_time.is_null());
        assert!(data.most_recent_active_time.is_null());
    }

    #[test]
    fn ntp_promo_defaults_are_zero() {
        let data = NtpPromoData::default();
        assert_eq!(data.last_session, 0);
        assert_eq!(data.session_count_in_term, 0);
        assert_eq!(data.term_count, 0);
        assert_eq!(data, NtpPromoData::default());
    }
}
