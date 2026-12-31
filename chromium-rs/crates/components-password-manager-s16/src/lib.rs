// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/password_manager/core/browser`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `credentials_cleaner.h` and `credentials_cleaner.cc`: [`credentials_cleaner`].
//! - `credentials_cleaner_runner.h` and `credentials_cleaner_runner.cc`:
//!   [`credentials_cleaner_runner`].
//! - `password_store/password_store_context_tracker.h` and `.cc`:
//!   [`password_store_context_tracker`].
//! - `remote_actor/remote_actor_credential_saving_controller.h` and `.cc`:
//!   [`remote_actor_credential_saving_controller`].
//! - `form_saver_impl.h` and `.cc`: [`form_saver_impl`]. Its 22 C++ tests are
//!   ported as 24 cases (the parameterized test runs over three save operations).
//! - `http_credentials_cleaner.h` and `.cc`: [`http_credentials_cleaner`]. Its
//!   two C++ tests are ported as three cases. The HSTS query goes through the
//!   [`http_credentials_cleaner::HstsQuery`] trait, and the tests use a fake for
//!   it instead of a real `NetworkContext`. The production
//!   `NetworkContextHstsQuery` is not covered by a test.
//! - `password_counter.h` and `.cc`: [`password_counter`]. Its 12 C++ tests are
//!   ported as 11 cases. `OnLoginsRetained` is compiled only on Android in the
//!   C++ test, so that test is not ported. One more test checks that the count
//!   wraps when an uncounted credential is removed, as the C++ `size_t` does.
//! - `ode/on_device_encryption_metrics_reporter.h` and `.cc`:
//!   [`on_device_encryption_metrics_reporter`]. Its 11 C++ tests are ported as
//!   13 cases. The identity manager is a fake with the same sign-in, sign-out
//!   and shutdown events, not a real `IdentityTestEnvironment`.
//! - `credential_manager_pending_prevent_silent_access_task.h` and `.cc`:
//!   [`credential_manager_pending_prevent_silent_access_task`]. Its six C++ tests
//!   are ported as six tests, against an in-memory password store.
//! - `old_google_credentials_cleaner.h` and `.cc`:
//!   [`old_google_credentials_cleaner`]. Its three C++ tests are ported as four
//!   tests; the fourth checks that a failed read does not set the preference.
//! - `remote_actor/remote_actor_credential_sharing_service_impl.h` and `.cc`:
//!   [`remote_actor_credential_sharing_service_impl`]. Its C++ tests are ported
//!   as six tests, the invalid-parameters test running its five cases in turn.
//!
//! Every C++ file of this crate is ported.
//!
//! ## Tests not ported
//!
//! `RemoteActorCredentialSavingControllerTest` has 47 of its 48 tests ported.
//! The one not ported is `ManualAuthenticationDisabledOnUnsupportedPlatform`,
//! which the C++ compiles only for Android and iOS, not for Linux. Its inputs and
//! expected values were not compared line by line with the 1702-line C++ file.
//!
//! The test `OnLoginsRetained` of `password_counter` is not ported, as described
//! above.
//!
//! ## Differences from the C++
//!
//! - The C++ `Observer*` of `CredentialsCleaner::StartCleaning` is a
//!   `std::rc::Weak<dyn CredentialsCleanerObserver>`.
//! - `CredentialsCleanerRunner` is created in an `Rc` by `new`, because its
//!   cleaners keep a weak reference to it. Its `shutdown` is an inherent method
//!   that takes `&self`, and the `KeyedService` impl calls it. `get_weak_ptr`
//!   returns a `CredentialsCleanerRunnerWeak`, which stops working on
//!   `shutdown`, as the C++ `base::WeakPtr` does.
//! - `PasswordStoreContextTracker` keys are `usize` values, and the stores are
//!   held through `Weak`, because the factory owns them.
//! - `RemoteActorCredentialSavingController` is generic over its URL functions
//!   (`U`), its Google/Gaia URL checks (`G`), and its sync service (`S`), because
//!   one type cannot implement both foreign URL traits. Its `Dependencies` take
//!   `Histograms`, a `Clock`, and a `TaskQueue` as new constructor parameters,
//!   which replace the C++ histogram, clock and task-runner globals. Its
//!   callbacks hold the controller through `Weak`, and no `RefCell` borrow is
//!   held across store, sharing or callback calls.
//! - `CredentialManagerPendingPreventSilentAccessTask` holds its delegate through
//!   a `Weak` pointer. When the delegate is gone, no store request is made and
//!   the delegate is not called.
//! - `OldGoogleCredentialCleaner` holds its observer through a `Weak` pointer.
//!   Once the observer is gone, the completion is not reported.
//! - `RemoteActorCredentialSharingServiceImpl` has no `IdentityManager` and no
//!   `SharedURLLoaderFactory`. Its two clients take `RemoteActorTransport`s,
//!   which send the requests with the access tokens. Whether there is a primary
//!   account is decided by the transport: a request that cannot be sent is a
//!   failed upload, as in the C++ test without an account.
//! - The C++ posted task of an invalid request runs on the `TaskQueue` of the
//!   service, and the callbacks of the store client run in
//!   `run_until_idle`, which the owner calls. The C++ `UmaHistogramEnumeration`
//!   is recorded as the enum value in a plain histogram.
//! - The client tag hash needs the obsolete primitives of the embedder, which
//!   the service takes as a parameter. The Passbox endpoint switch is passed in
//!   as a value instead of being read from the command line.
//! - The store of the pending-task tests is an in-memory fake that returns a
//!   login when its realm or its URL matches the query, and marks a login as
//!   grouped from a table set by the test. It does not use the affiliation
//!   service, so the expectations on the affiliated-match helper are not modelled.

pub mod credential_manager_pending_prevent_silent_access_task;
pub mod credentials_cleaner;
pub mod credentials_cleaner_runner;
pub mod form_saver_impl;
pub mod http_credentials_cleaner;
pub mod old_google_credentials_cleaner;
pub mod on_device_encryption_metrics_reporter;
pub mod password_counter;
pub mod password_store_context_tracker;
#[cfg(test)]
pub(crate) mod password_store_fake;
pub mod remote_actor_credential_saving_controller;
pub mod remote_actor_credential_sharing_service_impl;
