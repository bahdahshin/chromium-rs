// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part 4 of Chromium's `components/password_manager/core`
//! (`actor_login/internal`, `export`, `generation`, `http_auth_observer`,
//! `leak_detection`, `ode`, `password_store`, `sharing`, `stub_credentials_filter`
//! and `common/driver_id`).
//!
//! This is a partial port. Only the files listed below are complete. The other
//! files of the slice are not ported.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported
//!
//! - `components/password_manager/core/common/driver_id.h`
//! - `components/password_manager/core/browser/actor_login/internal/actor_login_metrics_helper_interface.h`
//! - `components/password_manager/core/browser/actor_login/internal/actor_login_get_credentials_helper.{h,cc}`
//! - `components/password_manager/core/browser/export/export_progress_status.h`
//! - `components/password_manager/core/browser/http_auth_observer.h`
//! - `components/password_manager/core/browser/stub_credentials_filter.{h,cc}`
//! - `components/password_manager/core/browser/ode/on_device_encryption_state_tracker.{h,cc}`
//! - `components/password_manager/core/browser/generation/password_generator.{h,cc}`
//! - `components/password_manager/core/browser/password_form.{h,cc}`
//! - `components/password_manager/core/browser/password_form_digest.h` (the
//!   `password_form_digest.cc` file is outside this slice)
//! - `components/password_manager/core/browser/password_store/password_store_interface.{h,cc}`
//! - `components/password_manager/core/browser/password_store/password_store_change.h`
//! - `components/password_manager/core/browser/password_store/stored_credential.{h,cc}`
//! - `components/password_manager/core/browser/password_store/password_store_consumer.{h,cc}`
//!   (except `cancelable_task_tracker()`, see below)
//! - `components/password_manager/core/browser/password_store/password_form_converters.{h,cc}`
//! - `components/password_manager/core/browser/leak_detection/bulk_leak_check.h`
//!   (except the `base::SupportsUserData` base of `LeakCheckCredential`)
//! - `components/password_manager/core/browser/sharing/recipient_info.{h,cc}`
//! - `components/password_manager/core/browser/sharing/password_sender_service.h`
//!
//! ## Not ported
//!
//! - `PasswordStoreConsumer::cancelable_task_tracker()`: `base::CancelableTaskTracker`
//!   is not in chromium-base, and no crate of the port has it yet.
//! - `LeakCheckCredential` derives from `base::SupportsUserData` in C++. Its user
//!   data map is not ported, because nothing in the slice reads it.
//! - `PasswordStoreInterface` refers to the sync types `syncer::DataTypeControllerDelegate`
//!   and `syncer::SyncService`, and to the store backend type. They are marker traits
//!   here, and their real definitions are in other slices.
//!
//! ## Tests not ported
//!
//! None are known. The 13 tests of `actor_login_get_credentials_helper_unittest.cc`,
//! the 19 tests of `password_form_unittest.cc`, and the 4 tests of
//! `password_form_converters_unittest.cc` are in their modules. The tests of
//! `on_device_encryption_state_tracker` and `password_generator` are in their
//! modules too. `ReturnedPasswordPreservesGeneratedValue` runs for both states
//! of `kUseProcessBoundPasswordString`, as in C++.
//!
//! ## Differences from the C++
//!
//! - `DCHECK_CALLED_ON_VALID_SEQUENCE` in `OnDeviceEncryptionStateTracker` is
//!   not ported. The tracker holds `Rc`s and is not `Send`, so it cannot leave
//!   the thread it was made on.
//! - `DriverId` is a signed 32-bit id where 0 is invalid, as in
//!   `base::IdType32`. Its other operations of `IdType` are not ported.
//! - `GeneratePassword()` uses `chromium_base::token::SystemRandom`. The
//!   `generate_password_with_random()` function takes the random source, which
//!   is used by tests. Its shuffle is a Fisher-Yates shuffle over that source,
//!   so the same seed gives other passwords than `base::RandomShuffle()`.
//! - `HttpAuthObserver` takes UTF-16 slices (`&[u16]`) instead of
//!   `std::u16string_view`, so that unpaired surrogates are kept.
//! - `ActorLoginMetricsHelperInterface::RecordDeduplicationOccurred` takes
//!   `&mut self`, as the C++ method is not const.
//! - `Time::Now()` is replaced by a `&dyn Clock` argument wherever C++ reads the
//!   clock (password notes and backup dates).
//! - `base::Location` is dropped. Nothing in the port uses it.
//! - `base::OnceClosure` is `Box<dyn FnOnce()>`. The C++ methods of
//!   `PasswordStoreInterface` with a `DoNothing()` default take the closure as a
//!   required argument here, so a caller that wants no completion passes an
//!   empty closure.
//! - `base::WeakPtr` is `std::rc::Weak`. `RefcountedKeyedService` is
//!   `KeyedService` with `Rc`.
//! - `std::string` is `String`, and `std::u16string` is `Vec<u16>`.
//! - `Store`, `MatchType` and `IsAccountStore` are newtypes over their bit flags.
//! - Moved-from `PasswordForm` values are left in a default state with
//!   `std::mem::take`, as C++ leaves them unspecified.
//! - `base::Value::Dict` JSON debug output is printed compactly, not pretty.
//! - The `submission_event` entry of the debug output of `PasswordForm` is the
//!   Rust `Debug` name of the enum value. It is not checked against the text of
//!   the C++ stream operator.
//! - `PasswordForm` `operator==` is `PartialEq`, and `operator<<` is `Display`.

pub mod affiliations;
pub mod browser;
pub mod common;
