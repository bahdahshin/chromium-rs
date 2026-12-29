// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_opener_policy_mojom_traits.h`
//! and `.cc`: the `StructTraits` of `CrossOriginOpenerPolicy`.

use chromium_mojom::services::network::public::mojom::cross_origin_opener_policy as wire;

use crate::cross_origin_opener_policy::CrossOriginOpenerPolicy;

/// The getters `value`, `reporting_endpoint`, `report_only_value`,
/// `report_only_reporting_endpoint` and `soap_by_default_value`, as a wire struct.
pub fn cross_origin_opener_policy_to_mojom(
    coop: &CrossOriginOpenerPolicy,
) -> wire::CrossOriginOpenerPolicy {
    wire::CrossOriginOpenerPolicy {
        value: coop.value,
        reporting_endpoint: coop.reporting_endpoint.clone(),
        report_only_value: coop.report_only_value,
        report_only_reporting_endpoint: coop.report_only_reporting_endpoint.clone(),
        soap_by_default_value: coop.soap_by_default_value,
    }
}

/// `StructTraits<CrossOriginOpenerPolicyDataView, CrossOriginOpenerPolicy>::Read`.
///
/// The wire enums are already of their type, since the decoder rejects a value
/// that is not one of them. So each read succeeds, and the C++ `Read` returns
/// true for a decoded message.
pub fn cross_origin_opener_policy_from_mojom(
    input: wire::CrossOriginOpenerPolicy,
) -> CrossOriginOpenerPolicy {
    CrossOriginOpenerPolicy {
        value: input.value,
        reporting_endpoint: input.reporting_endpoint,
        report_only_value: input.report_only_value,
        report_only_reporting_endpoint: input.report_only_reporting_endpoint,
        soap_by_default_value: input.soap_by_default_value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::cross_origin_opener_policy::CrossOriginOpenerPolicyValue;

    #[test]
    fn round_trip_keeps_every_field() {
        let coop = CrossOriginOpenerPolicy {
            value: CrossOriginOpenerPolicyValue::kNoopenerAllowPopups,
            reporting_endpoint: Some("default".to_owned()),
            report_only_value: CrossOriginOpenerPolicyValue::kSameOrigin,
            report_only_reporting_endpoint: None,
            soap_by_default_value: CrossOriginOpenerPolicyValue::kSameOriginAllowPopups,
        };
        let back =
            cross_origin_opener_policy_from_mojom(cross_origin_opener_policy_to_mojom(&coop));
        assert_eq!(back, coop);
    }
}
