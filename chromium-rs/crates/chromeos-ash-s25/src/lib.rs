// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the files of Chromium's `chromeos/ash/components`, slice
//! `chromeos-ash-s25`.
//!
//! Covered C++ files (each has a module with the same name):
//!
//! - `boca/spotlight/register_screen_request.{h,cc}`: [`register_screen_request`].
//! - `boca/spotlight/update_view_screen_state_request.{h,cc}`: [`update_view_screen_state_request`].
//! - `boca/spotlight/view_screen_request.{h,cc}`: [`view_screen_request`].
//! - `bookmarks/bookmark_model_provider.{h,cc}`: [`bookmark_model_provider`].
//! - `carrier_lock/psm_claim_verifier_impl.{h,cc}`: [`psm_claim_verifier_impl`].
//! - `consent_auditor/consent_auditor_provider.{h,cc}`: [`consent_auditor_provider`].
//! - `editor_menu/public/cpp/preset_text_query.{h,cc}`: [`preset_text_query`].
//! - `feature_engagement/feature_engagement_tracker_provider.{h,cc}`: [`feature_engagement_tracker_provider`].
//! - `file_manager/speedometer.{h,cc}`: [`speedometer`].
//! - `human_presence/human_presence_configuration.{h,cc}`: [`human_presence_configuration`].
//! - `language_packs/diff.{h,cc}`: [`diff`].
//! - `launcher_search/system_info/system_info_keyword_input.{h,cc}`: [`system_info_keyword_input`].
//! - `logging/log_file_util.{h,cc}`: [`log_file_util`].
//! - `login/auth/auth_status_consumer.{h,cc}`: [`auth_status_consumer`].
//! - `login/auth/authenticator.{h,cc}`: [`authenticator`].
//! - `media_device_salt/media_device_salt_service_provider.{h,cc}`: [`media_device_salt_service_provider`].
//! - `osauth/impl/auth_surface_registry.{h,cc}`: [`auth_surface_registry`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - Log messages (`LOG`, `PLOG`, `DPLOG`, `VLOG`, `DLOG`, `NOTIMPLEMENTED`)
//!   in all files. They are not sent anywhere, so the reasons of the failures
//!   are not reported.
//! - `hps_service.proto`, `private_membership` protocol buffers, and the
//!   `private_membership::rlwe` client: not in the source tree. See the
//!   differences below.
//! - `SimpleURLLoader` and `network::ResourceRequest` (in
//!   `psm_claim_verifier_impl.cc`): the URL loader is the [`psm_claim_verifier_impl::PsmTransport`]
//!   trait. The loader's own code is not ported here.
//! - `UrlFetchRequestBase` and `RequestSender`: they are in
//!   `google-apis-common-s1`. Here only the request subclasses are ported.
//!   The C++ `RequestSender` class (`request_sender.cc`) is in no crate. The
//!   tests start the request with the access token "dummy" that the C++
//!   `DummyAuthService` gives, as `StartRequestWithAuthRetry` does when the
//!   token is there. The fake URL loader factory is in the `test_network`
//!   module, which is only compiled for tests.
//! - `SystemInfoKeywordInput`'s default constructor: in C++ it leaves the
//!   input type uninitialized, so there is no equivalent here.
//!
//! ## Tests not ported
//!
//! - `speedometer_unittest.cc`, `human_presence_configuration_unittest.cc`,
//!   `diff_unittest.cc`, `log_file_util_unittest.cc`: all tests are ported.
//!   Their names are in the test modules of their files, in snake case.
//! - `register_screen_request_unittest.cc`, `update_view_screen_state_request_unittest.cc`
//!   and `view_screen_request_unittest.cc`: all tests are ported, with the same
//!   inputs and expected values. In the test modules of [`register_screen_request`],
//!   [`update_view_screen_state_request`] and [`view_screen_request`], the
//!   names are `init_register_screen_request_succeed`, `init_register_screen_and_fail`,
//!   `init_update_view_screen_state_request_succeed`,
//!   `init_update_view_screen_state_and_fail`, `init_view_screen_request_succeed`,
//!   `init_view_screen_request_succeed_without_robot_id` and `init_view_screen_and_fail`.
//!   The C++ tests send the request to a `net::EmbeddedTestServer`. Here it
//!   goes to a fake URL loader factory, which records the method, the URL,
//!   the Content-Type header and the body, and answers with HTTP 200 or 500.
//!   The tests check those values and the result of the callback.
//!
//! ## Differences from the C++
//!
//! - The singletons of `bookmark_model_provider`, `consent_auditor_provider`,
//!   `feature_engagement_tracker_provider` and `media_device_salt_service_provider`
//!   are thread-locals. [`register`] fills the slot, and the returned
//!   `Registration` clears it when it is dropped, as the C++ destructor does.
//!   `get` returns the registered object as `Rc<P>`, where `P` is its type.
//!   The model type, `bookmarks::BookmarkModel` and the others, is in no crate,
//!   so the provider trait has it as an associated type.
//! - `hps::FeatureConfig` is defined in [`human_presence_configuration`] with the
//!   fields used here. Its filter cases are 1, 2 and 3, as the C++ tests
//!   expect; the proto file itself is not in the tree.
//! - The field trial parameters are read from a [`human_presence_configuration::FeatureTrial`],
//!   given by the caller. The `FeatureList` of `chromium-base` does not list all
//!   the parameters of a feature.
//! - `Speedometer` takes its clock as a parameter; the default is
//!   `chromeos_ash_s11::default_clock::DefaultClock`. The C++ `base::RingBuffer<Sample, 20>`
//!   is a `VecDeque` with the same capacity and the same order.
//! - The C++ `DLOG_IF(FATAL, speed < 0)` in `Speedometer::GetRemainingTime` is
//!   a `debug_assert!`, since `DLOG` is only active in debug builds.
//! - `base::OnceCallbackList` in `auth_surface_registry` is a repeating list
//!   in `chromium-base`, where each wrapper takes its callback on the first run.
//!   The entry stays in the list until its subscription is dropped.
//! - `PsmClaimVerifierImpl` takes the URL loader, the API key and the PSM client
//!   as traits ([`psm_claim_verifier_impl::PsmTransport`],
//!   [`psm_claim_verifier_impl::PsmRlweClient`], [`psm_claim_verifier_impl::PsmClientFactory`]).
//!   The transport sets the `x-goog-api-key` and `Content-Type` headers, and it
//!   returns the body also for an HTTP error status, as
//!   `SetAllowHttpErrorResults(true)` does.
//! - `AuthStatusConsumer` is a trait. Its `NOTREACHED()` methods panic.
//! - `Authenticator` is a trait, and its consumer is a `Weak` reference, since
//!   the C++ raw pointer is not owned.
//! - `log_file_util` uses `std::fs` and `std::os::unix`. The creation time of a
//!   file is its change time, as `base::File::Info` on Linux gives it.

pub mod auth_status_consumer;
pub mod auth_surface_registry;
pub mod authenticator;
pub mod bookmark_model_provider;
pub mod consent_auditor_provider;
pub mod diff;
pub mod feature_engagement_tracker_provider;
pub mod human_presence_configuration;
pub mod log_file_util;
pub mod media_device_salt_service_provider;
pub mod preset_text_query;
pub mod psm_claim_verifier_impl;
pub mod register_screen_request;
pub mod speedometer;
pub mod system_info_keyword_input;
pub mod update_view_screen_state_request;
pub mod view_screen_request;

#[cfg(test)]
mod test_network;
