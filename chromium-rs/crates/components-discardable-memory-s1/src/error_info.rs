// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/ssl_errors/error_info.{h,cc}`.
//!
//! The messages come from the string resources (`IDS_...`), which get their
//! numbers at build time, so they are the [`StringId`] enum here, and their text
//! comes from [`ErrorInfoEnvironment`]. The same trait gives the clock, the
//! message formatter (ICU) and `BUILDFLAG(CHROME_ROOT_STORE_SUPPORTED)`.

use chromium_base::escape::escape_for_html;
use chromium_base::time::{Clock, Time};
use net_base_s2::net_error_list::{
    Error, ERR_CERTIFICATE_TRANSPARENCY_REQUIRED, ERR_CERT_AUTHORITY_INVALID,
    ERR_CERT_COMMON_NAME_INVALID, ERR_CERT_CONTAINS_ERRORS, ERR_CERT_DATE_INVALID,
    ERR_CERT_INVALID, ERR_CERT_KNOWN_INTERCEPTION_BLOCKED, ERR_CERT_NAME_CONSTRAINT_VIOLATION,
    ERR_CERT_NON_UNIQUE_NAME, ERR_CERT_NO_REVOCATION_MECHANISM, ERR_CERT_REVOKED,
    ERR_CERT_SELF_SIGNED_LOCAL_NETWORK, ERR_CERT_UNABLE_TO_CHECK_REVOCATION,
    ERR_CERT_VALIDITY_TOO_LONG, ERR_CERT_WEAK_KEY, ERR_CERT_WEAK_SIGNATURE_ALGORITHM,
    ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN,
};
use net_cert_s2::cert_status_flags::{
    CertStatus, CERT_STATUS_AUTHORITY_INVALID, CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED,
    CERT_STATUS_COMMON_NAME_INVALID, CERT_STATUS_DATE_INVALID, CERT_STATUS_INVALID,
    CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED, CERT_STATUS_NAME_CONSTRAINT_VIOLATION,
    CERT_STATUS_NON_UNIQUE_NAME, CERT_STATUS_NO_REVOCATION_MECHANISM, CERT_STATUS_REVOKED,
    CERT_STATUS_UNABLE_TO_CHECK_REVOCATION, CERT_STATUS_VALIDITY_TOO_LONG, CERT_STATUS_WEAK_KEY,
    CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
};
use net_ssl_s1::x509_certificate::X509Certificate;
use url_s2::gurl::GURL;

/// The string resources that the messages use (`IDS_...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringId {
    CertErrorNoSubjectAlternativeNamesDetails,
    CertErrorCommonNameInvalidDetails,
    CertErrorCommonNameInvalidDescription,
    CertErrorExpiredDetails,
    CertErrorExpiredDescription,
    CertErrorNotYetValidDetails,
    CertErrorNotYetValidDescription,
    CertErrorNotValidAtThisTimeDetails,
    CertErrorNotValidAtThisTimeDescription,
    /// `IDS_CERT_ERROR_AUTHORITY_INVALID_DETAILS_V2`, used with the Chrome root store.
    CertErrorAuthorityInvalidDetailsV2,
    /// `IDS_CERT_ERROR_AUTHORITY_INVALID_DETAILS`, used without the Chrome root store.
    CertErrorAuthorityInvalidDetails,
    CertErrorAuthorityInvalidDescription,
    CertErrorContainsErrorsDetails,
    CertErrorContainsErrorsDescription,
    CertErrorNoRevocationMechanismDetails,
    CertErrorNoRevocationMechanismDescription,
    CertErrorRevokedCertDetails,
    CertErrorRevokedCertDescription,
    CertErrorInvalidCertDetails,
    CertErrorInvalidCertDescription,
    CertErrorWeakSignatureAlgorithmDetails,
    CertErrorWeakSignatureAlgorithmDescription,
    CertErrorWeakKeyDetails,
    CertErrorWeakKeyDescription,
    CertErrorNameConstraintViolationDetails,
    CertErrorNameConstraintViolationDescription,
    CertErrorValidityTooLongDetails,
    CertErrorValidityTooLongDescription,
    CertErrorSummaryPinningFailureDetails,
    CertErrorSummaryPinningFailureDescription,
    CertErrorUnableToCheckRevocationDetails,
    CertErrorUnableToCheckRevocationDescription,
    CertErrorCertificateTransparencyRequiredDetails,
    CertErrorCertificateTransparencyRequiredDescription,
    CertErrorNonUniqueNameDetails,
    CertErrorNonUniqueNameDescription,
    CertErrorUnknownErrorDetails,
    CertErrorUnknownErrorDescription,
}

