// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/openssl_ssl_util.h` and `net/ssl/openssl_ssl_util.cc`:
//! glue between BoringSSL's error queue and `ssl` connection state, and the
//! net errors and NetLog entries that come from them.
//!
//! BoringSSL is not in any crate. The calls that the C++ makes into it are
//! traits that the caller implements:
//! - [`OpenSslErrorQueue`]: the error queue (`ERR_*`).
//! - [`SslErrorCodes`]: the library and reason numbers of SSL errors.
//! - [`SslConnection`]: the state of an `SSL` connection.
//! - [`SslCredentialApi`]: the `SSL_CREDENTIAL` calls.
//!
//! The mapping of the errors and the layout of the credentials are ported
//! here.

use std::sync::OnceLock;

use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::{
    Error, ERR_BAD_SSL_CLIENT_AUTH_CERT, ERR_EARLY_DATA_REJECTED, ERR_ECH_NOT_NEGOTIATED,
    ERR_FAILED, ERR_IO_PENDING, ERR_NOT_IMPLEMENTED, ERR_SSL_BAD_RECORD_MAC_ALERT,
    ERR_SSL_DECOMPRESSION_FAILURE_ALERT, ERR_SSL_DECRYPT_ERROR_ALERT,
    ERR_SSL_KEY_USAGE_INCOMPATIBLE, ERR_SSL_PROTOCOL_ERROR, ERR_SSL_SERVER_CERT_CHANGED,
    ERR_SSL_UNRECOGNIZED_NAME_ALERT, ERR_SSL_VERSION_OR_CIPHER_MISMATCH, ERR_TIMED_OUT,
    ERR_TLS13_DOWNGRADE_DETECTED, ERR_WRONG_VERSION_ON_EARLY_DATA,
};
use net_cert_s3::ssl_handshake_details::SSLHandshakeDetails;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;

/// `ERR_LIB_OFFSET`: the library number of an OpenSSL error is stored above
/// this bit.
pub const ERR_LIB_OFFSET: u32 = 23;
/// `ERR_LIB_MASK`.
pub const ERR_LIB_MASK: u32 = 0xff;
/// `ERR_REASON_MASK`.
pub const ERR_REASON_MASK: u32 = 0x007f_ffff;

/// `SSL_ERROR_SSL`, a result of `SSL_get_error`.
pub const SSL_ERROR_SSL: i32 = 1;
/// `SSL_ERROR_WANT_READ`.
pub const SSL_ERROR_WANT_READ: i32 = 2;
/// `SSL_ERROR_WANT_WRITE`.
pub const SSL_ERROR_WANT_WRITE: i32 = 3;
/// `SSL_ERROR_SYSCALL`.
pub const SSL_ERROR_SYSCALL: i32 = 5;
/// `SSL_ERROR_EARLY_DATA_REJECTED`.
pub const SSL_ERROR_EARLY_DATA_REJECTED: i32 = 15;

/// `ERR_GET_LIB`: the library number of a packed error code.
pub fn err_get_lib(packed_error: u32) -> i32 {
    ((packed_error >> ERR_LIB_OFFSET) & ERR_LIB_MASK) as i32
}

/// `ERR_GET_REASON`: the reason number of a packed error code.
pub fn err_get_reason(packed_error: u32) -> i32 {
    (packed_error & ERR_REASON_MASK) as i32
}

/// The error queue of BoringSSL, the `ERR_*` functions that this file uses.
pub trait OpenSslErrorQueue {
    /// `ERR_get_next_error_library`: allocates a new library number.
    fn get_next_error_library(&self) -> i32;

    /// `ERR_put_error(lib, 0, reason, file, line)`.
    fn put_error(&self, lib: i32, reason: i32, file: &str, line: i32);

    /// `ERR_peek_error`: the first error in the queue, or 0.
    fn peek_error(&self) -> u32;

    /// `ERR_get_error_line`: removes the first error. Returns its packed code,
    /// which is 0 if the queue is empty, and its file and line.
    fn get_error_line(&self) -> (u32, Option<String>, i32);
}

