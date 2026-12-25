// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `net/ssl`, `net/cert` and `net/dns/public`,
//! for Linux and ChromeOS.
//!
//! ## C++ files covered
//!
//! - `net/ssl/ssl_config.h` and `net/ssl/ssl_config.cc` as [`ssl_config`]
//! - `net/ssl/ssl_info.h` and `net/ssl/ssl_info.cc` as [`ssl_info`]
//! - `net/ssl/ssl_cert_request_info.h` as [`ssl_cert_request_info`]
//! - `net/cert/x509_certificate.h` as the [`x509_certificate`] interface
//! - `net/dns/public/secure_dns_policy.h` and `.cc` as [`secure_dns_policy`]
//! - `net/dns/public/resolution_details.h` as [`resolution_details`]
//! - `net/socket/next_proto.h` and `.cc` as [`next_proto`]
//!
//! The headers that these files need, and which have no crate, are ported
//! only as far as these files use them: [`cert_status_flags`],
//! [`ct_policy_status`], [`sct_status_flags`] and
//! [`signed_certificate_timestamp_and_status`].
//!
//! ## Not ported
//!
//! - `net/cert/x509_certificate.cc`, which parses certificates and calls
//!   BoringSSL. [`x509_certificate::X509Certificate`] is a trait, so the
//!   caller supplies the implementation. Its static constructors are not in
//!   the trait.
//! - `net/cert/x509_cert_types.h`, `net/cert/cert_verifier.h`, and the
//!   `net/cert/ct_*` classes. Only the parts that these files use are here.
//!   [`ssl_config`] holds the one `CertVerifier` flag it needs.
//! - The CT `SignedCertificateTimestamp` class.
//!   [`signed_certificate_timestamp_and_status::SignedCertificateTimestamp`]
//!   is a marker trait with no methods.
//! - `ssl_cert_request_info.cc` is ported only for the reset of the fields.
//! - The `operator<<` and `ToString` helpers that the C++ headers do not
//!   declare here.
//!
//! ## Tests not ported
//!
//! - `ssl_config_unittest.cc`, `ssl_info` and `x509_certificate_unittest.cc`.
//!   They use real certificates, which need the parser that is not ported.
//!
//! ## Differences from the C++
//!
//! - [`ssl_config::SSLConfig::is_allowed_bad_cert`] skips an entry with no
//!   certificate.
//! - `SSLInfo::crs_root_id` is always a field here. The C++ field is present
//!   only when `CHROME_ROOT_STORE_SUPPORTED` is set.
//! - The `SSLInfo` default for `signed_certificate_timestamps` is empty, and
//!   the C++ `SCTVerifyStatus` default is `None`, not uninitialized.
//! - `resolution_details` re-exports the mojom structs from `chromium-mojom`,
//!   as `net-base-s4` does, so the C++ enumerators `kUnknown`, `kCache`, ...
//!   keep their names.
//! - `SetValidStartForTesting` and `SetValidExpiryForTesting` take `&mut self`,
//!   not a const object.

pub mod cert_status_flags;
pub mod ct_policy_status;
pub mod next_proto;
pub mod resolution_details;
pub mod sct_status_flags;
pub mod secure_dns_policy;
pub mod signed_certificate_timestamp_and_status;
pub mod ssl_cert_request_info;
pub mod ssl_config;
pub mod ssl_info;
pub mod x509_certificate;
