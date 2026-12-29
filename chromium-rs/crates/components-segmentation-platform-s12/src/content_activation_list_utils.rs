// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/content/browser/content_activation_list_utils.{h,cc}`.

use chromium_base::feature::FeatureList;
use components_safe_browsing_s4::sb_protocol_manager_util::SbThreatType;
use components_safe_browsing_s4::util::{
    SubresourceFilterLevel, SubresourceFilterMatch, SubresourceFilterType,
};
use components_subresource_filter_s1::subresource_filter::activation_list::ActivationList;
use components_subresource_filter_s1::subresource_filter::subresource_filter_features::FILTER_ADS_ON_ABUSIVE_SITES;

/// `GetSubresourceFilterMatch` in the anonymous namespace.
fn get_subresource_filter_match(
    feature_list: &FeatureList,
    subresource_filter_match: &SubresourceFilterMatch,
    warning: &mut bool,
) -> ActivationList {
    let better_ads_level = subresource_filter_match
        .get(&SubresourceFilterType::BetterAds)
        .copied();
    let has_better_ads = better_ads_level.is_some();
    let abusive_level = subresource_filter_match
        .get(&SubresourceFilterType::Abusive)
        .copied();
    let has_abusive =
        abusive_level.is_some() && feature_list.is_enabled(&FILTER_ADS_ON_ABUSIVE_SITES);

    // If both `BETTER_ADS` and `ABUSIVE` are in the map, the one with `ENFORCE`
    // level is chosen. If it's a tie, `BETTER_ADS` gets the higher priority.
    if has_better_ads && has_abusive {
        if better_ads_level == Some(SubresourceFilterLevel::Enforce) {
            return ActivationList::BetterAds;
        }
        if abusive_level == Some(SubresourceFilterLevel::Enforce) {
            return ActivationList::Abusive;
        }
        *warning = true;
        return ActivationList::BetterAds;
    }
    if has_better_ads {
        *warning = better_ads_level == Some(SubresourceFilterLevel::Warn);
        return ActivationList::BetterAds;
    }
    if has_abusive {
        *warning = abusive_level == Some(SubresourceFilterLevel::Warn);
        return ActivationList::Abusive;
    }
    ActivationList::None
}

/// `GetListForThreatTypeAndMetadata`. The C++ `CHECK(warning)` is not needed:
/// `warning` is a `&mut bool`, which cannot be null. `feature_list` stands
/// for the global `base::FeatureList`.
pub fn get_list_for_threat_type_and_metadata(
    feature_list: &FeatureList,
    threat_type: SbThreatType,
    subresource_filter_match: &SubresourceFilterMatch,
    warning: &mut bool,
) -> ActivationList {
    if threat_type == SbThreatType::UrlPhishing {
        ActivationList::PhishingInterstitial
    } else if threat_type == SbThreatType::SubresourceFilter {
        get_subresource_filter_match(feature_list, subresource_filter_match, warning)
    } else {
        ActivationList::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Type = SubresourceFilterType;
    type Level = SubresourceFilterLevel;

    /// `TEST(ContentActivationListUtilsTest, GetListForThreatTypeAndMetadata)`.
    /// The C++ test sets the feature with `ScopedFeatureList` for each case;
    /// here each case gets its own `FeatureList`.
    #[test]
    fn get_list_for_threat_type_and_metadata_table() {
        struct Case {
            test_id: &'static str,
            sb_threat_type: SbThreatType,
            subresource_filter_match: Vec<(SubresourceFilterType, SubresourceFilterLevel)>,
            abusive_enabled: bool,
            expected_activation_list: ActivationList,
            expected_warning: bool,
        }
        let cases = [
            Case {
                test_id: "Phishing_Without_SocialEngineeringAds",
                sb_threat_type: SbThreatType::UrlPhishing,
                subresource_filter_match: vec![],
                abusive_enabled: false,
                expected_activation_list: ActivationList::PhishingInterstitial,
                expected_warning: false,
            },
            Case {
                test_id: "Empty_SubresourceFilterMatch",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![],
                abusive_enabled: false,
                expected_activation_list: ActivationList::None,
                expected_warning: false,
            },
            Case {
                test_id: "BetterAds_Warn_DisableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::BetterAds, Level::Warn)],
                abusive_enabled: false,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: true,
            },
            Case {
                test_id: "BetterAds_Enforce_DisableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::BetterAds, Level::Enforce)],
                abusive_enabled: false,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: false,
            },
            Case {
                test_id: "Abusive_Warn_DisableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::Abusive, Level::Warn)],
                abusive_enabled: false,
                expected_activation_list: ActivationList::None,
                expected_warning: false,
            },
            Case {
                test_id: "Abusive_Enforce_DisableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::Abusive, Level::Enforce)],
                abusive_enabled: false,
                expected_activation_list: ActivationList::None,
                expected_warning: false,
            },
            Case {
                test_id: "BetterAds_Warn_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::BetterAds, Level::Warn)],
                abusive_enabled: true,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: true,
            },
            Case {
                test_id: "BetterAds_Enforce_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::BetterAds, Level::Enforce)],
                abusive_enabled: true,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: false,
            },
            Case {
                test_id: "Abusive_Warn_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::Abusive, Level::Warn)],
                abusive_enabled: true,
                expected_activation_list: ActivationList::Abusive,
                expected_warning: true,
            },
            Case {
                test_id: "Abusive_Enforce_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![(Type::Abusive, Level::Enforce)],
                abusive_enabled: true,
                expected_activation_list: ActivationList::Abusive,
                expected_warning: false,
            },
            Case {
                test_id: "BetterAds_Warn_Abusive_Warn_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![
                    (Type::Abusive, Level::Warn),
                    (Type::BetterAds, Level::Warn),
                ],
                abusive_enabled: false,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: true,
            },
            Case {
                test_id: "BetterAds_Warn_Abusive_Enforce_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![
                    (Type::Abusive, Level::Enforce),
                    (Type::BetterAds, Level::Warn),
                ],
                abusive_enabled: true,
                expected_activation_list: ActivationList::Abusive,
                expected_warning: false,
            },
            Case {
                test_id: "BetterAds_Enforce_Abusive_Warn_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![
                    (Type::Abusive, Level::Warn),
                    (Type::BetterAds, Level::Enforce),
                ],
                abusive_enabled: true,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: false,
            },
            Case {
                test_id: "BetterAds_Enforce_Abusive_Enforce_EnableAdBlockOnAbusiveSites",
                sb_threat_type: SbThreatType::SubresourceFilter,
                subresource_filter_match: vec![
                    (Type::Abusive, Level::Enforce),
                    (Type::BetterAds, Level::Enforce),
                ],
                abusive_enabled: true,
                expected_activation_list: ActivationList::BetterAds,
                expected_warning: false,
            },
        ];
        for case in cases {
            let mut features = FeatureList::default();
            features.set_enabled(&FILTER_ADS_ON_ABUSIVE_SITES, case.abusive_enabled);
            let matched: SubresourceFilterMatch =
                case.subresource_filter_match.into_iter().collect();
            let mut warning = false;
            let list = get_list_for_threat_type_and_metadata(
                &features,
                case.sb_threat_type,
                &matched,
                &mut warning,
            );
            assert_eq!(list, case.expected_activation_list, "{}", case.test_id);
            assert_eq!(warning, case.expected_warning, "{}", case.test_id);
        }
    }
}