/// The reasons of SSL errors that the mapping tells apart. Each one is a
/// `SSL_R_*` value of BoringSSL, which the caller maps with
/// [`SslErrorCodes::classify_ssl_reason`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SslErrorReason {
    ReadTimeoutExpired,
    UnknownCertificateType,
    UnknownCipherType,
    UnknownKeyExchangeType,
    UnknownSslVersion,
    NoCipherMatch,
    NoSharedCipher,
    Tlsv1AlertInsufficientSecurity,
    Tlsv1AlertProtocolVersion,
    UnsupportedProtocol,
    Sslv3AlertBadCertificate,
    Sslv3AlertUnsupportedCertificate,
    Sslv3AlertCertificateRevoked,
    Sslv3AlertCertificateExpired,
    Sslv3AlertCertificateUnknown,
    Tlsv1AlertAccessDenied,
    Tlsv1AlertCertificateRequired,
    Tlsv1AlertUnknownCa,
    Sslv3AlertDecompressionFailure,
    Sslv3AlertBadRecordMac,
    Tlsv1AlertDecryptError,
    Tlsv1UnrecognizedName,
    ServerCertChanged,
    WrongVersionOnEarlyData,
    Tls13Downgrade,
    EchRejected,
    Sslv3AlertHandshakeFailure,
    HandshakeFailureOnClientHello,
    KeyUsageBitIncorrect,
    /// Any other reason.
    Other,
}

/// The numbers of the SSL library in the error queue.
pub trait SslErrorCodes {
    /// `ERR_LIB_SSL`.
    fn lib_ssl(&self) -> i32;

    /// Names the `SSL_R_*` reason `reason`. Reasons that are not listed in
    /// [`SslErrorReason`] are [`SslErrorReason::Other`].
    fn classify_ssl_reason(&self, reason: i32) -> SslErrorReason;
}

/// Where an error came from, as in `OpenSSLErrorInfo`. Its fields are zero or
/// empty when no error was taken from the queue.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenSslErrorInfo {
    pub error_code: u32,
    pub file: Option<String>,
    pub line: i32,
}

/// The process-wide library number for net errors put into OpenSSL, which
/// C++ keeps in a function-local static.
static OPENSSL_NET_ERROR_LIB: OnceLock<i32> = OnceLock::new();

/// `OpenSSLNetErrorLib`: the library number used for net errors. The first
/// call allocates it, and later calls return the same value.
pub fn open_ssl_net_error_lib(queue: &dyn OpenSslErrorQueue) -> i32 {
    *OPENSSL_NET_ERROR_LIB.get_or_init(|| queue.get_next_error_library())
}

/// `MapOpenSSLErrorSSL`: maps an SSL library error to a net error.
fn map_open_ssl_error_ssl(
    queue: &dyn OpenSslErrorQueue,
    codes: &dyn SslErrorCodes,
    error_code: u32,
) -> Error {
    match codes.classify_ssl_reason(err_get_reason(error_code)) {
        SslErrorReason::ReadTimeoutExpired => ERR_TIMED_OUT,
        SslErrorReason::UnknownCertificateType
        | SslErrorReason::UnknownCipherType
        | SslErrorReason::UnknownKeyExchangeType
        | SslErrorReason::UnknownSslVersion => ERR_NOT_IMPLEMENTED,
        SslErrorReason::NoCipherMatch
        | SslErrorReason::NoSharedCipher
        | SslErrorReason::Tlsv1AlertInsufficientSecurity
        | SslErrorReason::Tlsv1AlertProtocolVersion
        | SslErrorReason::UnsupportedProtocol => ERR_SSL_VERSION_OR_CIPHER_MISMATCH,
        SslErrorReason::Sslv3AlertBadCertificate
        | SslErrorReason::Sslv3AlertUnsupportedCertificate
        | SslErrorReason::Sslv3AlertCertificateRevoked
        | SslErrorReason::Sslv3AlertCertificateExpired
        | SslErrorReason::Sslv3AlertCertificateUnknown
        | SslErrorReason::Tlsv1AlertAccessDenied
        | SslErrorReason::Tlsv1AlertCertificateRequired
        | SslErrorReason::Tlsv1AlertUnknownCa => ERR_BAD_SSL_CLIENT_AUTH_CERT,
        SslErrorReason::Sslv3AlertDecompressionFailure => ERR_SSL_DECOMPRESSION_FAILURE_ALERT,
        SslErrorReason::Sslv3AlertBadRecordMac => ERR_SSL_BAD_RECORD_MAC_ALERT,
        SslErrorReason::Tlsv1AlertDecryptError => ERR_SSL_DECRYPT_ERROR_ALERT,
        SslErrorReason::Tlsv1UnrecognizedName => ERR_SSL_UNRECOGNIZED_NAME_ALERT,
        SslErrorReason::ServerCertChanged => ERR_SSL_SERVER_CERT_CHANGED,
        SslErrorReason::WrongVersionOnEarlyData => ERR_WRONG_VERSION_ON_EARLY_DATA,
        SslErrorReason::Tls13Downgrade => ERR_TLS13_DOWNGRADE_DETECTED,
        SslErrorReason::EchRejected => ERR_ECH_NOT_NEGOTIATED,
        // SSL_R_SSLV3_ALERT_HANDSHAKE_FAILURE may be returned from the server
        // after receiving ClientHello if there's no common supported cipher.
        // Map that specific case to ERR_SSL_VERSION_OR_CIPHER_MISMATCH to match
        // the NSS implementation. See https://goo.gl/oMtZW and
        // https://crbug.com/446505.
        SslErrorReason::Sslv3AlertHandshakeFailure => {
            // The alert has been taken from the queue, so the next error is the
            // one that the C++ `ERR_peek_error` reads.
            let next = queue.peek_error();
            if next != 0
                && err_get_lib(next) == codes.lib_ssl()
                && codes.classify_ssl_reason(err_get_reason(next))
                    == SslErrorReason::HandshakeFailureOnClientHello
            {
                return ERR_SSL_VERSION_OR_CIPHER_MISMATCH;
            }
            ERR_SSL_PROTOCOL_ERROR
        }
        SslErrorReason::KeyUsageBitIncorrect => ERR_SSL_KEY_USAGE_INCOMPATIBLE,
        _ => ERR_SSL_PROTOCOL_ERROR,
    }
}

