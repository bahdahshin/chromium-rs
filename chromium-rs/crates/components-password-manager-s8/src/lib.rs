// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/password_manager/core/browser`
//! and `components/feed/core/v2` in this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/password_manager/core/browser/browser_save_password_progress_logger.*`,
//!   in [`browser_save_password_progress_logger`]
//! - `components/password_manager/core/browser/features/password_manager_features_util.*`,
//!   in [`features::password_manager_features_util`]
//! - `components/password_manager/core/browser/form_fetcher.h`, in [`form_fetcher`]
//! - `components/password_manager/core/browser/password_bubble_experiment.*`,
//!   in [`password_bubble_experiment`]
//! - `components/password_manager/core/browser/password_manager_util.*`, in
//!   [`password_manager_util`]
//! - `components/password_manager/core/browser/password_sync_util.*`, in
//!   [`password_sync_util`]
//! - `components/feed/core/v2/feed_stream_surface.*`, in [`feed_stream_surface`]
//!
//! ## Not ported
//!
//! - The Android and iOS branches of `password_manager_util.cc`:
//!   `GetRecoverableErrorBlockingPasswordSavingOnMobile`,
//!   `IsCredentialProviderEnabledOnStartup` and
//!   `SetCredentialProviderEnabledOnStartup`. They are marked `other-system` in
//!   `PORTED.tsv`.
//! - `BrowserSavePasswordProgressLogger::LogPasswordRequirements` and the
//!   `PasswordRequirementsSpec` text it writes. The printer is in no crate.
//! - `BrowserSavePasswordProgressLogger::FormStructureToFieldsLogString`, the
//!   vote and field text of `LogFormStructure`. `autofill::FormStructure` is in
//!   no crate, so the fields and votes come from the caller as text.
//! - The per-field server and model prediction text. The C++ takes a map keyed by
//!   `FieldGlobalId` or `FieldRendererId`. The port takes a closure from the
//!   caller, so that map lookup is not ported.
//! - `autofill::SavePasswordProgressLogger` is not ported as a class. Its string
//!   IDs and helpers that the browser logger uses are copied into
//!   [`browser_save_password_progress_logger`]. Its `LogFormData` is a method of
//!   [`browser_save_password_progress_logger::BrowserSavePasswordProgressLogger`],
//!   because the browser logger inherits it.
//! - `SyncService`, `IdentityManager`, `FormStructure`, `PasswordFormMetricsRecorder`,
//!   `PasswordManagerMetricsRecorder`, `FeedStreamSurface`'s `StreamType` and the
//!   autofill client are not in any crate. They are named as traits or small
//!   stand-in types in [`sync_service`] and in the modules that use them.
//! - The `UserActionableError` and `TransportState` values of `SyncService` that
//!   the port checks are named in [`sync_service`]. The other values are left out.
//!
//! ## Tests not ported
//!
//! `password_manager_util_unittest.cc` has 76 tests. 68 are ported (see below).
//! The other 8 are not ported as tests of the port. One is a death test, and the
//! other 7 are compiled only for another system:
//!
//! - `PasswordManagerUtilRecoverableErrorPreventsFromSavingTestBase.MixedTrustedVaultAndPassphraseErrorsTriggersDcheck`
//!   is an `EXPECT_DCHECK_DEATH`, so it is not ported as a death test: the port
//!   has no `DCHECK`. The result that the C++ gives when DCHECKs are off is
//!   checked instead, in `recoverable_error_mixed_trusted_vault_and_passphrase_returns_passphrase`:
//!   the passphrase error is returned, because the passphrase check comes first.
//! - `ShouldShowTrustedVaultErrorInAutofillTest.DisabledOnNonDesktopPlatforms`
//!   is compiled only where Windows, macOS, Linux and ChromeOS are all false, so
//!   it does not run on Linux.
//! - The five `PasswordManagerUtilTrustedVaultErrorTest` tests are compiled only
//!   for Android or iOS.
//! - The two `PasswordManagerUtilRecoverableErrorTest` tests are compiled only
//!   for iOS.
//!
//! ## Tests ported
//!
//! - `password_manager_util_unittest.cc`: 68 tests, in
//!   `password_manager_util::unittest`. The fixtures use the fakes of
//!   `password_manager_util::unittest::fakes`: a client, a driver, a password
//!   store, a form manager, device authentication and an in-memory pref store.
//!   The `AvoidOverlappingAutofillMenuAndManualGeneration` test checks the two
//!   hide calls of the fake autofill client only.
//! - `browser_save_password_progress_logger_unittest.cc`: all 6 tests, in
//!   `browser_save_password_progress_logger`. They use a log manager that keeps
//!   the text of each entry, and the SHA-1 reference primitives for the form
//!   signatures.
//! - `features/password_manager_features_util_unittest.cc`: all 8 tests, in
//!   `features::password_manager_features_util`.
//! - `password_sync_util_unittest.cc`: all 10 tests, in `password_sync_util`. They
//!   use the fakes in [`test_support`] in place of `TestSyncService`.
//!
//! ## Differences from the C++
//!
//! - Feature flags, histograms and the URL parser are passed in as arguments
//!   (`FeatureList`, `Histograms`, `UrlEnv`) instead of being global state.
//!   `ManualPasswordGenerationEnabled` and
//!   `UserTriggeredManualGenerationFromContextMenu` record their context-menu
//!   event in the `Histograms` they are given.
//! - `password_manager_util::IsGaiaCredentialPage` takes the `GaiaUrls` and the
//!   `GaiaUrlEnvironment` it reads, in place of `GaiaUrls::GetInstance()`.
//! - `ShouldShowTrustedVaultErrorInAutofill` takes the Google-domain check as a
//!   closure, in place of `google_util::IsGoogleDomainUrl`. The driver is an
//!   `Option`, which replaces the C++ default `nullptr`.
//! - `GetMatchForUpdating` takes `username_updated_in_bubble` as a required
//!   argument. Rust has no default arguments, so callers pass `false` where the
//!   C++ uses its default.
//! - `MakeNormalizedBlocklistedForm` takes the `UrlEnv` that the Android facet
//!   check and the origin need. The C++ reads the global URL functions.
//! - `GetLoggerIfAvailable` takes the `ObsoletePrimitives` it needs.
//! - `IsAbleToSavePasswords` is named `is_able_to_save_passwords_for_client`.
//!   `GetMatchType` and `IsCredentialWeakMatch` have one function for each
//!   overload: `*_of_form` for `PasswordForm`, and the plain name for
//!   `StoredCredential`.
//! - `FindFormByUsername` and `FindCredentialByUsername` are generic over
//!   `Borrow`, so one function covers the C++ span and vector overloads.
//! - `FindBestMatches` sorts with a stable sort. The C++ `std::ranges::sort` is
//!   not stable, so credentials that compare equal can come out in another order.
//! - The `PasswordManagerClient` trait returns the stores and the sync service
//!   as references, not as pointers that can be null. The C++ null checks on
//!   the stores are therefore not present.
//! - `FormFetcher` is a trait. Mutating methods take `&mut self`, and the consumers
//!   are `Rc<dyn Consumer>`.
//! - `FeedStreamSurface` is generic over the stream type.
//! - `SyncService` and `IdentityManager` are traits in [`sync_service`]. The
//!   `SyncUserSettings` part that the port calls is [`sync_service::SyncUserSettingsView`].
//! - `MatchedFormType` and `ProvisionalSaveFailure` are small enums in this crate,
//!   with the values that the C++ enums have.
//! - `LogValue` writes pretty-printed JSON with the writer of
//!   [`browser_save_password_progress_logger`], which follows the layout of
//!   `base::JSONWriter` with `OPTIONS_PRETTY_PRINT`. The logger only writes strings,
//!   booleans and integers in it.
//! - Element IDs are scrubbed byte by byte, as the C++ does, also for the
//!   autocomplete attribute. The voted special symbol is written as UTF-8 text
//!   (`String::from_utf8_lossy`), while the C++ writes the one raw byte.
//! - `LogSuccessfulSubmissionIndicatorEvent` writes the `Debug` name of the event,
//!   not the C++ `operator<<` text.
//! - `FormFetcher::register_destruction_callback` takes a `FnOnce`, as the C++
//!   `OnceClosure` runs once.
//! - The fixture tests read preferences from an in-memory store, since the
//!   `TestingPrefServiceSimple` of the C++ tests is not in any crate. The store is
//!   a copy of the one that `components-prefs-s2` keeps for its own tests.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod browser_save_password_progress_logger;
pub mod features;
pub mod feed_stream_surface;
pub mod form_fetcher;
pub mod password_bubble_experiment;
pub mod password_manager_util;
pub mod password_sync_util;
pub mod sync_service;

#[cfg(test)]
mod test_support;
