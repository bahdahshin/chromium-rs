// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/security_interstitials/core/ssl_error_options_mask.{h,cc}`.

use net_base_s2::net_error_list::{
    Error, ERR_CERTIFICATE_TRANSPARENCY_REQUIRED, ERR_CERT_AUTHORITY_INVALID,
    ERR_CERT_COMMON_NAME_INVALID, ERR_CERT_CONTAINS_ERRORS, ERR_CERT_DATE_INVALID,
    ERR_CERT_INVALID, ERR_CERT_KNOWN_INTERCEPTION_BLOCKED, ERR_CERT_NAME_CONSTRAINT_VIOLATION,
    ERR_CERT_NON_UNIQUE_NAME, ERR_CERT_NO_REVOCATION_MECHANISM, ERR_CERT_REVOKED,
    ERR_CERT_SELF_SIGNED_LOCAL_NETWORK, ERR_CERT_UNABLE_TO_CHECK_REVOCATION,
    ERR_CERT_VALIDITY_TOO_LONG, ERR_CERT_WEAK_KEY, ERR_CERT_WEAK_SIGNATURE_ALGORITHM,
    ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN,
};

/// `security_interstitials::SSLErrorOptionsMask`: bit flags for the options of
/// an SSL error page.
pub struct SslErrorOptionsMask;

impl SslErrorOptionsMask {
    /// The error UI should support dismissing the error and loading the page.
    /// By default, the errors cannot be overridden via the UI.
    pub const SOFT_OVERRIDE_ENABLED: i32 = 1 << 0;
    /// The user must not be allowed to use a "secret code" to dismiss the error
    /// and load the page, even if the UI does not support it.
    pub const HARD_OVERRIDE_DISABLED: i32 = 1 << 1;
    /// The site has requested strict enforcement of certificate validation,
    /// for example with HTTP Strict-Transport-Security.
    pub const STRICT_ENFORCEMENT: i32 = 1 << 2;
}

/// `IsCertErrorFatal`: whether the error cannot be overridden.
///
/// # Panics
///
/// For a `cert_error` that is not in the list. The C++ has `NOTREACHED()`
/// there.
fn is_cert_error_fatal(cert_error: Error) -> bool {
    match cert_error {
        ERR_CERT_COMMON_NAME_INVALID
        | ERR_CERT_DATE_INVALID
        | ERR_CERT_AUTHORITY_INVALID
        | ERR_CERT_NO_REVOCATION_MECHANISM
        | ERR_CERT_UNABLE_TO_CHECK_REVOCATION
        | ERR_CERT_WEAK_SIGNATURE_ALGORITHM
        | ERR_CERT_NON_UNIQUE_NAME
        | ERR_CERT_WEAK_KEY
        | ERR_CERT_NAME_CONSTRAINT_VIOLATION
        | ERR_CERT_VALIDITY_TOO_LONG
        | ERR_CERTIFICATE_TRANSPARENCY_REQUIRED
        | ERR_CERT_KNOWN_INTERCEPTION_BLOCKED
        | ERR_CERT_SELF_SIGNED_LOCAL_NETWORK => false,
        ERR_CERT_CONTAINS_ERRORS
        | ERR_CERT_REVOKED
        | ERR_CERT_INVALID
        | ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN => true,
        _ => panic!("IsCertErrorFatal: unexpected certificate error {cert_error}"),
    }
}

/// `security_interstitials::CalculateSSLErrorOptionsMask`.
///
/// # Panics
///
/// For a `cert_error` that the C++ does not list, see [`is_cert_error_fatal`].
pub fn calculate_ssl_error_options_mask(
    cert_error: Error,
    hard_override_disabled: bool,
    should_ssl_errors_be_fatal: bool,
) -> i32 {
    let mut options_mask = 0;
    if !is_cert_error_fatal(cert_error) && !hard_override_disabled && !should_ssl_errors_be_fatal {
        options_mask |= SslErrorOptionsMask::SOFT_OVERRIDE_ENABLED;
    }
    if hard_override_disabled {
        options_mask |= SslErrorOptionsMask::HARD_OVERRIDE_DISABLED;
    }
    if should_ssl_errors_be_fatal {
        options_mask |= SslErrorOptionsMask::STRICT_ENFORCEMENT;
    }
    options_mask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_ssl_error_options_mask_test() {
        // Non-overridable cert error.
        let mask =
            calculate_ssl_error_options_mask(ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN, false, false);
        assert_eq!(0, mask);
        let mask =
            calculate_ssl_error_options_mask(ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN, true, false);
        assert_eq!(SslErrorOptionsMask::HARD_OVERRIDE_DISABLED, mask);
        let mask =
            calculate_ssl_error_options_mask(ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN, false, true);
        assert_eq!(SslErrorOptionsMask::STRICT_ENFORCEMENT, mask);
        // Overridable cert error.
        let mask = calculate_ssl_error_options_mask(ERR_CERT_DATE_INVALID, false, false);
        assert_eq!(SslErrorOptionsMask::SOFT_OVERRIDE_ENABLED, mask);
        let mask = calculate_ssl_error_options_mask(ERR_CERT_DATE_INVALID, true, false);
        assert_eq!(SslErrorOptionsMask::HARD_OVERRIDE_DISABLED, mask);
        let mask = calculate_ssl_error_options_mask(ERR_CERT_DATE_INVALID, false, true);
        assert_eq!(SslErrorOptionsMask::STRICT_ENFORCEMENT, mask);
    }

    #[test]
    fn flag_values() {
        assert_eq!(SslErrorOptionsMask::SOFT_OVERRIDE_ENABLED, 1);
        assert_eq!(SslErrorOptionsMask::HARD_OVERRIDE_DISABLED, 2);
        assert_eq!(SslErrorOptionsMask::STRICT_ENFORCEMENT, 4);
    }
}
