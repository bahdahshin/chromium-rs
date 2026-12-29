// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/bluetooth` files of the first slice, and of the
//! media and Windows helpers that sit next to them in the slice list.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/bluetooth/bluetooth_common.h`: [`bluetooth_common`].
//! - `device/bluetooth/bluetooth_discovery_session_outcome.h`:
//!   [`bluetooth_discovery_session_outcome`].
//! - `device/bluetooth/public/cpp/bluetooth_uuid.h`, `.cc`: [`bluetooth_uuid`].
//! - `device/bluetooth/public/cpp/bluetooth_address.h`, `.cc`:
//!   [`bluetooth_address`].
//! - `device/bluetooth/bluetooth_gatt_service.h`, `.cc`:
//!   [`bluetooth_gatt_service`].
//! - `device/bluetooth/bluetooth_gatt_characteristic.h`, `.cc`:
//!   [`bluetooth_gatt_characteristic`].
//! - `device/bluetooth/bluetooth_gatt_descriptor.h`, `.cc`:
//!   [`bluetooth_gatt_descriptor`].
//! - `device/bluetooth/bluetooth_remote_gatt_descriptor.h`, `.cc`:
//!   [`bluetooth_remote_gatt_descriptor`].
//! - `device/bluetooth/bluetooth_local_gatt_service.h`:
//!   [`bluetooth_local_gatt_service`].
//! - `device/bluetooth/bluetooth_low_energy_scan_session.h`, `.cc`:
//!   [`bluetooth_low_energy_scan_session`].
//! - `device/bluetooth/bluetooth_socket.h`, `.cc`: [`bluetooth_socket`].
//! - `device/bluetooth/bluetooth_socket_thread.h`, `.cc`:
//!   [`bluetooth_socket_thread`].
//! - `device/bluetooth/bluez/bluetooth_service_attribute_value_bluez.h`, `.cc`:
//!   [`bluez::service_attribute_value`].
//! - `device/bluetooth/bluez/bluetooth_service_record_bluez.h`, `.cc`:
//!   [`bluez::service_record`].
//! - `device/bluetooth/bluez/bluez_features.h`, `.cc`: [`bluez::features`].
//! - `device/bluetooth/dbus/bluez_dbus_client.h`: [`dbus::bluez_dbus_client`].
//! - `device/bluetooth/dbus/bluetooth_input_client.h`, `.cc`:
//!   [`dbus::bluetooth_input_client`].
//! - `device/bluetooth/floss/floss_features.h`, `.cc`: [`floss::features`].
//! - `device/bluetooth/floss/floss_version.h`, `.cc`: [`floss::version`].
//! - `media/filters/ffmpeg_bitstream_converter.h`: [`media::ffmpeg_bitstream_converter`].
//! - `media/filters/source_buffer_parse_warnings.h`:
//!   [`media::source_buffer_parse_warnings`].
//! - `media/formats/common/opus_constants.h`, `.cc`: [`media::opus_constants`].
//! - `media/formats/hls/quirks.h`: [`media::hls_quirks`].
//! - `media/formats/mp4/rcheck.h`: the macros [`rcheck`] and
//!   [`rcheck_media_logged`].
//! - `media/gpu/windows/format_utils.cc`, only
//!   `GetEncoderOutputColorSpaceFromInputColorSpace`:
//!   [`media::format_utils`].
//!
//! ## Not ported
//!
//! - `device/bluetooth/event_utils_winrt.h`, `media/gpu/windows/d3d_com_defs.h`,
//!   `media/gpu/windows/format_utils.h`, and the other functions of
//!   `media/gpu/windows/format_utils.cc`: they include Windows SDK headers
//!   (`windows.foundation.h`, `wrl/event.h`, `d3d11.h`, `d3d12.h`, `dxgi.h`
//!   and others), which are not in the source tree. The DXGI formats are
//!   values of `dxgi.h`, so they are not typed in from memory. The rows of
//!   `PORTED.tsv` say what is missing for each function.
//! - `device/bluetooth/bluetooth_remote_gatt_descriptor_unittest.cc`: the tests
//!   run the platform descriptor classes through the `BluetoothTest` fixture of
//!   `device/bluetooth/test`. See "Tests not ported" for the reasons.
//! - `device/bluetooth/bluez/bluetooth_service_record_bluez_unittest.cc`: both
//!   tests are ported in [`bluez::service_record`], with a fake record store
//!   and a fake device in place of `BluetoothAdapterBlueZ` and
//!   `BluetoothDeviceBlueZ`, which no crate ports. See "Tests not ported".
//! - The BlueZ and cros_system_api constants that `bluetooth_input_client.cc`
//!   reads from `third_party/cros_system_api/dbus/service_constants.h`: the
//!   header is not in the source tree. [`dbus::bluetooth_input_client`] has the
//!   values of the BlueZ interface, with the same names.
//! - Windows-only overloads of `BluetoothUUID`: the `GUID` constructor and
//!   `GetCanonicalValueAsGUID`.
//! - Logging, `CHECK`, `DCHECK`, `DLOG` and `MEDIA_LOG` are left out, except
//!   where a failed check changes a result (see the differences below).
//!
//! ## Tests not ported
//!
//! - `BluetoothUUIDTest.BluetoothUUID_GUID` and `BluetoothUUIDTest.GetCanonicalValueAsGUID`:
//!   Windows only.
//! - `BluetoothRemoteGattDescriptorTest` (`bluetooth_remote_gatt_descriptor_unittest.cc`),
//!   40 tests. Of these, 16 `TEST_P` tests are compiled only for WinRT.
//!   Of the 24 `TEST_F` tests, 22 are declared `DISABLED_` on Linux and ChromeOS
//!   by their `MAYBE_` macros, so gtest does not run them there. They are
//!   `GetIdentifier`, `GetUUID`, `ReadRemoteDescriptor_Empty`,
//!   `WriteRemoteDescriptor_Empty`, `ReadRemoteDescriptor_AfterDeleted`,
//!   `WriteRemoteDescriptor_AfterDeleted`, `ReadRemoteDescriptor`,
//!   `WriteRemoteDescriptor`, `ReadRemoteDescriptor_Twice`,
//!   `WriteRemoteDescriptor_Twice`, `ReadRemoteDescriptor_MultipleDescriptors`,
//!   `WriteRemoteDescriptor_MultipleDescriptors`, `ReadError`, `WriteError`,
//!   `ReadSynchronousError`, `WriteSynchronousError`,
//!   `ReadRemoteDescriptor_ReadPending`, `WriteRemoteDescriptor_WritePending`,
//!   `ReadRemoteDescriptor_WritePending`, `WriteRemoteDescriptor_ReadPending`,
//!   `ReadDuringDisconnect` and `WriteDuringDisconnect`. The other two,
//!   `ReadRemoteDescriptor_NSString` and `ReadRemoteDescriptor_NSNumber`, are
//!   compiled only for Apple. The 22 `DISABLED_` tests do not run on Linux or
//!   ChromeOS, so gtest skips them there. The reason for not porting the
//!   rest, which would matter if they were enabled, is that each
//!   test drives the platform descriptor, adapter and device classes through
//!   the `BluetoothTest` fixture and its fake D-Bus objects. None of these
//!   classes is ported in any crate, and this crate has only the interface
//!   `BluetoothRemoteGattDescriptor`, with no logic for the tests to check.
//! - `BluetoothServiceRecordBlueZTest.CreateAndRemove` and
//!   `BluetoothServiceRecordBlueZTest.GetServiceRecords` are ported as
//!   `create_and_remove` and `get_service_records` in
//!   [`bluez::service_record`]. The Rust tests do not run
//!   `BluetoothAdapterBlueZ` or `BluetoothDeviceBlueZ`, since no crate ports
//!   them. They build the records of `CreateFakeServiceRecords()` (handles
//!   `0x1337` and `0xffffffff`, class list `"1802"`), check them as
//!   `VerifyRecords()` does, and give out handles from a fake of the record
//!   store of `FakeBluetoothAdapterClient`. The connection state is a small
//!   fake device.
//!
//! ## Differences from the C++
//!
//! - Classes that are not in this slice are written as marker traits in
//!   [`not_in_slice`]: `BluetoothDevice`, and the local and remote GATT
//!   characteristic and descriptor classes. `net::IOBuffer` is the trait in
//!   `net-base-s4`.
//! - Functions that read the C++ global `base::FeatureList` take the
//!   [`chromium_base::feature::FeatureList`] as an argument. Functions that
//!   read `base::SysInfo::HardwareModelName()` take the name as an argument.
//!   Functions with a `BUILDFLAG(IS_CHROMEOS)` branch take that flag as an
//!   argument, and return the value of the other branch when it is `false`.
//! - `CHECK` failures that the C++ turns into a crash return `None` or an empty
//!   result instead: see [`bluez::service_attribute_value`],
//!   [`bluez::service_record`] and [`media::opus_constants`]. The `DCHECK`s of
//!   [`bluetooth_socket_thread`] are `debug_assert!`s.
//! - [`bluetooth_socket_thread::BluetoothSocketThread`] does not start an OS
//!   thread. Its task runner is a [`chromium_base::task::TaskQueue`] that the
//!   caller runs.
//! - The singleton of the socket thread is a `thread_local`.
//! - Callbacks are `Box<dyn FnOnce>`, observer lists hold `Weak` pointers, and
//!   `base::WeakPtr` is `std::rc::Weak`.
//! - Byte strings from outside, such as UUID and address text, are taken as
//!   `&[u8]` or `impl AsRef<[u8]>`, so any bytes can be passed.
//! - The error messages of the socket callbacks are `&str` in
//!   [`bluetooth_socket`], so a message that is not UTF-8 cannot be passed.
//! - The C++ `const BluetoothDevice*` argument of the socket accept callback
//!   may be null. The Rust argument is a reference, so it cannot be null.

