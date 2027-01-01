// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium's lookalike URL safety tips config, the location bar
//! model delegate, and the site token provider with its service.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/lookalikes/core/flat_safety_tips_allowlist.{h,cc}` as
//!   [`flat_safety_tips_allowlist`]
//! - `components/lookalikes/core/safety_tips_config.{h,cc}` as
//!   [`safety_tips_config`]
//! - `components/lookalikes/core/safety_tips.proto` as [`safety_tips_proto`]
//!   (the messages, as plain data, since the generated code is not in
//!   `chromium-proto`)
//! - `components/omnibox/browser/location_bar_model_delegate.{h,cc}` as
//!   [`location_bar_model_delegate`]
//! - `components/site_token_provider/features.{h,cc}` as [`features`]
//! - `components/site_token_provider/site_token_provider.{h,cc}` as
//!   [`site_token_provider`]. Its proto `proto/site_token_data.proto` is
//!   [`site_token_data`].
//! - `components/site_token_provider/site_token_provider_service.{h,cc}` as
//!   [`site_token_provider_service`]
//! - `components/streaming_client/streaming_websocket_client.{h,cc}` as
//!   [`streaming_websocket_client`]. The mojo calls that the class makes are
//!   traits of that module, and the tests use fakes of them.
//!
//! ## Not ported
//!
//! - The regular expressions of the allowed target patterns. RE2 is not in the
//!   tree. [`safety_tips_config::HostRegex`] is the trait the caller supplies.
//!   The tests use a small matcher of their own.
//! - The canonicalization of URLs and host and path variants is
//!   `components-safe-browsing-s4`. This crate calls it.
//! - `components/site_token_provider/site_token_provider_metrics_provider.{h,cc}`
//!   and `site_token_constants.h` are not in this slice. The preference file
//!   `site_token_provider_prefs.{h,cc}` is ported as [`site_token_provider_prefs`]
//!   because the slice's test uses it.
//! - `components/lookalikes/core/lookalike_url_util.{h,cc}` and the other files
//!   of `lookalikes/core` are not in this slice. The helpers of
//!   `safety_tip_test_utils.{h,cc}` are ported as test code only, in
//!   [`safety_tip_test_utils`].
//!
//! ## Tests not ported
//!
//! - No C++ test of the slice is left out. The 6 tests of the allowlist, the 9
//!   tests of the safety tips config, and the 17 tests of the site token
//!   provider and its service are ported in their modules. The test
//!   `SiteTokenProviderPrefsTest.RegisterProfilePrefs` of
//!   `site_token_provider_unittest.cc` is ported in [`site_token_provider_prefs`].
//!   The 18 tests of `streaming_websocket_client_unittest.cc` are ported in
//!   [`streaming_websocket_client`], in its `tests` module.
//!   The two extra tests in `safety_tips_config` check the initialize helpers
//!   and the flagged pages, which the C++ tests do not.
//!
//! ## Differences from the C++
//!
//! - The installed safety tips config is kept per thread. The C++ keeps it in
//!   a process-wide singleton.
//! - Compiled regexes are not cached. Each lookup compiles them again, which
//!   gives the same results.
//! - The feature parameters are read with the `FeatureList` that each object is
//!   given, not the global feature list.
//! - `SiteTokenProviderService` does not observe the identity manager. The
//!   caller passes each primary account change to `on_primary_account_changed`.
//! - `SiteTokenProviderService::shutdown` clears the identity, the cache and
//!   the timer. Later token updates and refreshes do nothing, as in C++, but the
//!   weak pointers are not invalidated.
//! - Callbacks are `Rc<dyn Fn>` and `Box<dyn FnOnce>`. The provider holds the
//!   fetch in an `Rc`, and its callback holds a `Weak`.
//! - The generic `AccessTokenSource` stands for `signin::IdentityManager` in
//!   the service and in the provider. `RequestLoader` stands for the
//!   `SharedURLLoaderFactory`.
//! - The `SafetyTipsConfig` messages are plain Rust structs, and their
//!   `SerializeAsString` comparisons are `PartialEq` comparisons.
//! - `SbProtocolManagerUtil::GenerateHostVariantsToCheck` takes the feature list
//!   and an empty suffix list. The default feature list selects the v4 hosts,
//!   which do not use the suffix list.
//! - A pattern that is not UTF-8 is skipped in `url_to_safety_tip_patterns`.
//!   The canonical URL is ASCII, so this does not happen.
//! - The site token request body is checked for UTF-8 before it is sent. It is
//!   always ASCII, so this does not fail.
//! - The streaming client's Mojo calls are plain method calls. A callback of the
//!   network runs inside the call that the network makes. The watchers call
//!   their callbacks when the caller pumps them, not on a task runner.
//! - The streaming client is created as an `Rc`, and its delegate is an
//!   `Rc<dyn Delegate>`. Its targets hold a `Weak` to it.
//! - The streaming client reads the process command line when it is created, not
//!   on each connection.
//! - A watcher callback carries no `MojoResult`. A closed consumer is reported by
//!   the next write, not by an idle writable watcher.
//! - The handshake response is not passed to the streaming client, because it
//!   does not use it.
//! - The streaming client has no sequence checker. Its `CHECK`s are `assert!`s.
//! - The tests of `SiteTokenProviderServiceTest` use an identity fake
//!   ([`site_token_test_utils`]) instead of the `IdentityTestEnvironment`.
//!   Sign-in and sign-out send the matching `PrimaryAccountChangeEvent` by hand.

pub mod features;
pub mod flat_safety_tips_allowlist;
pub mod location_bar_model_delegate;
pub mod safety_tips_config;
pub mod safety_tips_proto;
pub mod site_token_data;
pub mod site_token_provider;
pub mod site_token_provider_prefs;
pub mod site_token_provider_service;
pub mod streaming_websocket_client;

#[cfg(test)]
mod safety_tip_test_utils;

#[cfg(test)]
mod site_token_test_utils;