/// An argument of `base::i18n::MessageFormatter::FormatWithNumberedArgs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageArg {
    /// A string, such as a host name.
    Text(String),
    /// An integer, such as a number of days.
    Integer(i64),
    /// A time, formatted by the message formatter.
    Time(Time),
}

/// What the error messages need from the rest of Chromium: the clock, the
/// string resources, the message formatter, and the build flag
/// `BUILDFLAG(CHROME_ROOT_STORE_SUPPORTED)`.
pub trait ErrorInfoEnvironment: Clock {
    /// `l10n_util::GetStringUTF16`.
    fn get_string(&self, id: StringId) -> String;
    /// `l10n_util::GetStringFUTF16`: the string with its `$1`, `$2`...
    /// replaced by `substitutions`.
    fn get_string_f(&self, id: StringId, substitutions: &[&str]) -> String;
    /// `base::i18n::MessageFormatter::FormatWithNumberedArgs` of the text of
    /// `pattern`.
    fn format_with_numbered_args(&self, pattern: &str, args: &[MessageArg]) -> String;
    /// `BUILDFLAG(CHROME_ROOT_STORE_SUPPORTED)`.
    fn chrome_root_store_supported(&self) -> bool;
}

/// The certificate methods of `net::X509Certificate` that the messages need.
pub trait ErrorCertificate: X509Certificate {
    /// `GetSubjectAltName(&dns_names, nullptr)`: the DNS names, in order.
    fn subject_alt_name_dns_names(&self) -> Vec<String>;
}

/// `ssl_errors::ErrorInfo::ErrorType`. The numbers are histogrammed, so new
/// values go at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorType {
    CertCommonNameInvalid = 0,
    CertDateInvalid = 1,
    CertAuthorityInvalid = 2,
    CertContainsErrors = 3,
    CertNoRevocationMechanism = 4,
    CertUnableToCheckRevocation = 5,
    CertRevoked = 6,
    CertInvalid = 7,
    CertWeakSignatureAlgorithm = 8,
    CertWeakKey = 9,
    CertNameConstraintViolation = 10,
    Unknown = 11,
    // CERT_WEAK_KEY_DH = 12,
    CertPinnedKeyMissing = 13,
    CertValidityTooLong = 14,
    CertificateTransparencyRequired = 15,
    // CERT_SYMANTEC_LEGACY = 16,
    CertKnownInterceptionBlocked = 17,
    LegacyTls = 18,
    CertNonUniqueName = 19,
    CertSelfSignedLocalNetwork = 20,
}

/// `ErrorInfo::END_OF_ENUM`: the number of error types.
pub const END_OF_ENUM: usize = 21;

/// `ssl_errors::ErrorInfo`: a description of one certificate error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorInfo {
    details: String,
    short_description: String,
}

impl ErrorInfo {
    /// The private constructor.
    fn new(details: String, short_description: String) -> Self {
        Self {
            details,
            short_description,
        }
    }

    /// A description of the error.
    pub fn details(&self) -> &str {
        &self.details
    }

    /// A short message describing the error (1 line).
    pub fn short_description(&self) -> &str {
        &self.short_description
    }