/// `NetLogOpenSSLErrorParams`.
fn net_log_open_ssl_error_params(
    net_error: i32,
    ssl_error: i32,
    error_info: &OpenSslErrorInfo,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert("net_error".to_owned(), Value::Int(net_error));
    dict.insert("ssl_error".to_owned(), Value::Int(ssl_error));
    if error_info.error_code != 0 {
        dict.insert(
            "error_lib".to_owned(),
            Value::Int(err_get_lib(error_info.error_code)),
        );
        dict.insert(
            "error_reason".to_owned(),
            Value::Int(err_get_reason(error_info.error_code)),
        );
    }
    if let Some(file) = &error_info.file {
        dict.insert("file".to_owned(), Value::String(file.clone()));
    }
    if error_info.line != 0 {
        dict.insert("line".to_owned(), Value::Int(error_info.line));
    }
    dict
}

/// `OpenSSLPutNetError`: puts the net error `err` (negative) on the OpenSSL
/// error stack. `file` and `line` are the caller's location.
pub fn open_ssl_put_net_error(queue: &dyn OpenSslErrorQueue, file: &str, line: i32, err: Error) {
    // Net error codes are negative. Encode them as positive numbers.
    // OpenSSL reserves 12 bits for the reason code. A value outside that range
    // is a bug in the caller (`NOTREACHED` in C++); the value is passed on
    // as the C++ does. `i32::MIN` has no positive negation, so the negation
    // wraps instead of panicking.
    queue.put_error(
        open_ssl_net_error_lib(queue),
        err.wrapping_neg(),
        file,
        line,
    );
}

/// `MapOpenSSLError`: converts an OpenSSL error code to a net error, walking the
/// error stack if needed.
pub fn map_open_ssl_error(
    queue: &dyn OpenSslErrorQueue,
    codes: &dyn SslErrorCodes,
    err: i32,
) -> Error {
    let mut error_info = OpenSslErrorInfo::default();
    map_open_ssl_error_with_details(queue, codes, err, &mut error_info)
}

