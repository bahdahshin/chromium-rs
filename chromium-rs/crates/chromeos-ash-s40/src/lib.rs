// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the CryptAuth and device sync files of
//! `chromeos/ash/services/device_sync`, and of `device_operation_handler` of
//! `chromeos/ash/services/bluetooth_config`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `chromeos/ash/services/bluetooth_config/device_operation_handler.{h,cc}` in
//!   [`device_operation_handler`].
//! - `chromeos/ash/services/device_sync/cryptauth_client.h` in [`cryptauth_client`].
//!   There is no `.cc` file.
//! - `cryptauth_device.{h,cc}` in [`cryptauth_device`].
//! - `cryptauth_device_registry.{h,cc}` in [`cryptauth_device_registry`].
//! - `cryptauth_enrollment_manager.{h,cc}` in [`cryptauth_enrollment_manager`].
//! - `cryptauth_feature_type.{h,cc}` in [`cryptauth_feature_type`].
//! - `cryptauth_scheduler.{h,cc}` in [`cryptauth_scheduler`].
//! - `cryptauth_task_metrics_logger.{h,cc}` in [`cryptauth_task_metrics_logger`].
//! - `cryptauth_v2_enroller.{h,cc}` in [`cryptauth_v2_enroller`].
//! - `device_sync_base.{h,cc}` in [`device_sync_base`].
//! - `pref_names.{h,cc}` in [`pref_names`].
//! - `value_string_encoding.{h,cc}` in [`value_string_encoding`].
//! - `chromeos/ash/services/ime/constants.{h,cc}` in [`ime_constants`].
//!
//! ## Not ported
//!
//! - The `BLUETOOTH_LOG` and `DVLOG` lines of `device_operation_handler.cc` are
//!   not ported. They have no effect on the results.
//! - The UMA histograms of `cryptauth_task_metrics_logger.cc` are written to a
//!   [`chromium_base::metrics::Histograms`] recorder that the caller passes in.
//! - The `operator<<` overloads write the readable dictionary as pretty-printed
//!   JSON, as `DictValue::DebugString()` does. The port has `readable_json`
//!   methods for them, and [`cryptauth_device::dict_debug_string`].
//! - The `CryptAuthScheduler` and `CryptAuthEnrollmentManager` implementations
//!   are in other slices. Only their interfaces are here.
//! - The `CryptAuthClient` implementation is in another slice.
//! - `DeviceSyncBase`'s `Shutdown()` is the `Fn` closure passed to `DeviceSyncBase::new`.
//!
//! ## Tests not ported
//!
//! Every `TEST` of the two C++ unit tests of this slice is ported:
//!
//! - `cryptauth_device_unittest.cc`: `DeviceSyncCryptAuthDevice.ToAndFromDictionary`.
//!   Its `cryptauthv2::GetBetterTogetherDeviceMetadataForTest()` helper is
//!   ported into the test module, from `proto/cryptauth_v2_test_util.cc`.
//! - `cryptauth_feature_type_unittest.cc`: `DeviceSyncCryptAuthFeatureTypeTest`
//!   with `FeatureTypeSets`, `ToAndFromString`, `ToAndFromHash`,
//!   `ToAndFromSoftwareFeature` and `ToHash`.
//!
//! The port adds tests for the behaviour of the other files: the value string
//! encoding, the device registry, the task metrics, the v2 enroller, the
//! scheduler delegates, the device operation handler and the IME paths.
//! These tests do not come from C++ tests.
//!
//! ## Differences from the C++
//!
//! - The C++ feature sets and feature-dependent functions read the global
//!   `base::FeatureList`. The port takes the [`chromium_base::feature::FeatureList`]
//!   as a parameter, and computes each set when it is asked for.
//! - `CryptAuthFeatureTypeToGcmHash` and `CryptAuthFeatureTypeFromGcmHash` take
//!   a [`crypto_s1::primitives::Primitives`] for the SHA-256, as the C++ uses
//!   `crypto::hash`.
//! - The feature-state dictionary reads the numbers of the features and the
//!   states. A number that is not a feature or not a state makes the whole
//!   dictionary fail to parse. The C++ casts the number to the enum without a
//!   check.
//! - Instance IDs, device names and public keys are `Vec<u8>`, because the
//!   stored values are bytes. The readable dictionary shows a device name that
//!   is not UTF-8 with U+FFFD replacement characters. That output is never
//!   stored.
//! - `CryptAuthDevice` and the device registry take a `TimeFormatter` in the
//!   readable dictionary, because the metadata formats its times.
//! - The proto `cryptauthv2::ClientMetadata` is not in any crate. The scheduler
//!   and the enroller take it as the type parameter `M`, and the client app
//!   metadata as `A`.
//! - The enrollment result and the device sync result take their client
//!   directive as a type parameter `D`.
//! - `CryptAuthScheduler`, `CryptAuthEnrollmentManager` and `CryptAuthV2Enroller`
//!   are traits. Their C++ observers and delegates are `Weak` references. The
//!   observers are held in a `chromium_base::observers::ObserverList`.
//! - `CryptAuthClient` has one associated type per request and response message,
//!   because the CryptAuth v2 messages are not in any crate.
//! - The `DeviceOperationHandler` virtual methods are the trait
//!   [`device_operation_handler::DeviceOperationDelegate`], held as a `Weak`.
//!   No `RefCell` borrow is held while a delegate method or a callback runs.
//!   While the delegate handles a timeout, the running operation stays current.
//!   The delegate gets a copy of it without the callback.
//! - The IME directories are built from `IME_DIR_STRING`, which `constants.cc`
//!   defines as `input_methods`. The Google Chrome branding flag is a parameter
//!   of the functions in [`ime_constants`], so both branches are available.
//! - `DeviceSyncBase`'s receivers are bound to a target that holds a `Weak`
//!   reference to the derived object, which the caller passes in, as `this` is
//!   in the C++ without being owned.
//! - The `DeviceSyncBase` disconnect handler holds a `Weak` to the receiver
//!   set, so the set does not keep itself alive.

pub mod cryptauth_client;
pub mod cryptauth_device;
pub mod cryptauth_device_registry;
pub mod cryptauth_enrollment_manager;
pub mod cryptauth_feature_type;
pub mod cryptauth_scheduler;
pub mod cryptauth_task_metrics_logger;
pub mod cryptauth_v2_enroller;
pub mod device_operation_handler;
pub mod device_sync_base;
pub mod ime_constants;
pub mod pref_names;
pub mod value_string_encoding;
