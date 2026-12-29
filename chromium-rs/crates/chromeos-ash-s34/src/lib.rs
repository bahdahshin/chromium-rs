// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from `chromeos/ash/components/` (slice chromeos-ash-s34).
//!
//! The files covered are `kcer/ssl_private_key_kcer`,
//! `metrics_reporting/delayed_sampler`, `mojo_service_manager/utility_process_bridge`,
//! `multidevice/expiring_remote_device_cache`,
//! `osauth/impl/engines/cryptohome_smart_card_engine`,
//! `osauth/impl/request/token_based_auth_request`,
//! `osauth/impl/request/payments_autofill_auth_request`,
//! `phonehub/browser_tabs_model_controller`,
//! `phonehub/camera_roll_thumbnail_decoder_impl`,
//! `phonehub/camera_roll_manager_impl`, `phonehub/onboarding_ui_tracker_impl`,
//! `phonehub/user_action_recorder_impl`,
//! `scheduler_config/no_op_scheduler_configuration_manager`,
//! `smbfs/ip_address_mojom_traits` and
//! `tether/disconnect_tethering_request_sender_impl`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Tests ported
//!
//! - `kcer/ssl_private_key_kcer_unittest.cc`: 4 of 4. The fake Kcer returns a
//!   fixed signature for one key, scheme and data. The C++ `SignSuccess` checks
//!   an RSA signature with the public key; the port checks the bytes that the
//!   fake returns.
//! - `metrics_reporting/delayed_sampler_unittest.cc`: 1 of 1.
//! - `mojo_service_manager/utility_process_bridge_unittest.cc`: 8 of 8. The port
//!   also tests `UtilityProcessBridge::get_instance`.
//! - `phonehub/user_action_recorder_impl_unittest.cc`: 1 of 1.
//! - `phonehub/camera_roll_manager_impl`: 25 of 25 C++ tests.
//! - `phonehub/camera_roll_thumbnail_decoder_impl`: 7 of 7.
//! - `phonehub/onboarding_ui_tracker_impl`: 3 of 3.
//! - `phonehub/browser_tabs_model_controller`: 1 of 1.
//! - `multidevice/expiring_remote_device_cache`: 3 of 3.
//! - `tether/disconnect_tethering_request_sender_impl_unittest.cc`: 5 of 9.
//!
//! ## Tests not ported
//!
//! - `tether/disconnect_tethering_request_sender_impl_unittest.cc`: four tests
//!   are not ported, `MultipleRequestAttempts_Concurrent_DifferentDeviceId_
//!   {BothOperationsSuccessful, BothOperationsFailed, FirstOperationSuccessful,
//!   SecondOperationSuccessful}`. All nine C++ tests are `DISABLED_` on Linux.
//!   These four expect an operation for the second device. The fixture's
//!   fetcher returns only device 0, and `SendDisconnectRequestToDevice` refuses
//!   any other device, so the expected values cannot hold. The Rust test
//!   `requests_for_a_device_other_than_the_host_are_refused` checks that refusal.
//!
//! ## Differences from the C++
//!
//! - The camera roll thumbnail decoder decodes PNG only. The C++ Mojo data
//!   decoder for PNG, JPEG and WebP is not in any crate of this tree.
//! - `CameraRollManagerImpl` takes a `chromium_base::time::Clock`; `SystemClock`
//!   in [`clock`] is the default, and the tests use a `TestClock`.
//! - Camera roll refresh latency is recorded in this crate's thread histograms
//!   ([`uma`]). The download results are recorded by `chromeos-ash-s8` in its own
//!   histogram store.
//! - `OnboardingUiTrackerImpl` tests build their registry with
//!   `register_preference`, because the factory takes a `PrefRegistry`.
//! - `SSLPrivateKeyKcer` holds an `Option` certificate. A null certificate gives
//!   `ERR_UNEXPECTED`, as in C++. A null Kcer is a `Weak` that does not upgrade.
//! - `SSLPrivateKeyKcer`: the NSS error of the log line comes from the trait
//!   `NssErrorState`, which the caller supplies. A scheme value that is not a
//!   `SigningScheme` gets `ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED` without a call
//!   to Kcer and without a log line.
//! - `UtilityProcessBridge::get_instance` is one bridge per thread, not one per
//!   process. The caller passes the function that makes the bridge, in place of
//!   `GetServiceManagerProxy()`.
//! - The `DisconnectTetheringRequestSenderImpl::Factory` override is a field of
//!   the factory, not a static.
//! - `TokenBasedAuthRequest` takes its `AuthSessionStorage` as an argument, in
//!   place of `AuthSessionStorage::Get()`.
//! - `CryptohomeSmartCardEngine`: `NOTIMPLEMENTED()` calls in the C++ write a log
//!   line and go on. The port does nothing there. The factory holds the core, so
//!   the C++ `CHECK` on the global core has no counterpart.
//! - `NoOpSchedulerConfigurationManager`: `create` takes no arguments, because the
//!   C++ `DebugDaemonClient` and `PrefService` are not used.

pub mod clock;
pub mod kcer;
pub mod metrics_reporting;
pub mod mojo_service_manager;
pub mod multidevice;
pub mod osauth;
pub mod phonehub;
pub mod scheduler_config;
pub mod smbfs;
pub mod tether;
pub mod uma;

#[cfg(test)]
mod test_support;
