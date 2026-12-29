// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of files from Chromium's `services/preferences/tracked` and the
//! `services/` files listed below.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/preferences/tracked/pref_hash_store_impl.h` and `.cc`: see
//!   [`pref_hash_store_impl`]. The implementation and the unit tests of
//!   `pref_hash_store_impl_unittest.cc` are ported.
//! - `services/device/public/cpp/generic_sensor/orientation_util.h` and `.cc`:
//!   see [`orientation_util`].
//! - `services/device/usb/scoped_winusb_handle.h` and `.cc`: Windows only, so
//!   not ported.
//! - `services/webnn/public/mojom/supported_tensors_mojom_traits.h`: see
//!   [`supported_tensors_mojom_traits`].
//! - `services/tracing/public/cpp/traced_process.h` and `.cc`: see
//!   [`traced_process`].
//! - `services/proxy_resolver/public/cpp/mojo_host_mojom_traits.h` and `.cc`:
//!   see [`mojo_host_mojom_traits`].
//! - `services/on_device_model/public/cpp/adaptation_assets_mojom_traits.h` and
//!   `.cc`: see [`adaptation_assets_mojom_traits`].
//! - `services/on_device_model/public/cpp/capabilities_mojom_traits.h` and
//!   `.cc`: see [`capabilities_mojom_traits`].
//!
//! ## Not ported
//!
//! - `ScopedWinUsbHandle` and `WinUsbHandleTraits`: these are only compiled on
//!   Windows, which is not a target of this port.
//! - `PrefHashStoreImpl::Reset()`, declared in the header. The `.cc` has no
//!   definition for it, so there is nothing to port.
//!
//! ## Tests not ported
//!
//! - `CheckValueEnterpriseRoamingHmacOnWindows` in
//!   `pref_hash_store_impl_unittest.cc`: it is compiled only on Windows.
//! - In `ComputeSplitEncryptedHashes`, the two scenarios that the C++ test
//!   covers with a null encryptor and with a binary value are not ported. The
//!   Rust function takes the encryptor as a required parameter, so there is no
//!   null case. `chromium_base::value::Value` has no binary type, so the
//!   binary sub-item cannot be built.
//!
//! ## Differences from the C++
//!
//! - `base::FeatureList` and the UMA histogram functions are global in C++. In
//!   Rust the feature values are passed to `PrefHashStoreImpl::new` as a
//!   `FeatureList`, and the histogram samples go to a
//!   `chromium_base::metrics::Histograms`. The histogram samples are recorded
//!   as they are given, not clamped to the bucket range.
//! - The device ID is obtained from `services_preferences_tracked_1::device_id`,
//!   which on Linux returns "not implemented", so the device ID is empty.
//! - A transaction does not borrow the store. It holds an `Rc` to the store's
//!   state, because `PrefHashStore::begin_transaction` returns a box that
//!   outlives the call.
//! - The tests of `pref_hash_store_impl` use a test cipher, not AES-256-GCM:
//!   it is an HMAC-SHA-256 keystream with an HMAC tag, so a ciphertext that was
//!   made with another key or changed fails to open. Some C++ tests change the
//!   storage while a transaction is open. A Rust transaction holds the storage
//!   exclusively, so those tests make the change through the transaction
//!   (`import_auth_data`, which writes the same values) or before it starts.
//!   The super HMAC is rewritten when a transaction ends, so the outcome is the
//!   same.
//! - The mojom traits take the mojom structs as plain values, so the reads
//!   cannot fail for a struct member that is not nullable. A mojo handle is a
//!   number here, so the adaptation assets read takes a
//!   [`adaptation_assets_mojom_traits::FileHandles`] that turns a handle into a
//!   file.
//! - `supported_tensors_mojom_traits` repeats the data type mapping of
//!   `supported_data_types_mojom_traits.h`, which is ported in
//!   `services-network-s15`.
//! - `orientation_util` tests check the range rules and the quaternion of a few
//!   simple angles. The C++ slice has no unit test for this file.

pub mod adaptation_assets_mojom_traits;
pub mod capabilities_mojom_traits;
pub mod mojo_host_mojom_traits;
pub mod orientation_util;
pub mod pref_hash_store_impl;
pub mod supported_tensors_mojom_traits;
pub mod traced_process;