pub mod bluetooth_address;
pub mod bluetooth_common;
pub mod bluetooth_discovery_session_outcome;
pub mod bluetooth_gatt_characteristic;
pub mod bluetooth_gatt_descriptor;
pub mod bluetooth_gatt_service;
pub mod bluetooth_local_gatt_service;
pub mod bluetooth_low_energy_scan_session;
pub mod bluetooth_remote_gatt_descriptor;
pub mod bluetooth_socket;
pub mod bluetooth_socket_thread;
pub mod bluetooth_uuid;
pub mod bluez;
pub mod dbus;
pub mod floss;
pub mod media;
pub mod not_in_slice;

/// `RCHECK(condition)` from `media/formats/mp4/rcheck.h`: returns `false` from
/// the enclosing function when the condition does not hold. The C++ also logs
/// the condition text, which is left out.
#[macro_export]
macro_rules! rcheck {
    ($condition:expr) => {
        if !($condition) {
            return false;
        }
    };
}

/// `RCHECK_MEDIA_LOGGED(condition, media_log, msg)`: as [`rcheck`], and also
/// passes `msg` to the media log. `media_log` is a function that takes the
/// message, since `media::MediaLog` is not in this slice.
#[macro_export]
macro_rules! rcheck_media_logged {
    ($condition:expr, $media_log:expr, $msg:expr) => {
        if !($condition) {
            ($media_log)(&format!("Failure parsing MP4: {}", $msg));
            return false;
        }
    };
}
