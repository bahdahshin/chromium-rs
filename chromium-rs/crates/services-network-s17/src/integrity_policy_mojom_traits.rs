// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/integrity_policy_mojom_traits.{h,cc}`.
//!
//! `Read` copies the four lists. Each list is valid in its mojom type, so the
//! C++ failure cases do not happen here.

use chromium_mojom::services::network::public::mojom::integrity_policy::IntegrityPolicy as Wire;
use services_network_s6::integrity_policy::IntegrityPolicy;

/// The getters of `StructTraits<IntegrityPolicyDataView, IntegrityPolicy>`.
pub fn to_mojom(policy: &IntegrityPolicy) -> Wire {
    Wire {
        blocked_destinations: policy.blocked_destinations.clone(),
        sources: policy.sources.clone(),
        endpoints: policy.endpoints.clone(),
        parsing_errors: policy.parsing_errors.clone(),
    }
}

/// `StructTraits<IntegrityPolicyDataView, IntegrityPolicy>::Read`.
pub fn from_mojom(data: Wire) -> IntegrityPolicy {
    IntegrityPolicy {
        blocked_destinations: data.blocked_destinations,
        sources: data.sources,
        endpoints: data.endpoints,
        parsing_errors: data.parsing_errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_empty_policy() {
        let policy = from_mojom(Wire {
            blocked_destinations: Vec::new(),
            sources: Vec::new(),
            endpoints: Vec::new(),
            parsing_errors: Vec::new(),
        });
        assert!(policy.blocked_destinations.is_empty());
        assert!(policy.sources.is_empty());
        assert!(policy.endpoints.is_empty());
        assert!(policy.parsing_errors.is_empty());
    }
}
