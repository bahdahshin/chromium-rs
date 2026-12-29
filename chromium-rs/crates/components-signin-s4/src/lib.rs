// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these files of Chromium:
//!
//! - `components/signin/public/base/avatar_icon_util.h` and `.cc`, in
//!   [`avatar_icon_util`].
//! - `components/signin/public/base/signin_prefs_keys.h`, in
//!   [`signin_prefs_keys`]. It is only constants.
//! - `components/signin/public/browser/active_primary_accounts_metrics_recorder.h`
//!   and `.cc`, in [`active_primary_accounts_metrics_recorder`].
//! - `components/signin/public/identity_manager/access_token_restriction.h` and
//!   `.cc`, in [`access_token_restriction`].
//! - `components/omnibox/browser/keyword_extensions_delegate.h` and `.cc`, in
//!   [`keyword_extensions_delegate`]. It is the dummy implementation.
//! - `components/omnibox/browser/omnibox_navigation_observer.h`, in
//!   [`omnibox_navigation_observer`]. It is a trait.
//! - `components/omnibox/browser/on_device_model_update_listener.h` and `.cc`,
//!   in [`on_device_model_update_listener`].
//! - `components/omnibox/browser/prewarm_trigger.h`, in [`prewarm_trigger`].
//! - `components/omnibox/common/composebox_features.h` and `.cc`, in
//!   [`composebox_features`].
//! - `components/omnibox/common/omnibox_metrics_utils.h` and `.cc`, in
//!   [`omnibox_metrics_utils`].
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Build flags
//!
//! The C++ reads `BUILDFLAG` values at build time. This port fixes them to a
//! Linux desktop build: `IS_ANDROID` and `IS_IOS` are off. The build flag files
//! are not in the source tree. `ENABLE_PDF_SAVE_TO_DRIVE` is assumed on, as in a
//! branded desktop build (see [`access_token_restriction::ENABLE_PDF_SAVE_TO_DRIVE`]).
//!
//! ## Not ported
//!
//! - `kDeviceSignalsPermanentConsentReceived` in `signin_prefs_keys.h`. It is
//!   compiled only for Android, and it names a key of the device signals
//!   component, which is not ported.
//! - `ActivePrimaryAccountsMetricsRecorder::AccountWasSwitched`, the switch
//!   timestamps pref, and the switch histograms in `EmitMetrics` and
//!   `CleanUpExpiredEntries`. They are compiled only for iOS.
//! - The `omnibox::KeywordExtensionsDelegate` constructor argument, a
//!   `KeywordProvider*`. The dummy never uses it.
//! - The thread pool and reply of `OnDeviceModelUpdateListener::OnHeadModelUpdate`.
//!   See the differences below.
//!
//! ## Tests not ported
//!
//! - `OnDeviceModelUpdateListenerTest.OnHeadModelUpdate` in
//!   `on_device_model_update_listener_unittest.cc` reads the model from
//!   `components/test/data/omnibox`, which is not in the source tree. The test
//!   in [`on_device_model_update_listener`] writes a file of the same kind into a
//!   temporary directory instead.
//! - `ActivePrimaryAccountsMetricsRecorderTest.RecordsNumberOfAccountSwitches`
//!   and `LimitsTrackedNumberOfSwitches` are compiled only for iOS.
//!
//! All other TEST, TEST_F and TEST_P cases of the five unit test files are
//! ported in the modules, with the C++ inputs and expected values. The
//! parameterized `AccessTokenRestrictionParamTest.VerifyScope` cases run in one
//! test, and each case is checked in turn.
//!
//! ## Differences from the C++
//!
//! - Feature state and feature parameters are read from a
//!   [`chromium_base::feature::FeatureList`] that the caller passes, instead of
//!   the global `base::FeatureList`. The last argument of each function that
//!   reads a feature is that list.
//! - A feature is named by its C++ identifier without the leading `k`, as in
//!   `base::Feature`. Constants are in SCREAMING_SNAKE_CASE, without the `k`.
//! - `OnDeviceModelUpdateListener::GetInstance()` is
//!   [`on_device_model_update_listener::OnDeviceModelUpdateListener::with_instance`].
//!   The singleton is one per thread, and a closure is given the instance.
//! - The file name of the head model is kept as bytes, as `std::string` holds
//!   it. The directory is read at once, on the calling thread, since
//!   chromium-base has no thread pool. The C++ sets the name later, in a reply.
//! - `ActivePrimaryAccountsMetricsRecorder::new` also takes the task queue and
//!   clock of the timer, the primitives that hash a Gaia ID, and the histograms.
//!   The C++ uses globals for these.
//! - Histograms are recorded to [`chromium_base::metrics::Histograms`], a
//!   stand-in for the UMA functions. Times are recorded in milliseconds.
//! - `avatar_icon_util` works on URL paths as bytes. The size option pattern
//!   `s\d+` is matched by hand, with ASCII digits.
//! - The tests of `ActivePrimaryAccountsMetricsRecorder` use a copy of the
//!   in-memory user pref store in `test_support`, since the one in
//!   `components-prefs-s2` is visible only to that crate. `PrefRegistrySimple`
//!   cannot make a `PrefService`, which needs an `Rc<PrefRegistry>`, so the tests
//!   register the same three prefs on the registry of the service.
//! - `KeywordExtensionsDelegate::start` and `delete_suggestion` take the
//!   `TemplateURL` and `AutocompleteInput` as type parameters, since those
//!   classes are not in any crate. The dummy ignores them.

pub mod access_token_restriction;
pub mod active_primary_accounts_metrics_recorder;
pub mod avatar_icon_util;
pub mod composebox_features;
pub mod keyword_extensions_delegate;
pub mod omnibox_metrics_utils;
pub mod omnibox_navigation_observer;
pub mod on_device_model_update_listener;
pub mod prewarm_trigger;
pub mod signin_prefs_keys;

#[cfg(test)]
mod test_support;
