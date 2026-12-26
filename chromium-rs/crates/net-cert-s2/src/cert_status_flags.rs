// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/cert_status_flags.h`, `net/cert/cert_status_flags.cc` and
//! the flag list `net/cert/cert_status_flags_list.h`.

pub use net_ssl_s1::cert_status_flags::CertStatus;

use net_base_s2::net_error_list::{
    ERR_CERTIFICATE_TRANSPARENCY_REQUIRED, ERR_CERT_AUTHORITY_INVALID,
    ERR_CERT_COMMON_NAME_INVALID, ERR_CERT_DATE_INVALID, ERR_CERT_INVALID,
    ERR_CERT_KNOWN_INTERCEPTION_BLOCKED, ERR_CERT_NAME_CONSTRAINT_VIOLATION,
    ERR_CERT_NON_UNIQUE_NAME, ERR_CERT_NO_REVOCATION_MECHANISM, ERR_CERT_REVOKED,
    ERR_CERT_SELF_SIGNED_LOCAL_NETWORK, ERR_CERT_UNABLE_TO_CHECK_REVOCATION,
    ERR_CERT_VALIDITY_TOO_LONG, ERR_CERT_WEAK_KEY, ERR_CERT_WEAK_SIGNATURE_ALGORITHM, ERR_FAILED,
    ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN,
};

// The flags of `cert_status_flags_list.h`, in the same order.
pub const CERT_STATUS_COMMON_NAME_INVALID: CertStatus = 1 << 0;
pub const CERT_STATUS_DATE_INVALID: CertStatus = 1 << 1;
pub const CERT_STATUS_AUTHORITY_INVALID: CertStatus = 1 << 2;
pub const CERT_STATUS_NO_REVOCATION_MECHANISM: CertStatus = 1 << 4;
pub const CERT_STATUS_UNABLE_TO_CHECK_REVOCATION: CertStatus = 1 << 5;
pub const CERT_STATUS_REVOKED: CertStatus = 1 << 6;
pub const CERT_STATUS_INVALID: CertStatus = 1 << 7;
pub const CERT_STATUS_WEAK_SIGNATURE_ALGORITHM: CertStatus = 1 << 8;
pub const CERT_STATUS_NON_UNIQUE_NAME: CertStatus = 1 << 10;
pub const CERT_STATUS_WEAK_KEY: CertStatus = 1 << 11;
pub const CERT_STATUS_PINNED_KEY_MISSING: CertStatus = 1 << 13;
pub const CERT_STATUS_NAME_CONSTRAINT_VIOLATION: CertStatus = 1 << 14;
pub const CERT_STATUS_VALIDITY_TOO_LONG: CertStatus = 1 << 15;
pub const CERT_STATUS_IS_EV: CertStatus = 1 << 16;
pub const CERT_STATUS_REV_CHECKING_ENABLED: CertStatus = 1 << 17;
pub const CERT_STATUS_SHA1_SIGNATURE_PRESENT: CertStatus = 1 << 19;
pub const CERT_STATUS_KNOWN_INTERCEPTION_DETECTED: CertStatus = 1 << 21;
pub const CERT_STATUS_IS_QWAC: CertStatus = 1 << 22;
pub const CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED: CertStatus = 1 << 24;
pub const CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED: CertStatus = 1 << 26;
pub const CERT_STATUS_SELF_SIGNED_LOCAL_NETWORK: CertStatus = 1 << 28;

/// The union of the error flags, `CERT_STATUS_ALL_ERRORS` in C++.
pub const CERT_STATUS_ALL_ERRORS: CertStatus = 0xFF00_FFFF;

/// Returns true if `status` has an error flag, `IsCertStatusError` in C++.
pub fn is_cert_status_error(status: CertStatus) -> bool {
    (CERT_STATUS_ALL_ERRORS & status) != 0
}