/// `MapOpenSSLErrorWithDetails`: as [`map_open_ssl_error`], and the error taken
/// from the stack, if one was used, is written to `out_error_info`.
///
/// The `OpenSSLErrStackTracer` of the C++ is not here. It is only passed in to
/// make sure the caller clears the stack, which the caller does itself.
pub fn map_open_ssl_error_with_details(
    queue: &dyn OpenSslErrorQueue,
    codes: &dyn SslErrorCodes,
    err: i32,
    out_error_info: &mut OpenSslErrorInfo,
) -> Error {
    *out_error_info = OpenSslErrorInfo::default();
    match err {
        SSL_ERROR_WANT_READ | SSL_ERROR_WANT_WRITE => ERR_IO_PENDING,
        SSL_ERROR_EARLY_DATA_REJECTED => ERR_EARLY_DATA_REJECTED,
        // The C++ logs the SYSCALL error with PLOG. Logging is not ported.
        SSL_ERROR_SYSCALL => ERR_FAILED,
        SSL_ERROR_SSL => {
            // Walk down the error stack to find an SSL or net error.
            loop {
                let (error_code, file, line) = queue.get_error_line();
                if error_code == 0 {
                    // Map errors to ERR_SSL_PROTOCOL_ERROR by default, reporting
                    // the most recent error in `out_error_info`.
                    return ERR_SSL_PROTOCOL_ERROR;
                }
                *out_error_info = OpenSslErrorInfo {
                    error_code,
                    file,
                    line,
                };
                let lib = err_get_lib(error_code);
                if lib == codes.lib_ssl() {
                    return map_open_ssl_error_ssl(queue, codes, error_code);
                }
                if lib == open_ssl_net_error_lib(queue) {
                    // Net error codes are negative but encoded in OpenSSL as
                    // positive numbers.
                    return -err_get_reason(error_code);
                }
            }
        }
        // The C++ logs an unknown error with LOG(WARNING). Logging is not ported.
        _ => ERR_SSL_PROTOCOL_ERROR,
    }
}

/// `NetLogOpenSSLError`: adds an event with the OpenSSL error details.
pub fn net_log_open_ssl_error(
    net_log: &NetLogWithSource<'_>,
    event_type: NetLogEventType,
    net_error: i32,
    ssl_error: i32,
    error_info: &OpenSslErrorInfo,
) {
    net_log.add_event_with_params(event_type, || {
        net_log_open_ssl_error_params(net_error, ssl_error, error_info)
    });
}

/// The `SSL` connection state that the C++ reads.
pub trait SslConnection {
    /// `SSL_version`: the protocol version, as the TLS wire value (for
    /// example 0x0303 for TLS 1.2).
    fn version(&self) -> u16;
    /// `SSL_session_reused`.
    fn session_reused(&self) -> bool;
    /// `SSL_in_false_start`.
    fn in_false_start(&self) -> bool;
    /// `SSL_used_hello_retry_request`.
    fn used_hello_retry_request(&self) -> bool;
    /// `SSL_in_early_data`.
    fn in_early_data(&self) -> bool;
    /// `SSL_early_data_accepted`.
    fn early_data_accepted(&self) -> bool;
}

/// `TLS1_VERSION`.
pub const TLS1_VERSION: u16 = 0x0301;
/// `TLS1_1_VERSION`.
pub const TLS1_1_VERSION: u16 = 0x0302;
/// `TLS1_2_VERSION`.
pub const TLS1_2_VERSION: u16 = 0x0303;
/// `TLS1_3_VERSION`.
pub const TLS1_3_VERSION: u16 = 0x0304;

/// `GetNetSSLVersion`: the `SSL_CONNECTION_VERSION_*` value of `ssl`. A version
/// that is not one of the four TLS versions is `NOTREACHED` in C++, where the
/// function then returns an undefined value. Here it is
/// `SSL_CONNECTION_VERSION_UNKNOWN` (0).
pub fn get_net_ssl_version<S: SslConnection + ?Sized>(ssl: &S) -> i32 {
    use net_http_s4::ssl_connection_status_flags::SSLVersion;
    let version = match ssl.version() {
        TLS1_VERSION => SSLVersion::Tls1,
        TLS1_1_VERSION => SSLVersion::Tls11,
        TLS1_2_VERSION => SSLVersion::Tls12,
        TLS1_3_VERSION => SSLVersion::Tls13,
        _ => SSLVersion::Unknown,
    };
    version as i32
}

