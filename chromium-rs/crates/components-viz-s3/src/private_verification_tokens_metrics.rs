// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/private_verification_tokens/common/private_verification_tokens_metrics.h`.

#![allow(non_camel_case_types)]

/// `kFeatureActiveHistogram`.
pub const FEATURE_ACTIVE_HISTOGRAM: &str = "Security.PrivateVerificationTokens.FeatureActive";
/// `kEmptyCacheHistogram`.
pub const EMPTY_CACHE_HISTOGRAM: &str = "Security.PrivateVerificationTokens.EmptyCache";
/// `kTokenParsingResultHistogram`.
pub const TOKEN_PARSING_RESULT_HISTOGRAM: &str =
    "Security.PrivateVerificationTokens.TokenParsingResult";
/// `kFetchSetupResultHistogram`.
pub const FETCH_SETUP_RESULT_HISTOGRAM: &str =
    "Security.PrivateVerificationTokens.FetchSetupResult";
/// `kTokenFetchTimeHistogram`.
pub const TOKEN_FETCH_TIME_HISTOGRAM: &str = "Security.PrivateVerificationTokens.TokenFetchTime";
/// `kTokenAttachTimeHistogram`.
pub const TOKEN_ATTACH_TIME_HISTOGRAM: &str = "Security.PrivateVerificationTokens.TokenAttachTime";
/// `kRedemptionLimitHitHistogram`.
pub const REDEMPTION_LIMIT_HIT_HISTOGRAM: &str =
    "Security.PrivateVerificationTokens.RedemptionLimitHit";

/// `PrivateVerificationTokensFetchSetupResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivateVerificationTokensFetchSetupResult {
    kSuccess = 0,
    kInvalidVersion = 1,
    kFetcherInitFailed = 2,
}

impl PrivateVerificationTokensFetchSetupResult {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kFetcherInitFailed;
}

/// `PrivateVerificationTokensTokenParsingResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivateVerificationTokensTokenParsingResult {
    kSuccess = 0,
    kNetError = 1,
    kNullResponse = 2,
    kInvalidBatchSize = 3,
    kInvalidBucketCount = 4,
    kClientRequestGenerationFailed = 5,
    kAlreadyFinalized = 6,
    kInvalidResponseBodyLength = 7,
    kClientFinalizeFailed = 8,
}

impl PrivateVerificationTokensTokenParsingResult {
    /// `kMaxValue`.
    pub const K_MAX_VALUE: Self = Self::kClientFinalizeFailed;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names_match_the_header() {
        assert_eq!(
            FEATURE_ACTIVE_HISTOGRAM,
            "Security.PrivateVerificationTokens.FeatureActive"
        );
        assert_eq!(
            EMPTY_CACHE_HISTOGRAM,
            "Security.PrivateVerificationTokens.EmptyCache"
        );
        assert_eq!(
            TOKEN_PARSING_RESULT_HISTOGRAM,
            "Security.PrivateVerificationTokens.TokenParsingResult"
        );
        assert_eq!(
            FETCH_SETUP_RESULT_HISTOGRAM,
            "Security.PrivateVerificationTokens.FetchSetupResult"
        );
        assert_eq!(
            TOKEN_FETCH_TIME_HISTOGRAM,
            "Security.PrivateVerificationTokens.TokenFetchTime"
        );
        assert_eq!(
            TOKEN_ATTACH_TIME_HISTOGRAM,
            "Security.PrivateVerificationTokens.TokenAttachTime"
        );
        assert_eq!(
            REDEMPTION_LIMIT_HIT_HISTOGRAM,
            "Security.PrivateVerificationTokens.RedemptionLimitHit"
        );
    }

    #[test]
    fn enum_values_and_max_values_match_the_header() {
        assert_eq!(
            PrivateVerificationTokensFetchSetupResult::kSuccess as i32,
            0
        );
        assert_eq!(
            PrivateVerificationTokensFetchSetupResult::K_MAX_VALUE as i32,
            2
        );
        assert_eq!(
            PrivateVerificationTokensTokenParsingResult::kInvalidBucketCount as i32,
            4
        );
        assert_eq!(
            PrivateVerificationTokensTokenParsingResult::K_MAX_VALUE as i32,
            8
        );
    }
}