    /// `ErrorInfo::CreateError`: the messages of `error_type` for `cert` at
    /// `request_url`.
    pub fn create_error(
        env: &dyn ErrorInfoEnvironment,
        error_type: ErrorType,
        cert: &dyn ErrorCertificate,
        request_url: &GURL,
    ) -> ErrorInfo {
        let host = String::from_utf8_lossy(&request_url.get_host()).into_owned();
        let (details, short_description) = match error_type {
            ErrorType::CertCommonNameInvalid => {
                let dns_names = cert.subject_alt_name_dns_names();
                let details = if dns_names.is_empty() {
                    // The certificate had no DNS names, display an explanatory string.
                    env.get_string_f(
                        StringId::CertErrorNoSubjectAlternativeNamesDetails,
                        &[host.as_str()],
                    )
                } else {
                    // If the certificate contains multiple DNS names, we choose the most
                    // representative one -- either the DNS name that's also in the subject
                    // field, or the first one.
                    let common_name = &cert.subject().common_name;
                    let mut i = dns_names
                        .iter()
                        .position(|name| name == common_name)
                        .unwrap_or(dns_names.len());
                    if i == dns_names.len() {
                        i = 0;
                    }
                    let name = dns_names.get(i).map_or("", String::as_str);
                    env.get_string_f(
                        StringId::CertErrorCommonNameInvalidDetails,
                        &[host.as_str(), escape_for_html(name).as_str()],
                    )
                };
                let short = env.get_string(StringId::CertErrorCommonNameInvalidDescription);
                (details, short)
            }
            ErrorType::CertDateInvalid => {
                if cert.has_expired() {
                    // Make sure to round up to the smallest integer value not less than
                    // the expiration value.
                    let expiration_value = (env.now() - cert.valid_expiry()).in_days() + 1;
                    let details = env.format_with_numbered_args(
                        &env.get_string(StringId::CertErrorExpiredDetails),
                        &[
                            MessageArg::Text(host.clone()),
                            MessageArg::Integer(expiration_value),
                            MessageArg::Time(env.now()),
                        ],
                    );
                    let short = env.get_string(StringId::CertErrorExpiredDescription);
                    (details, short)
                } else if env.now() < cert.valid_start() {
                    let days_until_valid = (cert.valid_start() - env.now()).in_days();
                    let details = env.format_with_numbered_args(
                        &env.get_string(StringId::CertErrorNotYetValidDetails),
                        &[
                            MessageArg::Text(host.clone()),
                            MessageArg::Integer(days_until_valid),
                        ],
                    );
                    let short = env.get_string(StringId::CertErrorNotYetValidDescription);
                    (details, short)
                } else {
                    // Two possibilities: (1) an intermediate or root certificate has
                    // expired, or (2) the certificate has become valid since the error
                    // occurred. Both are probably rare cases. To avoid giving the wrong
                    // date, remove the information.
                    let details = env.get_string_f(
                        StringId::CertErrorNotValidAtThisTimeDetails,
                        &[host.as_str()],
                    );
                    let short = env.get_string(StringId::CertErrorNotValidAtThisTimeDescription);
                    (details, short)
                }
            }
            ErrorType::CertKnownInterceptionBlocked
            | ErrorType::CertAuthorityInvalid
            | ErrorType::CertSelfSignedLocalNetwork => {
                // BUILDFLAG(CHROME_ROOT_STORE_SUPPORTED) picks the V2 text.
                let id = if env.chrome_root_store_supported() {
                    StringId::CertErrorAuthorityInvalidDetailsV2
                } else {
                    StringId::CertErrorAuthorityInvalidDetails
                };
                let details = env.get_string_f(id, &[host.as_str()]);
                let short = env.get_string(StringId::CertErrorAuthorityInvalidDescription);
                (details, short)
            }
            ErrorType::CertContainsErrors => (
                env.get_string_f(StringId::CertErrorContainsErrorsDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorContainsErrorsDescription),
            ),
            ErrorType::CertNoRevocationMechanism => (
                env.get_string_f(
                    StringId::CertErrorNoRevocationMechanismDetails,
                    &[host.as_str()],
                ),
                env.get_string(StringId::CertErrorNoRevocationMechanismDescription),
            ),
            ErrorType::CertRevoked => (
                env.get_string_f(StringId::CertErrorRevokedCertDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorRevokedCertDescription),
            ),
            ErrorType::CertInvalid => (
                env.get_string_f(StringId::CertErrorInvalidCertDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorInvalidCertDescription),
            ),
            ErrorType::CertWeakSignatureAlgorithm => (
                env.get_string_f(
                    StringId::CertErrorWeakSignatureAlgorithmDetails,
                    &[host.as_str()],
                ),
                env.get_string(StringId::CertErrorWeakSignatureAlgorithmDescription),
            ),
            ErrorType::CertWeakKey => (
                env.get_string_f(StringId::CertErrorWeakKeyDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorWeakKeyDescription),
            ),
            ErrorType::CertNameConstraintViolation => (
                env.get_string_f(
                    StringId::CertErrorNameConstraintViolationDetails,
                    &[host.as_str()],
                ),
                env.get_string(StringId::CertErrorNameConstraintViolationDescription),
            ),
            ErrorType::CertValidityTooLong => (
                env.get_string_f(StringId::CertErrorValidityTooLongDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorValidityTooLongDescription),
            ),
            ErrorType::CertPinnedKeyMissing => (
                env.get_string(StringId::CertErrorSummaryPinningFailureDetails),
                env.get_string(StringId::CertErrorSummaryPinningFailureDescription),
            ),
            ErrorType::CertUnableToCheckRevocation => (
                env.get_string_f(
                    StringId::CertErrorUnableToCheckRevocationDetails,
                    &[host.as_str()],
                ),
                env.get_string(StringId::CertErrorUnableToCheckRevocationDescription),
            ),
            ErrorType::CertificateTransparencyRequired => (
                env.get_string(StringId::CertErrorCertificateTransparencyRequiredDetails),
                env.get_string(StringId::CertErrorCertificateTransparencyRequiredDescription),
            ),
            ErrorType::CertNonUniqueName => (
                env.get_string_f(StringId::CertErrorNonUniqueNameDetails, &[host.as_str()]),
                env.get_string(StringId::CertErrorNonUniqueNameDescription),
            ),
            ErrorType::Unknown => (
                env.get_string(StringId::CertErrorUnknownErrorDetails),
                env.get_string(StringId::CertErrorUnknownErrorDescription),
            ),
            // `LEGACY_TLS` has no message in the C++ switch, which reaches NOTREACHED.
            ErrorType::LegacyTls => panic!("no error message for LEGACY_TLS"),
        };
        ErrorInfo::new(details, short_description)
    }