/// `GetSSLHandshakeDetails`: which kind of handshake `ssl` completed.
/// The connection must have completed its handshake, or be in False Start or
/// early data.
pub fn get_ssl_handshake_details<S: SslConnection + ?Sized>(ssl: &S) -> SSLHandshakeDetails {
    if ssl.version() < TLS1_3_VERSION {
        if ssl.session_reused() {
            return SSLHandshakeDetails::TLS12Resume;
        }
        if ssl.in_false_start() {
            return SSLHandshakeDetails::TLS12FalseStart;
        }
        return SSLHandshakeDetails::TLS12Full;
    }
    let used_hello_retry_request = ssl.used_hello_retry_request();
    if ssl.in_early_data() || ssl.early_data_accepted() {
        debug_assert!(!used_hello_retry_request);
        return SSLHandshakeDetails::TLS13Early;
    }
    if ssl.session_reused() {
        return if used_hello_retry_request {
            SSLHandshakeDetails::TLS13ResumeWithHelloRetryRequest
        } else {
            SSLHandshakeDetails::TLS13Resume
        };
    }
    if used_hello_retry_request {
        SSLHandshakeDetails::TLS13FullWithHelloRetryRequest
    } else {
        SSLHandshakeDetails::TLS13Full
    }
}

/// `GetCertChainRawVector(X509Certificate&)`: the buffers of the certificate,
/// leaf first, as references. The C++ returns raw `CRYPTO_BUFFER*` pointers.
pub fn get_cert_chain_raw_vector_for_cert(
    cert: &dyn net_ssl_s1::x509_certificate::X509Certificate,
) -> Vec<&std::sync::Arc<dyn net_ssl_s1::x509_certificate::CryptoBuffer>> {
    cert.cert_buffers().iter().collect()
}

/// `GetCertChainRawVector(const std::vector<UniquePtr<CRYPTO_BUFFER>>&)`:
/// converts a chain to references, in order.
pub fn get_cert_chain_raw_vector<T>(cert_chain: &[T]) -> Vec<&T> {
    cert_chain.iter().collect()
}

/// The `SSL_CREDENTIAL` calls of `ConfigureSSLCredential`, with `Self` as the
/// `SSL`. Each method returns false where the C++ call returns false.
pub trait SslCredentialApi {
    /// `SSL_CREDENTIAL`.
    type Credential;
    /// `CRYPTO_BUFFER`, a certificate in the chain.
    type CryptoBuffer;
    /// `EVP_PKEY`.
    type PrivateKey;
    /// `SSL_PRIVATE_KEY_METHOD`.
    type PrivateKeyMethod;

    /// `SSL_CREDENTIAL_new_x509`. `None` if it fails.
    fn credential_new_x509(&mut self) -> Option<Self::Credential>;

    /// `SSL_CREDENTIAL_set1_cert_chain`.
    fn credential_set1_cert_chain(
        &mut self,
        credential: &mut Self::Credential,
        cert_chain: &[&Self::CryptoBuffer],
    ) -> bool;

    /// `SSL_CREDENTIAL_set1_signing_algorithm_prefs`.
    fn credential_set1_signing_algorithm_prefs(
        &mut self,
        credential: &mut Self::Credential,
        prefs: &[u16],
    ) -> bool;

    /// `SSL_CREDENTIAL_set1_private_key`.
    fn credential_set1_private_key(
        &mut self,
        credential: &mut Self::Credential,
        private_key: &Self::PrivateKey,
    ) -> bool;

    /// `SSL_CREDENTIAL_set_private_key_method`.
    fn credential_set_private_key_method(
        &mut self,
        credential: &mut Self::Credential,
        method: &Self::PrivateKeyMethod,
    ) -> bool;

    /// `SSL_CREDENTIAL_set1_ocsp_response`, with the bytes that the C++ wraps in
    /// a `CRYPTO_BUFFER`. A failure to allocate that buffer makes this false.
    fn credential_set1_ocsp_response(
        &mut self,
        credential: &mut Self::Credential,
        ocsp_response: &[u8],
    ) -> bool;

    /// `SSL_CREDENTIAL_set1_signed_cert_timestamp_list`, with the bytes that the
    /// C++ wraps in a `CRYPTO_BUFFER`.
    fn credential_set1_signed_cert_timestamp_list(
        &mut self,
        credential: &mut Self::Credential,
        signed_cert_timestamp_list: &[u8],
    ) -> bool;

    /// `SSL_CREDENTIAL_set1_trust_anchor_id`.
    fn credential_set1_trust_anchor_id(
        &mut self,
        credential: &mut Self::Credential,
        trust_anchor_id: &[u8],
    ) -> bool;

