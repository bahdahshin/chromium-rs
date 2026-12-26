// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `crypto/cose.h` and `crypto/cose.cc` (module [`cose`]), and of
//! the files of `device/bluetooth/floss` that are listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//!
//! - `device/bluetooth/floss/floss_lescan_client.h` is included by
//!   `floss_dbus_client.cc`, but nothing in that file uses it, so it has no
//!   module here.
//! - `device/bluetooth/floss/floss_adapter_client.h` and
//!   `device/bluetooth/bluetooth_device.h` are not ported. Only the types that
//!   the D-Bus readers use are here: `VendorProductInfo` and the enums of
//!   `floss_adapter_client.rs`, and `ConnectErrorCode` and `VendorIdSource` of
//!   `bluetooth_device.rs`.
//!
//! The Floss D-Bus client ([`floss_dbus_client`]) is ported. Its
//! `call_method` takes the `dbus_s2` bus as an `Option<&Rc<Bus<T>>>`, where
//! `None` is the null bus of the C++ code, and its callbacks are the boxed
//! `FnOnce` of [`floss_dbus_client::ResponseCallback`].
//!
//! ## Tests not ported
//!
//! None. The unit tests of `floss_dbus_client_unittest.cc` and
//! `exported_callback_manager_unittest.cc` are in
//! `floss_dbus_client/tests.rs` and `exported_callback_manager/tests.rs`.
//! The unit test of the callback manager uses a fake `LibDbus` and a fake
//! bus, and does not run the D-Bus daemon.
//!
//! ## Differences from the C++
//!
//! - [`cose::public_key_to_cose_key`] takes the BoringSSL calls as a
//!   `KeyLibrary` from `crypto-s2`. The encoder is `components-cbor-s1`.
//! - `ConnectErrorCode` and `VendorIdSource` stand in for the
//!   `bluetooth_device.h` types, and `ScopedFd` for `base::ScopedFD`. The
//!   `ScopedFd` does not close the descriptor when dropped.
//! - The `dbus_s2` bus does not export methods, so the callback manager takes
//!   the bus through `ExportCallbackBus`, which the caller implements over
//!   `dbus_s1::exported_object::ExportedObject`.
//! - The CHECKs of `cose.cc` are `assert!`s and the NOTREACHED paths are
//!   `panic!`s, both documented on the functions.
//! - A `Vec<u8>` is written element by element through the generic `Vec<T>`
//!   writer. The C++ `std::vector<uint8_t>` overload writes the array with
//!   `AppendArrayOfBytes`, which gives the same D-Bus array. Rust has no
//!   specialization for it, so the bytes of a `BluetoothUUID` and a `[u8]` use
//!   `AppendArrayOfBytes`, as the C++ span overload does.
//! - The unit tests use a fake library in `cose/tests.rs`. It parses the
//!   public keys from their DER encoding and does no cryptography. The
//!   public keys and their COSE encodings are the C++ values in
//!   `cose_test_data.rs`, generated from `crypto/test_support.cc`.

pub mod bluetooth_device;
pub mod cose;
pub mod exported_callback_manager;
pub mod floss_adapter_client;
pub mod floss_dbus_client;

#[cfg(test)]
mod cose_test_data;