    /// `ErrorInfo::NetErrorToErrorType`: the error type of a network error.
    ///
    /// # Panics
    ///
    /// Panics for a network error that has no error type, as `NOTREACHED` does.
    pub fn net_error_to_error_type(net_error: Error) -> ErrorType {
        match net_error {
            ERR_CERT_COMMON_NAME_INVALID => ErrorType::CertCommonNameInvalid,
            ERR_CERT_DATE_INVALID => ErrorType::CertDateInvalid,
            ERR_CERT_AUTHORITY_INVALID => ErrorType::CertAuthorityInvalid,
            ERR_CERT_CONTAINS_ERRORS => ErrorType::CertContainsErrors,
            ERR_CERT_NO_REVOCATION_MECHANISM => ErrorType::CertNoRevocationMechanism,
            ERR_CERT_UNABLE_TO_CHECK_REVOCATION => ErrorType::CertUnableToCheckRevocation,
            ERR_CERT_REVOKED => ErrorType::CertRevoked,
            ERR_CERT_INVALID => ErrorType::CertInvalid,
            ERR_CERT_WEAK_SIGNATURE_ALGORITHM => ErrorType::CertWeakSignatureAlgorithm,
            ERR_CERT_NON_UNIQUE_NAME => ErrorType::CertNonUniqueName,
            ERR_CERT_WEAK_KEY => ErrorType::CertWeakKey,
            ERR_CERT_NAME_CONSTRAINT_VIOLATION => ErrorType::CertNameConstraintViolation,
            ERR_CERT_VALIDITY_TOO_LONG => ErrorType::CertValidityTooLong,
            ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN => ErrorType::CertPinnedKeyMissing,
            ERR_CERTIFICATE_TRANSPARENCY_REQUIRED => ErrorType::CertificateTransparencyRequired,
            ERR_CERT_KNOWN_INTERCEPTION_BLOCKED => ErrorType::CertKnownInterceptionBlocked,
            ERR_CERT_SELF_SIGNED_LOCAL_NETWORK => ErrorType::CertSelfSignedLocalNetwork,
            _ => panic!("network error {net_error} has no error type"),
        }
    }

