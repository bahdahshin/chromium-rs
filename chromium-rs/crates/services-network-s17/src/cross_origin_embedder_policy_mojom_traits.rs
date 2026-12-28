// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cross_origin_embedder_policy_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits` has getters and a `Read`. The Rust types have the
//! same four fields as the mojom struct, so the getters are the field reads.
//! `Read` cannot fail here: the enum values are already checked by the mojom
//! type, and the strings are valid UTF-8.

use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicy as Wire;
use services_network_s3::cross_origin_embedder_policy::CrossOriginEmbedderPolicy;

/// The getters of `StructTraits<CrossOriginEmbedderPolicyDataView, ...>`.
pub fn to_mojom(coep: &CrossOriginEmbedderPolicy) -> Wire {
    Wire {
        value: coep.value,
        reporting_endpoint: coep.reporting_endpoint.clone(),
        report_only_value: coep.report_only_value,
        report_only_reporting_endpoint: coep.report_only_reporting_endpoint.clone(),
    }
}

/// `StructTraits<CrossOriginEmbedderPolicyDataView, ...>::Read`.
pub fn from_mojom(input: Wire) -> CrossOriginEmbedderPolicy {
    CrossOriginEmbedderPolicy {
        value: input.value,
        reporting_endpoint: input.reporting_endpoint,
        report_only_value: input.report_only_value,
        report_only_reporting_endpoint: input.report_only_reporting_endpoint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicyValue;

    #[test]
    fn round_trips_all_fields() {
        let coep = CrossOriginEmbedderPolicy {
            value: CrossOriginEmbedderPolicyValue::kRequireCorp,
            reporting_endpoint: Some("default".to_string()),
            report_only_value: CrossOriginEmbedderPolicyValue::kCredentialless,
            report_only_reporting_endpoint: None,
        };
        assert_eq!(from_mojom(to_mojom(&coep)), coep);
    }
}
