// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the files of `components/password_manager/core/browser`
//! (remote actor, sharing and well-known change password) and of
//! `components/policy` and `components/metrics` that this slice needs.
//! PORTED.tsv lists each C++ function and what it became.
//!
//! ## State
//!
//! This crate has not been accepted, because several files and their C++ tests
//! are not ported, and the values in one of its larger test files have not
//! been compared with the C++.
//!
//! ## Ported
//!
//! - `components/password_manager/core/browser/remote_actor/remote_actor_manual_authentication_result.{h,cc}`:
//!   [`remote_actor_manual_authentication_result`].
//! - `components/policy/core/common/policy_loader_command_line.{h,cc}`:
//!   [`policy_loader_command_line`]. The policy map is the trait
//!   [`policy_loader_command_line::PolicyMapLoad`]. The three tests of
//!   `policy_loader_command_line_unittest.cc` are in the module; their inputs
//!   were not compared line by line in this pass.
//! - `components/metrics/install_date_provider.{h,cc}`: [`install_date_provider`].
//!   Local State is the trait [`install_date_provider::InstallDatePrefs`]. The
//!   three tests were compared with `install_date_provider_unittest.cc`: the
//!   inputs and expected values are the same.
//! - `components/metrics/metrics_data_validation.{h,cc}`: [`metrics_data_validation`].
//!   The feature list is passed in. The two tests of the C++ file are in the
//!   module; their inputs were not compared line by line in this pass.
//! - `components/metrics/system_profile_user_stream.{h,cc}`: [`system_profile_user_stream`].
//!   The histogram is passed in as `Histograms`. The one parameterized C++ test
//!   is a loop in the module; its inputs were not compared line by line in this pass.
//! - `components/metrics/date_changed_helper.{h,cc}`: [`date_changed_helper`].
//!   The current time is passed in, and the local midnight comes from a
//!   `LocalTimeZone`. Local State is the trait [`date_changed_helper::DateChangedPrefs`].
//!   The C++ tests use the local zone of the machine. The Rust tests run every
//!   test in three fixed-offset zones (UTC, +05:30 and -08:00), since the crates
//!   have no system time zone.
//! - `components/metrics/cached_metrics_provider.{h,cc}`: [`cached_metrics_provider`].
//!   The C++ override becomes the free function
//!   [`cached_metrics_provider::provide_system_profile_metrics`]. The three tests
//!   of `cached_metrics_provider_unittest.cc` are in the module. The fixture
//!   writes the four recorder preferences itself, because `PrefRegistrySimple`
//!   does not give out the `PrefRegistry` that a service needs.
//! - `components/password_manager/core/browser/sharing/password_receiver_service_impl.{h,cc}`:
//!   [`password_receiver_service_impl`], with the interface
//!   `PasswordReceiverService` from `password_receiver_service.h`. Every
//!   function of the `.cc` file is ported except the sync observer
//!   registration (see "Not ported").
//! - `components/password_manager/core/browser/sharing/password_sender_service_impl.{h,cc}`:
//!   [`password_sender_service_impl`], with the interface `PasswordSenderService`
//!   of `components-password-manager-s4`. The bridge is the trait
//!   [`password_sender_service_impl::OutgoingSyncBridge`].
//!
//! ## Not ported
//!
//! The following C++ files are not ported yet, so this crate does not count
//! them. Their parts are open work for this slice:
//!
//! - `components/password_manager/core/browser/well_known_change_password/well_known_change_password_state.{h,cc}`:
//!   the state machine needs a `SimpleURLLoader` trait, an `AffiliationService`
//!   trait and a one-shot timer trait. None of them is written in this crate yet.
//! - `components/policy/content/proceed_until_response_navigation_throttle.{h,cc}`:
//!   the throttle needs the `NavigationThrottleRegistry` that the C++ base class
//!   holds. The `NavigationThrottle` trait of `content-public-s2` exists, but the
//!   throttle does not keep the registry yet.
//! - `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_data_type_controller.{h,cc}`
//! - `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_data_type_controller.{h,cc}`:
//!   both need the `DataTypeController` base trait of `components-sync-s9` and a
//!   boolean pref member. Neither is written in this crate yet.
//! - `components/metrics/structured/lib/key_data_file_delegate.{h,cc}`: needs a
//!   file-storage trait with the `PersistentProto` calls and the sequence
//!   checker wiring. Not written in this crate yet.
//! - Inside `password_receiver_service_impl`: `PasswordReceiverServiceImpl::OnSyncServiceInitialized`
//!   and `OnSyncShutdown` store the sync service but do not register as its
//!   observer. `ReceiverSyncService` has no observer methods yet. The embedder
//!   must call `on_sync_shutdown` when the sync service shuts down.
//! - `components/password_manager/core/browser/sharing/password_sender_service_impl.{h,cc}`
//!   needs one accessor that is not public yet: `OutgoingPasswordSharingInvitationSyncBridge`
//!   of `components-password-manager-s10` keeps its change processor private.
//!   The trait method `OutgoingSyncBridge::controller_delegate` stands for that
//!   accessor, and the adapter that implements it must be written with the
//!   accessor. The C++ delegate is `syncer::DataTypeControllerDelegate`, and the
//!   trait type of `components-password-manager-s4` is the marker
//!   `DataTypeControllerDelegate`, so the adapter must also convert between them.
//!
//! ## Tests not ported
//!
//! - `well_known_change_password_state_unittest.cc` (479 lines): the classes it
//!   tests are not written in this crate (see above).
//! - `proceed_until_response_navigation_throttle_unittest.cc` (925 lines): the
//!   throttle is not written in this crate (see above).
//! - `key_data_file_delegate_unittest.cc` (376 lines): the class is not written
//!   in this crate (see above).
//! - `password_receiver_service_impl_unittest.cc`: the 26 C++ tests are ported
//!   in `password_receiver_service_impl/tests.rs`. The parameterized tests
//!   (`IconUrl` with four cases, `InvalidOriginRealm` with thirteen cases) are
//!   loops over their cases. The fixture uses these fakes, which are written in
//!   that module:
//!   - `FakeStore` implements `PasswordStoreInterface`. Replies to `get_logins`
//!     and `add_login` are posted to a `Scheduler`, and the test runs them with
//!     `run_until_idle` or `run_one`. The affiliation expectations of
//!     `MockAffiliatedMatchHelper` are a list in the store, which returns the
//!     affiliated and grouped credentials with their match type.
//!   - `FakeSync` implements `ReceiverSyncService` only. It does not implement
//!     `components-password-manager-s8`'s `SyncService`, and it models the two
//!     states that the tests use: signed in with sync, or signed in with account
//!     storage and passwords selected.
//!   - The histogram checks read the samples of `password_manager_metrics_util`
//!     of this thread from the number of samples before the test step, since a
//!     `HistogramTester` cannot reset them here.
//!   - `DestroyServicesLikeProfileShutdown` calls `on_sync_shutdown` and drops
//!     the service. The fake stores have no backend to shut down, and the replies
//!     that are pending still run afterwards.
//!
//! The Android branches of the C++ helpers are not used, as the tests run on
//! Linux.
//!
//! ## Differences from the C++
//!
//! - Calls that the C++ makes to a clock or to the system time take the time as
//!   a parameter. Time zones use `LocalTimeZone` from the segmentation platform
//!   crate.
//! - `Histograms` is passed in where the C++ records a UMA histogram.
//! - The password receiver service is shared as `Rc<RefCell<Self>>`. The
//!   public entry is `PasswordReceiverServiceImpl::receive_invitation`, which
//!   starts the tasks without a borrow of the service. The trait method
//!   `PasswordReceiverService::process_incoming_sharing_invitation` starts them
//!   while `&mut self` is held, so a store that answers synchronously must not
//!   be used through it.
//! - `ProcessIncomingSharingInvitationTask::new` does not query the store. The
//!   query is made by `start`, after the task is in the service's list.
//! - The task identifier replaces the `this` pointer of the done callback.
//! - The password stores are held as `Rc`, and the sync bridge as
//!   `Rc<RefCell<dyn IncomingSyncBridge>>`.
//! - `PasswordSenderServiceImpl` takes the bridge by value. The C++ `CHECK` that
//!   the `unique_ptr` is not null has no counterpart, since a value cannot be null.
//!   `SendPasswords` borrows the bridge mutably, so the bridge is in a `RefCell`.
//!
pub mod cached_metrics_provider;
pub mod date_changed_helper;
pub mod install_date_provider;
pub mod metrics_data_validation;
pub mod password_receiver_service_impl;
pub mod password_sender_service_impl;
pub mod policy_loader_command_line;
pub mod remote_actor_manual_authentication_result;
pub mod system_profile_user_stream;