    /// `ErrorInfo::GetErrorsForCertStatus`: appends one error for each error
    /// flag of `cert_status`, in the order of the flags. With `None`, only the
    /// flags are checked, and nothing is created.
    pub fn get_errors_for_cert_status(
        env: &dyn ErrorInfoEnvironment,
        cert: &dyn ErrorCertificate,
        cert_status: CertStatus,
        url: &GURL,
        errors: Option<&mut Vec<ErrorInfo>>,
    ) {
        const ERROR_FLAGS: [CertStatus; 14] = [
            CERT_STATUS_COMMON_NAME_INVALID,
            CERT_STATUS_DATE_INVALID,
            CERT_STATUS_AUTHORITY_INVALID,
            CERT_STATUS_NO_REVOCATION_MECHANISM,
            CERT_STATUS_UNABLE_TO_CHECK_REVOCATION,
            CERT_STATUS_REVOKED,
            CERT_STATUS_INVALID,
            CERT_STATUS_WEAK_SIGNATURE_ALGORITHM,
            CERT_STATUS_NON_UNIQUE_NAME,
            CERT_STATUS_WEAK_KEY,
            CERT_STATUS_NAME_CONSTRAINT_VIOLATION,
            CERT_STATUS_VALIDITY_TOO_LONG,
            CERT_STATUS_CERTIFICATE_TRANSPARENCY_REQUIRED,
            CERT_STATUS_KNOWN_INTERCEPTION_BLOCKED,
        ];
        const ERROR_TYPES: [ErrorType; 14] = [
            ErrorType::CertCommonNameInvalid,
            ErrorType::CertDateInvalid,
            ErrorType::CertAuthorityInvalid,
            ErrorType::CertNoRevocationMechanism,
            ErrorType::CertUnableToCheckRevocation,
            ErrorType::CertRevoked,
            ErrorType::CertInvalid,
            ErrorType::CertWeakSignatureAlgorithm,
            ErrorType::CertNonUniqueName,
            ErrorType::CertWeakKey,
            ErrorType::CertNameConstraintViolation,
            ErrorType::CertValidityTooLong,
            ErrorType::CertificateTransparencyRequired,
            ErrorType::CertKnownInterceptionBlocked,
        ];
        let Some(errors) = errors else {
            return;
        };
        for (flag, error_type) in ERROR_FLAGS.iter().zip(ERROR_TYPES.iter()) {
            if cert_status & flag != 0 {
                errors.push(ErrorInfo::create_error(env, *error_type, cert, url));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_errors_map_to_error_types() {
        assert_eq!(
            ErrorInfo::net_error_to_error_type(ERR_CERT_COMMON_NAME_INVALID),
            ErrorType::CertCommonNameInvalid
        );
        assert_eq!(
            ErrorInfo::net_error_to_error_type(ERR_CERT_SELF_SIGNED_LOCAL_NETWORK),
            ErrorType::CertSelfSignedLocalNetwork
        );
        assert_eq!(
            ErrorInfo::net_error_to_error_type(ERR_SSL_PINNED_KEY_NOT_IN_CERT_CHAIN),
            ErrorType::CertPinnedKeyMissing
        );
    }

    #[test]
    fn error_type_numbers_are_histogrammed_values() {
        assert_eq!(ErrorType::CertCommonNameInvalid as i32, 0);
        assert_eq!(ErrorType::Unknown as i32, 11);
        assert_eq!(ErrorType::CertPinnedKeyMissing as i32, 13);
        assert_eq!(ErrorType::CertSelfSignedLocalNetwork as i32, 20);
        assert_eq!(END_OF_ENUM, 21);
    }
}
