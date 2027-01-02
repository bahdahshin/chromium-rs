// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/tips/core/tips_types.h` and `tips_types.cc`.

/// `tips::TipsNotificationsFeatureType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipsNotificationsFeatureType {
    EnhancedSafeBrowsing = 0,
    QuickDelete = 1,
    GoogleLens = 2,
    BottomOmnibox = 3,
    PasswordAutofill = 4,
    Signin = 5,
    CreateTabGroups = 6,
    CustomizeMvt = 7,
    RecentTabs = 8,
}

/// `tips::TipsNotificationsFeatureType::kMaxValue`, which is `kRecentTabs`.
pub const TIPS_NOTIFICATIONS_FEATURE_TYPE_MAX_VALUE: TipsNotificationsFeatureType =
    TipsNotificationsFeatureType::RecentTabs;

/// `tips::SignalType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalType {
    UserAction,
    HistogramSum,
    HistogramEnum,
}

/// `tips::SignalDefinition`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignalDefinition {
    pub name: String,
    pub signal_type: SignalType,
    pub days: i32,
    /// Only used for `SignalType::HistogramEnum`.
    pub enum_values: Vec<i32>,
}

/// `tips::UserAction`.
pub fn user_action(name: &str, days: i32) -> SignalDefinition {
    SignalDefinition {
        name: name.to_string(),
        signal_type: SignalType::UserAction,
        days,
        enum_values: Vec::new(),
    }
}

/// `tips::HistogramSum`.
pub fn histogram_sum(name: &str, days: i32) -> SignalDefinition {
    SignalDefinition {
        name: name.to_string(),
        signal_type: SignalType::HistogramSum,
        days,
        enum_values: Vec::new(),
    }
}

/// `tips::HistogramEnum`.
pub fn histogram_enum(name: &str, days: i32, values: Vec<i32>) -> SignalDefinition {
    SignalDefinition {
        name: name.to_string(),
        signal_type: SignalType::HistogramEnum,
        days,
        enum_values: values,
    }
}

/// `tips::TipFeatureRank`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipFeatureRank {
    EnhancedSafeBrowsing = 0,
    QuickDelete = 1,
    GoogleLens = 2,
    BottomOmnibox = 3,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_constructors_set_type_and_days() {
        let a = user_action("Tips.Action", 7);
        assert_eq!(a.name, "Tips.Action");
        assert_eq!(a.signal_type, SignalType::UserAction);
        assert_eq!(a.days, 7);
        assert!(a.enum_values.is_empty());

        let s = histogram_sum("Tips.Sum", 3);
        assert_eq!(s.signal_type, SignalType::HistogramSum);
        assert!(s.enum_values.is_empty());

        let e = histogram_enum("Tips.Enum", 1, vec![1, 2, 5]);
        assert_eq!(e.signal_type, SignalType::HistogramEnum);
        assert_eq!(e.days, 1);
        assert_eq!(e.enum_values, vec![1, 2, 5]);
    }

    #[test]
    fn feature_type_values_match_cpp() {
        assert_eq!(TipsNotificationsFeatureType::EnhancedSafeBrowsing as i32, 0);
        assert_eq!(TipsNotificationsFeatureType::BottomOmnibox as i32, 3);
        assert_eq!(TipsNotificationsFeatureType::RecentTabs as i32, 8);
        assert_eq!(
            TIPS_NOTIFICATIONS_FEATURE_TYPE_MAX_VALUE,
            TipsNotificationsFeatureType::RecentTabs
        );
        assert_eq!(TipFeatureRank::GoogleLens as i32, 2);
    }
}
