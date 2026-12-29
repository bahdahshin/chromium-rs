// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the Chromium `services/network` slice `services-network-s22`.
//!
//! Covered C++ files:
//! - `services/network/public/cpp/*`: the parsers for content-language,
//!   COEP, COOP, document isolation policy and X-Frame-Options, and the
//!   mojom traits for cert verify results, hash values, host resolver
//!   endpoints, IP addresses, annotation tags, renderer process ids and
//!   shared dictionary isolation keys.
//! - `services/network/trust_tokens/trust_token_client_data_canonicalization.*`.
//! - `services/network/ignore_errors_cert_verifier.*`,
//!   `mojo_host_resolver_impl.*`, `multiple_durable_message_writer_impl.*`,
//!   `proxy_config_service_mojo.*`, `services/metrics/ukm_recorder_factory_impl.*`.
//! - `services/audio/ml_model_manager_impl.cc`.
//! - `services/webnn/public/mojom/context_properties_mojom_traits.h`.
//! - `device/fido/cable/noise.*`, and the FIDO user
//!   verification requirement and the BlueZ scan record wrapper functions in
//!   `device/bluetooth/bluez/ble_scan_parser/wrapper_functions.*`.
//!
//! ## State
//!
//! This crate has not been accepted, because several files and test files have
//! not been compared with the C++, and five C++ tests are not ported.
//!
//! ## Not ported
//!
//! - `ProxyConfigServiceMojo` as a `net::ProxyConfigService`: its
//!   `GetLatestProxyConfig` copies the configuration, and `ProxyConfig` has no
//!   copy. The methods are inherent methods instead.
//! - X509 certificate, OCSP, SCT and CT reads of `CertVerifyResult`, and the
//!   `IPEndPoint` and `ConnectionEndpointMetadata` reads of the host resolver
//!   endpoint: no mojom traits crate for them is in this slice, so the caller
//!   supplies those parts.
//! - Trust-token and proxy mojom `ReadDataTypeLimits` for WebNN data type
//!   limits: the caller supplies the conversion.
//!
//! ## Tests not ported
//!
//! - `ignore_errors_cert_verifier_unittest.cc`: `TestNoMatchCertOk` and
//!   `TestNoMatchCertError` load `ok_cert.pem` (`GetNonAllowlistedTestCert`),
//!   and `TestMatch` and `TestUserDataDirSwitchRequired` load
//!   `x509_verify_results.chain.pem` (`GetAllowlistedTestCert`). Both files
//!   are in `net/data/ssl/certificates` of the Chromium tree. This crate has
//!   no PEM certificate loader and no `X509Certificate` implementation, so
//!   these four are open, not ported.
//! - `proxy_config_service_mojo_unittest.cc`: `NonPollingPlatformDoesNotActivateFieldTrial`:
//!   it registers a field trial override and checks `IsTrialActive`.
//!   `chromium-base` has no `FieldTrialList` (it has only
//!   `hash_field_trial_name`), so the trial cannot be created or queried.
//! - `context_properties_mojom_traits_unittest.cc`: `Basic` is open: it is a
//!   round trip of a full `ContextProperties` table with a data type limits
//!   value for every operand, and that table is not written in this crate yet.
//!   The enum mappings are tested by `enum_values_round_trip`.
//!
//! ## Differences from the C++
//!
//! - `DCHECK` and `CHECK` become `debug_assert!` and `Option`/`bool` results;
//!   no code path panics on external data.
//! - `MutablePartialNetworkTrafficAnnotationTag` completing id hash code is
//!   `cfg!(debug_assertions)` in place of `!NDEBUG`, and `-1` otherwise.
//! - `UkmRecorderFactoryImpl` holds the receivers in a `ReceiverSet`, so the
//!   interfaces it creates end with the factory and are removed on disconnect.
//! - `MojoHostResolverImpl` cannot call its client synchronously inside
//!   `start`. The C++ contract returns `ERR_IO_PENDING` first.
//! - The jobs of `MojoHostResolverImpl` are in a map keyed by a number that
//!   never repeats, in place of the `std::list` of the C++. A job's key is its
//!   iterator.
//! - `MlModelManagerImpl` runs its file reads and their replies on the
//!   `TaskQueue` returned by `task_queue()`, in place of the thread pool and
//!   the sequence. The TFLite runtime is replaced by the `ModelFile` and
//!   `FlatBufferBuilder` traits.
//! - `ProxyConfigServiceMojo` keeps the configuration in an `Rc` and
//!   `GetLatestProxyConfig` returns it instead of copying it.
//!   `flush_poller_for_testing` takes the queue that the poller pipe delivers on.
//! - A configuration that does not convert from its mojom form is dropped and
//!   the state is left as it was. The C++ rejects the message and closes the
//!   pipe. `chromium-mojom` has no bad-message report, so the pipe stays open.
//! - `Noise` is an inherent type over a `Crypto` reference, not the
//!   `NoiseState` trait of `device-fido-cable-3`. `encrypt_and_hash` and
//!   `decrypt_and_hash` take the AEAD library of `crypto-s2`, which has
//!   associated data.
//! - Mojo objects are `Rc`-based: a `Receiver` is kept by its owner, and a
//!   `Remote` is dropped with its job.
//! - `MultipleDurableMessageWriterImpl` calls its messages through the trait
//!   `DevtoolsDurableMessage` of this crate. The four writer tests wrap the
//!   real `DevtoolsDurableMessage` of `services-network-s12` in a test type,
//!   so its accounting delegate and its eviction check run in those tests.

pub mod cert_verify_result_mojom_traits;
pub mod content_language_parser;
pub mod context_properties_mojom_traits;
pub mod cross_origin_embedder_policy_parser;
pub mod cross_origin_opener_policy_parser;
pub mod document_isolation_policy_parser;
pub mod fido_user_verification_requirement;
pub mod hash_value_mojom_traits;
pub mod host_resolver_endpoint_result_mojom_traits;
pub mod ignore_errors_cert_verifier;
pub mod ip_address_mojom_traits;
pub mod ml_model_manager_impl;
pub mod mojo_host_resolver_impl;
pub mod multiple_durable_message_writer_impl;
pub mod mutable_partial_network_traffic_annotation_tag_mojom_traits;
pub mod noise;
pub mod proxy_config_service_mojo;
pub mod renderer_process_id_mojom_traits;
pub mod shared_dictionary_isolation_key_mojom_traits;
#[cfg(test)]
pub mod test_support;
pub mod trust_token_client_data_canonicalization;
pub mod ukm_recorder_factory_impl;
pub mod wrapper_functions;
pub mod x_frame_options_parser;
