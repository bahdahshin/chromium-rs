// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chromeos/ash/components` files for attestation, boca,
//! browser contexts, DriveFS authentication and Kcer.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `chromeos/ash/components/attestation/attestation_flow_type_decider.{h,cc}`,
//!   with `attestation_flow_type_decider_unittest.cc` (its 2 tests), and one more
//!   test for the WeakPtr behaviour: module [`attestation_flow_type_decider`].
//! - `chromeos/ash/components/attestation/attestation_flow_adaptive.{h,cc}`,
//!   with `attestation_flow_adaptive_unittest.cc` (its 6 tests): module
//!   [`attestation_flow_adaptive`].
//! - `chromeos/ash/components/boca/session_api/create_session_request.{h,cc}`,
//!   `update_session_config_request.{h,cc}` and `update_session_request.{h,cc}`,
//!   with their unit tests (6 each): modules [`create_session_request`],
//!   [`update_session_config_request`] and [`update_session_request`].
//! - `chromeos/ash/components/drivefs/drivefs_auth.{h,cc}`, with
//!   `drivefs_auth_unittest.cc` (its 10 tests): module [`drivefs_auth`].
//! - `chromeos/ash/components/boca/babelorca/oauth_token_fetcher.{h,cc}`, with
//!   the `TokenFetcher` interface and `TokenDataWrapper` of `token_fetcher.h`
//!   and `token_data_wrapper.h`, and `oauth_token_fetcher_unittest.cc` (its 7
//!   tests): module [`oauth_token_fetcher`].
//! - `chromeos/ash/components/boca/babelorca/tachyon_authed_client_impl.{h,cc}`,
//!   with `tachyon_authed_client_impl_unittest.cc` (its 8 tests): module
//!   [`tachyon_authed_client_impl`].
//! - `chromeos/ash/components/kcer/extra_instances.{h,cc}`: module
//!   [`extra_instances`]. It has no unit test in C++.
//! - `chromeos/ash/components/browser_context_helper/browser_context_flusher.{h,cc}`:
//!   module [`browser_context_flusher`]. It has no unit test in C++.
//! - `chromeos/ash/components/osauth/public/auth_policy_connector.h`: module
//!   [`auth_policy_connector`]. It has no unit test in C++.
//!
//! - `chromeos/ash/components/boca/babelorca/tachyon_streaming_client.{h,cc}`,
//!   with `tachyon_streaming_client_unittest.cc` (its 15 tests, the
//!   parameterized ones twice): module [`tachyon_streaming_client`].
//!
//! ## Not ported
//!
//! Nothing in the files of this slice is left out.
//!
//! ## Tests not ported
//!
//! Nothing is left out of the unit tests of this slice.
//!
//! ## Differences from the C++
//!
//! - `TachyonStreamingClient` takes its task queue and its `Histograms` as
//!   two more constructor arguments. The C++ takes the current sequence, and
//!   it records through the global UMA functions.
//! - The enum values of `TachyonStreamingClient::StreamEndReason` are the
//!   same, and its names are in Rust style (`ConnectionClosedSuccess`).
//! - The parsing service is the trait
//!   `tachyon_streaming_client::TachyonParsingService`, which takes the bytes
//!   of a stream segment. The generated mojom trait takes a `String`.
//! - The response-header parser reads only the response code of the loader.
//!   Its callbacks for dates and content types give no value.
//! - The C++ `LOG` and `VLOG` lines are not ported, since the crate has no
//!   logger.
//!
//! - The `WeakPtr` of `AttestationFlowTypeDecider` is an `Rc` token. A callback
//!   whose decider was dropped does not run, as in the C++.
//! - The `AttestationFlowStatusReporter` is shared with the callback as
//!   `Rc<RefCell<_>>`, because the C++ passes a raw pointer that must outlive
//!   the check.
//! - `AttestationFlowAdaptive` keeps its state in one object that its callbacks
//!   reach by a `Weak`. The steps of the flow run one after another, so a flow
//!   that answers while the factory is borrowed does not nest.
//! - `DriveFsAuth` takes its clock, identity manager, timer and delegate as
//!   traits or `Rc`s. The timer is the trait [`drivefs_auth::OneShotTimer`].
//! - `OAuthTokenFetcher` takes its identity manager, its retry timer and its
//!   histograms as arguments. The timer is [`drivefs_auth::OneShotTimer`], and
//!   the histograms are `chromium_base::metrics::Histograms`.
//! - `TachyonAuthedClientImpl` serializes the proto on the calling thread,
//!   where the C++ posts it to the thread pool. A `MessageLite` is not `Send`.
//!   Its token manager is shared as `Rc<RefCell<dyn TokenManager>>`, and that
//!   manager must not run the callback of `force_fetch_token` inside the call.
//!   The serialization of `chromium_proto` messages cannot fail, so the C++
//!   branch for a failed serialization is not reached.
//! - `BrowserContextFlusher::Get()` and `AuthPolicyConnector::Get()` are
//!   thread-local registries of the thread, not a process singleton.
//! - `ExtraInstances` is generic over the token type `T`. `extra_instances::get`
//!   is the `Get()` singleton: one instance for each token type, kept in a
//!   `thread_local!` map, and made by the first call. The static methods of
//!   C++ (`GetDefaultKcer` and the others) are methods of the instance here.
//!   The empty instance is initialized with a fresh task queue where the C++
//!   passes a null task runner. The tests of `extra_instances` use a fake
//!   `KcerToken` with the requests of the tests of `chromeos-ash-s18` copied.

pub mod attestation_flow_adaptive;
#[cfg(test)]
mod attestation_flow_adaptive_tests;
pub mod attestation_flow_type_decider;
pub mod auth_policy_connector;
pub mod browser_context_flusher;
pub mod create_session_request;
#[cfg(test)]
mod create_session_request_tests;
pub mod drivefs_auth;
#[cfg(test)]
mod drivefs_auth_tests;
pub mod extra_instances;
pub mod oauth_token_fetcher;
#[cfg(test)]
mod oauth_token_fetcher_tests;
pub mod tachyon_authed_client_impl;
#[cfg(test)]
mod tachyon_authed_client_impl_tests;
pub mod tachyon_streaming_client;
#[cfg(test)]
mod tachyon_streaming_client_tests;
#[cfg(test)]
mod test_support;
pub mod update_session_config_request;
#[cfg(test)]
mod update_session_config_request_tests;
pub mod update_session_request;
#[cfg(test)]
mod update_session_request_tests;
