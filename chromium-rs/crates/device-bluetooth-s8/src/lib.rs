// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/bluetooth/bluetooth_gatt_connection.h` and `.cc`,
//! `device/bluetooth/device.h` and `.cc`, and
//! `device/bluetooth/dbus/bluetooth_profile_manager_client.h` and `.cc`, with
//! the unit tests of `device/bluetooth/device_unittest.cc`. It also ports
//! `device/fido/enclave/enclave_authenticator.h` and `.cc`.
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
//! - `device/fido/enclave/enclave_authenticator.h` and `.cc`:
//!   [`enclave_authenticator`]. All functions with a definition in the `.cc`
//!   are ported. See "Differences from the C++" for the trait that the
//!   enclave protocol is.
//!
//! ## Not ported
//!
//! - `device/bluetooth/dbus/bluetooth_profile_manager_client.cc`, the
//!   `BluezDBusClient` `Init` and the metrics of `bluetooth_metrics_helper` are
//!   ported, but the constants of `third_party/cros_system_api/dbus/service_constants.h`
//!   are not. See "Differences from the C++".
//! - Logging (`DVLOG`, `LOG`) is not ported.
//! - `FIDO_LOG` (logging) of `enclave_authenticator.cc` is not ported. The
//!   `CHECK`s of that file are `assert!`s with `# Panics` notes.
//! - `EnclaveAuthenticator::SetOauthToken` is declared in the header, but
//!   `enclave_authenticator.cc` has no definition of it, so it is not ported.
//! - The virtual methods `BluetoothGattConnection::IsConnected` and
//!   `Disconnect` are inherent methods here. The subclasses that the C++
//!   platforms add for Android and Apple are not in this slice.
//!
//! ## Tests not ported
//!
//! `device/fido/enclave/enclave_authenticator.cc` has no unit test file in the
//! source tree. The tests of `enclave_authenticator::tests` are the port's own,
//! and their expected values are read from the C++ code.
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
//! - [`enclave_authenticator::EnclaveAuthenticator`] is not a
//!   `FidoAuthenticator` trait object. The trait's `get_weak_ptr` takes
//!   `&mut self` and returns a `Weak` of the trait object, which needs the
//!   object in an `Rc` that the caller does not hold. Its methods are inherent
//!   methods with the C++ names in Rust style, and the shared state
//!   [`enclave_authenticator::EnclaveAuthenticatorCore`] is in an `Rc`, so the
//!   callbacks hold `Weak` references, as the C++ `WeakPtr`s do.
//! - The enclave protocol is the trait [`enclave_authenticator::EnclaveProtocol`],
//!   with the calls that the class makes: `Transact`, the command builders and
//!   the response parsers of `device-fido-s12`. The key library, the hash
//!   primitives and the random source that those functions take are inside
//!   the implementation of the trait.
//! - The C++ globals of the file are values of [`enclave_authenticator::EnclaveDeps`]:
//!   the DEFLATE implementation, the data decoder service (made on first use),
//!   the feature list, the enclave identity (`GetEnclaveIdentity()`, called
//!   for each transaction), and the UMA histograms. `RandomId` takes the random
//!   source as an argument.
//! - `EnclaveAuthenticator::PendingGetAssertionRequest` and
//!   `PendingMakeCredentialRequest` keep their callback in an `Option`, so that
//!   a second completion fails a `CHECK` as the C++ null callback does.

pub mod adapter_view;
pub mod bluetooth_gatt_connection;
pub mod dbus;
pub mod device;
pub mod enclave_authenticator;
