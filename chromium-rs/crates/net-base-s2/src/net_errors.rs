// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/net_errors.h` and `net/base/net_errors.cc`.
//!
//! The codes themselves are in [`crate::net_error_list`], and are re-exported
//! here as they are in C++ (`net::ERR_FAILED`, `net::OK`).

use chromium_mojom::mojo::public::mojom::base::file_error::FileError;
use net_base_s1::net_error_details::QuicErrorCode;

pub use crate::net_error_list::*;

/// `net::ErrorToString`: the name with the `net::` prefix, such as
/// `net::ERR_FAILED`.
pub fn error_to_string(error: i32) -> String {
    format!("net::{}", error_to_short_string(error))
}

/// `net::ErrorToShortString`: the name without `net::`, such as `ERR_FAILED`.
/// Zero is `OK`. A code that is not in `net_error_list.h` is `ERR_<unknown>`.
pub fn error_to_short_string(error: i32) -> String {
    if error == OK {
        return "OK".to_string();
    }
    let label = NET_ERRORS
        .iter()
        .find(|(_, value)| *value == error)
        .map_or("<unknown>", |(label, _)| label);
    format!("ERR_{label}")
}

/// `net::ExtendedErrorToString`. For `ERR_QUIC_PROTOCOL_ERROR` with a non-zero
/// extended code, the QUIC error name is appended with
/// `quic_error_code_to_string`, which the caller supplies: it is the QUIC
/// library's `QuicErrorCodeToString`.
pub fn extended_error_to_string(
    error: i32,
    extended_error_code: i32,
    quic_error_code_to_string: impl Fn(QuicErrorCode) -> String,
) -> String {
    if error == ERR_QUIC_PROTOCOL_ERROR && extended_error_code != 0 {
        let quic_code = QuicErrorCode(extended_error_code as u32);
        return format!(
            "net::ERR_QUIC_PROTOCOL_ERROR.{}",
            quic_error_code_to_string(quic_code)
        );
    }
    error_to_string(error)
}

/// `net::IsCertificateError`. Certificate errors are the codes from
/// `ERR_CERT_BEGIN` down to `ERR_CERT_END` (exclusive), and
/// `ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN`.
pub fn is_certificate_error(error: i32) -> bool {
    (error <= ERR_CERT_BEGIN && error > ERR_CERT_END)
        || error == ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN
}

/// `net::IsClientCertificateError`. This does not include
/// `ERR_SSL_PROTOCOL_ERROR`, which may also mean a bad client certificate.
pub fn is_client_certificate_error(error: i32) -> bool {
    matches!(
        error,
        ERR_BAD_SSL_CLIENT_AUTH_CERT
            | ERR_SSL_CLIENT_AUTH_PRIVATE_KEY_ACCESS_DENIED
            | ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY
            | ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED
            | ERR_SSL_CLIENT_AUTH_NO_COMMON_ALGORITHMS
    )
}

/// `net::IsHostnameResolutionError`. `ERR_NAME_RESOLUTION_FAILED` is not an
/// input here: it is a `DCHECK` in C++.
pub fn is_hostname_resolution_error(error: i32) -> bool {
    debug_assert_ne!(ERR_NAME_RESOLUTION_FAILED, error);
    error == ERR_NAME_NOT_RESOLVED
}

/// `net::IsRequestBlockedError`.
pub fn is_request_blocked_error(error: i32) -> bool {
    matches!(
        error,
        ERR_BLOCKED_BY_CLIENT
            | ERR_BLOCKED_BY_ADMINISTRATOR
            | ERR_BLOCKED_BY_CSP
            | ERR_BLOCKED_IN_INCOGNITO_BY_ADMINISTRATOR
    )
}

/// `net::IsOkOrDefinedError`: true for `OK` and for every code in
/// `net_error_list.h`.
pub fn is_ok_or_defined_error(error: i32) -> bool {
    error == OK || NET_ERRORS.iter().any(|(_, value)| *value == error)
}

