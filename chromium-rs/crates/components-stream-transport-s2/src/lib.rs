// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the stream transport files of Chromium's `components/stream_transport`
//! and of the files listed in this crate's `PORTED.tsv`.
//!
//! Ported files:
//! - `internal/proto_stream/oauth_stream_connection_delegate.{h,cc}` as
//!   [`oauth_stream_connection_delegate`], with its unit test in
//!   `oauth_stream_connection_delegate_tests.rs`.
//! - `public/proto_stream/oauth_stream_connection_delegate.{h,cc}` as
//!   [`public_proto_stream_oauth_stream_connection_delegate`].
//! - `internal/upstream_message_client.{h,cc}` as [`upstream_message_client`], with
//!   its unit tests in `upstream_message_client_tests.rs`.
//! - The upstream URL loader and identity manager uses of that client, as
//!   [`url_loader`] and [`identity`].
//! - The browser actuator messages used by that client, as [`browser_actuator_messages`].
//! - `remote_cocoa/common/file_path_with_access_grant_mojom_traits.{h,cc}` as
//!   [`file_path_with_access_grant_mojom_traits`].
//! - `webapps/browser/image_visual_diff.{h,cc}` as [`image_visual_diff`].
//! - `contextual_search/drive_file_sanitizer.{h,cc}` as [`drive_file_sanitizer`].
//! - `omnibox/browser/omnibox_icon_source.{h,cc}` as [`omnibox_icon_source`].
//! - `payments/core/payment_response.{h,cc}` as [`payment_response`].
//! - `payments/core/has_enrolled_instrument_query.{h,cc}` as
//!   [`has_enrolled_instrument_query`].
//! - `page_content_annotations/core/page_content_annotations_metrics.{h,cc}` as
//!   [`page_content_annotations_metrics`].
//! - `download/content/public/download_navigation_observer.{h,cc}` as
//!   [`download_navigation_observer`], without the `WebContentsObserver` base.
//! - `supervised_user/core/browser/api_access_token_fetcher.{h,cc}` as
//!   [`api_access_token_fetcher`].
//! - `variations/net/variations_url_loader_throttle.{h,cc}` as
//!   [`variations_url_loader_throttle`].
//! - `multistep_filter/core/verification/filter_application_verifier.{h,cc}` as
//!   [`filter_application_verifier`].
//!
//! ## State
//!
//! This crate has not been accepted, because several files are not ported, and
//! the others have not been compared with the C++.
//!
//! ## Not ported
//!
//! These C++ files have no Rust counterpart in this crate yet:
//! - `enterprise/client_certificates/core/ssl_client_cert_identity_wrapper.{h,cc}`:
//!   `net_url_request_s3::ssl_private_key::SSLPrivateKey` is not `Send + Sync`, so
//!   it cannot back a `ClientCertIdentity` without changing that crate.
//! - `private_insights/fcp_files.{h,cc}`: needs the federated compute `Files` trait,
//!   which has no crate here.
//! - `user_education/scoped_typed_data.h`: a Chromium Mojo typed-data helper with no crate.
//! - `ukm/iwa_source_url_recorder.{h,cc}`: needs `UkmRecorder` and
//!   `DelegatingUkmRecorder`, which are not ported.
//! - `webauthn/core/browser/passkey_data_type_controller.{h,cc}`: needs the sync
//!   `DataTypeController` base class, which is not ported.
//! - `history/content/browser/history_context_helper.{h,cc}`,
//!   `history/content/browser/web_contents_top_sites_observer.{h,cc}`: need the
//!   `WebContents` and history service types, which have no crate here.
//! - `openscreen_platform/logging.cc`, `openscreen_platform/task_runner.{h,cc}`:
//!   need the Openscreen platform API, which has no crate here.
//! - `webapps/browser/banners/native_app_banner_data.{h,cc}`: needs the banner
//!   manager types, which have no crate here.
//!
//! ## Tests not ported
//!
//! The tests of the files above are not ported, for the same reasons:
//! - `ssl_client_cert_identity_wrapper_unittest.cc`: `AcquirePrivateKey`, which
//!   needs the test certificate file and `net::CreateFailSigningSSLPrivateKey`.
//! - `fcp_files_unittest.cc`: `CreateTempFile`.
//! - The unit tests of the other unported files listed above.
//!
//! ## Differences from the C++
//!
//! - The upstream client gets its task queue, histograms, clock, feature list,
//!   browser version, request-id generator and endpoint trust check through
//!   [`upstream_message_client::UpstreamMessageClientDeps`], in place of the
//!   process globals. The endpoint trust check is a closure, because building
//!   `net::IsUrlPotentiallyTrustworthy` needs the `TrustworthyDeps` forwarding,
//!   which is not ported.
//! - The protobuf messages of `browser_actuator` and `stream_transport` are not in
//!   `chromium-proto`. [`browser_actuator_messages`] hand-writes their proto3
//!   wire format, with field numbers from the `.proto` files.
//! - The URL loader is not a mojo pipe: a request is one [`url_loader::UploadRequest`]
//!   value, and its 5xx retry policy is the `max_5xx_retries` field.
//! - The identity manager and the URL loader factory are traits,
//!   [`identity::IdentityManagerForStream`] and [`url_loader::UpstreamUrlLoaderFactory`].
//!   Their callbacks are `Box<dyn FnOnce>`, and the caller owns the fetch through
//!   `Rc` and `Weak`.
//! - `DCHECK`s are not ported. A `CHECK` that fails in C++ panics in Rust only in
//!   test code, and the shipped code returns an error value instead.

pub mod api_access_token_fetcher;
pub mod browser_actuator_messages;
pub mod download_navigation_observer;
pub mod drive_file_sanitizer;
pub mod file_path_with_access_grant_mojom_traits;
pub mod filter_application_verifier;
pub mod has_enrolled_instrument_query;
pub mod identity;
pub mod image_visual_diff;
pub mod oauth_stream_connection_delegate;
pub mod omnibox_icon_source;
pub mod page_content_annotations_metrics;
pub mod payment_response;
pub mod public_proto_stream_oauth_stream_connection_delegate;
pub mod upstream_message_client;
pub mod url_loader;
pub mod variations_url_loader_throttle;

#[cfg(test)]
mod oauth_stream_connection_delegate_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod upstream_message_client_tests;
