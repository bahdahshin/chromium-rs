// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of slice 48 of Chromium's `chrome/browser` C++ code.
//!
//! ## State
//!
//! This crate has not been accepted, because the session prewarmer, the
//! redirection connector and the request tracker are not ported, and many
//! files have not been compared with the C++.
//!
//! ## Ported
//!
//! - `chrome/browser/metrics/bluetooth_metrics_provider.{h,cc}`: module
//!   [`bluetooth_metrics_provider`].
//! - `chrome/browser/media_galleries/fileapi/media_file_validator_factory.{h,cc}`:
//!   module [`media_file_validator_factory`].
//! - `chrome/browser/nearby_sharing/certificates/common.{h,cc}`: module
//!   [`nearby_certificates_common`].
//! - `chrome/browser/nearby_sharing/instantmessaging/stream_parser.{h,cc}`:
//!   module [`stream_parser`].
//! - `chrome/browser/notifications/scheduler/public/` `client_overview`,
//!   `finds_agent`, `notification_background_task_scheduler`,
//!   `notification_entry`, `notification_params` and `tips_agent`: modules of
//!   the same names.
//! - `chrome/browser/notifications/scheduler/notification_background_task_scheduler_impl.{h,cc}`:
//!   module [`notification_background_task_scheduler_impl`].
//! - `chrome/browser/nearby_sharing/instantmessaging/token_fetcher.{h,cc}`:
//!   module [`token_fetcher`]. The identity manager is the trait
//!   `TokenFetcherIdentityManager`, and a running fetch is a handle that the
//!   identity manager returns.
//! - `chrome/browser/media/router/providers/openscreen/network_service_async_packet_sender.{h,cc}`:
//!   module [`network_service_async_packet_sender`]. The network context is the
//!   trait `CreateUdpSocket`, which every `NetworkContext` implements.
//! - `chrome/browser/net/chrome_report_sender.{h,cc}`: module
//!   [`chrome_report_sender`]. `SendReport` is `send_report`.
//! - `chrome/browser/net/dns_probe_runner.{h,cc}`: module [`dns_probe_runner`].
//!   The network context is the trait `CreateHostResolver`, which every
//!   `NetworkContext` implements. `DnsProbeRunner` takes the `TaskQueue`.
//! - `chrome/browser/net/secure_dns_util.{h,cc}`: module [`secure_dns_util`].
//!   `SelectEnabledProviders` takes the `FeatureList` and the histograms are
//!   passed in.
//! - `chrome/browser/new_tab_page/modules/v2/most_relevant_tab_resumption/url_visit_types_mojom_traits.h`:
//!   module [`url_visit_types_mojom_traits`]. The generated `FormFactor` enum
//!   is written here with the values of `url_visit_types.mojom`.
//!
//! ## Not ported
//!
//! - `chrome/browser/loader/from_gws_navigation_and_keep_alive_request_tracker.{h,cc}`
//! - `chrome/browser/media/redirection_connector.{h,cc}`
//! - `chrome/browser/net/device_bound_session_prewarmer.{h,cc}`
//!
//! ## Tests not ported
//!
//! - `nearby_sharing/certificates/common_unittest.cc`:
//!   `ValidityPeriod_PrivateCertificate` and `ValidityPeriod_PublicCertificate`
//!   build their certificates with `NearbySharePrivateCertificate` and
//!   `NearbyShareDecryptedPublicCertificate`. Their implementation files are in
//!   no slice. The boundary cases are checked with explicit times in the tests
//!   of `nearby_certificates_common`. `AuthenticationTokenHash` is ported.
//! - `nearby_sharing/instantmessaging/stream_parser_unittest.cc`: the eight
//!   `TEST_F` cases compare the generated `StreamBody` and
//!   `ReceiveMessagesResponse` protocol buffers, which no crate has. The tests in
//!   `stream_parser` use hand-written wire bytes and a test response type, with
//!   the same split points.
//! - The unit tests of the other files are not ported.
//!
//! ## Differences from the C++
//!
//! - The HKDF and random functions of `nearby_certificates_common` take the
//!   primitives and the random source as trait objects, instead of using the
//!   global crypto library.
//! - `NotificationEntry` and `NotificationParams` take a `Clock` or a
//!   `UuidGenerator` where the C++ constructors read the time or generate a
//!   UUID.
//! - `BluetoothMetricsProvider` takes the histogram sink and a function for
//!   `IsFlossEnabled()`.
//! - `MediaFileValidatorFactory` takes the image decoder and the task queue for
//!   its image validator.
//! - `StreamParser` takes the function that decodes a response.
//! - `NotificationBackgroundTaskSchedulerImpl` does not write the
//!   `NOTIMPLEMENTED()` log message.
//! - `NotificationEntry` and `NotificationParams` have no `operator==`
//!   for `NotificationEntry`, because `NotificationData` has no equality.
//! - `TokenFetcher` holds its identity manager as an `Rc`, not as a raw
//!   pointer. Its callbacks hold a `Weak` pointer to the fetch state.
//! - `NetworkServiceAsyncPacketSender::new` takes the `TaskQueue` that the
//!   mojo pipe delivers on. A moved-from sender does not exist in Rust, so the
//!   unbound branch of `SendTo` is kept but is never taken.
//! - `send_report` takes a `Report` with the URL, content type and body as
//!   bytes. The C++ `SimpleURLLoaderOwner` is an `Rc` held by the loader's
//!   callbacks, released when the loader reports the result.
//! - `DnsProbeRunner` takes the `TaskQueue` that its mojo pipes deliver on, and
//!   the DNS configuration overrides in the mojom form that
//!   `CreateHostResolver` takes. `secure_dns_util::make_probe_runner` builds
//!   that form from the DNS-over-HTTPS config. The URI template expansion of
//!   the DoH tests is a stand-in that accepts literal text and `{?dns}`.
//! - `secure_dns_util::select_enabled_providers` takes the `FeatureList` it
//!   checks, and the histogram functions take the `Histograms` they record to.
//! - The `SimpleURLLoader` environment of the `chrome_report_sender` tests
//!   is a fake whose watchers never report a pipe as ready. The responses in
//!   the tests have no body, and the upload body is not checked.

pub mod bluetooth_metrics_provider;
pub mod chrome_report_sender;
pub mod client_overview;
pub mod dns_probe_runner;
pub mod finds_agent;
pub mod media_file_validator_factory;
pub mod nearby_certificates_common;
pub mod network_service_async_packet_sender;
pub mod notification_background_task_scheduler;
pub mod notification_background_task_scheduler_impl;
pub mod notification_entry;
pub mod notification_params;
pub mod secure_dns_util;
pub mod stream_parser;
pub mod tips_agent;
pub mod token_fetcher;
pub mod url_visit_types_mojom_traits;
