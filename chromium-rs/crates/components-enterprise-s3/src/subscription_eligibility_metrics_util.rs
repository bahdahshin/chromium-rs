// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subscription_eligibility/subscription_eligibility_metrics_util.{h,cc}`.

use std::collections::BTreeSet;

/// `AiSubscriptionTierStatus`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiSubscriptionTierStatus {
    ValueNotSet = 0,
    NoProfilesSubscribed = 1,
    SomeProfilesSubscribed = 2,
    AllProfilesSubscribedButDifferentTiers = 3,
    AllProfilesSubscribedForUnknownTier = 4,
    AllProfilesAtTierEquals1 = 5,
    AllProfilesAtTierEquals2 = 6,
    AllProfilesAtTierEquals3 = 7,
}

/// `kAiSubscriptionTierStatusHistogramName`.
pub const AI_SUBSCRIPTION_TIER_STATUS_HISTOGRAM_NAME: &str =
    "SubscriptionEligibility.AiSubscriptionTierStatus";

/// `kAiSubscriptionTierSyntheticTrialName`.
pub const AI_SUBSCRIPTION_TIER_SYNTHETIC_TRIAL_NAME: &str = "AiSubscriptionTier";

/// `GetSyntheticTrialGroupName()`.
///
/// # Panics
///
/// Panics on `ValueNotSet`, as the C++ `NOTREACHED()` does.
pub fn get_synthetic_trial_group_name(status: AiSubscriptionTierStatus) -> &'static str {
    match status {
        AiSubscriptionTierStatus::ValueNotSet => panic!("NOTREACHED: no tier status"),
        AiSubscriptionTierStatus::NoProfilesSubscribed => "NoProfilesSubscribed",
        AiSubscriptionTierStatus::SomeProfilesSubscribed => "SomeProfilesSubscribed",
        AiSubscriptionTierStatus::AllProfilesSubscribedButDifferentTiers => {
            "AllProfilesSubscribedButDifferentTiers"
        }
        AiSubscriptionTierStatus::AllProfilesAtTierEquals1 => "Tier1",
        AiSubscriptionTierStatus::AllProfilesAtTierEquals2 => "Tier2",
        AiSubscriptionTierStatus::AllProfilesAtTierEquals3 => "Tier3",
        AiSubscriptionTierStatus::AllProfilesSubscribedForUnknownTier => {
            "AllProfilesSubscribedForUnknownTier"
        }
    }
}

/// `ComputeAiSubscriptionTierStatus()`.
///
/// # Panics
///
/// Panics when `subscription_tiers` is empty, as the C++ `CHECK_EQ` does.
pub fn compute_ai_subscription_tier_status(
    subscription_tiers: &BTreeSet<i32>,
) -> AiSubscriptionTierStatus {
    if subscription_tiers.len() > 1 {
        if subscription_tiers.contains(&0) {
            // Some profiles enabled and some not enabled.
            return AiSubscriptionTierStatus::SomeProfilesSubscribed;
        }
        // All profiles enabled but at different tiers.
        return AiSubscriptionTierStatus::AllProfilesSubscribedButDifferentTiers;
    }
    assert_eq!(subscription_tiers.len(), 1);
    if subscription_tiers.contains(&0) {
        return AiSubscriptionTierStatus::NoProfilesSubscribed;
    }
    if subscription_tiers.contains(&1) {
        return AiSubscriptionTierStatus::AllProfilesAtTierEquals1;
    }
    if subscription_tiers.contains(&2) {
        return AiSubscriptionTierStatus::AllProfilesAtTierEquals2;
    }
    if subscription_tiers.contains(&3) {
        return AiSubscriptionTierStatus::AllProfilesAtTierEquals3;
    }
    AiSubscriptionTierStatus::AllProfilesSubscribedForUnknownTier
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_ai_subscription_tier_status_cases() {
        let tiers = |values: &[i32]| values.iter().copied().collect::<BTreeSet<i32>>();
        // All profiles not enabled (only 0).
        assert_eq!(
            AiSubscriptionTierStatus::NoProfilesSubscribed,
            compute_ai_subscription_tier_status(&tiers(&[0]))
        );
        // Some profiles enabled and some not enabled.
        assert_eq!(
            AiSubscriptionTierStatus::SomeProfilesSubscribed,
            compute_ai_subscription_tier_status(&tiers(&[0, 1]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::SomeProfilesSubscribed,
            compute_ai_subscription_tier_status(&tiers(&[0, 2]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::SomeProfilesSubscribed,
            compute_ai_subscription_tier_status(&tiers(&[0, 1, 2]))
        );
        // All profiles enabled but at different tiers.
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesSubscribedButDifferentTiers,
            compute_ai_subscription_tier_status(&tiers(&[1, 2]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesSubscribedButDifferentTiers,
            compute_ai_subscription_tier_status(&tiers(&[1, 3]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesAtTierEquals1,
            compute_ai_subscription_tier_status(&tiers(&[1]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesAtTierEquals2,
            compute_ai_subscription_tier_status(&tiers(&[2]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesAtTierEquals3,
            compute_ai_subscription_tier_status(&tiers(&[3]))
        );
        assert_eq!(
            AiSubscriptionTierStatus::AllProfilesSubscribedForUnknownTier,
            compute_ai_subscription_tier_status(&tiers(&[4]))
        );
    }

    #[test]
    fn synthetic_trial_group_names() {
        assert_eq!(
            get_synthetic_trial_group_name(AiSubscriptionTierStatus::AllProfilesAtTierEquals2),
            "Tier2"
        );
        assert_eq!(
            get_synthetic_trial_group_name(AiSubscriptionTierStatus::SomeProfilesSubscribed),
            "SomeProfilesSubscribed"
        );
    }
}
