// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of slice net-http-s12 of Chromium's `net/http`, `net/cert`,
//! `net/quic`, `device/bluetooth` and `device/fido`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `net/http/http_auth_handler_digest.h`, `net/http/http_auth_handler_digest.cc`:
//!   [`http_auth_handler_digest`], with its tests.
//! - `net/quic/quic_network_connectivity_tracker.h`,
//!   `net/quic/quic_network_connectivity_tracker.cc`:
//!   [`quic_network_connectivity_tracker`], with its tests.
//! - `net/cert/do_nothing_ct_verifier.h`, `net/cert/do_nothing_ct_verifier.cc`:
//!   [`do_nothing_ct_verifier`].
//! - `net/cert/x509_cert_types.h`, `net/cert/x509_cert_types.cc`:
//!   [`x509_cert_types`], partly: see "Not ported".
//! - `net/ssl/client_cert_matcher.h`, `net/ssl/client_cert_matcher.cc`:
//!   [`client_cert_matcher`], partly: see "Differences from the C++".
//! - `device/bluetooth/discovery_session.h`, `device/bluetooth/discovery_session.cc`:
//!   [`bluetooth_discovery_session`].
//! - `net/http/http_proxy_client_socket.h`, `net/http/http_proxy_client_socket.cc`:
//!   [`http_proxy_client_socket`], with its tests, except the Android-only part of
//!   `HttpProxyClientSocketTest.Tag`. See "Differences from the C++".
//! - `device/bluetooth/server_socket.h`, `device/bluetooth/server_socket.cc`:
//!   [`server_socket`], with its tests.
//! - `device/fido/enclave/enclave_discovery.h`, `device/fido/enclave/enclave_discovery.cc`:
//!   [`enclave_discovery`]. There is no unit test file for it.
//! - `device/bluetooth/public/mojom/gatt_result_type_converter.h`:
//!   [`bluetooth_gatt_result`].
//!
//! ## Not ported
//!
//! - The `DCHECK`s and `DVLOG` logging of the files above. The `LOG(ERROR)` of
//!   `ServerSocket::OnAcceptError` is not written either.
//! - `net/http/http_proxy_client_socket.cc`: the Android branch of `ApplySocketTag`.
//! - `net/cert/x509_cert_types.cc`: the name parser. BoringSSL's `bssl::ParseName`
//!   and `X509NameAttribute::ValueAsStringWithUnsafeOptions` are the traits
//!   [`x509_cert_types::NameParser`] and [`x509_cert_types::X509NameAttribute`].
//!   The caller implements them.
//! - `net/http/http_auth_handler_digest.cc`: the BoringSSL digest context
//!   (`EVP_DigestInit` and the others). The hashes are the trait
//!   [`http_auth_handler_digest::DigestPrimitives`].
//!
//! ## Tests not ported
//!
//! - `net/cert/x509_cert_types_unittest.cc`: the six `X509TypesTest.ParseDN*` tests
//!   are ported in `x509_cert_types::unittest`. BoringSSL's name parser is not
//!   ported, so those tests use a small BER parser of the name structure as the
//!   test double of [`x509_cert_types::NameParser`].
//! - `net/http/http_proxy_client_socket_unittest.cc`: `HttpProxyClientSocketTest.Tag`
//!   is ported only for the forwarding of the tag to the transport socket. Its
//!   Android-only checks are not compiled.
//! - `net/http/http_auth_handler_digest_unittest.cc`: `DigestAuthDoesNotCrash` is a
//!   `FUZZ_TEST` for the fuzztest framework, which is not in the crate. Its body is
//!   `http_auth_handler_digest::tests::digest_auth_does_not_crash`, run on four
//!   fixed inputs and not on the fuzzer dictionary.
//!
//! ## Differences from the C++
//!
//! - `HttpAuthHandlerDigest::Factory` takes the hashes ([`http_auth_handler_digest::DigestPrimitives`])
//!   and a random source (`SecureRandom`) when it is made. C++ uses BoringSSL and
//!   `crypto::RandBytes` directly.
//! - The ISO-8859-1 realm is decoded byte by byte, which is exact for that charset,
//!   and never fails, as the C++ `ConvertToUtf8AndNormalize` does not for it.
//! - The digest token is a `String` in the handler trait. A realm, nonce or opaque
//!   value that is not UTF-8 cannot be sent, and the handler returns `ERR_INVALID_RESPONSE`.
//! - `GenerateAuthTokenImpl` with no credentials returns `ERR_INVALID_AUTH_CREDENTIALS`.
//!   Digest does not allow default credentials, so a caller that follows the
//!   handler's contract never gets this.
//! - `QuicNetworkConnectivityTracker` registers an observer object that shares its
//!   flag, so the global observer list holds no cycle to the tracker.
//! - `CertPrincipal` is in `net-ssl-s1`. Its methods are the extension trait
//!   [`x509_cert_types::CertPrincipalExt`].
//! - `ClientCertIssuerSource::GetCertsByName` takes `&self`, so a collection of sources
//!   can be searched while it is borrowed.
//! - `FilterMatchingClientCertIdentities` does not set the intermediates of the
//!   identities in place. `X509Certificate` has no clone with different
//!   intermediates, and the identity trait gives no mutable access to its data.
//!   It returns each kept identity with its intermediates. Its sort is stable,
//!   where the C++ sort is not. The clock is a parameter, where the C++ reads the
//!   system time.
//! - `DiscoverySession::Stop` stops the platform session with no-op callbacks and
//!   replies with success, as the C++ does.
//! - `HttpProxyClientSocket` is shared through an `Rc<RefCell<_>>`, and its callbacks
//!   hold a `Weak` to it. Its auth controller is a trait object
//!   ([`http_proxy_client_socket::TunnelAuthController`]). With no controller, a 407
//!   fails with `ERR_TUNNEL_CONNECTION_FAILED`. The NetLog events use the socket's
//!   own source. The HTTP stream parser needs a `'static` source, so no NetLog is
//!   captured. Dropping the tunnel disconnects the socket only when no other holder
//!   has it borrowed at that moment. The C++ destructor always disconnects it.
//! - `ServerSocket` takes the data pipes and the device info from a
//!   [`server_socket::ServerSocketEnv`]. The device passed by the platform socket is a
//!   marker trait with no methods, so its name cannot be read directly.
//! - `EnclaveAuthenticatorDiscovery` takes the enclave dependencies as a closure that
//!   makes them for each authenticator, and the random source as a parameter.

pub mod bluetooth_discovery_session;
pub mod bluetooth_gatt_result;
pub mod client_cert_matcher;
pub mod do_nothing_ct_verifier;
pub mod enclave_discovery;
pub mod http_auth_handler_digest;
pub mod http_proxy_client_socket;
pub mod quic_network_connectivity_tracker;
pub mod server_socket;
pub mod x509_cert_types;
