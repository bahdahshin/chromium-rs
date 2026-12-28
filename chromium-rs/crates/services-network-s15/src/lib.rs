// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of Chromium's `services/network/public/cpp`,
//! `services/video_capture` and `services/webnn/public/mojom`: the mojom traits
//! and the helpers of network services that the C++ keeps out of the network
//! service itself.
//!
//! Each C++ file is one module with the same name, except that the proxy,
//! permissions policy and devtools helpers keep their C++ names too:
//!
//! - `cookie_manager_shared_mojom_traits`, `cross_origin_opener_policy`,
//!   `cross_origin_opener_policy_mojom_traits`,
//!   `declarative_performance_observer_parser`, `devices_changed_notifier`,
//!   `devtools_observer_util`, `network_interface_change_listener_mojom_traits`,
//!   `network_isolation_partition_mojom_traits`,
//!   `not_implemented_url_loader_factory`, `ocsp_verify_result_mojom_traits`,
//!   `permissions_policy_features_internal`, `proxy_config_mojom_traits`,
//!   `reporting_api_endpoint_mojom_traits`, `self_deleting_url_loader_factory`,
//!   `source_type_mojom_traits`, `supported_data_types_mojom_traits`,
//!   `x509_certificate_mojom_traits`.
//!
//! Two files that are in no slice are ported as well, since the proxy tests
//! need them: `proxy_config_with_annotation_mojom_traits` (the traits of
//! `net::ProxyConfigWithAnnotation`) and the traits of the mutable traffic
//! annotation tag, which are in the same module.
//!
//! The per-function status is in `PORTED.tsv`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - The crash keys and `DUMP_WILL_BE_NOTREACHED` of
//!   `NotImplementedURLLoaderFactory`, and `base::debug::DumpWithoutCrashing` in
//!   the proxy bypass-rule read. These are crash reports and are not ported; the
//!   reads and the creations still behave as in C++.
//! - The `DCHECK`s of sequence affinity in `DevicesChangedNotifier`.
//! - The `ProxyChain`, `ProxyServer`, `SchemeHostPort` and origin conversions, and
//!   the referrer policy, request priority and trust token conversions. Their traits are in other
//!   C++ headers that are not in this slice, so the callers provide them, see
//!   the `ProxyMojomConverters` trait and the closures of
//!   `devtools_observer_util::RequestConversions`.
//! - The `SchemefulSite` and `CookiePartitionKey` mojom traits. They are in
//!   `services-network-s10` (`cookie_manager_mojom_traits`), and this crate uses
//!   them in its cookie tests only, as a dev-dependency.
//!
//! ## Tests not ported
//!
//! Every C++ unit test of the slice is listed here, in the order of its C++
//! file. All of them are ported, with these differences.
//!
//! - `proxy_config_mojom_traits_unittest.cc`: all fourteen tests are ported. They
//!   round-trip a `ProxyConfigWithAnnotation` with the traits of
//!   `proxy_config_with_annotation_mojom_traits`, and compare its value and its
//!   traffic annotation.
//!
//! All other C++ tests of the slice are ported: the cookie inclusion status
//! round trips, the cookie exemption reason, the `SiteForCookies` and cookie
//! partition key round trips, the declarative performance observer parser (10),
//! the network interface change listener (3), the self-deleting loader factory
//! (1), and the devices changed notifier (1).
//!
//! ## Differences from the C++
//!
//! - The C++ process-wide caches (`NoDestructor` in the permissions policy)
//!   are per-thread caches here. The feature list is passed in as a
//!   `FeatureList` instead of being read from the global feature list.
//! - `base::SystemMonitor` is the trait `SystemMonitor` and `base::SystemMonitor::DeviceType`
//!   is the enum `DeviceType`, which has only the video capture device and the other devices.
//! - The sequence of the C++ `DevicesChangedNotifier` is the `TaskQueue` that it
//!   is created with, and its observers are called in the order they were added.
//! - `ocsp_verify_result_mojom_traits` uses a local stand-in for the BoringSSL
//!   enum `bssl::OCSPVerifyResult::ResponseStatus`, because no crate holds that
//!   type. The revocation status and the result struct are those of `net-cert-s6`.
//! - `devtools_observer_util::extract_dev_tools_info_from_response_head` returns
//!   `None` when the response head has no headers, since the mojom struct of
//!   DevTools needs them and the response head does not.
//! - The C++ `int` resource type of a request becomes a `u32` in the DevTools
//!   struct, as the mojom field is declared.
//! - `SelfDeletingUrlLoaderFactory::report_bad_message` takes the id of the
//!   receiver that received the message, and the reporter, as parameters: the
//!   bindings have no dispatch context that gives them. The C++ deletes the
//!   factory at once when no receiver is left; here it is deleted when the last
//!   reference to it is dropped.

pub mod cookie_manager_shared_mojom_traits;
pub mod cross_origin_opener_policy;
pub mod cross_origin_opener_policy_mojom_traits;
pub mod declarative_performance_observer_parser;
pub mod devices_changed_notifier;
pub mod devtools_observer_util;
pub mod network_interface_change_listener_mojom_traits;
pub mod network_isolation_partition_mojom_traits;
pub mod not_implemented_url_loader_factory;
pub mod ocsp_verify_result_mojom_traits;
pub mod permissions_policy_features_internal;
pub mod proxy_config_mojom_traits;
pub mod proxy_config_with_annotation_mojom_traits;
pub mod reporting_api_endpoint_mojom_traits;
pub mod self_deleting_url_loader_factory;
pub mod source_type_mojom_traits;
pub mod supported_data_types_mojom_traits;
pub mod x509_certificate_mojom_traits;
