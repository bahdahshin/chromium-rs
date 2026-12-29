// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_opener_policy.h` and
//! `.cc`: the `network::CrossOriginOpenerPolicy` struct, the access report
//! types, and the augmentation of a COOP by a COEP.
//!
//! The C++ `operator==` is the derived `PartialEq`. The copy and move
//! constructors and destructor are Rust's own.

use chromium_mojom::services::network::public::mojom::cross_origin_opener_policy::{
    CoopAccessReportType, CrossOriginOpenerPolicyValue,
};
use services_network_s3::cross_origin_embedder_policy::{
    compatible_with_cross_origin_isolated, CrossOriginEmbedderPolicy,
};

/// `network::CrossOriginOpenerPolicy`. The defaults are the C++ member
/// initialisers: `kUnsafeNone` and no reporting endpoints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossOriginOpenerPolicy {
    pub value: CrossOriginOpenerPolicyValue,
    pub reporting_endpoint: Option<String>,
    pub report_only_value: CrossOriginOpenerPolicyValue,
    pub report_only_reporting_endpoint: Option<String>,
    pub soap_by_default_value: CrossOriginOpenerPolicyValue,
}

impl Default for CrossOriginOpenerPolicy {
    fn default() -> Self {
        Self {
            value: CrossOriginOpenerPolicyValue::kUnsafeNone,
            reporting_endpoint: None,
            report_only_value: CrossOriginOpenerPolicyValue::kUnsafeNone,
            report_only_reporting_endpoint: None,
            soap_by_default_value: CrossOriginOpenerPolicyValue::kUnsafeNone,
        }
    }
}

/// `IsAccessFromCoopPage`: true for the three "access from" reports.
pub fn is_access_from_coop_page(report_type: CoopAccessReportType) -> bool {
    match report_type {
        CoopAccessReportType::kAccessFromCoopPageToOpener
        | CoopAccessReportType::kAccessFromCoopPageToOpenee
        | CoopAccessReportType::kAccessFromCoopPageToOther => true,
        CoopAccessReportType::kAccessToCoopPageFromOpener
        | CoopAccessReportType::kAccessToCoopPageFromOpenee
        | CoopAccessReportType::kAccessToCoopPageFromOther => false,
    }
}

/// `CoopAccessReportTypeToString`: the name used in reports.
pub fn coop_access_report_type_to_string(report_type: CoopAccessReportType) -> &'static str {
    match report_type {
        CoopAccessReportType::kAccessFromCoopPageToOpener => "access-from-coop-page-to-opener",
        CoopAccessReportType::kAccessFromCoopPageToOpenee => "access-from-coop-page-to-openee",
        CoopAccessReportType::kAccessFromCoopPageToOther => "access-from-coop-page-to-other",
        CoopAccessReportType::kAccessToCoopPageFromOpener => "access-to-coop-page-from-opener",
        CoopAccessReportType::kAccessToCoopPageFromOpenee => "access-to-coop-page-from-openee",
        CoopAccessReportType::kAccessToCoopPageFromOther => "access-to-coop-page-from-other",
    }
}

/// `AugmentCoopWithCoep`: a COOP of `same-origin` becomes
/// `same-origin-plus-COEP` when the COEP allows cross-origin isolation, and the
/// report-only value is changed in the same way.
pub fn augment_coop_with_coep(
    coop: &mut CrossOriginOpenerPolicy,
    coep: &CrossOriginEmbedderPolicy,
) {
    // [spec]: 4.1.2. If coep's value is compatible with cross-origin isolation,
    //                then set policy's value to "same-origin-plus-COEP".
    // "COOP: same-origin" case.
    if coop.value == CrossOriginOpenerPolicyValue::kSameOrigin
        && compatible_with_cross_origin_isolated(coep.value)
    {
        coop.value = CrossOriginOpenerPolicyValue::kSameOriginPlusCoep;
        coop.soap_by_default_value = CrossOriginOpenerPolicyValue::kSameOriginPlusCoep;
    }

    // COOP-Report-Only:
    //
    // [spec]: 6.1.2. If coep's value is compatible with cross-origin isolation or
    // coep's report-only value is compatible with cross-origin isolation, then
    // set policy's report-only value to "same-origin-plus-COEP".
    if coop.report_only_value == CrossOriginOpenerPolicyValue::kSameOrigin
        && (compatible_with_cross_origin_isolated(coep.value)
            || compatible_with_cross_origin_isolated(coep.report_only_value))
    {
        coop.report_only_value = CrossOriginOpenerPolicyValue::kSameOriginPlusCoep;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicyValue;

    #[test]
    fn same_origin_with_require_corp_becomes_plus_coep() {
        let mut coop = CrossOriginOpenerPolicy {
            value: CrossOriginOpenerPolicyValue::kSameOrigin,
            report_only_value: CrossOriginOpenerPolicyValue::kSameOrigin,
            ..Default::default()
        };
        let coep =
            CrossOriginEmbedderPolicy::from_value(CrossOriginEmbedderPolicyValue::kRequireCorp);
        augment_coop_with_coep(&mut coop, &coep);
        assert_eq!(
            coop.value,
            CrossOriginOpenerPolicyValue::kSameOriginPlusCoep
        );
        assert_eq!(
            coop.soap_by_default_value,
            CrossOriginOpenerPolicyValue::kSameOriginPlusCoep
        );
        assert_eq!(
            coop.report_only_value,
            CrossOriginOpenerPolicyValue::kSameOriginPlusCoep
        );
    }

    #[test]
    fn unsafe_none_is_not_changed() {
        let mut coop = CrossOriginOpenerPolicy::default();
        let coep =
            CrossOriginEmbedderPolicy::from_value(CrossOriginEmbedderPolicyValue::kRequireCorp);
        augment_coop_with_coep(&mut coop, &coep);
        assert_eq!(coop, CrossOriginOpenerPolicy::default());
    }

    #[test]
    fn access_report_names_and_directions() {
        assert!(is_access_from_coop_page(
            CoopAccessReportType::kAccessFromCoopPageToOther
        ));
        assert!(!is_access_from_coop_page(
            CoopAccessReportType::kAccessToCoopPageFromOpenee
        ));
        assert_eq!(
            coop_access_report_type_to_string(CoopAccessReportType::kAccessToCoopPageFromOther),
            "access-to-coop-page-from-other"
        );
    }
}
