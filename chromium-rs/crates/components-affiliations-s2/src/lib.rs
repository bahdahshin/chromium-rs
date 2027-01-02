// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files of `components/affiliations`, `components/signin`,
//! `components/unexportable_keys`, `components/supervised_user`,
//! `components/mirroring/service`, `components/visited_url_ranking`,
//! `components/one_time_tokens` and `components/history_clusters`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! Every file listed above is ported.
//!
//! ## Tests not ported
//!
//! - `EmailOneTimeTokenFetchCoordinatorTest.LogsBase64UrlEncodedMessageReference`:
//!   it stores the reference as the non-UTF-8 bytes `"\xFF\xFE\x80\x01"`. The
//!   `EncryptedMessageReference` of `components_user_education_s2` holds a
//!   `String`, so the bytes cannot be kept. It is replaced by
//!   `log_encodes_message_reference_as_base64url`, which checks the same
//!   base64url encoding with text references.
//!
//! ## Differences from the C++
//!
//! - The affiliation parser takes a `UrlEnv` (the IDN converter and the
//!   public suffix list) as a parameter, where the C++ uses global state.
//! - Time comes from an injected `Rc<dyn Clock>`, and UMA histograms go to an
//!   injected `Histograms`, so that tests can check them. The C++ uses
//!   `base::TimeTicks::Now()` and the global histogram functions.
//! - Mojo, Openscreen and the identity manager are replaced by small traits
//!   that the crate defines (`MessagePort`, `CastMessageChannel`,
//!   `MessagePortClient`, `Delegate`, and others). Their mojo pipes are not
//!   bound, so the inbound pipe of `OpenscreenMessagePort` is not connected.
//! - The observer and callback lists of the C++ classes are `RefCell` state,
//!   and no borrow is held while a delegate, observer or callback runs. This
//!   lets them be called again from inside a callback.
//! - Tests of the `audio_capturing_callback` use `TimeTicks::default()` in
//!   place of `TimeTicks::Now()`, as they do not check the time.
//! - The hash affiliation fetcher sends its request through the
//!   `LookupTransport` trait, which the caller implements. The C++ version
//!   uses `SimpleURLLoader`. The variations header is not sent, as the
//!   variations component is not a dependency of this crate. The hash prefix
//!   uses the `Primitives` passed in, instead of the global SHA-256 function.
//! - The clusterer reads its configuration with `get_config`, which uses the
//!   same thread-local feature list and command line as the C++ global. It
//!   sorts the visits with a stable sort, where the C++ `std::sort` is not
//!   stable, so visits with the same visit time may be ordered differently.
//! - The email one-time-token fetch coordinator has no weak pointer to its
//!   delegate. The delegate is a borrowed `&dyn Delegate`, so the early return
//!   of the C++ code for a destroyed delegate does not exist.
//! - The background long task scheduler tests check the named duration
//!   histograms only. `Histograms` has no query by prefix, so the C++ check of
//!   the exact total count for the prefix is not repeated.
//! - The family link observer has no registration with an identity manager.
//!   Its owner forwards the primary account change, extended account info
//!   update and shutdown events to it. Its destructor does not unregister.
//! - `AccountInfoFetcherGaia` takes the URL loader factory through the
//!   `GaiaOAuthEnvironment` of `components-optimization-guide-s9`, and the token
//!   service through `ProfileOAuth2TokenServiceForGaia`. Account info is read
//!   with the default feature list.

pub mod account_info_fetcher_gaia;
pub mod audio_capturing_callback;
#[cfg(test)]
mod audio_capturing_callback_tests;
pub mod background_long_task_scheduler;
#[cfg(test)]
mod background_long_task_scheduler_tests;
pub mod clusterer;
#[cfg(test)]
mod clusterer_tests;
#[cfg(test)]
mod clustering_test_utils;
pub mod device_parental_controls_noop_impl;
pub mod email_one_time_token_fetch_coordinator;
#[cfg(test)]
mod email_one_time_token_fetch_coordinator_tests;
pub mod expiring_cache;
#[cfg(test)]
mod expiring_cache_tests;
pub mod family_link_user_capabilities;
#[cfg(test)]
mod family_link_user_capabilities_tests;
pub mod hash_affiliation_fetcher;
#[cfg(test)]
mod hash_affiliation_fetcher_tests;
pub mod lookup_affiliation_response_parser;
#[cfg(test)]
mod lookup_affiliation_response_parser_tests;
pub mod oauth_consumer;
pub mod on_device_clustering_util;
#[cfg(test)]
mod on_device_clustering_util_tests;
pub mod openscreen_message_port;
#[cfg(test)]
mod openscreen_message_port_tests;
pub mod tab_event_tracker;
pub mod tab_event_tracker_impl;
#[cfg(test)]
mod tab_event_tracker_impl_tests;
