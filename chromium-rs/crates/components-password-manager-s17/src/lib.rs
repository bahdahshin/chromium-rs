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
//! This crate has not been accepted, because the password receiver service,
//! the change password state and two smaller files and their tests have not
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
//!   inputs and expected values are the same. The `.h` and `.cc` files were not
//!   compared line by line in this pass.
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
//! - `components/policy/content/proceed_until_response_navigation_throttle.{h,cc}`:
//!   [`proceed_until_response_navigation_throttle`]. The wrapper holds the
//!   registry as `Rc<dyn NavigationThrottleRegistry>`, because the trait of
//!   `content-public-s2` does not hold it. The 22 tests of the C++ file are in
//!   `proceed_until_response_navigation_throttle/tests.rs`, run by a fake
//!   navigation that delivers the events and records deferrals and results.
//!   The name with the client's name is `'static`, because each distinct name
//!   is stored once; `name()` and `get_name_for_logging` both return it. The
//!   deferred result is resolved without the wrapper, so the registry gets an
//!   identity with the wrapper's name and a copy of its resume and cancel
//!   callbacks. The copy is taken at each event that the wrapper receives, so a
//!   callback that is set after the last event is not seen on that path.
//! - `components/password_manager/core/browser/well_known_change_password/well_known_change_password_state.{h,cc}`:
//!   [`well_known_change_password_state`]. The loader and the timer are the
//!   traits [`well_known_change_password_state::WellKnownUrlLoader`] and
//!   [`well_known_change_password_state::OneShotTimer`]. The 12 of the 14 C++
//!   parameterized tests that do not need `AffiliationServiceImpl` are in
//!   `well_known_change_password_state/tests.rs`, each run for both delay
//!   parameters, on a mock clock.
//! - `components/password_manager/core/browser/sharing/password_receiver_service_impl.{h,cc}`:
//!   [`password_receiver_service_impl`], with the interface
//!   `PasswordReceiverService` from `password_receiver_service.h`. The functions
//!   of the `.cc` file are ported, including the observer registration of
//!   `OnSyncServiceInitialized` and `OnSyncShutdown`.
//! - `components/password_manager/core/browser/sharing/password_sender_service_impl.{h,cc}`:
//!   [`password_sender_service_impl`], with the interface `PasswordSenderService`
//!   of `components-password-manager-s4`. The bridge is the trait
//!   [`password_sender_service_impl::OutgoingSyncBridge`].
//! - `components/metrics/structured/lib/key_data_file_delegate.{h,cc}`:
//!   [`key_data_file_delegate::KeyDataFileDelegate`], the `StorageDelegate` of
//!   `components-metrics-s3`. The proto is the trait
//!   [`key_data_file_delegate::KeyDataStore`], which lends the keys by reference.
//!   The 10 `TEST_F` of `key_data_file_delegate_unittest.cc` are in
//!   `key_data_file_delegate/tests.rs`, run on a fake store that stands for the
//!   file, with the same inputs and expected values. One more test checks
//!   `write_now_for_testing` on its own.
//!
//! ## Not ported
//!
//! The following C++ files are not ported yet, so this crate does not count
//! them. Their parts are open work for this slice:
//!
//! - `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_data_type_controller.{h,cc}`:
//!   the controller is [`incoming_password_sharing_invitation_data_type_controller`],
//!   with the base class `DataTypeController` of `components-sync-s9`. Its two
//!   delegates are `ForwardingDelegate`s to the delegate that the constructor
//!   takes. The receiver's own controller delegate has the activation response
//!   `()`, while the base class needs `DataTypeActivationResponse<P>`, so the
//!   embedder must supply a delegate with the real response. The trait
//!   `PasswordReceiverService::get_controller_delegate` still returns the `()`
//!   one, so the receiver cannot be wired through it yet.
//! - `components/password_manager/core/browser/sharing/outgoing_password_sharing_invitation_data_type_controller.{h,cc}`:
//!   the controller is [`outgoing_password_sharing_invitation_data_type_controller`],
//!   with the base class `DataTypeController` and the same forwarding delegates
//!   as the incoming controller. The constructor takes the sender's delegate with
//!   the real activation response. The sender's `get_controller_delegate` returns
//!   the marker type of `components-password-manager-s4`, so the embedder must
//!   supply that delegate too.
//! - `components/password_manager/core/browser/sharing/password_sender_service_impl.{h,cc}`
//!   needs one accessor that is not public yet: `OutgoingPasswordSharingInvitationSyncBridge`
//!   of `components-password-manager-s10` keeps its change processor private.
//!   The trait method `OutgoingSyncBridge::controller_delegate` stands for that
//!   accessor, and the adapter that implements it must be written with the
//!   accessor. The C++ delegate is `syncer::DataTypeControllerDelegate`, and the
//!   trait type of `components-password-manager-s4` is the marker
//!   `DataTypeControllerDelegate`, so the adapter must also convert between them.
//!   Until then `PasswordSenderServiceImpl::get_controller_delegate` returns the
//!   marker type.
//!
//! ## Tests not ported
//!
//! - `well_known_change_password_state_unittest.cc`: 12 of the 14 `TEST_P`
//!   tests are ported. Two are not, because they use `AffiliationServiceImpl`
//!   with `MockAffiliationFetcherFactory`, which is in no slice:
//!   `PrefetchCallbackTriggersOnProcessingFinished` and
//!   `FetchCallbackStoresPatternedChangePasswordUrlOverride`. The state calls
//!   only the `AffiliationService` trait, which the other tests cover with a fake.
//! - `password_receiver_service_impl_unittest.cc`: the 26 C++ tests are ported
//!   in `password_receiver_service_impl/tests.rs`. The four
//!   `ShouldRecordWhenSharedPasswordAlreadyExistsAsSharedFrom...` tests are one
//!   loop over their four cases. The parameterized tests
//!   (`IconUrl` with four cases, `InvalidOriginRealm` with thirteen cases) are
//!   loops over their cases. The fixture uses these fakes, which are written in
//!   that module:
//!   - `FakeStore` implements `PasswordStoreInterface`. Replies to `get_logins`
//!     and `add_login` are posted to a `Scheduler`, and the test runs them with
//!     `run_until_idle` or `run_one`. The affiliation expectations of
//!     `MockAffiliatedMatchHelper` are a list in the store, which returns the
//!     affiliated and grouped credentials with their match type.
//!   - `FakeSync` implements `ReceiverSyncService` only. It keeps the weak
//!     observers that `add_observer` gives it, and `shut_down` tells them as
//!     `OnSyncShutdown`. It models the two states that the tests use: signed in
//!     with sync, or signed in with account storage and passwords selected.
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
//! - `KeyDataFileDelegate` takes the random numbers and the histograms as
//!   parameters, since the C++ uses the global ones. Its proto is the trait
//!   `KeyDataStore`. The caller reports the read and write results with
//!   `on_read` and `on_write`, where the C++ `PersistentProto` runs its
//!   callbacks. The fake store in the tests writes on each queued write.
//! - `Histograms` is passed in where the C++ records a UMA histogram.
//! - `ReceiverSyncService` has `add_observer` and `remove_observer`, which the
//!   receiver uses to observe the sync service. The blanket implementation over
//!   `components-password-manager-s8`'s `SyncService` is removed, because that
//!   trait has no observer methods. The embedder implements `ReceiverSyncService`
//!   for its sync service.
//! - The password receiver service is shared as `Rc<RefCell<Self>>`. The
//!   public entry is `PasswordReceiverServiceImpl::receive_invitation`, which
//!   starts the tasks without a borrow of the service. The trait method
//!   `PasswordReceiverService::process_incoming_sharing_invitation` starts them
//!   while `&mut self` is held, so a store that answers synchronously must not
//!   be used through it.
//! - `ProcessIncomingSharingInvitationTask::new` does not query the store. The
//!   query is made by `start`, after the task is in the service's list.
//! - The URLs of an invitation (origin, signon realm, avatar and sender profile
//!   image, and the same-origin checks) are built with the IDNA support of the
//!   environment, through `UrlEnv`, as the C++ `GURL` uses the global IDNA.
//! - The task identifier replaces the `this` pointer of the done callback.
//! - The password stores are held as `Rc`, and the sync bridge as
//!   `Rc<RefCell<dyn IncomingSyncBridge>>`.
//! - The throttle holds the registry as `Rc<dyn NavigationThrottleRegistry>`.
//!   Its deferred result is resolved through a weak reference, so the client
//!   does not keep the wrapper alive.
//! - The well-known change password state takes its timer in `new`, and its
//!   delegate as `Rc<RefCell<dyn WellKnownChangePasswordStateDelegate>>`. Its
//!   loader owns the pending request, so dropping the state does not cancel it.
//!   The response headers are `Arc<HttpResponseHeaders>`, as the C++ uses
//!   `scoped_refptr`.
//! - `PasswordSenderServiceImpl` takes the bridge by value. The C++ `CHECK` that
//!   the `unique_ptr` is not null has no counterpart, since a value cannot be null.
//!   `SendPasswords` borrows the bridge mutably, so the bridge is in a `RefCell`.
//!
pub mod cached_metrics_provider;
pub mod date_changed_helper;
pub mod incoming_password_sharing_invitation_data_type_controller;
pub mod install_date_provider;
pub mod key_data_file_delegate;
pub mod metrics_data_validation;
pub mod outgoing_password_sharing_invitation_data_type_controller;
pub mod password_receiver_service_impl;
pub mod password_sender_service_impl;
pub mod policy_loader_command_line;
pub mod proceed_until_response_navigation_throttle;
pub mod remote_actor_manual_authentication_result;
pub mod system_profile_user_stream;
pub mod well_known_change_password_state;
