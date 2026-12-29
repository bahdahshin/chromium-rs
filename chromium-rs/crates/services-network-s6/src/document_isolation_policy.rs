// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/document_isolation_policy.{h,cc}`.

use chromium_mojom::services::network::public::mojom::document_isolation_policy::DocumentIsolationPolicyValue;

/// `network::DocumentIsolationPolicy`: the parsed `Document-Isolation-Policy`
/// header. See the comments of `network.mojom.DocumentIsolationPolicy`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentIsolationPolicy {
    pub value: DocumentIsolationPolicyValue,
    pub reporting_endpoint: Option<String>,
    pub report_only_value: DocumentIsolationPolicyValue,
    pub report_only_reporting_endpoint: Option<String>,
}

impl Default for DocumentIsolationPolicy {
    /// The C++ default constructor: `kNone` for both values, and no endpoints.
    fn default() -> Self {
        Self {
            value: DocumentIsolationPolicyValue::kNone,
            reporting_endpoint: None,
            report_only_value: DocumentIsolationPolicyValue::kNone,
            report_only_reporting_endpoint: None,
        }
    }
}

impl From<DocumentIsolationPolicyValue> for DocumentIsolationPolicy {
    /// The C++ `explicit` constructor from a value. It sets `value` only.
    fn from(value: DocumentIsolationPolicyValue) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }
}

/// `network::DIPCompatibleWithCrossOriginIsolated` for a whole policy.
pub fn dip_compatible_with_cross_origin_isolated_policy(dip: &DocumentIsolationPolicy) -> bool {
    dip_compatible_with_cross_origin_isolated(dip.value)
}

/// `network::DIPCompatibleWithCrossOriginIsolated` for a value.
pub fn dip_compatible_with_cross_origin_isolated(value: DocumentIsolationPolicyValue) -> bool {
    match value {
        DocumentIsolationPolicyValue::kNone => false,
        DocumentIsolationPolicyValue::kIsolateAndCredentialless
        | DocumentIsolationPolicyValue::kIsolateAndRequireCorp => true,
    }
}
