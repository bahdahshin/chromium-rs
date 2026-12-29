// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part 13 of Chromium's `components/password_manager/core/browser`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `actor_login/internal/actor_login_duplicate_permission_cleaner.{h,cc}`
//! - `actor_login/internal/actor_login_permission_cleaning_service_impl.{h,cc}`
//! - `credential_manager_logger.{h,cc}`
//! - `credential_manager_utils.{h,cc}`
//! - `http_password_store_migrator.{h,cc}`
//! - `form_fetcher_impl.{h,cc}`
//! - `credential_manager_pending_request_task.{h,cc}`
//! - `insecure_credentials_helper.{h,cc}`
//! - `leak_detection/bulk_leak_check_service_interface.{h,cc}`
//! - `leak_detection/leak_detection_check_factory_impl.{h,cc}`
//!
//! ## Not ported
//!
//! - `FormFetcherImpl` takes a narrow `FormFetcherClient` trait instead of the
//!   whole `PasswordManagerClient`, which has about 24 associated types and
//!   `&mut self` methods that do not fit nullable stores.
//!
//! ## Tests not ported
//!
//! - `form_fetcher_impl_unittest.cc`: `FormFetcherImplTest.DontFetchStatistics`
//!   is in the `IS_IOS || IS_ANDROID` branch and is not built on Linux. Its
//!   `FetchStatistics` branch is ported.
//!
//! Every other TEST, TEST_F and TEST_P of the C++ test files is ported. The
//! `TEST_P` tests run both values of their feature parameter.
//!
//! ## Differences from the C++
//!
//! - `base::BarrierClosure` and `base::ConcurrentCallbacks` are the crate-local
//!   `closures::Barrier` and `closures::ConcurrentCallbacks`.
//! - The `Cycle` chain in `form_fetcher_impl` stores each fetch's results in
//!   its own `OnceCell`s, so the getters can return slices of `&self`. The
//!   C++ members are overwritten in place.
//! - `LeakDetectionCheckFactoryImpl` takes its services from a
//!   `LeakDetectionCheckServices` trait. The C++ defaults (the API key of a
//!   channel from `google_apis::GetAPIKey`, the queues, the primitives, the
//!   cipher library and the network request factory) are supplied by the
//!   caller. The identity manager is passed as an `Rc`, so the bulk check can
//!   keep it.
//! - `FormFetcherImpl` writes its progress messages through a `FormFetcherLogger`
//!   that `FormFetcherClient::logger` returns. The caller makes it from the
//!   `BrowserSavePasswordProgressLogger`, or returns `None` when logging is off.
//! - `CredentialManagerPendingRequestTask` asks its client whether
//!   `kDeviceReauthRefactor` is enabled (`is_device_reauth_refactor_enabled`),
//!   and then calls one of the two reauth checks, as the C++ task does with
//!   `base::FeatureList::IsEnabled`.
//! - `InsecureCredentialsHelper` is kept alive by a thread-local registry until
//!   its store reply arrives, in place of `base::Owned`.
//! - `FormFetcherImpl::clone_fetcher` copies the values of the newest cycle
//!   into a new fetcher, and does not copy the HTTP migrators.
//! - The user action `CredentialManager_Autosignin` is not recorded: the
//!   metrics crate keeps its user action recording private.
//! - `FormFetcherImpl` notifies its consumers in a loop that stops once a
//!   consumer destroys the fetcher, as the C++ observer list does.
//! - `ActorLoginDuplicatePermissionCleaner` handles a permission reply that
//!   arrives while the service call is still running after that call returns,
//!   so the service's `RefCell` is not borrowed when the cleanup deletes
//!   permissions through it.
//! - The tests use fake stores that do not match logins themselves: the tests
//!   deliver the replies that the C++ store would give, and the affiliation
//!   service is not needed. `ServiceDestroyedWhileUpdateLoginsInFlight` holds
//!   the update completion of the fake store instead of waiting on a task.

pub mod actor_login;
pub mod closures;
pub mod credential_manager_logger;
pub mod credential_manager_pending_request_task;
pub mod credential_manager_utils;
pub mod form_fetcher_impl;
pub mod http_password_store_migrator;
pub mod insecure_credentials_helper;
pub mod leak_detection;

#[cfg(test)]
mod credential_manager_pending_request_task_tests;
#[cfg(test)]
mod form_fetcher_impl_tests;
#[cfg(test)]
mod http_password_store_migrator_tests;
#[cfg(test)]
mod insecure_credentials_helper_tests;
#[cfg(test)]
mod test_fakes;
