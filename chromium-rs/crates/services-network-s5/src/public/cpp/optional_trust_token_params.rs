// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/optional_trust_token_params.{h,cc}`.
//!
//! The C++ class holds a nullable `mojom::TrustTokenParamsPtr`. Here it holds
//! an `Option<Box<TrustTokenParams>>`, and cloning copies the parameters.

use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenParams;

/// `network::OptionalTrustTokenParams`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OptionalTrustTokenParams {
    ptr: Option<Box<TrustTokenParams>>,
}

impl OptionalTrustTokenParams {
    /// `OptionalTrustTokenParams()`: empty.
    pub fn new() -> Self {
        Self::default()
    }

    /// `OptionalTrustTokenParams(std::nullopt_t)`: empty.
    pub fn from_nullopt() -> Self {
        Self::default()
    }

    /// `explicit OptionalTrustTokenParams(mojom::TrustTokenParamsPtr)`. A null
    /// pointer gives an empty object.
    pub fn from_ptr(ptr: Option<Box<TrustTokenParams>>) -> Self {
        Self { ptr }
    }

    /// `OptionalTrustTokenParams(const mojom::TrustTokenParams&)`: a copy of
    /// `params`, as `mojo::Clone` makes.
    pub fn from_params(params: &TrustTokenParams) -> Self {
        Self {
            ptr: Some(Box::new(params.clone())),
        }
    }

    /// `has_value()`.
    pub fn has_value(&self) -> bool {
        self.ptr.is_some()
    }

    /// `value()`.
    ///
    /// # Panics
    ///
    /// Panics if the object is empty (the C++ `CHECK`).
    pub fn value(&self) -> &TrustTokenParams {
        match &self.ptr {
            Some(params) => params,
            None => panic!("OptionalTrustTokenParams is empty"),
        }
    }

    /// `value()` (non-const).
    ///
    /// # Panics
    ///
    /// Panics if the object is empty.
    pub fn value_mut(&mut self) -> &mut TrustTokenParams {
        match &mut self.ptr {
            Some(params) => params,
            None => panic!("OptionalTrustTokenParams is empty"),
        }
    }

    /// `as_ptr()`: the pointer, null if the object is empty.
    pub fn as_ptr(&self) -> &Option<Box<TrustTokenParams>> {
        &self.ptr
    }

    /// `as_ptr()` (non-const).
    pub fn as_ptr_mut(&mut self) -> &mut Option<Box<TrustTokenParams>> {
        &mut self.ptr
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::trust_tokens::{
        TrustTokenOperationType, TrustTokenRefreshPolicy, TrustTokenSignRequestData,
    };
    use chromium_mojom::url::mojom::origin::Origin;

    fn nonempty_trust_token_params() -> OptionalTrustTokenParams {
        let params = TrustTokenParams {
            operation: TrustTokenOperationType::kRedemption,
            refresh_policy: TrustTokenRefreshPolicy::kRefresh,
            sign_request_data: TrustTokenSignRequestData::kInclude,
            include_timestamp_header: true,
            // The origin https://issuer.com, as its mojom form.
            issuers: vec![Origin {
                scheme: "https".to_string(),
                host: "issuer.com".to_string(),
                port: 443,
                nonce_if_opaque: None,
            }],
            additional_signed_headers: vec![
                "some_header".to_string(),
                "another_header".to_string(),
            ],
            possibly_unsafe_additional_signing_data: Some(
                "some additional signing data".to_string(),
            ),
        };
        OptionalTrustTokenParams::from_params(&params)
    }

    #[test]
    fn empty() {
        assert_eq!(
            OptionalTrustTokenParams::new(),
            OptionalTrustTokenParams::new()
        );
        assert!(!OptionalTrustTokenParams::new().has_value());
        assert!(!OptionalTrustTokenParams::from_nullopt().has_value());
        assert_eq!(
            OptionalTrustTokenParams::from_nullopt(),
            OptionalTrustTokenParams::new()
        );
        assert_ne!(
            OptionalTrustTokenParams::new(),
            nonempty_trust_token_params()
        );
    }

    #[test]
    fn copy_and_move() {
        let input = nonempty_trust_token_params();
        assert!(input.has_value());
        assert_eq!(input, input.clone());
        let assigned = input.clone();
        assert_eq!(input, assigned);
        let moved = assigned;
        assert_eq!(input, moved);
        let move_assigned = moved;
        assert_eq!(input, move_assigned);
    }

    #[test]
    fn dereference() {
        let input = nonempty_trust_token_params();
        assert_eq!(
            input.value().operation,
            TrustTokenOperationType::kRedemption
        );
        let ptr = input.as_ptr().as_ref().expect("a non-empty pointer");
        assert_eq!(ptr.operation, TrustTokenOperationType::kRedemption);
        assert_eq!(
            input.value().operation,
            TrustTokenOperationType::kRedemption
        );
    }

    #[test]
    #[should_panic]
    fn dereference_empty() {
        let input = OptionalTrustTokenParams::from_nullopt();
        // The C++ test checks for a CHECK failure.
        let _operation = input.value().operation;
    }

    #[test]
    fn dereference_empty_gives_null_pointer() {
        let input = OptionalTrustTokenParams::from_nullopt();
        assert_eq!(input.as_ptr(), &None);
    }
}
