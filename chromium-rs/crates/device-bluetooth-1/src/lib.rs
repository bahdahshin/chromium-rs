//! The platform-independent core of Chromium's Bluetooth adapter, ported from
//! `device/bluetooth/bluetooth_adapter.{h,cc}`.
//!
//! Ported files:
//!
//! - `device/bluetooth/bluetooth_adapter.h` and `.cc`, in part: the adapter
//!   state, observers, power requests and their callbacks ([`adapter`]), the
//!   discovery queue and sessions ([`discovery`]), the default pairing
//!   delegates ([`pairing`]), the device list and the device timeout
//!   ([`devices`]), the GATT notifications ([`gatt`] and the `Notify*` methods
//!   of [`adapter`]), and the platform methods of [`platform::Platform`].
//! - `device/bluetooth/bluetooth_adapter_factory.h` and `.cc`: the factory, its
//!   waiting callbacks, its override values, and `Get()` as a handle to the
//!   factory of the current thread ([`factory`]).
//! - `device/bluetooth/advertisement.h` and `.cc`: the Mojo
//!   `bluetooth::Advertisement` ([`advertisement`]).
//! - `device/bluetooth/bluetooth_adapter_stub.cc`: `BluetoothAdapter::create_adapter`
//!   in [`adapter`].
//!
//! The platform parts of the C++ class are the pure virtual methods and the
//! defaults that only the platform overrides. They are the [`platform::Platform`]
//! trait. Each platform implements it for its own adapter state. The GATT
//! objects that the adapter reports are the traits of [`gatt`].
//!
//! The crate depends on `chromium-base`, on `device-bluetooth-s1` for the scan
//! session and the UUID types, and on `device-bluetooth-s2` for the scan filter.
//! It has no `unsafe` code.
//!
//! ## State
//!
//! This crate has not been accepted, because the discovery and session classes
//! are only partly ported, and three C++ tests of local GATT services are
//! missing.
//!
//! ## Not ported
//!
//! - `device/bluetooth/adapter.{h,cc}` (the Mojo `bluetooth::Adapter`). It is
//!   Mojo glue: each method forwards to the platform adapter and wraps the
//!   result in a Mojo message. It needs the methods listed below, and the
//!   socket and advertisement types, which are not in this slice.
//! - `BluetoothAdapter::Observer::DeviceAdvertisementReceived` is ported in
//!   two forms. The form that takes the parsed values is
//!   [`Observer::device_advertisement_received_with_data`](platform::Observer::device_advertisement_received_with_data),
//!   with the UUID and data types of [`devices`]. The form that takes the device,
//!   RSSI and EIR is
//!   [`Observer::device_advertisement_received`](platform::Observer::device_advertisement_received).
//! - `BluetoothAdapterFactory::GetClassicAdapter` on Windows, and
//!   `ClassicAdapterInitialized`. Windows only.
//! - `BluetoothAdapterFactory::GetOsPermissionStatus` on macOS. The port
//!   always reports that the status is allowed, as on Linux and ChromeOS.
//! - `BluetoothAdapter::CreateAdapter` for Fuchsia. Fuchsia only.
//! - The logging calls. They are not ported.
//! - `BluetoothAdapter::CanonicalizeBluetoothAddress` is not in this slice, in
//!   `device/bluetooth/public/cpp/bluetooth_address.cc`. The platform supplies
//!   it through [`platform::Platform::canonicalize_address`].
//! - The socket, advertisement and device types of the pure virtual methods
//!   below are not in this crate. They are associated types of
//!   [`platform::Platform`], which each platform defines.
//!
//! ## Tests not ported
//!
//! Each C++ test is listed here by name, unless it is ported in a Rust test
//! whose doc comment names the C++ test.
//!
//! - `device/bluetooth/advertisement_unittest.cc`: both tests are ported in
//!   [`advertisement`], as `test_unregister` and `test_on_destroy_calls_unregister`.
//! - `device/bluetooth/adapter_unittest.cc` (27 tests). They test the Mojo
//!   `bluetooth::Adapter`, and the platform advertisement, socket, GATT and
//!   supported-roles code that the adapter forwards to. Not ported:
//!   `TestRegisterAdvertisement_*` (6), `TestConnectToServiceInsecurely_*`
//!   (11), `CreateLocalGattService` and `CreateLocalGattService_DisallowedUuid`,
//!   `MemoryCleanUp_ResetGattServiceMojoRemote`,
//!   `TestCreateRfcommServiceInsecurely_*` (3),
//!   `TestIsLeScatternetDualRoleSupported_*` (2, need `GetSupportedRoles`),
//!   and `TestMetricsOnShutdown_*` (2, the Mojo adapter and metrics are not ported).
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothAdapterTest`
//!   (14 tests):
//!   - Ported under the same behaviour: `NoDefaultPairingDelegate`,
//!     `OneDefaultPairingDelegate`, `SamePriorityDelegates`,
//!     `HighestPriorityDelegate` and `UnregisterDelegate`, in [`pairing`].
//!     `TestQueueingLogic` and `ShortCircuitUpdateTest`, in [`discovery`].
//!     `GetMergedDiscoveryFilterEmpty` and `GetMergedDiscoveryFilterRegular`,
//!     in [`discovery`]. `GetMergedDiscoveryFilterRssi`,
//!     `GetMergedDiscoveryFilterTransport` and `GetMergedDiscoveryFilterAllFields`,
//!     in [`discovery`], with the test-only `ModelFilter` (see below).
//!     `StartDiscoverySession_Destroy` (the success case), in [`discovery`].
//!     `StartDiscoverySessionError_Destroy`, in [`discovery`].
//!   - The C++ `Destroy` tests destroy the adapter inside the callback. A
//!     method of the adapter cannot drop the adapter it runs in, so the Rust
//!     tests drop the adapter after the callback.
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothTest`
//!   fixture (30 tests). Each test is listed with the reason it is not ported:
//!   - Compiled only for Android, Apple or Windows, so not on Linux or
//!     ChromeOS: `AdapterIllegalStateBeforeStartScan`,
//!     `AdapterIllegalStateBeforeStopScan`, `NoLocationServices` (Android), and
//!     the `DiscoverConnectedLowEnergyDevice*` tests (5, Apple).
//!   - Disabled on Linux and ChromeOS (`DISABLED_` in the C++): the
//!     `MAYBE_ConstructDefaultAdapter`, `MAYBE_ConstructWithoutDefaultAdapter` and
//!     `MAYBE_ConstructFakeAdapter` tests, `MAYBE_DiscoverySession`,
//!     `MAYBE_NoPermissions`, the `MAYBE_DiscoverLowEnergyDevice*` tests (3),
//!     `MAYBE_DiscoverMultipleLowEnergyDevices`, the
//!     `MAYBE_TogglePowerFakeAdapter_*` tests except the one ported below (4),
//!     `MAYBE_TogglePowerBeforeScan`, `MAYBE_TurnOffAdapterWithConnectedDevice`,
//!     `MAYBE_EnsureUpdatedTimestamps`, `MAYBE_RemoveOutdatedDevices` and
//!     `MAYBE_RemoveOutdatedDeviceGattConnect`.
//!   - Ported: `MAYBE_TogglePowerFakeAdapter`, enabled on Linux, as
//!     `toggle_power_fake_adapter` in [`adapter`].
//!   - Not ported, although enabled on Linux and ChromeOS:
//!     `MAYBE_RegisterLocalGattServices`, `MAYBE_RegisterMultipleServices` and
//!     `MAYBE_DeleteServices`. They create local GATT services through the
//!     adapter, and this crate's [`platform::Platform::create_local_gatt_service`]
//!     returns no service. Their fixture is `BluetoothTestBase`, from
//!     `device/bluetooth/test/bluetooth_test.cc`, which is in no slice.
//! - `device/bluetooth/bluetooth_adapter_unittest.cc`, `BluetoothTestWinrt`
//!   (28 `TEST_P` tests). They run only on Windows, on the WinRT adapter.
//!
//! ## Differences from the C++
//!
//! - The adapter is shared as a [`adapter::SharedAdapter`], an
//!   `Rc<RefCell<BluetoothAdapter>>`. The weak pointer of C++ is
//!   [`adapter::BluetoothAdapter::get_weak_ptr`], which takes that handle, since
//!   a method on `&self` cannot make a weak pointer.
//! - Callbacks are `Box<dyn FnOnce>`. A scan result is not delivered by a
//!   callback the platform holds. The platform reports it by calling
//!   [`BluetoothAdapter::on_discovery_change_complete`], which the host calls
//!   from its event loop.
//! - The discovery session object is not in this crate. A session is a
//!   [`discovery::SessionId`] held by the caller. A `BluetoothDiscoverySession`
//!   stops itself when it is destroyed. Here the caller stops the session with
//!   [`BluetoothAdapter::stop_discovery_session`], and an unstarted session
//!   whose start request fails is stopped by the adapter.
//! - The device type is a trait parameter of [`platform::Platform`]. The
//!   discovery filter is the trait [`filter::DiscoveryFilter`]. The low energy
//!   scan filter is `BluetoothLowEnergyScanFilter` of `device-bluetooth-s2`.
//! - The UUIDs that `Platform` methods take and return are canonical strings, as
//!   [`platform::Platform::get_uuids`] returns them. The observer's long form of
//!   `DeviceAdvertisementReceived` takes `BluetoothUuid` values, as the C++ does.
//!   `device-bluetooth-s4` has the same `ServiceDataMap` and `ManufacturerDataMap`
//!   types, and it can use the ones of [`devices`].
//! - Sessions are kept in a `BTreeMap` by creation order. The C++ set is
//!   ordered by pointer value, which is not defined. The merged filter is
//!   built from sessions in that order.
//! - The device map is a `HashMap`, so the order of
//!   [`BluetoothAdapter::get_devices`] is not defined, as in C++.
//! - A device's timeout uses the `Clock` given to [`BluetoothAdapter::new`],
//!   not `Time::NowFromSystemTime()`. The tests can then move time.
//! - `RemoveTimedOutDevices` decides on all devices before it removes any. In
//!   C++ each device is removed as it is checked. The observers cannot tell
//!   the difference, because they cannot reach the adapter.
//! - The observers do not receive the adapter pointer. The C++ `DCHECK`s on
//!   the adapter pointer and on `device->GetAdapter()` are not ported.
//! - `AddObserver` does not add an observer that is already added. The C++
//!   `ObserverList::AddObserver` does the same, and only reports the repeat with
//!   a log line, which is not ported.
//! - `RemoveDiscoverySession` for a session that is not in the adapter still
//!   queues the request, as the C++ does when its `DCHECK` is not fatal. The
//!   `DCHECK` is not ported.
//! - Most `DCHECK`s are not ported. The one invariant in the discovery queue,
//!   that no request is awaiting a response when a new group starts, is a
//!   `debug_assert!`.
//! - Logging (`BLUETOOTH_LOG`, `DVLOG`) is not ported.
//! - The filter merge is not in this crate. The adapter uses the
//!   [`filter::DiscoveryFilter`] trait. The merge tests use `ModelFilter` in
//!   `testing.rs`, which is test code that follows
//!   `bluetooth_discovery_filter.cc` for RSSI, pathloss, transport and UUIDs.
//!   Device-name filters are not modelled.
//! - `Platform::initialize` runs its callback at once by default. The factory
//!   calls `initialize` only for an adapter that is not initialized. For an
//!   initialized adapter it runs the waiting callbacks itself, with no borrow of
//!   the adapter held. A callback given to `get_adapter` may therefore call the
//!   factory, but it must not borrow the adapter while `initialize` is running.
//! - `CreateLocalGattService` takes no delegate, because the delegate of the C++
//!   method is not part of [`platform::Platform`]. It returns the service, or
//!   `None` where C++ returns a null pointer.
//! - `RetrieveGattConnectedDevicesWithDiscoveryFilter` returns a list of pairs,
//!   a device and its UUIDs, in place of the C++ `unordered_map`.
//! - `CreateRfcommService`, `CreateL2capService`, `RegisterAdvertisement`,
//!   `SetAdvertisingInterval`, `ResetAdvertising`, `ConnectDevice` and
//!   `GetPendingAdvertisementsForTesting` are the methods of
//!   [`platform::Platform`] of the same snake-case names. The C++ callbacks
//!   take the platform's socket, advertisement and device, as the associated
//!   types `Socket`, `Advertisement`, `AdvertisementData` and `Device`. The
//!   error callbacks take the message as a `&str`, or the advertisement's
//!   `ErrorCode`. The C++ base class has none of these bodies, so the trait has
//!   no default except for `GetPendingAdvertisementsForTesting`, which is empty.
//!   The test doubles of this crate create no sockets or advertisements and
//!   refuse `ConnectDevice`.
//! - `AddressType` of `BluetoothDevice` is defined in [`devices`].
//! - The GATT notifications take the traits of [`gatt`]. The C++ check that
//!   stops the value-changed loop when an observer destroys the characteristic
//!   is not needed here, because the characteristic is borrowed for the whole
//!   loop.
//! - `BatteryType` is defined in [`devices`]. `device-bluetooth-s4` has its own
//!   copy of the same enum, because it depends on this crate.
//! - `BluetoothAdapterFactory` is generic over the platform. `get()` gives the
//!   factory of the current thread, not one for the whole process, so each thread
//!   has its own adapter. A clone of the handle shares the factory's state.
//!   `IsBluetoothSupported` and the other static methods are methods of the
//!   factory. Linux and ChromeOS support Bluetooth, as the C++
//!   `kBluetoothSupportedByPlatform` does there.
//! - The factory's methods take `&self`. The factory's state is not borrowed
//!   while its callbacks run, so a callback may call the factory again.

pub mod adapter;
pub mod advertisement;
pub mod devices;
pub mod discovery;
pub mod factory;
pub mod filter;
pub mod gatt;
pub mod pairing;
pub mod platform;

#[cfg(test)]
mod testing;

pub use adapter::{BluetoothAdapter, Closure};
pub use devices::DEVICE_TIMEOUT;
pub use discovery::{DiscoveryState, SessionId, SessionStatus};
pub use filter::DiscoveryFilter;
pub use pairing::PairingDelegatePriority;
pub use platform::{AdapterDevice, DiscoverySessionOutcome, Observer, PermissionStatus, Platform};
