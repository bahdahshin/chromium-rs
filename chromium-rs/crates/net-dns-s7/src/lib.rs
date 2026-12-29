// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the net/dns, net/spdy, net/ssl, net/http (basic auth), net/filter
//! (zstd), net/cert/internal (NSS trust store), services/device/generic_sensor
//! (fusion algorithms) and services/device/geolocation (empty Wi-Fi provider)
//! files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! No file of this slice is missing. Two library dependencies are traits that
//! the caller implements:
//! - zstd's streaming decoder is [`zstd_source_stream::ZstdDecoder`], created by
//!   a [`zstd_source_stream::ZstdDecoderFactory`]. This workspace has no zstd
//!   decoder.
//! - NSS is [`trust_store_nss::Nss`]. This workspace has no NSS binding.
//!
//! ## Tests not ported
//!
//! - The 15 tests of `net/filter/zstd_source_stream_unittest.cc` are not
//!   ported by name. They decode real zstd frames from
//!   `net/data/filter_unittests` (`google.zst`, `google.szst`, `test.dict`) and
//!   compare the output bytes. Those expected bytes are what libzstd produces,
//!   so the tests need a zstd decoder behind `ZstdDecoderFactory`. The stream
//!   logic they reach is covered by the tests in `zstd_source_stream::tests`,
//!   which use a scripted decoder. This workspace has no zstd decoder crate.
//!
//! The tests that are ported in addition:
//! - All 41 `TEST_F` cases of `net/dns/host_resolver_cache_unittest.cc` are
//!   ported in `host_resolver_cache::tests` and its submodules, with the fuzz
//!   seed of the same file. The fuzzer's random mutator is not ported.
//! - The 30 `TEST_F` cases of `net/cert/internal/trust_store_nss_unittest.cc`
//!   and the typed suites `CertIssuerSourceSyncTest` (five cases) and
//!   `CertIssuerSourceSyncNotNormalizedTest` (one case) are ported in
//!   `trust_store_nss::nss_tests`. They run against an in-memory `Nss`
//!   implementation (`Db`, `FakeNss`) that holds the certificates loaded from
//!   `testdata/`, copied from `net/data`.
//!
//! The tests that are ported are `net/spdy/spdy_log_util_unittest.cc`,
//! `net/ssl/ssl_client_auth_cache_unittest.cc`,
//! `net/http/http_auth_handler_basic_unittest.cc` (its cases are ported as
//! `#[test]` functions in `http_auth_handler_basic`), and the four
//! `services/device/generic_sensor/*_unittest.cc` files, which are in the
//! `fusion_test_support` module plus each fusion algorithm's `tests` module.
//!
//! ## Differences from the C++
//!
//! - Time: one `Clock` trait stands in for both `base::Clock` and
//!   `base::TickClock`. `SSLClientAuthCache::add` takes the time as an
//!   argument instead of reading `base::Time::Now()`.
//! - The `Idna` converter is passed to `HostResolverCache::new`, not taken from
//!   a global. The name, dependency and feature objects that the C++ reads
//!   from globals are parameters of the functions that need them.
//! - `HostResolverCache` stores several results per key in a `Vec` (the C++
//!   uses a multimap).
//! - `elide_http_header_block_for_net_log` takes the header block as a slice
//!   of name and value pairs in insertion order, because quiche's
//!   `HttpHeaderBlock` is not in any crate. The auth-challenge splitter is a
//!   parameter.
//! - `HttpAuthHandlerBasic::Factory` takes the string-conversion helper
//!   (`NetStringUtil`) at construction, because no crate implements it.
//! - zstd: the decoder is [`zstd_source_stream::ZstdDecoder`]. Its allocations
//!   are counted by `AllocationTracker`, and `DumpWithoutCrashing` is an
//!   `Rc<dyn Fn(bool)>` in the environment.
//! - NSS: the NSS calls are [`trust_store_nss::Nss`]. The trust flags are three
//!   booleans, and the trust constructors are [`trust_store_nss::NssTrustValues`].
//! - NSS tests: the built-in root is `net/data/ssl/certificates/root_ca_cert.pem`
//!   placed in the fake root slot, because the NSS built-in module is not in
//!   this tree. `CERTDB_*` expectations are the [`trust_store_nss::SslTrustFlags`]
//!   values. `TrustedCertWithDifferentKey` uses the old and new roots of the
//!   rollover chain (same subject, different key) instead of a generated
//!   imposter, because no certificate builder is in the workspace.
//! - Host resolver tests: `Idna` is an ASCII-only fake, and the clock is
//!   `chromium_base::time::TestClock` for both wall and tick time.
//! - The SSL client certificate cache test fixtures use `FakeCert` and
//!   `FakeKey` in place of the C++ test data files loaded by
//!   `ImportCertFromFile`.
//! - Fused sensor sources are `Weak<dyn FusionSources>` held by the
//!   algorithm; a fusion algorithm that is used after its sources are dropped
//!   panics, as the C++ would dereference a null pointer.

pub mod empty_wifi_data_provider;
pub mod fusion_sources_link;
pub mod gravity_fusion_algorithm_using_accelerometer;
pub mod host_resolver_cache;
pub mod http_auth_handler_basic;
pub mod linear_acceleration_fusion_algorithm_using_accelerometer;
pub mod relative_orientation_euler_angles_fusion_algorithm_using_accelerometer;
pub mod relative_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_gyroscope;
pub mod spdy_log_util;
pub mod ssl_client_auth_cache;
pub mod ssl_config_service_defaults;
pub mod trust_store_nss;
pub mod zstd_source_stream;

#[cfg(test)]
mod fusion_test_support;
