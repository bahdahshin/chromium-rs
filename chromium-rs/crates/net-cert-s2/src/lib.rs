// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the `net/cert`, `net/websockets`, `net/quic`, `net/spdy` and
//! `net/dns/public` files of the `net-cert-s2` slice, with their unit tests.
//!
//! C++ files covered:
//!
//! - `net/cert/`: `asn1_util.cc`, `asn1_util.h`, `cert_database.cc`,
//!   `cert_database.h`, `cert_net_fetcher.h`, `cert_status_flags.cc`,
//!   `cert_status_flags.h`, `cert_status_flags_list.h`, `cert_verify_result.cc`,
//!   `cert_verify_result.h`, `ct_policy_status.cc`, `ct_policy_status.h`,
//!   `ct_sct_to_string.cc`, `ct_sct_to_string.h`,
//!   `ct_signed_certificate_timestamp_log_param.cc`,
//!   `ct_signed_certificate_timestamp_log_param.h`, `ct_verifier.h`,
//!   `scoped_nss_types.h`, `sct_status_flags.cc`, `sct_status_flags.h`,
//!   `signed_certificate_timestamp.cc`, `signed_certificate_timestamp.h`,
//!   `signed_certificate_timestamp_and_status.cc`,
//!   `signed_certificate_timestamp_and_status.h`, `time_conversions.cc`,
//!   `time_conversions.h`, `x509_certificate_net_log_param.cc`,
//!   `x509_certificate_net_log_param.h`.
//! - `net/dns/public/`: `dns_protocol.h`, `secure_dns_mode.h`, `util.cc`,
//!   `util.h`.
//! - `net/quic/`: `network_connection.cc`, `network_connection.h`,
//!   `quic_clock_skew_detector.cc`, `quic_clock_skew_detector.h`,
//!   `quic_crypto_client_config_handle.cc`, `quic_crypto_client_config_handle.h`,
//!   `quic_socket_config_step.cc`, `quic_socket_config_step.h`,
//!   `quic_zero_rtt_no_ticket_reason.h`.
//! - `net/spdy/`: `multiplexed_session_creation_initiator.h`,
//!   `spdy_session_key.cc`, `spdy_session_key.h`.
//! - `net/websockets/`: `websocket_errors.cc`, `websocket_errors.h`,
//!   `websocket_handshake_constants.h`, `websocket_handshake_request_info.cc`,
//!   `websocket_handshake_request_info.h`,
//!   `websocket_handshake_response_info.cc`,
//!   `websocket_handshake_response_info.h`.
//!
//! Unit tests covered: `cert/cert_database_unittest.cc`,
//! `cert/signed_certificate_timestamp_unittest.cc` (in part),
//! `quic/network_connection_unittest.cc`, `spdy/spdy_session_key_unittest.cc`.
//!
//! ## Not ported
//!
//! - `SCTListToPrintableValues` and `NetLogSignedCertificateTimestampParams`
//!   (`ct_signed_certificate_timestamp_log_param.cc`). They read the fields of
//!   each SCT in a list. The list holds the `SignedCertificateTimestamp` marker
//!   trait of `net-ssl-s1`, which gives no access to the concrete SCT here, so
//!   the fields cannot be read. Exposing them needs a change in `net-ssl-s1`.
//! - `CertVerifyResult::NetLogParams` (`cert_verify_result.cc`). It needs the PEM
//!   chain of the verified certificate, which the `X509Certificate` trait does
//!   not expose, and the SCT fields, as above.
//! - The `X509Certificate` parsing and the PEM chain (`x509_certificate.cc`),
//!   which is not in this slice.
//! - The NSS and BoringSSL-backed code: the `ScopedCERTCertificate` deleter is a
//!   `Drop` on the implementor of `NssCertificate`, and the BoringSSL pki
//!   calendar encoding is behind the `DerTimeCodec` trait.
//! - The platform branches of `util.cc` (Windows and Apple) and the observer
//!   list of the threads: `ObserverListThreadSafe` is not ported, and
//!   `CertDatabase` is per thread.
//!
//! ## Tests not ported
//!
//! - `time_conversions_unittest.cc`: its calendar cases (the years, the
//!   day-of-month checks, and the rejection of `Time::Max` and `Time::Min`
//!   by BoringSSL) check the BoringSSL pki GeneralizedTime codec, which is the
//!   `DerTimeCodec` trait here. Only the glue of `time_conversions.cc` is
//!   tested in Rust, with a fake codec.
//! - `signed_certificate_timestamp_unittest.cc`: the `SignatureSchemeToString`
//!   assertions compare BoringSSL signature algorithm names such as
//!   `rsa_pkcs1_sha256`. Those names come from the BoringSSL table, which is
//!   behind the `SignatureAlgorithmNames` trait, so only the hex fallback is
//!   tested. The cases that build an SCT with `GetX509CertSCT` (in
//!   `net/test/ct_test_util.cc`, outside the slice) use an SCT built in the test
//!   instead.
//!
//! ## Differences from the C++
//!
//! - `SignedCertificateTimestamp::Version`, `Origin` and `WebSocketError` are
//!   newtypes over `i32` with associated constants. C++ enums are not closed,
//!   so any value is allowed.
//! - `base::Pickle` and `PickleIterator` are the `chromium-base` types, and
//!   `Persist` and `CreateFromPickle` take them as arguments.
//! - Out parameters are return values: `WaitForResult`, `GetMdnsReceiveEndPoint`
//!   and `GetNameForHttpsQuery` return `Option` or tuples, and `NetworkConnection`
//!   has `connection_description` returning `Option<&'static str>`.
//! - `SpdySessionKey::new` takes the `FeatureList` as an argument, as the other
//!   crates do, and the key implements `Ord` in the order of the C++ `operator<`.
//! - `CertDatabase` is a per-thread singleton, and its observers are `Rc` values
//!   held through `ObserverList`.
//! - The DER reader `Der` in `asn1_util.rs` replaces `bssl::der::Parser`, whose
//!   source is not in the tree, so its rules are not checked against it.
//! - `CertVerifyResult::crs_root_id` is `Option<i32>`, as the C++
//!   `std::optional<int32_t>`. The C++ field is compiled only when
//!   `CHROME_ROOT_STORE_SUPPORTED` is set. The Rust field is always present.
//! - Hash and signature names, `signature_scheme_to_string` and the
//!   `QuicCryptoClientConfigHandle` methods, go through traits, because the
//!   BoringSSL and quiche code they need are outside this crate.

pub mod asn1_util;
pub mod cert_database;
pub mod cert_net_fetcher;
pub mod cert_status_flags;
pub mod cert_verify_result;
pub mod ct_policy_status;
pub mod ct_sct_to_string;
pub mod ct_signed_certificate_timestamp_log_param;
pub mod ct_verifier;
pub mod dns_protocol;
pub mod multiplexed_session_creation_initiator;
pub mod network_connection;
pub mod quic_clock_skew_detector;
pub mod quic_crypto_client_config_handle;
pub mod quic_socket_config_step;
pub mod quic_zero_rtt_no_ticket_reason;
pub mod scoped_nss_types;
pub mod sct_status_flags;
pub mod secure_dns_mode;
pub mod signed_certificate_timestamp;
pub mod signed_certificate_timestamp_and_status;
pub mod spdy_session_key;
pub mod time_conversions;
pub mod util;
pub mod websocket_errors;
pub mod websocket_handshake_constants;
pub mod websocket_handshake_request_info;
pub mod websocket_handshake_response_info;
pub mod x509_certificate_net_log_param;
