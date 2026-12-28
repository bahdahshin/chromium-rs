// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/bluetooth/bluetooth_gatt_connection.h` and `.cc`,
//! `device/bluetooth/device.h` and `.cc`, and
//! `device/bluetooth/dbus/bluetooth_profile_manager_client.h` and `.cc`, with
//! the unit tests of `device/bluetooth/device_unittest.cc`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/bluetooth/bluetooth_gatt_connection.h` and `.cc`:
//!   [`bluetooth_gatt_connection`]. All functions are ported.
//! - `device/bluetooth/device.h` and `.cc`: [`device`]. All functions are
//!   ported. The Mojo interface is `device::Device` of
//!   `chromium-mojom`.
//! - `device/bluetooth/dbus/bluetooth_profile_manager_client.h` and `.cc`:
//!   [`dbus::bluetooth_profile_manager_client`]. All functions are ported.
//!
//! ## Not ported
//!
//! - `device/fido/enclave/enclave_authenticator.h` and `.cc`. The class is
//!   `EnclaveAuthenticator`, a `FidoAuthenticator` that makes and checks
//!   credentials through an enclave. It depends on the CTAP request and
//!   response types, the large blob code, the network context factory, the
//!   sync protocol messages, and the enclave transact and protocol utilities
//!   of `device-fido-s12`. Its rows in `PORTED.tsv`
//!   are `missing`. It is not in this crate's public API.
//! - `device/bluetooth/dbus/bluetooth_profile_manager_client.cc`, the
//!   `BluezDBusClient` `Init` and the metrics of `bluetooth_metrics_helper` are
//!   ported, but the constants of `third_party/cros_system_api/dbus/service_constants.h`
//!   are not. See "Differences from the C++".
//! - Logging (`DVLOG`, `LOG`) is not ported.
//! - The virtual methods `BluetoothGattConnection::IsConnected` and
//!   `Disconnect` are inherent methods here. The subclasses that the C++
//!   platforms add for Android and Apple are not in this slice.
//!
//! ## Tests not ported
//!
//! `device/bluetooth/device_unittest.cc` has five `TEST_F`s in the fixture
//! `BluetoothInterfaceDeviceTest`, and all five are ported in the module `device::tests`:
//! `GetServices`, `GetCharacteristics`, `GetServicesNotDiscovered`,
//! `GetServicesLostConnectionWithPendingRequests` and
//! `GetServicesForcedDisconnectionWithPendingRequests`. The gmock mocks of the
//! C++ fixture are fakes of the traits that the device uses. The tests are in
//! the module `device::tests`, which is private.
//!
//! The other C++ files above have no unit test file in the slice.
//!
//! ## Differences from the C++
//!
//! - The adapter is the trait [`adapter_view::AdapterView`], and the device is
//!   [`adapter_view::RemoteGattDevice`]. The platform adapter of
//!   `device-bluetooth-1` does not implement these traits in this crate. The
//!   platform bridges them. The C++ `BluetoothDevice::GetGattService` returns a
//!   `BluetoothRemoteGattService`, and the trait of `device-bluetooth-s4` gives
//!   only the service trait object, so `RemoteGattDevice` adds the accessors
//!   that return the remote services.
//! - The observers are `Weak<dyn AdapterObserver>`. The adapter holds them
//!   weakly, and the device removes itself from the adapter when it is dropped,
//!   which finds the observer by its pointer.
//! - [`device::Device`] is self-owned. It holds a strong reference to itself
//!   from creation until its pipe is closed, and its pipe's target holds only a
//!   `Weak` reference. The C++ `MakeSelfOwnedReceiver` deletes the object when
//!   the pipe closes; the port drops the self reference at that point.
//! - [`bluetooth_gatt_connection::BluetoothGattConnection`] is a handle that the
//!   caller owns. Its `Drop` disconnects, as the C++ destructor does. The device
//!   keeps an inner object, which the handle keeps alive, through the trait
//!   `BluetoothGattConnection` of `device-bluetooth-s4`. The device holds the
//!   inner object weakly, so no reference cycle is made.
//! - The C++ raw pointer `device_` of a connection is a `Weak` here, so the port
//!   never keeps a device alive. The C++ `DCHECK`s are `debug_assert!`s.
//! - Where the C++ `DCHECK`s that the adapter has the device and then uses it,
//!   the port returns without a reply, so the callback is dropped.
//!   `GetDescriptors` replies `nullopt` when the device is missing, as the C++
//!   does, since that method checks for it.
//! - The reply callbacks check that the device is alive, as the C++ `WeakPtr`s
//!   do. A callback whose device is gone is dropped without a reply.
//! - `WriteValueForCharacteristic` and `WriteValueForDescriptor` split one reply
//!   callback between success and error, as `base::SplitOnceCallback` does. The
//!   first one that runs takes it.
//! - The descriptor read and write take `&mut self` in the trait, so the port
//!   holds a `RefCell` borrow of the descriptor while the call runs. A callback
//!   that uses the same descriptor during that call would panic. The C++ does
//!   not have this limit.
//! - [`device::convert_gatt_error_code`] is the `TypeConverter` of
//!   `device/bluetooth/public/mojom/gatt_result_type_converter.h`. That header is
//!   not in this slice, and the port puts the conversion here.
//! - [`dbus::bluetooth_profile_manager_client::create`] takes the histograms and
//!   the clock. The C++ `Create()` uses the global histograms and
//!   `base::Time::Now()`.
//! - The constants of `bluetooth_profile_manager::` (the interface, the method
//!   names, the option keys and the role values) come from
//!   `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//!   source tree. The port uses the BlueZ names. They are not compared with the
//!   C++ header, and they are not verified.
//! - `BluetoothProfileManagerClient::Options` has `Option` fields in place of
//!   the `unique_ptr` fields. `Clone` copies each field, as the C++ `Clone()`
//!   does.
//! - The `Device` observer callbacks (`DeviceChanged` and
//!   `GattServicesDiscovered`) take a `RemoteGattDevice`, not the adapter and
//!   the device. The adapter argument is not used by the C++ code.
//! - `DeviceInfo.name_for_display` converts UTF-16 with replacement characters
//!   (`String::from_utf16_lossy`), as `base::UTF16ToUTF8` does.

pub mod adapter_view;
pub mod bluetooth_gatt_connection;
pub mod dbus;
pub mod device;