/// Maps a certificate status to the most serious net error, as
/// `MapCertStatusToNetError` in C++.
///
/// The C++ code reaches `NOTREACHED()` when no error flag is set. Here that
/// case returns `ERR_FAILED`, so the result is always defined.
pub fn map_cert_status_to_net_error(cert_status: CertStatus) -> i32 {
    // A certificate may have several errors. The most serious one is reported.
    // Unrecoverable errors.
    if cert_status & CERT_STATUS_INVALID != 0 {
        return ERR_CERT_INVALID;
    }
    if cert_status & CERT_STATUS_PINNED_KEY_MISSING != 0 {
        return ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN;
    }
    // Potentially recoverable errors.
    if cert_status & CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED != 0 {
        return ERR_CERT_KNOWN_INTERCEPTION_BLOCKED;
    }
    if cert_status & CERT_STATUS_REVOKED != 0 {
        return ERR_CERT_REVOKED;
    }
    if cert_status & CERT_STATUS_AUTHORITY_INVALID != 0
        && cert_status & CERT_STATUS_SELF_SIGNED_LOCAL_NETWORK == 0
    {
        return ERR_CERT_AUTHORITY_INVALID;
    }
    if cert_status & CERT_STATUS_COMMON_NAME_INVALID != 0 {
        return ERR_CERT_COMMON_NAME_INVALID;
    }
    if cert_status & CERT_STATUS_SELF_SIGNED_LOCAL_NETWORK != 0 {
        return ERR_CERT_SELF_SIGNED_LOCAL_NETWORK;
    }
    if cert_status & CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED != 0 {
        return ERR_CERTIFICATE_TRANSPARENCY_REQUIRED;
    }
    if cert_status & CERT_STATUS_NAME_CONSTRAINT_VIOLATION != 0 {
        return ERR_CERT_NAME_CONSTRAINT_VIOLATION;
    }
    if cert_status & CERT_STATUS_WEAK_SIGNATURE_ALGORITHM != 0 {
        return ERR_CERT_WEAK_SIGNATURE_ALGORITHM;
    }
    if cert_status & CERT_STATUS_WEAK_KEY != 0 {
        return ERR_CERT_WEAK_KEY;
    }
    if cert_status & CERT_STATUS_DATE_INVALID != 0 {
        return ERR_CERT_DATE_INVALID;
    }
    if cert_status & CERT_STATUS_VALIDITY_TOO_LONG != 0 {
        return ERR_CERT_VALIDITY_TOO_LONG;
    }
    if cert_status & CERT_STATUS_NON_UNIQUE_NAME != 0 {
        return ERR_CERT_NON_UNIQUE_NAME;
    }
    if cert_status & CERT_STATUS_UNABLE_TO_CHECK_REVOCATION != 0 {
        return ERR_CERT_UNABLE_TO_CHECK_REVOCATION;
    }
    if cert_status & CERT_STATUS_NO_REVOCATION_MECHANISM != 0 {
        return ERR_CERT_NO_REVOCATION_MECHANISM;
    }
    // Unknown status. C++ reaches NOTREACHED() here. A status of 0 is not
    // expected to reach this point.
    ERR_FAILED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_values() {
        assert_eq!(CERT_STATUS_COMMON_NAME_INVALID, 1);
        assert_eq!(CERT_STATUS_SELF_SIGNED_LOCAL_NETWORK, 1 << 28);
        assert_eq!(CERT_STATUS_ALL_ERRORS, 0xFF00_FFFF);
    }

    #[test]
    fn is_error() {
        assert!(!is_cert_status_error(0));
        // IS_EV is not an error.
        assert!(!is_cert_status_error(CERT_STATUS_IS_EV));
        assert!(is_cert_status_error(CERT_STATUS_REVOKED));
    }

    #[test]
    fn map_most_serious_first() {
        assert_eq!(
            map_cert_status_to_net_error(CERT_STATUS_REVOKED | CERT_STATUS_DATE_INVALID),
            ERR_CERT_REVOKED
        );
        assert_eq!(
            map_cert_status_to_net_error(CERT_STATUS_INVALID | CERT_STATUS_REVOKED),
            ERR_CERT_INVALID
        );
        assert_eq!(
            map_cert_status_to_net_error(CERT_STATUS_PINNED_KEY_MISSING),
            ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN
        );
    }

    #[test]
    fn authority_invalid_is_skipped_for_self_signed_local_network() {
        assert_eq!(
            map_cert_status_to_net_error(
                CERT_STATUS_AUTHORITY_INVALID | CERT_STATUS_SELF_SIGNED_LOCAL_NETWORK
            ),
            ERR_CERT_SELF_SIGNED_LOCAL_NETWORK
        );
        assert_eq!(
            map_cert_status_to_net_error(CERT_STATUS_AUTHORITY_INVALID),
            ERR_CERT_AUTHORITY_INVALID
        );
    }

    #[test]
    fn no_error_flag_gives_failed() {
        assert_eq!(map_cert_status_to_net_error(0), ERR_FAILED);
    }
}
