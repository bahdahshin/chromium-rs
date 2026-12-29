// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of Chromium files in `services/device/hid`, `services/device/generic_sensor`,
//! `services/device/public/cpp/generic_sensor`, `services/webnn/public`,
//! `device/fido/hid` and `device/bluetooth/floss`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/device/generic_sensor/orientation_euler_angles_fusion_algorithm_using_quaternion.{h,cc}`:
//!   [`orientation_euler_angles_fusion_algorithm_using_quaternion`].
//! - `services/device/hid/hid_connection.{h,cc}`: [`hid_connection`]. The platform
//!   calls are the trait `PlatformHidConnection`.
//! - `services/device/hid/hid_connection_impl.{h,cc}`: [`hid_connection_impl`].
//! - `services/device/public/cpp/generic_sensor/sensor_mojom_traits.{h,cc}`:
//!   [`sensor_mojom_traits`].
//! - `services/webnn/public/cpp/ml_number.{h,cc}`: [`ml_number`].
//! - `services/webnn/public/mojom/ep_device_info_mojom_traits.h`:
//!   [`ep_device_info_mojom_traits`].
//! - `services/webnn/public/mojom/number_mojom_traits.h`: [`number_mojom_traits`].
//! - `services/webnn/public/mojom/operand_descriptor_mojom_traits.{h,cc}`:
//!   [`operand_descriptor_mojom_traits`].
//! - `device/bluetooth/floss/floss_bluetooth_telephony_client.{h,cc}`:
//!   [`floss_bluetooth_telephony_client`].
//! - `device/fido/hid/fido_hid_device.{h,cc}`: [`fido_hid_device`], the class
//!   `FidoHidDevice` with its transaction state machine and its helpers.
//!
//! ## Not ported
//!
//! - Logging. `HID_LOG`, `FIDO_LOG`, `LOG(ERROR)` and `base::HexEncode` in the
//!   messages are not ported. The results of the calls are kept.
//! - The platform implementations of `HidConnection` (Linux, Windows, macOS,
//!   Android). They are in other slices.
//!
//! ## Tests not ported
//!
//! - `services/device/hid/hid_connection_unittest.cc`: `HidConnectionTest.ReadWrite`
//!   is not ported. It opens a real USB device, the HID echo test gadget of
//!   `UsbTestGadget`, and returns at once when that gadget is not enabled, so it
//!   needs physical hardware. The other 20 TESTs are ported in
//!   `hid_connection::tests`, with a platform fake whose operations always
//!   succeed, and with the report descriptors of the test file.
//! - `services/device/hid/hid_connection_impl_unittest.cc`: all 15 TESTs are
//!   ported in `hid_connection_impl::tests`, with a mock platform connection
//!   and the mojo pipes of `chromium-mojom`.
//! - `device/fido/hid/fido_hid_device_unittest.cc`: 19 of the 20 TESTs of
//!   `FidoHidDeviceTest` are ported in `fido_hid_device::scripted_tests`, with a
//!   scripted mock connection, a fake HID manager and mock time. Every scripted
//!   read and write must happen before a test ends, as the gmock expectations of
//!   the C++ mock do. Not ported: `GetAssertionMultiBatchMessageError`. Its checks
//!   are on `FidoDeviceAuthenticator::GetAssertion`
//!   (`device/fido/fido_device_authenticator.{h,cc}`, 1716 lines of C++). That
//!   class is in no slice and in no crate, and it is too large to write against a
//!   trait. The expected `kUserConsentButCredentialNotRecognized` comes from the
//!   logic of that class, not from `FidoHidDevice`.
//! - `device/bluetooth/floss/floss_bluetooth_telephony_client_unittest.cc`
//!   (`FlossBluetoothTelephonyClientTest.SetPhoneOpsEnabled`) is ported in
//!   `floss_bluetooth_telephony_client::tests`. Its D-Bus transport is the
//!   in-memory libdbus of `floss_bluetooth_telephony_client::fake_dbus`, a copy
//!   of the test fake of `device-bluetooth-s7` that answers method calls at once.
//!
//! The 20 TESTs of `hid_connection_unittest.cc` and all 15 of
//! `hid_connection_impl_unittest.cc` are ported too (see above). The tests that are
//! ported: all TESTs of `ml_number_unittest.cc` (as `ml_number`
//! tests, with the fp16 values written out by hand), of
//! `orientation_euler_angles_fusion_algorithm_using_quaternion_unittest.cc`
//! (`ReadSourceSensorFailed` and `CheckSampleValues`, with the same values as
//! `orientation_test_data.h`), and all 11 TESTs of
//! `operand_descriptor_mojom_traits_unittest.cc` (`OperandDescriptorMojomTraitsTest.*`,
//! in `operand_descriptor_mojom_traits::tests`). A round trip there is the
//! serialization of the three fields in a test helper, then
//! `OperandDescriptorTraits::read`. `ByteLengthExceedTensorSizeLimit` builds the
//! context with only the tensor byte length limit of `GetContextPropertiesForTesting()`
//! (`INT_MAX`), since `Create` checks only that limit.
//!
//! ## Differences from the C++
//!
//! - `fp16_ieee_from_fp32_value` and `fp16_ieee_to_fp32_value` are written in this
//!   crate, because `third_party/fp16` is not in the source tree. `MLNumber`
//!   uses them as the C++ does.
//! - `base::saturated_cast` is written in `ml_number`: integer targets are clamped
//!   and NaN gives 0; `float` targets clamp to `FLT_MAX` and `-FLT_MAX`.
//! - `base::RefCountedBytes` is `Rc<Vec<u8>>`. The callbacks take the byte count
//!   separately, as the C++ does.
//! - `HidConnection` holds its `base::FeatureList` checks in a `FeatureList` given to
//!   `HidConnection::new`. `base::FeatureList::IsEnabled` is global in C++.
//! - `HidConnection` keeps its client as a `Weak` reference, and does not own it.
//!   A dropped client receives no reports. The C++ client is a raw pointer.
//! - `HidConnection` and `HidConnectionImpl` take `&self`, and keep their state in
//!   a `RefCell` that is not borrowed while a callback runs.
//! - `HidConnectionImpl` is kept alive by its receiver and watcher pipes through
//!   their disconnect handlers. The C++ object deletes itself.
//! - `FidoHidDevice` is returned in an `Rc<RefCell<_>>` by `FidoHidDevice::new`,
//!   because its callbacks refer to it through a `Weak`. The constructor takes the
//!   `TaskQueue` for the timers and the posted callbacks, the `Remote` of the
//!   `HidManager`, and a `SecureRandom` for the nonce. The C++ uses the process
//!   random source and the `HidManager` raw pointer.
//! - The callbacks of the HID connection run in a task of their own, and never
//!   while the device is borrowed. A transaction callback runs after the borrow
//!   has ended, so it may call back into the device. The callback of a wink that
//!   the device does not perform is also run in a task of its own. The wink stays
//!   queued until then, so no later transaction starts before it.
//! - `FidoHidDevice::discover_supported_protocol_and_device_info` repeats the
//!   default body of the `FidoDevice` trait, because a Rust override cannot call the
//!   default body.
//! - The report size is `max_output_report_size as u8`, as the C++ `uint8_t` member.
//! - A missing buffer in a read that reports success is a device error. The C++
//!   code `DCHECK`s it.
//! - The `FIDO_LOG` messages and `base::HexEncode` in them are not written.
//!   `WriteCancelComplete` keeps its connection, but does not log a failure.
//! - `SensorMojomTraits::read_configuration` passes a NaN frequency, as the C++
//!   check does. Then `PlatformSensorConfiguration::new` asserts that the value is
//!   above zero, which a debug build reports.
//! - `OrientationEulerAnglesFusionAlgorithmUsingQuaternion` reads its source
//!   readings through [`services_device_s4::platform_sensor_fusion::FusionSources`]
//!   and not through the empty `PlatformSensorFusion` trait of `services-device-s1`.

pub mod ep_device_info_mojom_traits;
pub mod fido_hid_device;
pub mod floss_bluetooth_telephony_client;
pub mod hid_connection;
pub mod hid_connection_impl;
pub mod ml_number;
pub mod number_mojom_traits;
pub mod operand_descriptor_mojom_traits;
pub mod orientation_euler_angles_fusion_algorithm_using_quaternion;
pub mod sensor_mojom_traits;
