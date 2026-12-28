// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cors/cors_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits<CorsErrorStatusDataView, CorsErrorStatus>` has the
//! getters and `Read`. `Read` fails when the issue ID is not a valid
//! `UnguessableToken`, which is a zero token. The C++ then does not fill in the
//! output.

use chromium_base::token::UnguessableToken;
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as WireToken;
use chromium_mojom::services::network::public::mojom::cors::CorsErrorStatus as Wire;
use services_network_s3::cors_error_status::CorsErrorStatus;

/// The getters of `StructTraits<CorsErrorStatusDataView, CorsErrorStatus>`.
pub fn to_mojom(status: &CorsErrorStatus) -> Wire {
    let token = status.issue_id.token();
    Wire {
        cors_error: status.cors_error,
        failed_parameter: status.failed_parameter.clone(),
        resource_address_space: status.resource_address_space,
        inconsistent_address_space: status.inconsistent_address_space,
        has_authorization_covered_by_wildcard_on_preflight: status
            .has_authorization_covered_by_wildcard_on_preflight,
        issue_id: WireToken {
            high: token.high,
            low: token.low,
        },
    }
}

/// `StructTraits<CorsErrorStatusDataView, CorsErrorStatus>::Read`. `None` when
/// the issue ID is zero, as the C++ `Read` returns false.
pub fn from_mojom(data: Wire) -> Option<CorsErrorStatus> {
    let issue_id = UnguessableToken::deserialize(data.issue_id.high, data.issue_id.low)?;
    Some(CorsErrorStatus {
        cors_error: data.cors_error,
        failed_parameter: data.failed_parameter,
        resource_address_space: data.resource_address_space,
        inconsistent_address_space: data.inconsistent_address_space,
        has_authorization_covered_by_wildcard_on_preflight: data
            .has_authorization_covered_by_wildcard_on_preflight,
        issue_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::SystemRandom;
    use chromium_mojom::services::network::public::mojom::cors::CorsError;
    use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;

    #[test]
    fn mojo_round_trip() {
        let mut original = CorsErrorStatus::new(CorsError::kInsecureLocalNetwork);
        original.resource_address_space = IPAddressSpace::kLoopback;
        original.inconsistent_address_space = IPAddressSpace::kLocal;
        original.failed_parameter = "bleep".to_string();
        original.has_authorization_covered_by_wildcard_on_preflight = true;

        let copy = from_mojom(to_mojom(&original));
        assert_eq!(copy.as_ref(), Some(&original));
        let copy = copy.expect("the round trip keeps the issue ID");
        assert_eq!(copy.issue_id, original.issue_id);
        assert_eq!(copy.failed_parameter, "bleep");
        assert!(copy.has_authorization_covered_by_wildcard_on_preflight);
    }

    #[test]
    fn zero_issue_id_is_rejected() {
        let wire = Wire {
            cors_error: CorsError::kInvalidResponse,
            failed_parameter: String::new(),
            resource_address_space: IPAddressSpace::kPublic,
            inconsistent_address_space: IPAddressSpace::kUnknown,
            has_authorization_covered_by_wildcard_on_preflight: false,
            issue_id: WireToken { high: 0, low: 0 },
        };
        assert!(from_mojom(wire).is_none());
    }

    #[test]
    fn random_issue_id_survives_the_round_trip() {
        let original = CorsErrorStatus::new(CorsError::kInvalidResponse);
        let token = UnguessableToken::create(&SystemRandom);
        let mut with_token = original.clone();
        with_token.issue_id = token;
        let copy = from_mojom(to_mojom(&with_token)).expect("a non-zero token is valid");
        assert_eq!(copy.issue_id, token);
    }
}
