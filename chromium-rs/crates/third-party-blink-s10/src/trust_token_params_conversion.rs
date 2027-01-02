// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/loader/fetch/trust_token_params_conversion.{h,cc}`.
//!
//! The blink `network::mojom::blink::TrustTokenParams` is not generated in
//! `chromium-mojom`, and neither is `blink::SecurityOrigin`. The struct is read
//! through [`BlinkTrustTokenParams`], and an issuer is converted to its origin
//! by the implementation, as `SecurityOrigin::ToUrlOrigin()` does.

use chromium_mojom::services::network::public::mojom::trust_tokens::{
    TrustTokenOperationType, TrustTokenParams, TrustTokenRefreshPolicy, TrustTokenSignRequestData,
};
use chromium_mojom::url::mojom::origin::Origin;
use services_network_s5::public::cpp::optional_trust_token_params::OptionalTrustTokenParams;

/// The fields of `network::mojom::blink::TrustTokenParams` that the conversion
/// reads.
pub trait BlinkTrustTokenParams {
    fn operation(&self) -> TrustTokenOperationType;
    fn refresh_policy(&self) -> TrustTokenRefreshPolicy;
    fn sign_request_data(&self) -> TrustTokenSignRequestData;
    fn include_timestamp_header(&self) -> bool;
    /// `issuer->ToUrlOrigin()` for each issuer, in order.
    fn issuer_origins(&self) -> Vec<Origin>;
    /// The `String`s of `additional_signed_headers`, converted with `Latin1()`.
    fn additional_signed_headers(&self) -> Vec<String>;
    /// `possibly_unsafe_additional_signing_data`, or `None` if the WTF string
    /// is null. Otherwise `Utf8()` of the string.
    fn possibly_unsafe_additional_signing_data(&self) -> Option<String>;
}

/// `blink::ConvertTrustTokenParams`: converts the optional blink struct to the
/// network one. A missing value stays missing.
pub fn convert_trust_token_params<T: BlinkTrustTokenParams>(
    maybe_in: Option<&T>,
) -> OptionalTrustTokenParams {
    let Some(input) = maybe_in else {
        return OptionalTrustTokenParams::from_nullopt();
    };

    let out = TrustTokenParams {
        operation: input.operation(),
        refresh_policy: input.refresh_policy(),
        sign_request_data: input.sign_request_data(),
        include_timestamp_header: input.include_timestamp_header(),
        issuers: input.issuer_origins(),
        additional_signed_headers: input.additional_signed_headers(),
        possibly_unsafe_additional_signing_data: input.possibly_unsafe_additional_signing_data(),
    };
    OptionalTrustTokenParams::from_ptr(Some(Box::new(out)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken;

    /// A fake blink struct with fixed fields.
    struct FakeParams {
        issuers: Vec<Origin>,
        headers: Vec<String>,
        unsafe_data: Option<String>,
    }

    impl BlinkTrustTokenParams for FakeParams {
        fn operation(&self) -> TrustTokenOperationType {
            TrustTokenOperationType::kRedemption
        }
        fn refresh_policy(&self) -> TrustTokenRefreshPolicy {
            TrustTokenRefreshPolicy::kRefresh
        }
        fn sign_request_data(&self) -> TrustTokenSignRequestData {
            TrustTokenSignRequestData::kHeadersOnly
        }
        fn include_timestamp_header(&self) -> bool {
            true
        }
        fn issuer_origins(&self) -> Vec<Origin> {
            self.issuers.clone()
        }
        fn additional_signed_headers(&self) -> Vec<String> {
            self.headers.clone()
        }
        fn possibly_unsafe_additional_signing_data(&self) -> Option<String> {
            self.unsafe_data.clone()
        }
    }

    fn origin(host: &str) -> Origin {
        Origin {
            scheme: "https".to_string(),
            host: host.to_string(),
            port: 443,
            nonce_if_opaque: None::<UnguessableToken>,
        }
    }

    #[test]
    fn missing_input_gives_no_value() {
        let converted = convert_trust_token_params::<FakeParams>(None);
        assert!(!converted.has_value());
    }

    #[test]
    fn fields_are_copied_in_order() {
        let input = FakeParams {
            issuers: vec![origin("issuer-a.test"), origin("issuer-b.test")],
            headers: vec!["x-one".to_string(), "x-two".to_string()],
            unsafe_data: Some("data".to_string()),
        };
        let converted = convert_trust_token_params(Some(&input));
        assert!(converted.has_value());
        let out = converted.value();
        assert_eq!(TrustTokenOperationType::kRedemption, out.operation);
        assert_eq!(TrustTokenRefreshPolicy::kRefresh, out.refresh_policy);
        assert_eq!(
            TrustTokenSignRequestData::kHeadersOnly,
            out.sign_request_data
        );
        assert!(out.include_timestamp_header);
        assert_eq!(
            vec![origin("issuer-a.test"), origin("issuer-b.test")],
            out.issuers
        );
        assert_eq!(
            vec!["x-one".to_string(), "x-two".to_string()],
            out.additional_signed_headers
        );
        assert_eq!(
            Some("data".to_string()),
            out.possibly_unsafe_additional_signing_data
        );
    }

    #[test]
    fn a_null_signing_data_string_stays_unset() {
        let input = FakeParams {
            issuers: Vec::new(),
            headers: Vec::new(),
            unsafe_data: None,
        };
        let converted = convert_trust_token_params(Some(&input));
        assert_eq!(
            None,
            converted.value().possibly_unsafe_additional_signing_data
        );
        assert!(converted.value().issuers.is_empty());
    }
}