/// `net::FileErrorToNetError`. The file error type is the Mojo `FileError`,
/// which has the same values as `base::File::Error`.
pub fn file_error_to_net_error(file_error: FileError) -> Error {
    match file_error {
        FileError::OK => OK,
        FileError::EXISTS => ERR_FILE_EXISTS,
        FileError::NOT_FOUND => ERR_FILE_NOT_FOUND,
        FileError::ACCESS_DENIED => ERR_ACCESS_DENIED,
        FileError::NO_MEMORY => ERR_OUT_OF_MEMORY,
        FileError::NO_SPACE => ERR_FILE_NO_SPACE,
        FileError::INVALID_OPERATION => ERR_INVALID_ARGUMENT,
        FileError::ABORT => ERR_ABORTED,
        FileError::INVALID_URL => ERR_INVALID_URL,
        FileError::TOO_MANY_OPENED => ERR_INSUFFICIENT_RESOURCES,
        FileError::SECURITY => ERR_ACCESS_DENIED,
        // No good mappings for these, so they fall through to a generic failure.
        FileError::NOT_A_DIRECTORY
        | FileError::NOT_A_FILE
        | FileError::NOT_EMPTY
        | FileError::IO
        | FileError::IN_USE
        | FileError::FAILED => ERR_FAILED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_certificate_error() {
        // Positive tests.
        assert!(super::is_certificate_error(ERR_CERT_AUTHORITY_INVALID));
        assert!(super::is_certificate_error(ERR_CERT_COMMON_NAME_INVALID));
        assert!(super::is_certificate_error(ERR_CERT_CONTAINS_ERRORS));
        assert!(super::is_certificate_error(ERR_CERT_DATE_INVALID));
        assert!(super::is_certificate_error(
            ERR_CERTIFICATE_TRANSPARENCY_REQUIRED
        ));
        assert!(super::is_certificate_error(ERR_CERT_INVALID));
        assert!(super::is_certificate_error(
            ERR_CERT_NAME_CONSTRAINT_VIOLATION
        ));
        assert!(super::is_certificate_error(ERR_CERT_NON_UNIQUE_NAME));
        assert!(super::is_certificate_error(
            ERR_CERT_NO_REVOCATION_MECHANISM
        ));
        assert!(super::is_certificate_error(ERR_CERT_REVOKED));
        assert!(super::is_certificate_error(
            ERR_CERT_UNABLE_TO_CHECK_REVOCATION
        ));
        assert!(super::is_certificate_error(ERR_CERT_VALIDITY_TOO_LONG));
        assert!(super::is_certificate_error(ERR_CERT_WEAK_KEY));
        assert!(super::is_certificate_error(
            ERR_CERT_WEAK_SIGNATURE_ALGORITHM
        ));
        assert!(super::is_certificate_error(
            ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN
        ));
        assert!(super::is_certificate_error(
            ERR_CERT_KNOWN_INTERCEPTION_BLOCKED
        ));
        assert!(super::is_certificate_error(
            ERR_CERT_SELF_SIGNED_LOCAL_NETWORK
        ));

        // Negative tests.
        assert!(!super::is_certificate_error(ERR_SSL_PROTOCOL_ERROR));
        assert!(!super::is_certificate_error(ERR_SSL_KEY_USAGE_INCOMPATIBLE));
        assert!(!super::is_certificate_error(
            ERR_SSL_CLIENT_AUTH_PRIVATE_KEY_ACCESS_DENIED
        ));
        assert!(!super::is_certificate_error(ERR_QUIC_CERT_ROOT_NOT_KNOWN));
        assert!(!super::is_certificate_error(
            ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY
        ));
        assert!(!super::is_certificate_error(ERR_FAILED));
        assert!(!super::is_certificate_error(OK));

        // Fails whenever ERR_CERT_END changes, so that the test is updated.
        assert_eq!(ERR_CERT_END, -220);
    }

    #[test]
    fn is_client_certificate_error() {
        // Positive tests.
        assert!(super::is_client_certificate_error(
            ERR_BAD_SSL_CLIENT_AUTH_CERT
        ));
        assert!(super::is_client_certificate_error(
            ERR_SSL_CLIENT_AUTH_PRIVATE_KEY_ACCESS_DENIED
        ));
        assert!(super::is_client_certificate_error(
            ERR_SSL_CLIENT_AUTH_CERT_NO_PRIVATE_KEY
        ));
        assert!(super::is_client_certificate_error(
            ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED
        ));
        assert!(super::is_client_certificate_error(
            ERR_SSL_CLIENT_AUTH_NO_COMMON_ALGORITHMS
        ));

        // Negative tests.
        assert!(!super::is_client_certificate_error(ERR_CERT_REVOKED));
        assert!(!super::is_client_certificate_error(ERR_SSL_PROTOCOL_ERROR));
        assert!(!super::is_client_certificate_error(ERR_CERT_WEAK_KEY));
    }

    #[test]
    fn is_ok_or_defined_error() {
        assert!(super::is_ok_or_defined_error(OK));
        for (_, value) in NET_ERRORS {
            assert!(super::is_ok_or_defined_error(*value));
        }

        // Error -813 was removed and is not defined.
        assert!(!super::is_ok_or_defined_error(-813));
    }

    #[test]
    fn error_to_short_string_names() {
        assert_eq!(error_to_short_string(OK), "OK");
        assert_eq!(error_to_short_string(ERR_FAILED), "ERR_FAILED");
        assert_eq!(error_to_string(ERR_FAILED), "net::ERR_FAILED");
        assert_eq!(error_to_short_string(-813), "ERR_<unknown>");
    }

    #[test]
    fn file_error_to_net_error_maps() {
        assert_eq!(file_error_to_net_error(FileError::OK), OK);
        assert_eq!(
            file_error_to_net_error(FileError::NOT_FOUND),
            ERR_FILE_NOT_FOUND
        );
        assert_eq!(
            file_error_to_net_error(FileError::SECURITY),
            ERR_ACCESS_DENIED
        );
        assert_eq!(file_error_to_net_error(FileError::IO), ERR_FAILED);
    }
}
