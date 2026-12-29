// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/local_network_access_check_result.{h,cc}`.

use chromium_mojom::services::network::public::mojom::cors::CorsError;
use std::fmt;

/// C++ `LocalNetworkAccessCheckResult`. The discriminants are kept because
/// they are used for UMA histograms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum LocalNetworkAccessCheckResult {
    /// Request is allowed because it is missing a client security state.
    kAllowedMissingClientSecurityState = 0,
    /// Not a private network request: the resource address space is no less
    /// public than the client's.
    kAllowedNoLessPublic = 1,
    /// Private network request: allowed because policy is `kAllow`.
    kAllowedByPolicyAllow = 2,
    /// Private network request: allowed because policy is `kWarn`.
    kAllowedByPolicyWarn = 3,
    /// URL loader options include `kURLLoadOptionBlockLocalRequest` and the
    /// resource address space is not `kPublic`.
    kBlockedByLoadOption = 4,
    /// Private network request: blocked because policy is `kBlock`.
    kBlockedByPolicyBlock = 5,
    /// Request connected to two different IP address spaces for the same
    /// response.
    kBlockedByInconsistentIpAddressSpace = 11,
    /// Private network request: allowed because same origin.
    kAllowedPotentiallyTrustworthySameOrigin = 12,
    /// Local network access request: blocked unless user grants permission.
    kLNAPermissionRequired = 13,
    /// Local network access request: allowed with warning in devtools.
    kLNAAllowedByPolicyWarn = 14,
    /// Request carries a `target_ip_address_space` that did not match the ip
    /// address that served the request.
    kBlockedByRequiredIpAddressSpaceMismatch = 15,
}

impl LocalNetworkAccessCheckResult {
    /// C++ `kMaxValue`, required for UMA histogram logging.
    pub const kMaxValue: Self = Self::kBlockedByRequiredIpAddressSpaceMismatch;
}

/// C++ `LocalNetworkAccessCheckResultToStringPiece`.
pub fn LocalNetworkAccessCheckResultToStringPiece(
    result: LocalNetworkAccessCheckResult,
) -> &'static str {
    use LocalNetworkAccessCheckResult as Result;
    match result {
        Result::kAllowedMissingClientSecurityState => "allowed-missing-client-security-state",
        Result::kAllowedNoLessPublic => "allowed-no-less-public",
        Result::kAllowedByPolicyAllow => "allowed-by-policy-allow",
        Result::kAllowedByPolicyWarn => "allowed-by-policy-warn",
        Result::kBlockedByLoadOption => "blocked-by-load-option",
        Result::kBlockedByPolicyBlock => "insecure-local-network",
        Result::kBlockedByInconsistentIpAddressSpace => "blocked-by-inconsistent-ip-address-space",
        Result::kAllowedPotentiallyTrustworthySameOrigin => {
            "allowed-potentially-trustworthy-same-origin"
        }
        Result::kLNAPermissionRequired => "lna-permission-required",
        Result::kLNAAllowedByPolicyWarn => "lna-allowed-by-policy-warn",
        Result::kBlockedByRequiredIpAddressSpaceMismatch => {
            "blocked-by-required-ip-address-space-mismatch"
        }
    }
}

/// C++ `operator<<` for `LocalNetworkAccessCheckResult`.
impl fmt::Display for LocalNetworkAccessCheckResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(LocalNetworkAccessCheckResultToStringPiece(*self))
    }
}

/// C++ `LocalNetworkAccessCheckResultToCorsError`.
pub fn LocalNetworkAccessCheckResultToCorsError(
    result: LocalNetworkAccessCheckResult,
) -> Option<CorsError> {
    use LocalNetworkAccessCheckResult as Result;
    match result {
        Result::kAllowedMissingClientSecurityState
        | Result::kAllowedNoLessPublic
        | Result::kAllowedByPolicyAllow
        | Result::kAllowedByPolicyWarn
        | Result::kAllowedPotentiallyTrustworthySameOrigin
        | Result::kLNAAllowedByPolicyWarn => None,
        // The C++ comment says this error does not fit well, but it is kept.
        Result::kBlockedByLoadOption | Result::kBlockedByPolicyBlock => {
            Some(CorsError::kInsecureLocalNetwork)
        }
        Result::kBlockedByInconsistentIpAddressSpace
        | Result::kBlockedByRequiredIpAddressSpaceMismatch => {
            Some(CorsError::kInvalidLocalNetworkAccess)
        }
        Result::kLNAPermissionRequired => Some(CorsError::kLocalNetworkAccessPermissionDenied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_match_cpp() {
        assert_eq!(
            LocalNetworkAccessCheckResultToStringPiece(
                LocalNetworkAccessCheckResult::kBlockedByPolicyBlock
            ),
            "insecure-local-network"
        );
        assert_eq!(
            LocalNetworkAccessCheckResult::kLNAPermissionRequired.to_string(),
            "lna-permission-required"
        );
    }

    #[test]
    fn cors_error_mapping() {
        assert_eq!(
            LocalNetworkAccessCheckResultToCorsError(
                LocalNetworkAccessCheckResult::kAllowedNoLessPublic
            ),
            None
        );
        assert_eq!(
            LocalNetworkAccessCheckResultToCorsError(
                LocalNetworkAccessCheckResult::kBlockedByLoadOption
            ),
            Some(CorsError::kInsecureLocalNetwork)
        );
        assert_eq!(
            LocalNetworkAccessCheckResultToCorsError(
                LocalNetworkAccessCheckResult::kBlockedByInconsistentIpAddressSpace
            ),
            Some(CorsError::kInvalidLocalNetworkAccess)
        );
        assert_eq!(
            LocalNetworkAccessCheckResultToCorsError(
                LocalNetworkAccessCheckResult::kLNAPermissionRequired
            ),
            Some(CorsError::kLocalNetworkAccessPermissionDenied)
        );
    }
}
