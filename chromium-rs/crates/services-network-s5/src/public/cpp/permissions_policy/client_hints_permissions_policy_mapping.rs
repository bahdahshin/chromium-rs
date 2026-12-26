// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/permissions_policy/client_hints_permissions_policy_mapping.h`.
//!
//! The C++ maps are compile-time tables. Here they are slices, with the same
//! entries in the same order. The C++ `static_assert` that the table has as
//! many entries as `kClientHintToNameMap` is a unit test below.

use std::collections::{BTreeMap, BTreeSet};

use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy_feature::PermissionsPolicyFeature;
use chromium_mojom::services::network::public::mojom::web_client_hints_types::WebClientHintsType;

/// `kClientHintToPolicyFeatureMap`: each client hint and its permissions
/// policy feature. Several hints can share a feature.
pub const CLIENT_HINT_TO_POLICY_FEATURE_MAP: &[(WebClientHintsType, PermissionsPolicyFeature)] = &[
    (
        WebClientHintsType::kDeviceMemory_DEPRECATED,
        PermissionsPolicyFeature::kClientHintDeviceMemory,
    ),
    (
        WebClientHintsType::kDpr_DEPRECATED,
        PermissionsPolicyFeature::kClientHintDPR,
    ),
    (
        WebClientHintsType::kResourceWidth_DEPRECATED,
        PermissionsPolicyFeature::kClientHintWidth,
    ),
    (
        WebClientHintsType::kViewportWidth_DEPRECATED,
        PermissionsPolicyFeature::kClientHintViewportWidth,
    ),
    (
        WebClientHintsType::kRtt_DEPRECATED,
        PermissionsPolicyFeature::kClientHintRTT,
    ),
    (
        WebClientHintsType::kDownlink_DEPRECATED,
        PermissionsPolicyFeature::kClientHintDownlink,
    ),
    (
        WebClientHintsType::kEct_DEPRECATED,
        PermissionsPolicyFeature::kClientHintECT,
    ),
    (
        WebClientHintsType::kUA,
        PermissionsPolicyFeature::kClientHintUA,
    ),
    (
        WebClientHintsType::kUAArch,
        PermissionsPolicyFeature::kClientHintUAArch,
    ),
    (
        WebClientHintsType::kUAPlatform,
        PermissionsPolicyFeature::kClientHintUAPlatform,
    ),
    (
        WebClientHintsType::kUAModel,
        PermissionsPolicyFeature::kClientHintUAModel,
    ),
    (
        WebClientHintsType::kUAMobile,
        PermissionsPolicyFeature::kClientHintUAMobile,
    ),
    (
        WebClientHintsType::kUAFullVersion,
        PermissionsPolicyFeature::kClientHintUAFullVersion,
    ),
    (
        WebClientHintsType::kUAPlatformVersion,
        PermissionsPolicyFeature::kClientHintUAPlatformVersion,
    ),
    (
        WebClientHintsType::kPrefersColorScheme,
        PermissionsPolicyFeature::kClientHintPrefersColorScheme,
    ),
    (
        WebClientHintsType::kUABitness,
        PermissionsPolicyFeature::kClientHintUABitness,
    ),
    (
        WebClientHintsType::kViewportHeight,
        PermissionsPolicyFeature::kClientHintViewportHeight,
    ),
    (
        WebClientHintsType::kDeviceMemory,
        PermissionsPolicyFeature::kClientHintDeviceMemory,
    ),
    (
        WebClientHintsType::kDpr,
        PermissionsPolicyFeature::kClientHintDPR,
    ),
    (
        WebClientHintsType::kResourceWidth,
        PermissionsPolicyFeature::kClientHintWidth,
    ),
    (
        WebClientHintsType::kViewportWidth,
        PermissionsPolicyFeature::kClientHintViewportWidth,
    ),
    (
        WebClientHintsType::kUAFullVersionList,
        PermissionsPolicyFeature::kClientHintUAFullVersionList,
    ),
    (
        WebClientHintsType::kUAWoW64,
        PermissionsPolicyFeature::kClientHintUAWoW64,
    ),
    (
        WebClientHintsType::kSaveData,
        PermissionsPolicyFeature::kClientHintSaveData,
    ),
    (
        WebClientHintsType::kPrefersReducedMotion,
        PermissionsPolicyFeature::kClientHintPrefersReducedMotion,
    ),
    (
        WebClientHintsType::kUAFormFactors,
        PermissionsPolicyFeature::kClientHintUAFormFactors,
    ),
    (
        WebClientHintsType::kPrefersReducedTransparency,
        PermissionsPolicyFeature::kClientHintPrefersReducedTransparency,
    ),
];

/// `internal::MakePolicyFeatureToClientHintMap()`: maps each permissions policy
/// feature to the client hints that map to it. A feature that no client hint
/// maps to is not in the map.
pub fn make_policy_feature_to_client_hint_map(
) -> BTreeMap<PermissionsPolicyFeature, BTreeSet<WebClientHintsType>> {
    let mut map: BTreeMap<PermissionsPolicyFeature, BTreeSet<WebClientHintsType>> = BTreeMap::new();
    for (hint, feature) in CLIENT_HINT_TO_POLICY_FEATURE_MAP.iter() {
        map.entry(*feature).or_default().insert(*hint);
    }
    map
}

/// `kPolicyFeatureToClientHintMap`, looked up: the client hints that map to
/// `feature`. Empty if no client hint maps to it, as a `FixedFlatMap` lookup
/// that finds nothing gives an empty `EnumSet`.
pub fn policy_feature_to_client_hints(
    feature: PermissionsPolicyFeature,
) -> BTreeSet<WebClientHintsType> {
    make_policy_feature_to_client_hint_map()
        .remove(&feature)
        .unwrap_or_default()
}

/// `internal::CountUniquePolicyFeatures()`: the number of distinct
/// permissions policy features in the map.
pub fn count_unique_policy_features() -> usize {
    let mut features: Vec<PermissionsPolicyFeature> = CLIENT_HINT_TO_POLICY_FEATURE_MAP
        .iter()
        .map(|(_, feature)| *feature)
        .collect();
    features.sort();
    features.dedup();
    features.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use services_network_s2::client_hints::CLIENT_HINT_TO_NAME_MAP;

    #[test]
    fn map_has_one_entry_per_client_hint_name() {
        // The C++ static_assert: both tables have the same size.
        assert_eq!(
            CLIENT_HINT_TO_POLICY_FEATURE_MAP.len(),
            CLIENT_HINT_TO_NAME_MAP.len()
        );
    }

    #[test]
    fn policy_feature_lookup_collects_all_hints_of_a_feature() {
        let hints = policy_feature_to_client_hints(PermissionsPolicyFeature::kClientHintDPR);
        assert_eq!(
            hints,
            BTreeSet::from([
                WebClientHintsType::kDpr_DEPRECATED,
                WebClientHintsType::kDpr
            ])
        );
        assert!(policy_feature_to_client_hints(PermissionsPolicyFeature::kCamera).is_empty());
    }

    #[test]
    fn counts_unique_policy_features() {
        assert_eq!(count_unique_policy_features(), 23);
    }
}
