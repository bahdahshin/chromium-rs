// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `ash/webui` directories (slice 2).
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `ash/webui/annotator/public/cpp/annotator_client.{h,cc}`
//! - `ash/webui/camera_app_ui/camera_app_events_sender.{h,cc}`
//! - `ash/webui/diagnostics_ui/backend/system/cpu_usage_data.{h,cc}`
//! - `ash/webui/diagnostics_ui/mojom/network_provider_mojom_traits.{h,cc}`
//! - `ash/webui/eche_app_ui/feature_status_provider.{h,cc}`
//! - `ash/webui/help_app_ui/search/search_metadata.{h,cc}`
//! - `ash/webui/os_feedback_ui/backend/help_content_provider.{h,cc}`
//! - `ash/webui/projector_app/projector_app_client.{h,cc}`
//! - `ash/webui/projector_app/projector_oauth_token_fetcher.{h,cc}`
//! - `ash/webui/projector_app/projector_xhr_sender.{h,cc}`
//! - `ash/webui/projector_app/public/cpp/projector_app_constants.{h,cc}`
//! - `ash/webui/scanning/scanning_app_delegate.h`
//!
//! ## Not ported
//!
//! Every file of this slice is ported. No function is left out.
//!
//! ## Tests not ported
//!
//! Every test of the C++ unit tests of this slice is ported:
//!
//! - `camera_app_events_sender_unittest.cc`: all 14 tests, in
//!   `camera_app_events_sender_tests.rs`.
//! - `help_content_provider_unittest.cc`: all 10 tests, in
//!   `help_content_provider_tests.rs`.
//! - `cpu_usage_data_unittest.cc`: all 6 tests, in `cpu_usage_data.rs`.
//! - `network_provider_mojom_traits_unittest.cc`: both tests, as
//!   `security_type_table_matches_both_directions` and
//!   `authentication_type_table_matches_both_directions` in
//!   `network_provider_mojom_traits.rs`. The C++ `TestToMojom` and
//!   `TestFromMojom` check the same pairs in both directions.
//!
//! `projector_oauth_token_fetcher.rs` and `projector_xhr_sender.rs` have no C++
//! unit tests. Their tests in `projector_oauth_token_fetcher_tests.rs` and
//! `projector_xhr_sender_tests.rs` take their expected values from the C++
//! source.
//!
//! ## Differences from the C++
//!
//! - `AnnotatorClient` and `ProjectorAppClient` are traits. The C++ constructor
//!   registration is done by `AnnotatorClientRegistration::new` and
//!   `ProjectorAppClientRegistration::new`, and `get()` returns an `Rc`. The
//!   registration is per thread. `get()` always panics when nothing is
//!   registered. For `AnnotatorClient` the C++ checks this with `CHECK`; for
//!   `ProjectorAppClient` it checks with `DCHECK`, and a Rust reference cannot
//!   be null.
//! - `FeatureStatusProvider` is a trait with default methods. The observer list
//!   is `chromium_base::observers::ObserverList`, which holds observers weakly.
//! - `CpuUsageData` arithmetic wraps on overflow and underflow, as unsigned
//!   arithmetic does in C++.
//! - `ScanningAppDelegate`'s `BindScanServiceCallback` is an `Rc` of a
//!   function, since a repeating callback can be copied. The `ScanService`
//!   mojom is not in `chromium-mojom`, so `ScanService` is a marker trait.
//! - `base::FilePath` is `std::path::PathBuf` or `Path`. The
//!   `base::FilePath::CharType` constants are `&str`, as `char` is on Linux.
//! - `std::u16string` is `Vec<u16>`.
//! - `AnnotatorTool` is ported here, since its mojom type is not in
//!   `chromium-mojom`. `AnnotationsOverlayView`, `UntrustedAnnotatorPageHandlerImpl`,
//!   `SelectFilePolicy`, `WebUI` and `GetVideoResult` are marker traits.
//! - The `EnumTraits` specializations of `network_provider_mojom_traits.cc` are
//!   structs with `to_mojom` and `from_mojom`. Each match covers every
//!   enumerator, so the `NOTREACHED()` after each switch has no counterpart.
//! - `camera_app_events_sender.cc` records the events with the generated classes
//!   of `structured_events.h`. That header is made from `structured.xml`, which
//!   is not in the source tree. So an event is a `CameraAppEvent`: its name is
//!   the C++ class name, such as `CameraApp_StartSession`, and each metric is
//!   named by its C++ setter without `Set`, such as `Fps`. The event and metric
//!   names and the hashes of the real recorder are not checked against the XML.
//!   The `Language` metric is `base::HashMetricName` of the language, as 32 bits,
//!   and the test value of the C++ test is checked. The events go to a
//!   `StructuredMetricsRecorder`, which stands in for
//!   `StructuredMetricsClient::Record`. The recorder is passed to the
//!   constructor. The mojom types of `events_sender.mojom` and `types.mojom`
//!   are in `camera_app_events_mojom.rs`, since no crate has them.
//! - `CameraAppEventsSender` is shared through an `Rc`. Its mojo receivers hold a
//!   `Weak` reference to it. `base::TimeTicks::Now()` is a monotonic clock that
//!   starts at the first call in the process.
//! - An `OpenCameraEventParams` without a camera module ends the process with
//!   `unreachable!`.
//! - `HelpContentProvider` takes the application locale as the trait `AppLocale`
//!   and the API key as the trait `HelpContentEnvironment`, since
//!   `base::i18n::LanguageTag` and `GetAPIKey()` are not in any crate. The
//!   `os_feedback_ui.mojom` types are in `help_content_provider.rs`. Their
//!   `String16` fields are `Vec<u16>`, and `PopulateSearchResponse` sets
//!   `total_results` from an `int`, so a negative value wraps as in C++.
//!   A response body that is not UTF-8 does not parse, as JSON requires UTF-8.
//!   The bounded download (`kMaxBodySize`) is the `max_body_size` option of
//!   `simple_url_loader.rs`. The factory must stop reading at that size.
//! - The `HelpContentProvider` receiver is a `chromium_mojom::bindings::Receiver`
//!   whose target holds a `Weak` reference, so the receiver does not keep the
//!   provider alive.
//! - `ProjectorOAuthTokenFetcher` takes `signin::IdentityManager` as the trait
//!   `OAuthIdentityManager`. The completion of a fetch holds a `Weak` reference
//!   to the state of the fetcher. Its callbacks run with no borrow held, and
//!   the fetch handle is dropped after them. The pending entry of an email is
//!   removed before its callbacks run, so a request for the same email from
//!   inside a callback starts a new fetch. The `signin::AccessTokenFetcher` is an
//!   opaque `Box<dyn Any>` that keeps the request alive. `base::Time::Now()`
//!   is the system clock.
//! - `ProjectorXhrSender` takes the identity manager, the network, the API key
//!   and the Drive playback feature as `Rc` and traits. The network is the trait
//!   `SimpleUrlLoaderFactory` in `simple_url_loader.rs`, whose handle keeps a
//!   request alive. The body of a response is `Vec<u8>`, passed on as it was
//!   received. The C++ `projector_types.mojom` types are defined in
//!   `projector_xhr_sender.rs`. The traffic annotation names are those of the
//!   C++, but the policy text of the annotation is not in the port. The
//!   logging of the C++ is not ported.
//! - `simple_url_loader.rs`: a request without a body size limit is the C++
//!   `DownloadToStringOfUnboundedSizeUntilCrashAndDie`, and the factory decides
//!   how it reads the body.

pub mod annotator_client;
pub mod camera_app_events_mojom;
pub mod camera_app_events_sender;
#[cfg(test)]
mod camera_app_events_sender_tests;
pub mod cpu_usage_data;
pub mod feature_status_provider;
pub mod help_content_provider;
#[cfg(test)]
mod help_content_provider_tests;
pub mod network_provider_mojom_traits;
pub mod projector_app_client;
pub mod projector_app_constants;
pub mod projector_oauth_token_fetcher;
#[cfg(test)]
mod projector_oauth_token_fetcher_tests;
pub mod projector_xhr_sender;
#[cfg(test)]
mod projector_xhr_sender_tests;
pub mod scanning_app_delegate;
pub mod search_metadata;
pub mod simple_url_loader;
