// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/document_isolation_policy_mojom_traits.{h,cc}`.
//!
//! Only `Read` is in the C++ file. As in the COEP traits, the mojom enum
//! values and the strings are already valid, so the read cannot fail.

use chromium_mojom::services::network::public::mojom::document_isolation_policy::DocumentIsolationPolicy as Wire;
use services_network_s6::document_isolation_policy::DocumentIsolationPolicy;

/// The getters of `StructTraits<DocumentIsolationPolicyDataView, DocumentIsolationPolicy>`.
pub fn to_mojom(policy: &DocumentIsolationPolicy) -> Wire {
    Wire {
        value: policy.value,
        reporting_endpoint: policy.reporting_endpoint.clone(),
        report_only_value: policy.report_only_value,
        report_only_reporting_endpoint: policy.report_only_reporting_endpoint.clone(),
    }
}

/// `StructTraits<DocumentIsolationPolicyDataView, DocumentIsolationPolicy>::Read`.
pub fn from_mojom(input: Wire) -> DocumentIsolationPolicy {
    DocumentIsolationPolicy {
        value: input.value,
        reporting_endpoint: input.reporting_endpoint,
        report_only_value: input.report_only_value,
        report_only_reporting_endpoint: input.report_only_reporting_endpoint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::document_isolation_policy::DocumentIsolationPolicyValue;

    #[test]
    fn round_trips_all_fields() {
        let policy = DocumentIsolationPolicy {
            value: DocumentIsolationPolicyValue::kIsolateAndCredentialless,
            reporting_endpoint: None,
            report_only_value: DocumentIsolationPolicyValue::kIsolateAndRequireCorp,
            report_only_reporting_endpoint: Some("dip".to_string()),
        };
        assert_eq!(from_mojom(to_mojom(&policy)), policy);
    }

    #[test]
    fn reads_all_fields() {
        let wire = Wire {
            value: DocumentIsolationPolicyValue::kIsolateAndRequireCorp,
            reporting_endpoint: Some("endpoint".to_string()),
            report_only_value: DocumentIsolationPolicyValue::kNone,
            report_only_reporting_endpoint: None,
        };
        let policy = from_mojom(wire);
        assert_eq!(
            policy.value,
            DocumentIsolationPolicyValue::kIsolateAndRequireCorp
        );
        assert_eq!(policy.reporting_endpoint.as_deref(), Some("endpoint"));
        assert_eq!(
            policy.report_only_value,
            DocumentIsolationPolicyValue::kNone
        );
        assert_eq!(policy.report_only_reporting_endpoint, None);
    }
}
