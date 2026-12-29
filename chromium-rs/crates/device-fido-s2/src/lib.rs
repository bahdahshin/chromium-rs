// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the second part of `device/fido` and of the Bluetooth files that sit
//! next to it: the caBLE and enclave constants, the enclave metrics and
//! overrides, the request filter, the COSE algorithm bitfield, the Bluetooth
//! advertisement and local GATT characteristic interfaces, the BlueZ metrics,
//! and the D-Bus GATT option reader.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/fido/cable/fido_ble_uuids.h` and `.cc`: [`fido_ble_uuids`].
//! - `device/fido/enclave/attestation_report.h`: [`enclave_attestation_report`].
//! - `device/fido/enclave/constants.h` and `.cc`: [`enclave_constants`].
//! - `device/fido/enclave/metrics.h` and `.cc`: [`enclave_metrics`].
//! - `device/fido/filter.h` and `.cc`: [`filter`].
//! - `device/fido/public/cose_algorithm_bitfield.h` and `.cc`:
//!   [`cose_algorithm_bitfield`].
//! - `device/bluetooth/bluetooth_advertisement.h` and `.cc`:
//!   [`bluetooth_advertisement`].
//! - `device/bluetooth/bluetooth_local_gatt_characteristic.h`:
//!   [`bluetooth_local_gatt_characteristic`].
//! - `device/bluetooth/bluez/metrics_recorder.h` and `.cc`:
//!   [`bluez_metrics_recorder`].
//! - `device/bluetooth/dbus/bluetooth_gatt_attribute_helpers.h` and `.cc`:
//!   [`bluetooth_gatt_attribute_helpers`].
//!
//! ## Not ported
//!
//! - Nothing in the C++ files of this slice is left out, apart from the
//!   logging calls described below.
//! - `bluetooth_advertisement.h` has no Windows, Apple or Android code. Its one
//!   platform condition is the enumerator `ERROR_INVALID_ADVERTISEMENT_INTERVAL`,
//!   which is compiled for Linux and ChromeOS, and it is kept.
//!
//! ## Tests not ported
//!
//! - `device/bluetooth/bluetooth_local_gatt_characteristic_unittest.cc`: the 11
//!   tests `BluetoothLocalGattCharacteristicTest.ReadLocalCharacteristicValue`,
//!   `WriteLocalCharacteristicValue`, `PrepareWriteLocalCharacteristicValue`,
//!   `ReadLocalCharacteristicValueFail`,
//!   `ReadLocalCharacteristicValueWrongPermission`,
//!   `WriteLocalCharacteristicValueFail`,
//!   `WriteLocalCharacteristicValueWrongPermission`,
//!   `StartAndStopNotifications`, `SendNotifications`,
//!   `SendNotificationsWrongProperties` and
//!   `SendNotificationsServiceNotRegistered`. The header they name is an
//!   interface with no code of its own. The tests call the BlueZ implementation
//!   of the characteristic, `device/bluetooth/bluez/bluetooth_local_gatt_characteristic_bluez.cc`,
//!   through the fake BlueZ server of `device/bluetooth/test/bluetooth_test_bluez.cc`.
//!   No crate ports either file, and the code of this slice is not in between.
//!
//! The other C++ tests of this slice are ported: `BluetoothAdvertisementTest`,
//! `CoseAlgorithmBitfieldTest`, and `FidoFilter` (`Basic`, `InvalidFilters` and
//! `InvalidJSON`).
//!
//! ## Differences from the C++
//!
//! - The `FIDO_LOG` call of `MaybeInitialize` in `filter.cc` is left out.
//! - `GetEnclaveIdentity` takes the command line as a parameter, because
//!   `base::CommandLine::ForCurrentProcess()` does not exist here.
//! - Process globals are per thread. The enclave overrides and the request
//!   filter are thread-local, so tests on several threads do not share them.
//!   The filter's feature state is a `FeatureList` passed to
//!   `filter::maybe_initialize`.
//! - Histograms go to the per-thread samples of `chromeos_ash_s8::uma`.
//! - `ScopedEnclaveOverride` and `ScopedFilterForTesting` are guards. Their
//!   destructors panic where the C++ `CHECK`s fail, and both must be dropped in
//!   reverse order.
//! - The BlueZ error strings are searched as bytes, not as text.
//! - `GetEnclaveIdentity` reads a non-ASCII `enclave-url` switch as empty, as
//!   `GetSwitchValueASCII` does.
//! - `BluetoothLocalGattCharacteristic::NotifyValueChanged` takes
//!   `Option<&dyn BluetoothDevice>`, as the C++ `device` pointer may be null.
//!   `BluetoothDevice` is the marker trait of `device-bluetooth-s1`, so this
//!   crate cannot ask a device for its identifier.
//! - `BluetoothAdvertisement` is an interface, and it is held by `Rc`, not by
//!   `base::RefCounted`. Its observers are weak references, as C++ observers are
//!   raw pointers that outlive the advertisement. Its C++ `Unregister` runs in
//!   the implementation's `Drop`.
//! - `BluetoothAdvertisement::Data` has a public `Default`, the private C++
//!   default constructor.
//! - `BluetoothLocalGattCharacteristic::GetService` returns an `Option`, because
//!   its C++ result is a pointer that may be null.
//! - The `kFido...` and `kGoogle...` constants are `&str`, and the binary UUIDs
//!   are `[u8; 16]`.
//! - The packed AMD structures are `#[repr(C, packed)]`, and their sizes and
//!   offsets are tested.
//! - The `k` prefix of the C++ constant names is dropped, and the rest is in
//!   `SCREAMING_SNAKE_CASE`.
//! - The `ReadOptions` null check of the C++ cannot happen in Rust.

pub mod bluetooth_advertisement;
pub mod bluetooth_gatt_attribute_helpers;
pub mod bluetooth_local_gatt_characteristic;
pub mod bluez_metrics_recorder;
pub mod cose_algorithm_bitfield;
pub mod enclave_attestation_report;
pub mod enclave_constants;
pub mod enclave_metrics;
pub mod fido_ble_uuids;
pub mod filter;
