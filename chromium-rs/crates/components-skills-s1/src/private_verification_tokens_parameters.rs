// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_verification_tokens/common/private_verification_tokens_parameters.h`
//! and `.cc`.

/// `private_verification_tokens::PrivateVerificationTokensParameters`: the
/// limits and sizes of one protocol version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrivateVerificationTokensParameters {
    /// Minimum acceptable batch size.
    pub min_batch_size: i32,
    /// Maximum acceptable batch size.
    pub max_batch_size: i32,
    /// Limit for maximum number of redeemers.
    pub max_number_of_redeemers: i32,
    /// Number of metadata buckets.
    pub num_buckets: u8,
    /// Size of a single serialized token request in bytes.
    pub single_request_size: usize,
    /// Size of the blinded token request in bytes.
    pub blinded_request_size: usize,
    /// Maximum size of a token response body in bytes. The C++ comment gives
    /// the layout of a response for one token (355 bytes), and a batch of 20
    /// tokens (7100 bytes) fits in the 7 * 1024 limit.
    pub max_response_body_size: usize,
    pub max_distinct_issuers_per_session: usize,
}

impl PrivateVerificationTokensParameters {
    /// `kAthmTokenType`: the token type of the ATHM (anonymous tokens with
    /// private metadata) protocol.
    pub const ATHM_TOKEN_TYPE: u16 = 0xC07E;
}

/// `GetParametersForVersion`: the parameters of the protocol `version`, or
/// `None` for an unknown version.
pub fn get_parameters_for_version(version: u32) -> Option<PrivateVerificationTokensParameters> {
    if version == 1 {
        return Some(PrivateVerificationTokensParameters {
            min_batch_size: 2,
            max_batch_size: 20,
            max_number_of_redeemers: 2,
            num_buckets: 2,
            single_request_size: 36,
            blinded_request_size: 33,
            max_response_body_size: 7 * 1024,
            max_distinct_issuers_per_session: 2,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_parameters_for_version_1() {
        let params = get_parameters_for_version(1);
        assert!(params.is_some());
        let params = params.unwrap_or_default();
        assert_eq!(params.min_batch_size, 2);
        assert_eq!(params.max_batch_size, 20);
        assert_eq!(params.max_number_of_redeemers, 2);
        assert_eq!(params.num_buckets, 2);
        assert_eq!(params.single_request_size, 36);
        assert_eq!(params.blinded_request_size, 33);
        assert_eq!(params.max_response_body_size, /* 7 * 1024 = */ 7168);
        assert_eq!(params.max_distinct_issuers_per_session, 2);
    }

    #[test]
    fn get_parameters_for_unknown_version() {
        assert_eq!(get_parameters_for_version(2), None);
    }

    #[test]
    fn athm_token_type() {
        assert_eq!(PrivateVerificationTokensParameters::ATHM_TOKEN_TYPE, 0xC07E);
    }
}
