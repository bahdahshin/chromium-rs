// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files:
//!
//! - `chromeos/ash/services/device_sync/group_private_key_and_better_together_metadata_status.h`
//!   and `.cc`: [`group_private_key_status`]
//! - `chromeos/ash/services/device_sync/proto/cryptauth_logging.h` and `.cc`:
//!   [`cryptauth_logging`], with the messages in [`cryptauth_v2`]
//! - `chromeos/ash/services/device_sync/proto/enum_util.h` and `.cc`: [`enum_util`]
//! - `chromeos/ash/services/multidevice_setup/public/cpp/prefs.h` and `.cc`: [`prefs`]
//! - `chromeos/ash/services/quick_pair/public/cpp/battery_notification.h` and `.cc`:
//!   [`battery_notification`]
//! - `chromeos/ui/base/window_state_type.h` and `.cc`: [`window_state_type`]
//! - `chromeos/components/magic_boost/public/cpp/magic_boost_state.h` and `.cc`:
//!   [`magic_boost_state`]
//! - `device/gamepad/public/cpp/gamepad.h`: [`gamepad`]
//! - `device/gamepad/gamepad_standard_mappings.h` and `.cc`:
//!   [`gamepad_standard_mappings`]
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `GetGamepadStandardMappingFunction`, declared in `gamepad_standard_mappings.h`,
//!   is defined in `gamepad_standard_mappings_linux.cc`. That file is not in this
//!   slice, and its device table is about 1,200 lines. It is missing here.
//! - The `LOG(WARNING)` and `LOG` lines in `battery_notification.cc` are left out.
//! - `CHECK_EQ(g_magic_boost_state, this)` in the destructor of `MagicBoostState`
//!   is not ported. Only one instance can be installed, and it is dropped with its
//!   last `Rc`.
//! - `GroupPrivateKeyStatus` and `BetterTogetherMetadataStatus` are generated
//!   from `device_sync.mojom` in `chromium-mojom`, with the same values as in the
//!   C++ header. They are re-exported here, and only the stream text is written.
//! - `DeviceType` and `SoftwareFeature` are the `chromium-proto` types from
//!   `cryptauth_api.proto`. `BeaconSeed` and `BetterTogetherDeviceMetadata` are
//!   the `chromium-proto` types from `cryptauth_better_together_device_metadata.proto`.
//! - The `cryptauthv2` messages of `cryptauth_common.proto`,
//!   `cryptauth_devicesync.proto` and `cryptauth_directive.proto` are not generated
//!   in `chromium-proto`. The stand-ins in [`cryptauth_v2`] are written by hand.
//! - `gamepad_pad_state_provider.cc`, which the unit test uses, is not in this
//!   slice. See below.
//!
//! ## Tests not ported
//!
//! - `device/gamepad/gamepad_standard_mappings_unittest.cc` has two tests, and both
//!   are ported under the same names. They call `MapAndSanitizeGamepadData` of
//!   `GamepadPadStateProvider` in the C++, which is in `gamepad_pad_state_provider.cc`
//!   and not in this slice. The Rust copies the steps of that call that the tests
//!   need, and calls [`gamepad_standard_mappings::set_standard_gamepad_button_types`]
//!   on the same inputs.
//!
//! The other files have no unit tests in the C++ tree. Their tests here are
//! written from the C++ source.
//!
//! ## Differences from the C++
//!
//! - The C++ stream operators of `base::Value` and of the dictionaries write
//!   `DebugString()`. Chromium-base has no such format, so the `*_to_log_string`
//!   functions here write the compact JSON of `Value::to_json`.
//! - `base::TimeFormatShortDateAndTimeWithTimeZone` and
//!   `base::TimeDurationFormatWithSeconds` depend on the locale. The caller
//!   supplies them as [`cryptauth_logging::TimeFormatter`].
//! - The C++ reads the global feature list and the global `base::FeatureList`. Here
//!   the feature list is an argument of the functions that read a feature.
//! - [`magic_boost_state`] has the C++ singleton as a per-thread instance. The
//!   C++ base class is a trait with provided methods, and its protected `Update*`
//!   methods are public trait methods.
//! - `IsDefaultFeatureEnabledValue` panics if the pref is not registered.
//! - `ClientDirectiveToReadableDictionary` writes "Next enrollment" only when the
//!   duration formats.
//! - `TruncateStringForLogs` works on bytes, as the C++ does. The callers in this
//!   file pass base64url text, which is ASCII, so the truncation of their output
//!   keeps characters whole.
//! - `GamepadTouch::surface_width` and `surface_height` are zero by default. The
//!   C++ struct has no initializer for them.
//! - The enum values of `CanonicalButtonIndex`, `CanonicalAxisIndex` and the
//!   device button enums are `usize` constants, since they index arrays.
//! - `ui::mojom::WindowShowState` is written in [`window_state_type`]. Its
//!   `.mojom` file is in the source tree and no crate generates it.

pub mod battery_notification;
pub mod cryptauth_logging;
pub mod cryptauth_v2;
pub mod enum_util;
pub mod gamepad;
pub mod gamepad_standard_mappings;
pub mod group_private_key_status;
pub mod magic_boost_state;
pub mod prefs;
pub mod window_state_type;
