// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the files of this slice.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files covered
//!
//! - `components/password_manager/core/browser/leak_detection/leak_detection_check_impl.h`
//!   and `.cc`: [`leak_detection_check_impl`], with its unit tests in
//!   `leak_detection_check_impl::tests`.
//! - `components/password_manager/core/browser/leak_detection/leak_detection_request.h`
//!   and `.cc`: [`leak_detection_request`], with its 10 unit tests.
//! - `components/password_manager/core/browser/remote_actor/remote_actor_utils.h` and `.cc`:
//!   [`remote_actor_utils`], with its 8 unit tests in `remote_actor_utils::tests`.
//! - `components/password_manager/core/browser/remote_actor/remote_actor_credential_sharing_result.h` and `.cc`:
//!   [`remote_actor_credential_sharing_result`].
//! - `components/password_manager/core/browser/stub_form_saver.h` and `.cc`: [`stub_form_saver`].
//! - `components/password_manager/core/browser/password_store/get_logins_with_affiliations_request_handler.h`
//!   and `.cc`: [`get_logins_with_affiliations_request_handler`], with its 13
//!   unit tests.
//! - `components/history/core/browser/time_period_filter_utils.h` and `.cc`:
//!   [`time_period_filter_utils`], with its unit tests.
//! - `components/password_manager/core/browser/sharing/incoming_password_sharing_invitation_sync_bridge.h`
//!   and `.cc`: [`incoming_password_sharing_invitation_sync_bridge`], with its unit tests.
//! - `chromeos/ash/components/tether/keep_alive_scheduler.h` and `.cc`:
//!   [`keep_alive_scheduler`], with its unit tests.
//!
//! ## Not ported
//!
//! - The `BUILDFLAG(IS_IOS)` branch of `IsRemoteActorStoreReadyForSaving`, which
//!   also accepts `kDeviceManagementError`. Only the Linux and ChromeOS side is
//!   ported.
//! - The `BUILDFLAG(IS_ANDROID)` branch of `IsExtendedPSLMatch`, which returns
//!   true there. The Rust port has the other branch.
//! - The `DLOG` and `DVLOG` lines of `leak_detection_request.cc` and
//!   `leak_detection_check_impl.cc`. The crate writes no log.
//! - The `PA_LOG` lines of `keep_alive_scheduler.cc`, for the same reason.
//! - The traffic annotation of the lookup request. It is metadata for the
//!   network stack.
//!
//! ## Tests not ported
//!
//! - The log check of `AccessTokenNotLogged` in
//!   `leak_detection_check_impl_unittest.cc`. The C++ test captures the log with
//!   `MockLog` and checks that the access token is in no line. No log capture
//!   exists in the workspace, and the port writes no log, so the Rust test checks
//!   only the request part: the token reaches the request.
//!
//! The tests of `leak_detection_request`, `remote_actor_utils`,
//! `time_period_filter_utils`, `get_logins_with_affiliations_request_handler`,
//! the incoming invitation sync bridge and `keep_alive_scheduler` were compared
//! with their C++ tests for inputs and expected values. The C++ call
//! expectations of the affiliation tests (`WillOnce`, `Times`) are not checked,
//! see the differences below. The tests of `leak_detection_check_impl` were not
//! compared with the C++ for inputs and expected values.
//!
//! ## Differences from the C++
//!
//! - The request handler takes the IDNA converter and the public suffix list in a
//!   [`get_logins_with_affiliations_request_handler::HandlerEnv`]. The C++
//!   code reads them from globals. The backend is an `Rc<RefCell<B>>`, and the
//!   handler keeps a `Weak` to it.
//! - The request handler's test fakes answer each call at once, and do not
//!   count calls the way the C++ mocks do.
//! - A form that matches neither the digest nor its PSL keeps no match type,
//!   and the merge removes it from the result.
//! - `StubFormSaver::Clone()` returns `nullptr` in C++. `FormSaver::clone_saver`
//!   returns a `Box`, which cannot be null, so it returns another
//!   `StubFormSaver`.
//! - The network request of `LeakDetectionRequest` is the trait
//!   `LookupSingleLeakTransport`. The transport owns the download, so the
//!   request does not keep a `SimpleURLLoader`. Deleting the request does not
//!   cancel a download that is in flight.
//! - The `DLOG` lines are not ported, see above. Histograms are recorded in a
//!   `chromium_base::metrics::Histograms` that is passed in, not in the global UMA.
//! - `LeakDetectionCheckImpl` takes its identity manager and its request
//!   factory as traits, given to `new` and to `set_network_factory`. The state
//!   is shared with the token, payload and response callbacks through a `Weak`,
//!   so the callbacks do nothing after the check is dropped. The C++
//!   `TimeCallback` reads the time from the `Clock` of
//!   `LeakDetectionCheckDeps`.
//! - The local time zone is the trait `LocalCalendar`. The labels are the trait
//!   `HistoryStrings`, with ids named after the `IDS_*` constants. The unit tests
//!   of `time_period_filter_utils` use a UTC calendar, not the local time zone
//!   of the C++ tests.
//! - `IsGoogleOrGaiaUrl` and `GetOriginFromDomainOrOrigin` take the trait
//!   `GoogleOrGaiaUrlChecks` for the two Google and Gaia checks. The tests of
//!   `remote_actor_utils::tests` use a fake of that trait. It models
//!   `google.com`, `youtube.com` with their subdomains, the suffixes that
//!   `google_util` lists, and the Gaia origin. The country-code rules of
//!   `google_util` are not modelled.
//! - `CheckRemoteActorIdentityAndVaultState` and its helpers take the traits
//!   `RemoteActorIdentityManager` and `RemoteActorSyncService`. The sync trait
//!   extends the password manager's `SyncService`, with the three methods that
//!   the password manager trait does not have.
//! - The incoming invitation sync bridge takes its store as the trait
//!   `SyncMetadataStore` and the password receiver service as a shared
//!   `Rc<RefCell<_>>`. The store factory is called for this type only, so the
//!   `DataType` argument is not passed. The Rust calls `model_ready_to_sync`
//!   only with a batch, so a store that reports neither an error nor a batch
//!   leaves the bridge waiting. The C++ tests expect an empty batch from the
//!   store on the first start.
//! - `KeepAliveScheduler` takes no host connection factory. The production
//!   [`keep_alive_scheduler::KeepAliveOperationFactoryImpl`] holds it. The timer,
//!   the operation and the active host are the traits `RepeatingTimer`,
//!   `TickleOperationFactory` with `TickleOperation`, and `ActiveHostSource`.
//!   The active host, the scan cache and the operation factory are shared
//!   through `Rc`, since the observers of the active host must be `'static`.
//!   The interval is the value of `kKeepAliveIntervalMinutes`, 3 minutes. The
//!   fake active host of the tests takes a `RemoteDeviceRef`, not the device ID
//!   string, and its fake operation does not run `Initialize`.

pub mod get_logins_with_affiliations_request_handler;
#[cfg(test)]
mod get_logins_with_affiliations_request_handler_tests;
pub mod incoming_password_sharing_invitation_sync_bridge;
pub mod keep_alive_scheduler;
pub mod leak_detection_check_impl;
pub mod leak_detection_request;
pub mod remote_actor_credential_sharing_result;
pub mod remote_actor_utils;
pub mod stub_form_saver;
pub mod time_period_filter_utils;
