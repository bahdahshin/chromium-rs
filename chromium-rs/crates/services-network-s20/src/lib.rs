// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `services/network/public/cpp`, of two files of
//! `services/device/generic_sensor` and of one file of `components/feed/core/v2`,
//! as listed in `PORTED.tsv`.
//!
//! C++ files covered (ported in full):
//! - `services/network/public/cpp/integrity_policy_parser.{h,cc}`:
//!   [`integrity_policy_parser`].
//! - `services/network/public/cpp/supports_loading_mode/supports_loading_mode_parser.{h,cc}`:
//!   [`supports_loading_mode_parser`].
//! - `services/network/public/cpp/spki_hash_set.{h,cc}`: [`spki_hash_set`].
//! - `services/network/public/cpp/default_credentials_mojom_traits.{h,cc}`:
//!   [`default_credentials_mojom_traits`].
//! - `services/network/public/cpp/storage_access_api_mojom_traits.{h,cc}`:
//!   [`storage_access_api_mojom_traits`].
//! - `services/network/public/cpp/integrity_metadata_mojom_traits.{h,cc}`:
//!   [`integrity_metadata_mojom_traits`].
//! - `services/network/public/cpp/parsed_request_cookie_mojom_traits.{h,cc}`:
//!   [`parsed_request_cookie_mojom_traits`].
//! - `services/network/public/cpp/web_transport_send_stream_stats_mojom_traits.{h,cc}`:
//!   [`web_transport_send_stream_stats_mojom_traits`].
//! - `services/network/public/cpp/http_response_headers_mojom_traits.{h,cc}`:
//!   [`http_response_headers_mojom_traits`].
//! - `services/network/public/cpp/ip_endpoint_mojom_traits.{h,cc}`:
//!   [`ip_endpoint_mojom_traits`]. The `IPAddress` read that it needs is
//!   [`ip_endpoint_mojom_traits::read_ip_address`], with the rule of
//!   `ip_address_mojom_traits.cc`.
//! - `services/network/public/cpp/signed_certificate_timestamp_and_status_mojom_traits.{h,cc}`:
//!   [`signed_certificate_timestamp_and_status_mojom_traits`].
//! - `services/network/public/cpp/cookie_encryption_provider_impl.{h,cc}`:
//!   [`cookie_encryption_provider_impl`], with the typemap of the encryptor
//!   passed in (see below).
//! - `services/network/public/cpp/proxy_config_with_annotation_mojom_traits.{h,cc}`:
//!   [`proxy_config_with_annotation_mojom_traits`], which calls the conversion
//!   of `services-network-s15`.
//! - `components/feed/core/v2/feed_network_impl.{h,cc}`: the identity manager,
//!   the loader factory, the preferences, the gzip compressor and the
//!   metrics reporter are traits of [`feed_network_impl`]. The
//!   `SimpleURLLoader` results are a [`feed_network_impl::LoaderOutcome`].
//!   The access token timeout is posted to the `TaskQueue` in
//!   [`feed_network_impl::FeedNetworkServices`].
//! - `services/device/generic_sensor/orientation_quaternion_fusion_algorithm_using_euler_angles.{h,cc}`:
//!   [`orientation_quaternion_fusion_algorithm_using_euler_angles`], with its two
//!   unit tests.
//!
//! C++ files whose logic is in another crate, and which are re-exported or
//! called from here:
//! - `services/device/generic_sensor/absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer.{h,cc}`:
//!   [`absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer`]
//!   re-exports the algorithm of `services-device-s4`. The twelve unit tests
//!   are ported in that module.
//!
//! - `components/feed/core/v2/feed_network_impl.{h,cc}`: [`feed_network_impl`],
//!   with its services as traits (see below). Tracing is left out.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! The algorithm of `services/device/generic_sensor/absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer.{h,cc}`
//! is not written in this crate. It is the file of `services-device-s4`, which
//! this crate re-exports. Only its unit test is ported here.
//!
//! ## Tests not ported
//!
//! The C++ tests of the files listed above are ported, with the fakes that they
//! need. The two tests of
//! `services/network/public/cpp/ssl_info_mojom_traits_unittest.cc` (`Default`
//! and `NonDefault`) are ported in [`ssl_info_mojom_traits`]. The
//! `NonDefault` test uses fake certificates and a fake SCT, since the real test
//! certificate files are not in this crate.
//!
//! ## Differences from the C++
//!
//! - `ParseIntegrityPolicyFromHeaders` takes the [`chromium_base::feature::FeatureList`]
//!   that the C++ reads from the global feature list. The `CHECK` on
//!   `kIntegrityPolicyScript` is an `assert!`.
//! - The messages of the integrity policy parser are `String`s, as the mojom
//!   type holds them. A header value that is not UTF-8 is shown with lossy
//!   replacement in those messages only; the parse itself works on bytes.
//! - `CreateSPKIHashSet` does not log the invalid fingerprints.
//! - The `ParsedRequestCookie` of `net::cookie_util` is a `(String, String)` pair.
//! - `ssl_info_mojom_traits`: the write direction takes the SCT writer as a
//!   [`ssl_info_mojom_traits::SignedCertificateTimestampToMojom`] trait,
//!   which the caller implements with the `StructTraits` of the concrete SCT
//!   type. The SCT fields are not reachable through the marker trait of
//!   `net_ssl_s1`. A null SCT, or an SCT or status without a mojom form,
//!   refuses the whole `SSLInfo`.
//! - `cookie_encryption_provider_impl`: the C++ raw pointer to the
//!   `OSCryptAsync` is an `Rc`. The C++ typemap of `os_crypt_async::Encryptor`
//!   to the mojom struct is passed in as [`cookie_encryption_provider_impl::EncryptorToMojom`],
//!   because `components-services-s1` has no accessor for the keys of an
//!   `Encryptor`. The receiver holds a `Weak` reference to the implementation.
//! - `orientation_quaternion_fusion_algorithm_using_euler_angles`: the
//!   `FusionSources` of the C++ `fusion_sensor_` is a `Weak` trait object.
//! - `feed_network_impl`: the 33 tests of `feed_network_impl_unittest.cc` are in
//!   `feed_network_impl/tests.rs`, in the C++ order, with the same inputs and
//!   expected values. The C++ fixture's services are fakes in that file: the
//!   identity manager (automatic token issue, pending fetches that time out on
//!   the mock clock), the loader factory (a load is matched to a response by its
//!   URL, and times out on the mock clock), the preferences, the metrics reporter
//!   (it records the three UMA histograms of the C++ static function), and the
//!   gzip compressor. The gzip fake writes one stored block, not a deflate
//!   stream, and the test reads it back with its own reader. The C++ variations
//!   header is added by the real loader factory, which is not in this crate.
//! - The test `Receiver` replaces `CallbackReceiver`. Its `get` does not wait:
//!   the tests run the task queue first, as the C++ `RunAndGetResult` does.
//! - `absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer`:
//!   the twelve tests compare their inputs and expected values with the C++
//!   tests. The algorithm itself is in `services-device-s4`.

pub mod absolute_orientation_euler_angles_fusion_algorithm_using_accelerometer_and_magnetometer;
pub mod cookie_encryption_provider_impl;
pub mod default_credentials_mojom_traits;
pub mod feed_network_impl;
pub mod http_response_headers_mojom_traits;
pub mod integrity_metadata_mojom_traits;
pub mod integrity_policy_parser;
pub mod ip_endpoint_mojom_traits;
pub mod orientation_quaternion_fusion_algorithm_using_euler_angles;
pub mod parsed_request_cookie_mojom_traits;
pub mod proxy_config_with_annotation_mojom_traits;
pub mod signed_certificate_timestamp_and_status_mojom_traits;
pub mod spki_hash_set;
pub mod ssl_info_mojom_traits;
pub mod storage_access_api_mojom_traits;
pub mod supports_loading_mode_parser;
pub mod web_transport_send_stream_stats_mojom_traits;
