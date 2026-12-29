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
//! - `device/bluetooth/adapter.h` and `.cc`, in part: the Mojo
//!   `bluetooth::Adapter` ([`mojo_adapter`]). It forwards the observer
//!   notifications, `GetInfo`, `GetDevices`, `AddObserver`,
//!   `RegisterAdvertisement`, `SetDiscoverable`, `SetName`,
//!   `StartDiscoverySession` with its session object, `AllowConnectionsForUuid`
//!   and `IsLeScatternetDualRoleSupported`. Its connection requests,
//!   `ConnectToServiceInsecurely` and `CreateRfcommServiceInsecurely` with their
//!   sockets and pending requests, are in [`mojo_service`]. `CreateLocalGattService`
//!   and its GATT service object are in [`mojo_gatt`]. The rest is under
//!   "Not ported".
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
//! This crate has not been accepted, because the connection to a device is not
//! ported, the main adapter class has not been compared with the C++, and
//! neither have the values in most of its tests.
//!
//! ## Not ported
//!
//! - `device/bluetooth/adapter.{h,cc}`, in part. These methods are missing, and
//!   the `mojom::Adapter` trait is not implemented, because it has them:
//!   - `ConnectToDevice` and `OnGattConnect`: they need the device connection
//!     (`CreateGattConnection`) and the Mojo `Device` object, which this crate does
//!     not have.
//!   - `ServerSocket::Accept()` is in `device/bluetooth/server_socket.cc`, not in
//!     this slice. The Mojo server socket replies with no connection (see below).
//!   - `ConnectToServiceInsecurely` on Windows and macOS (the `#else` branch of
//!     `ConnectToServiceInsecurely`, which replies `Device does not exist.`). Only
//!     the Linux and ChromeOS branch is ported.
//! - `BluetoothAdapter::Observer::DeviceAdvertisementReceived` is ported in
//!   two forms. The form that takes the parsed values is
//!   [`Observer::device_advertisement_received_with_data`](platform::Observer::device_advertisement_received_with_data),
//!   with the UUID and data types of [`devices`]. The form that takes the device,
//!   RSSI and EIR is
//!   [`Observer::device_advertisement_received`](platform::Observer::device_advertisement_received).
//! - Differences of the Mojo adapter ([`mojo_adapter`]):
//!   - The C++ `mojo::ReportBadMessage` reports the message and closes the
//!     client's pipe. The port records the message (see
//!     [`mojo_adapter::Adapter::bad_messages`]), replies with an empty result,
//!     and keeps the pipe open, because a bindings receiver cannot be closed
//!     from its own call.
//!   - The ChromeOS-only fields of `AdapterInfo`, `floss` and
//!     `extended_advertisement_support`, are left unset on every platform.
//!   - `IsLeScatternetDualRoleSupported` uses the ChromeOS branch of the C++ on
//!     every platform, so on Linux the platform's supported roles decide.
//!   - Replies are posted to the task queue, as C++ Mojo replies arrive as
//!     messages after the call.
//!   - The observers are forwarded through a `Forwarder` that holds a weak
//!     pointer, so the platform adapter does not keep the Mojo adapter alive.
//!   - Dropping a `DiscoverySession` stops it if the adapter is free, and
//!     leaves it if the adapter is busy.
//!   - The replies of `ConnectToServiceInsecurely` and
//!     `CreateRfcommServiceInsecurely` are posted to the task queue, as the other
//!     replies are.
//!   - The data pipes of a connection have a capacity of 64 kB each, the Mojo Core
//!     default. The pipes are made by `bindings::data_pipe`, which cannot fail, so
//!     the C++ error replies for a failed pipe (`Failed to create receiving
//!     DataPipe.` and `Failed to create sending DataPipe.`) are not reached.
//!   - The request ids are 32-bit and wrap around. The C++ `int` would overflow.
//!   - The `Socket` object of a connection calls the platform socket's
//!     `disconnect`. The `ServerSocket` object replies with no connection to
//!     `accept`, see the list above.
//! - The adapter's metrics are recorded through `chromeos_ash_s8::uma`, the sink
//!   of the current thread, which the tests read with `histograms()`.
//!   `Adapter::drop` records `Bluetooth.Mojo.PendingConnectAtShutdown.DurationWaiting`
//!   with the `UmaHistogramMediumTimes` helper and `NumberOfServiceDiscoveriesInProgress`
//!   with the `UmaHistogramCounts100` helper, both private to `mojo_adapter`. They keep
//!   the sample of C++: milliseconds, or the count. The bucket layouts (1 ms to 3
//!   minutes and 1 to 100, 50 buckets each) are not kept, because the stand-in
//!   histograms store raw samples. The connection results are recorded through
//!   `device-fido-s2`. The C++ error replies for a failed data pipe are not reached,
//!   see the list above.
//! - `BluetoothAdapterFactory::GetClassicAdapter` on Windows, and
//!   `ClassicAdapterInitialized`. Windows only.
//! - `BluetoothAdapterFactory::GetOsPermissionStatus` on macOS. The port
//!   always reports that the status is allowed, as on Linux and ChromeOS.
//! - `BluetoothAdapter::CreateAdapter` is ported as `BluetoothAdapter::create_adapter`,
//!   the same function as `bluetooth_adapter_stub.cc`. The C++ definition in
//!   `bluetooth_adapter.cc` is compiled only where the guard leaves out Android,
//!   ChromeOS, Apple, Windows and Linux. The Rust function panics on every system.
//! - The logging calls. They are not ported.
//! - `LocalGattService::create_characteristic` defaults to creating no
//!   characteristic, and `LocalGattService::register_with_error_code` defaults to
//!   `GattErrorCode::Failed`. A platform with a GATT server overrides both. The
//!   C++ platform has these as pure virtual methods, or with the error code.
//! - `LocalGattService::identifier` defaults to the UUID, the key that
//!   `GetGattService()` finds the service by.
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
//! - `device/bluetooth/adapter_unittest.cc` (27 tests). The Linux tests are ported
//!   in [`mojo_adapter`] and [`mojo_service`], each Rust test named after its C++
//!   test in its doc comment:
//!   - `TestRegisterAdvertisement_Success`, `_Error`, `_ScanResponseData`,
//!     `_NotConnectable`, `_Connectable` and `_DisallowedUuid`.
//!   - `TestConnectToServiceInsecurely_DisallowedUuid`, `_KnownDevice_Success`,
//!     `_KnownDevice_Error`, `_UnknownDevice_Success_ServicesAlreadyResolved`,
//!     `_UnknownDevice_Success_WaitForServicesToResolve`,
//!     `_UnknownDevice_Failure_WaitForServicesToResolve_DeviceRemoved`,
//!     `_UnknownDevice_Failure_WaitForServicesToResolve_DeviceChangedWithNoRssi`,
//!     `_UnknownDevice_Error`, `_HalfPaired` and `_UnknownDevice_Error_DeviceRemoved`.
//!     The last one is in the ChromeOS block of the C++; the port runs it on Linux.
//!   - `TestConnectToServiceInsecurely_UnknownDevice` is in the `#else` branch of
//!     the C++ block that starts with `IS_CHROMEOS || IS_LINUX`, so it is compiled
//!     only for the other systems and not on Linux or ChromeOS.
//!   - `TestCreateRfcommServiceInsecurely_DisallowedUuid`, `_Error` and `_Success`.
//!   - `TestIsLeScatternetDualRoleSupported_Suppported` and `_NotSupported`, in
//!     [`mojo_adapter`]. They are ChromeOS only in C++.
//!   - The `HalfPaired` test checks that `Forget` is not called. The fake device has
//!     no `Forget`, so it cannot be called. The test asserts the connection only.
//!   - The C++ addresses `00:00:00:00:01` and `00:00:00:00:02` have five octets,
//!     which the address canonicaliser rejects. The tests use the six-octet forms
//!     `00:00:00:00:00:01` and `00:00:00:00:00:02`.
//!   - `CreateLocalGattService`, `CreateLocalGattService_DisallowedUuid` and
//!     `MemoryCleanUp_ResetGattServiceMojoRemote` (ChromeOS block in C++, run here
//!     on Linux): ported as `test_create_local_gatt_service`,
//!     `test_create_local_gatt_service_disallowed_uuid` and
//!     `test_memory_clean_up_reset_gatt_service_mojo_remote` in [`mojo_gatt`].
//!   - `TestMetricsOnShutdown_NoPendingConnects` and `_PendingConnects` (ChromeOS
//!     block in C++, run here on Linux): ported as
//!     `test_metrics_on_shutdown_no_pending_connects` and
//!     `test_metrics_on_shutdown_pending_connects` in [`mojo_service`].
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
//!   - Ported in [`adapter`]: `MAYBE_RegisterLocalGattServices`, as
//!     `register_local_gatt_services`, `MAYBE_RegisterMultipleServices`, as
//!     `register_multiple_services`, and `MAYBE_DeleteServices`, as
//!     `delete_services`. The fake platform keeps the list of services that it
//!     has made, and the registered set is read from that list. The C++ fixture
//!     `BluetoothTestBase::RegisteredGattServices()` is not in any slice, so the
//!     test reads the set from the fake instead. `RegisterLocalGattServices`
//!     also creates a characteristic and a descriptor and checks nothing about
//!     them. They are not created, because the local service trait has no
//!     characteristic methods.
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
//! - [`gatt::LocalGattService`] has `register`, `unregister` and `delete` as
//!   required methods, for the local GATT tests. No other crate implements
//!   this trait, so no implementation outside this crate changes.
//! - `CreateLocalGattService` takes no delegate, because the delegate of the C++
//!   method is not part of [`platform::Platform`]. It returns the service, or
//!   `None` where C++ returns a null pointer.
//! - `RetrieveGattConnectedDevicesWithDiscoveryFilter` returns a list of pairs,
//!   a device and its UUIDs, in place of the C++ `unordered_map`.
//! - `CreateRfcommService`, `CreateL2capService`, `RegisterAdvertisement`,
//!   `SetAdvertisingInterval`, `ResetAdvertising` and `ConnectDevice` are the
//!   methods of [`platform::Platform`] of the same snake-case names.
//!   `GetPendingAdvertisementsForTesting` is
//!   [`platform::Platform::pending_advertisements_for_testing`]. The C++ callbacks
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
pub mod mojo_adapter;
mod mojo_gatt;
mod mojo_service;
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
