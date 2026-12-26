// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of shared headers from Chromium's `net/cert`, `net/ssl` and
//! `net/quic`, for Linux and ChromeOS.
//!
//! ## C++ files covered
//!
//! - `net/cert/cert_verifier.h` and `net/cert/cert_verifier.cc` as
//!   [`cert_verifier`]
//! - `net/cert/sct_auditing_delegate.h` as [`sct_auditing_delegate`]
//! - `net/ssl/ssl_config_service.h` and `net/ssl/ssl_config_service.cc` as
//!   [`ssl_config_service`]
//! - `net/ssl/ssl_key_logger.h` and `net/ssl/ssl_key_logger.cc` as
//!   [`ssl_key_logger`]
//! - `net/quic/quic_context.h` and `net/quic/quic_context.cc` as
//!   [`quic_context`]
//!
//! ## Not ported
//!
//! - The implementations of [`cert_verifier::CertVerifier`]:
//!   `MultiThreadedCertVerifier`, `CachingCertVerifier` and
//!   `CoalescingCertVerifier`. The static `CertVerifier::CreateDefault` and
//!   `CertVerifier::CreateDefaultWithoutCaching` build them, and they are
//!   missing. `DefaultCertVerifyProcFactory` is missing for the same reason.
//! - `CertVerifyResult`, `CertNetFetcher`, `CertVerifyProc` and the
//!   `CertVerifyProc` builtins. The interfaces take them as associated types.
//! - `net/cert/x509_util.h`. The SHA-256 key of `RequestParams` reads the
//!   certificate bytes through [`net_ssl_s1::x509_certificate::CryptoBuffer`].
//! - The SHA-256 itself. [`cert_verifier::RequestParams::new`] takes a
//!   [`third_party_api::crypto::Digest`].
//! - The QUICHE types: the connection helper, the clock, the random generator
//!   and the crypto client config. They are traits here, and the caller
//!   supplies the implementations. The QUICHE constants are [`quic_context::QuicConstants`].
//! - The default `QuicContext()` constructor, which builds a
//!   `QuicChromiumConnectionHelper`. The caller passes the helper to
//!   `QuicContext::new`.
//! - `net/ssl/cert_compression.h`. `configure_certificate_compression` is a
//!   method of [`quic_context::QuicCryptoClientConfig`].
//! - The `DCHECK`s of the C++ files.
//!
//! ## Tests not ported
//!
//! - `cert_verifier_unittest.cc` uses real certificates from files and the
//!   X.509 parser, which is not ported. The comparison test is written with
//!   fake certificates instead, in [`cert_verifier`].
//! - `ssl_config_service_unittest.cc` is ported in [`ssl_config_service`].
//!   Its feature tests use [`chromium_base::feature::FeatureList`] instead of
//!   `ScopedFeatureList`.
//!
//! ## Differences from the C++
//!
//! - `RequestParams` takes the hostname as `&str`. Canonical hostnames are
//!   ASCII. The OCSP response and the SCT list are bytes.
//! - `RequestParams::flags` of the default value is 0. The C++ leaves it
//!   uninitialized.
//! - The `Request` and `Observer` interfaces do not have C++ reference
//!   counting. Observers are passed as `&Arc<dyn Observer>` and kept as
//!   [`std::sync::Weak`].
//! - `SSLConfigService` keeps its observers in an [`ssl_config_service::ObserverList`],
//!   which is the state of the C++ base class.
//! - `SSLContextConfig::SelectAllTrustAnchorIDs` takes `now`, which the C++
//!   reads from `base::Time::Now()`. `RequestServerPadding` and
//!   `GetSupportedGroups` take the [`chromium_base::feature::FeatureList`].
//! - The SSL key logger is a process-wide static behind a mutex. The
//!   callback takes only the line, since the `SSL` pointer is not used.
//! - The `QuicContext` methods that return QUICHE pointers return references
//!   to trait objects. The helper is never null, so `SetHelperForTesting(nullptr)`
//!   is not possible.
//! - `GetDefaultVersion` and `SelectQuicVersion` return `Unsupported` for an
//!   empty version list, where C++ reads past the end of it.

pub mod cert_verifier;
pub mod quic_context;
pub mod sct_auditing_delegate;
pub mod ssl_config_service;
pub mod ssl_key_logger;