    /// `SSL_CREDENTIAL_set_must_match_issuer`.
    fn credential_set_must_match_issuer(&mut self, credential: &mut Self::Credential, value: bool);

    /// `SSL_add1_credential`: adds the credential to the `SSL`.
    fn add1_credential(&mut self, credential: Self::Credential) -> bool;
}

/// The private key of [`ConfigureSslCredentialParams`]: either a key or a
/// method that uses one. The C++ `std::variant` holds non-null pointers, which
/// is a `CHECK` there. A reference cannot be null here.
pub enum PrivateKeyVariant<'a, K, M> {
    /// `EVP_PKEY*`.
    Pkey(&'a K),
    /// `const SSL_PRIVATE_KEY_METHOD*`.
    Method(&'a M),
}

/// `ConfigureSSLCredentialParams`: what [`configure_ssl_credential`] needs.
pub struct ConfigureSslCredentialParams<'a, B, K, M> {
    pub cert_chain: &'a [&'a B],
    pub private_key: PrivateKeyVariant<'a, K, M>,
    pub signing_algorithm_prefs: &'a [u16],
    pub ocsp_response: &'a [u8],
    pub signed_cert_timestamp_list: &'a [u8],
    pub trust_anchor_id: &'a [u8],
}

/// `ConfigureSSLCredential`: adds a credential to `ssl`. Each optional part is
/// set only if it is not empty. A trust anchor ID also sets
/// `SSL_CREDENTIAL_set_must_match_issuer`.
pub fn configure_ssl_credential<S>(
    ssl: &mut S,
    params: ConfigureSslCredentialParams<'_, S::CryptoBuffer, S::PrivateKey, S::PrivateKeyMethod>,
) -> bool
where
    S: SslCredentialApi,
{
    let Some(mut credential) = ssl.credential_new_x509() else {
        return false;
    };
    if !ssl.credential_set1_cert_chain(&mut credential, params.cert_chain) {
        return false;
    }
    if !params.signing_algorithm_prefs.is_empty()
        && !ssl.credential_set1_signing_algorithm_prefs(
            &mut credential,
            params.signing_algorithm_prefs,
        )
    {
        return false;
    }
    match params.private_key {
        PrivateKeyVariant::Pkey(pkey) => {
            if !ssl.credential_set1_private_key(&mut credential, pkey) {
                return false;
            }
        }
        PrivateKeyVariant::Method(method) => {
            if !ssl.credential_set_private_key_method(&mut credential, method) {
                return false;
            }
        }
    }
    if !params.ocsp_response.is_empty()
        && !ssl.credential_set1_ocsp_response(&mut credential, params.ocsp_response)
    {
        return false;
    }
    if !params.signed_cert_timestamp_list.is_empty()
        && !ssl.credential_set1_signed_cert_timestamp_list(
            &mut credential,
            params.signed_cert_timestamp_list,
        )
    {
        return false;
    }
    if !params.trust_anchor_id.is_empty() {
        if !ssl.credential_set1_trust_anchor_id(&mut credential, params.trust_anchor_id) {
            return false;
        }
        ssl.credential_set_must_match_issuer(&mut credential, true);
    }
    if !ssl.add1_credential(credential) {
        // The C++ logs "Failed to set certificate" with LOG(WARNING). Logging
        // is not ported.
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// A fake error queue with a fixed library number.
    #[derive(Default)]
    struct FakeQueue {
        errors: RefCell<VecDeque<(u32, Option<String>, i32)>>,
        put: RefCell<Vec<(i32, i32, String, i32)>>,
        next_lib: i32,
    }

    impl OpenSslErrorQueue for FakeQueue {
        fn get_next_error_library(&self) -> i32 {
            self.next_lib
        }

        fn put_error(&self, lib: i32, reason: i32, file: &str, line: i32) {
            self.put
                .borrow_mut()
                .push((lib, reason, file.to_owned(), line));
        }

        fn peek_error(&self) -> u32 {
            self.errors.borrow().front().map_or(0, |e| e.0)
        }

        fn get_error_line(&self) -> (u32, Option<String>, i32) {
            self.errors.borrow_mut().pop_front().unwrap_or((0, None, 0))
        }
    }

    const LIB_SSL: i32 = 6;

    /// Packs a library and reason into an error code, as `ERR_PACK` does.
    fn pack(lib: i32, reason: i32) -> u32 {
        ((lib as u32) << ERR_LIB_OFFSET) | reason as u32
    }

    struct FakeCodes;

    impl SslErrorCodes for FakeCodes {
        fn lib_ssl(&self) -> i32 {
            LIB_SSL
        }

        fn classify_ssl_reason(&self, reason: i32) -> SslErrorReason {
            match reason {
                1 => SslErrorReason::ReadTimeoutExpired,
                2 => SslErrorReason::NoSharedCipher,
                3 => SslErrorReason::Sslv3AlertHandshakeFailure,
                4 => SslErrorReason::HandshakeFailureOnClientHello,
                5 => SslErrorReason::KeyUsageBitIncorrect,
                _ => SslErrorReason::Other,
            }
        }
    }

    #[test]
    fn packed_error_fields() {
        let code = pack(6, 0x1234);
        assert_eq!(6, err_get_lib(code));
        assert_eq!(0x1234, err_get_reason(code));
        assert_eq!(0x007f_ffff, err_get_reason(u32::MAX));
    }

    #[test]
    fn maps_ssl_reasons_to_net_errors() {
        let queue = FakeQueue::default();
        let mut info = OpenSslErrorInfo::default();
        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 1), None, 0));
        assert_eq!(
            ERR_TIMED_OUT,
            map_open_ssl_error_with_details(&queue, &FakeCodes, SSL_ERROR_SSL, &mut info)
        );
        assert_eq!(pack(LIB_SSL, 1), info.error_code);

        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 2), Some("f.cc".into()), 7));
        assert_eq!(
            ERR_SSL_VERSION_OR_CIPHER_MISMATCH,
            map_open_ssl_error_with_details(&queue, &FakeCodes, SSL_ERROR_SSL, &mut info)
        );
        assert_eq!(Some("f.cc".to_owned()), info.file);
        assert_eq!(7, info.line);

        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 5), None, 0));
        assert_eq!(
            ERR_SSL_KEY_USAGE_INCOMPATIBLE,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SSL)
        );
    }

    #[test]
    fn handshake_failure_depends_on_previous_error() {
        let queue = FakeQueue::default();
        // The alert is taken first, and the ClientHello error is the next one.
        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 3), None, 0));
        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 4), None, 0));
        assert_eq!(
            ERR_SSL_VERSION_OR_CIPHER_MISMATCH,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SSL)
        );
        // Without the ClientHello error after it, it is a protocol error.
        queue.errors.borrow_mut().clear();
        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 3), None, 0));
        queue
            .errors
            .borrow_mut()
            .push_back((pack(LIB_SSL, 3), None, 0));
        assert_eq!(
            ERR_SSL_PROTOCOL_ERROR,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SSL)
        );
    }

    #[test]
    fn empty_stack_and_other_codes() {
        let queue = FakeQueue::default();
        assert_eq!(
            ERR_SSL_PROTOCOL_ERROR,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SSL)
        );
        assert_eq!(
            ERR_IO_PENDING,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_WANT_READ)
        );
        assert_eq!(
            ERR_IO_PENDING,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_WANT_WRITE)
        );
        assert_eq!(
            ERR_EARLY_DATA_REJECTED,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_EARLY_DATA_REJECTED)
        );
        assert_eq!(
            ERR_FAILED,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SYSCALL)
        );
        assert_eq!(
            ERR_SSL_PROTOCOL_ERROR,
            map_open_ssl_error(&queue, &FakeCodes, 99)
        );
    }

    #[test]
    fn net_errors_on_the_stack_are_decoded() {
        let queue = FakeQueue {
            next_lib: 40,
            ..Default::default()
        };
        let lib = open_ssl_net_error_lib(&queue);
        queue.errors.borrow_mut().push_back((
            pack(lib, ERR_TIMED_OUT.unsigned_abs() as i32),
            None,
            0,
        ));
        assert_eq!(
            ERR_TIMED_OUT,
            map_open_ssl_error(&queue, &FakeCodes, SSL_ERROR_SSL)
        );
        open_ssl_put_net_error(&queue, "x.cc", 3, ERR_FAILED);
        assert_eq!(
            vec![(lib, 2, "x.cc".to_owned(), 3)],
            queue.put.borrow().clone()
        );
    }

    #[test]
    fn net_error_lib_is_allocated_once() {
        let first = FakeQueue {
            next_lib: 50,
            ..Default::default()
        };
        let second = FakeQueue {
            next_lib: 60,
            ..Default::default()
        };
        let lib = open_ssl_net_error_lib(&first);
        assert_eq!(lib, open_ssl_net_error_lib(&second));
    }

    #[test]
    fn net_log_params_include_only_present_fields() {
        let info = OpenSslErrorInfo {
            error_code: pack(LIB_SSL, 1),
            file: None,
            line: 0,
        };
        let dict = net_log_open_ssl_error_params(-2, 1, &info);
        assert_eq!(Some(&Value::Int(-2)), dict.get("net_error"));
        assert_eq!(Some(&Value::Int(1)), dict.get("error_reason"));
        assert_eq!(Some(&Value::Int(LIB_SSL)), dict.get("error_lib"));
        assert!(!dict.contains_key("file"));
        assert!(!dict.contains_key("line"));
    }

    struct FakeSsl {
        version: u16,
        reused: bool,
        false_start: bool,
        hrr: bool,
        early: bool,
        accepted: bool,
    }

    impl SslConnection for FakeSsl {
        fn version(&self) -> u16 {
            self.version
        }
        fn session_reused(&self) -> bool {
            self.reused
        }
        fn in_false_start(&self) -> bool {
            self.false_start
        }
        fn used_hello_retry_request(&self) -> bool {
            self.hrr
        }
        fn in_early_data(&self) -> bool {
            self.early
        }
        fn early_data_accepted(&self) -> bool {
            self.accepted
        }
    }

    fn fake(version: u16) -> FakeSsl {
        FakeSsl {
            version,
            reused: false,
            false_start: false,
            hrr: false,
            early: false,
            accepted: false,
        }
    }

    #[test]
    fn net_ssl_version_values() {
        assert_eq!(3, get_net_ssl_version(&fake(TLS1_VERSION)));
        assert_eq!(4, get_net_ssl_version(&fake(TLS1_1_VERSION)));
        assert_eq!(5, get_net_ssl_version(&fake(TLS1_2_VERSION)));
        assert_eq!(6, get_net_ssl_version(&fake(TLS1_3_VERSION)));
        assert_eq!(0, get_net_ssl_version(&fake(0x0200)));
    }

    #[test]
    fn handshake_details_before_tls13() {
        let mut ssl = fake(TLS1_2_VERSION);
        assert_eq!(
            SSLHandshakeDetails::TLS12Full,
            get_ssl_handshake_details(&ssl)
        );
        ssl.false_start = true;
        assert_eq!(
            SSLHandshakeDetails::TLS12FalseStart,
            get_ssl_handshake_details(&ssl)
        );
        ssl.reused = true;
        assert_eq!(
            SSLHandshakeDetails::TLS12Resume,
            get_ssl_handshake_details(&ssl)
        );
    }

    #[test]
    fn handshake_details_tls13() {
        let mut ssl = fake(TLS1_3_VERSION);
        assert_eq!(
            SSLHandshakeDetails::TLS13Full,
            get_ssl_handshake_details(&ssl)
        );
        ssl.hrr = true;
        assert_eq!(
            SSLHandshakeDetails::TLS13FullWithHelloRetryRequest,
            get_ssl_handshake_details(&ssl)
        );
        ssl.hrr = false;
        ssl.reused = true;
        assert_eq!(
            SSLHandshakeDetails::TLS13Resume,
            get_ssl_handshake_details(&ssl)
        );
        ssl.hrr = true;
        assert_eq!(
            SSLHandshakeDetails::TLS13ResumeWithHelloRetryRequest,
            get_ssl_handshake_details(&ssl)
        );
        ssl.hrr = false;
        ssl.reused = false;
        ssl.accepted = true;
        assert_eq!(
            SSLHandshakeDetails::TLS13Early,
            get_ssl_handshake_details(&ssl)
        );
    }

    #[test]
    fn cert_chain_keeps_order() {
        let chain = [1u8, 2, 3];
        assert_eq!(vec![&1u8, &2, &3], get_cert_chain_raw_vector(&chain[..]));
    }
}
