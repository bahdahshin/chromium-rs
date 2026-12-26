// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `services/network/public/cpp/cross_origin_embedder_policy.h` and `.cc`.

use chromium_mojom::services::network::public::mojom::cross_origin_embedder_policy::CrossOriginEmbedderPolicyValue;

/// `network::CrossOriginEmbedderPolicy`. It corresponds to
/// `network::mojom::CrossOriginEmbedderPolicy`; see the comments there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrossOriginEmbedderPolicy {
    pub value: CrossOriginEmbedderPolicyValue,
    pub reporting_endpoint: Option<String>,
    pub report_only_value: CrossOriginEmbedderPolicyValue,
    pub report_only_reporting_endpoint: Option<String>,
}

impl CrossOriginEmbedderPolicy {
    /// `explicit CrossOriginEmbedderPolicy(CrossOriginEmbedderPolicyValue)`.
    pub fn from_value(value: CrossOriginEmbedderPolicyValue) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }
}

/// `CompatibleWithCrossOriginIsolated(const CrossOriginEmbedderPolicy&)`.
pub fn compatible_with_cross_origin_isolated_policy(coep: &CrossOriginEmbedderPolicy) -> bool {
    compatible_with_cross_origin_isolated(coep.value)
}

/// `CompatibleWithCrossOriginIsolated(CrossOriginEmbedderPolicyValue)`.
///
/// An embedder policy value is compatible with cross-origin isolation if it is
/// "credentialless" or "require-corp". See
/// <https://html.spec.whatwg.org/C/#compatible-with-cross-origin-isolation>.
pub fn compatible_with_cross_origin_isolated(value: CrossOriginEmbedderPolicyValue) -> bool {
    match value {
        CrossOriginEmbedderPolicyValue::kNone => false,
        CrossOriginEmbedderPolicyValue::kCredentialless
        | CrossOriginEmbedderPolicyValue::kRequireCorp => true,
    }
}
