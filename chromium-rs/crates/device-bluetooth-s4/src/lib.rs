// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `device/bluetooth/bluetooth_device.h` and `.cc`, and of
//! the `chrome/updater` files that this slice lists.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/bluetooth/bluetooth_device.h` and `.cc`: [`bluetooth_device`].
//!   Its only row that is not ported is `IsLowEnergyDevice`, which is Apple only.
//! - `chrome/updater/get_updater_scope.h` and `.cc`: [`updater::get_updater_scope`],
//!   the Linux and ChromeOS branches.
//! - `chrome/updater/app/app.h` and `.cc`: [`updater::app`].
//! - `chrome/updater/util/util.h`: [`updater::util`], in part. The
//!   `operator<<` overloads are [`updater::util::OptionalDisplay`] and
//!   [`updater::util::EnumDisplay`], `ToSignedIntegral`, `CeilingDivide`,
//!   `GetExecutableRelativePath`, `MigrateLegacyUpdaters`, `WrongUser` and
//!   `EulaAccepted`. `GetBundledEnterpriseCompanionExecutablePath` is missing.
//! - `chrome/updater/util/util.cc`: [`updater::util`], in part. Every function
//!   is ported except the four overloads that take only the scope
//!   (`GetVersionedInstallDirectory`, `GetUpdaterExecutablePath`,
//!   `GetCrashDatabasePath` and `EnsureCrashDatabasePath`), and the Windows
//!   functions. See "Not ported".
//!
//! ## Not ported
//!
//! - `chrome/updater/branded_constants.h`. Its constants are the macros
//!   `UPDATER_APPID`, `QUALIFICATION_APPID`, `SETUP_MUTEX` and the others,
//!   which the build defines in `chrome/updater/updater_branding.h`. That file
//!   is not in the tree, so no value is typed in here.
//! - `chrome/updater/util/util.cc`, `GetVersionedInstallDirectory(scope)`,
//!   `GetUpdaterExecutablePath(scope)`, `GetCrashDatabasePath(scope)` and
//!   `EnsureCrashDatabasePath(scope)`: they read `kUpdaterVersion`, which is
//!   in `chrome/updater/updater_version.h`. That file is generated at build
//!   time and is not in the tree. The overloads that take a version are
//!   ported.
//! - `chrome/updater/util/linux_util.cc`, `GetBundledEnterpriseCompanionExecutablePath`:
//!   it reads `kUpdaterVersion` (see above), and the executable name of
//!   `chrome/enterprise_companion/installer_paths.h`, which no crate ports.
//! - Windows only: `GetTaskNamePrefix`, `GetTaskDisplayName` and
//!   `GetCommandLineLegacyCompatible` in `util.cc`, and the Windows branches of
//!   `get_updater_scope.cc`: `IsPrefersForCommandLine` and
//!   `GetUpdaterScopeForCommandLine` also have a Windows body, which uses the
//!   Windows tag helpers and the Google Update shim. The Linux body is ported.
//!   The Windows and macOS declarations of `util.h` are not ported.
//! - `device/bluetooth/bluetooth_device.h`, `IsLowEnergyDevice`: Apple only.
//! - The classes that the device uses but that are not in this slice are traits:
//!   [`bluetooth_device::BluetoothAdapter`] (the part of `BluetoothAdapter`),
//!   [`bluetooth_device::BluetoothGattConnection`] (its
//!   `InvalidateConnectionReference` and its constructor, which is
//!   `BluetoothAdapter::create_gatt_connection`), and the two functions of the
//!   strings and of `device/base`: `get_string_f` and `has_graphic_character`.
//!   The strings come from `device/bluetooth/strings/grit/bluetooth_strings.h`,
//!   which is not in the tree.
//! - The updater's own values are parameters or traits, since their sources are
//!   not ported: the install directory (`chrome/updater/util/path_util.h`), the
//!   product name and the product id (branding macros), the effective user
//!   (`geteuid`), the registration request type, and the URL functions of
//!   `AppendQueryParameter`. The logging of base and the thread pool of base are
//!   the traits [`updater::util::LoggingSetup`] and
//!   [`updater::util::ThreadPoolSetup`].
//! - Logging: `DVLOG`, `VLOG` and `BLUETOOTH_LOG` are not ported. The `DCHECK`s
//!   are `debug_assert!`s. `ScopedDisallowBlocking` is not ported, since
//!   `chromium-base` has no such guard. The Windows event tracing of
//!   `InitLogging` is not ported.
//!
//! ## Tests not ported
//!
//! Each C++ `TEST`, `TEST_F` and `TEST_P` of the four unit test files is either
//! ported, or listed here with its reason.
//!
//! - `device/bluetooth/bluetooth_device_unittest.cc`: 10 tests are ported
//!   in [`bluetooth_device::tests`]: `CanonicalizeAddressFormat_AcceptsAllValidFormats`,
//!   `CanonicalizeAddressFormat_AcceptsAllValidFormatsBytes`,
//!   `CanonicalizeAddressFormat_RejectsInvalidFormats`,
//!   `GattDisconnectionFailsPendingConnection`, `GattConnectionErrorReentrancy`,
//!   and the five tests that use `BluetoothTest` on a simulated low energy
//!   device: `LowEnergyDeviceProperties`, `LowEnergyDeviceNoUUIDs`,
//!   `GetServiceDataUUIDs_GetServiceDataForUUID` (its Linux branch),
//!   `GetName_NullName` and `GetDeviceTransportType`. Those five run on a fake
//!   adapter and a fake device, not on the BlueZ adapter. The fake device
//!   takes the advertisements of `GetLowEnergyDeviceData` and merges them as
//!   `FakeBluetoothDeviceClient` does, so the BlueZ caching of service data is
//!   in the test. The class `0x1F00` and the transport are what the fake
//!   reports, and the mapping of the BlueZ device type is not checked. The
//!   display name of `IDS_BLUETOOTH_DEVICE_UNKNOWN` is the English text that
//!   the test expects, since the resource file is not in the tree.
//!   Not ported:
//!   - 49 `TEST_P(BluetoothTestWinrt, ...)`: they are compiled only for Windows.
//!   - 37 other `TEST_F(BluetoothTest, ...)` in the `BluetoothTest` fixture
//!     (`device/bluetooth/test/bluetooth_test.h`). On Linux the fixture is
//!     `BluetoothTestBlueZ` (`bluetooth_test_bluez.cc`), which runs the BlueZ
//!     adapter, `device/bluetooth/bluez/bluetooth_adapter_bluez.cc`, through
//!     fake D-Bus objects. That adapter is in no crate. Of the 37, 33 are
//!     `DISABLED_` on Linux: three directly (`LowEnergyDeviceNameDelayed`,
//!     `GattServicesDiscovered_SomeServicesBlocked` and `GattConnectedNameChange`),
//!     and 30 through their `MAYBE_` macros (for example
//!     `AdvertisementData_Discovery` and `GattServicesDiscovered_Success`).
//!     `TwoPendingServiceDiscoveryRequests` and `ExtraDidDiscoverServicesCall`
//!     are compiled only for Apple, and `BluetoothGattConnection_NullAndroidGattAfterDisconnect`
//!     and `BluetoothGattConnection_DisconnectGattWithoutCallback` only for
//!     Android. None of the 37 runs on Linux.
//! - `chrome/updater/branded_constants_unittest.cc`: `SetupMutex` and
//!   `AppIdsAreSubstitutedGuids` check the branding macros, which are not in
//!   the tree.
//! - `chrome/updater/get_updater_scope_unittest.cc`: `NoParams` and `System` are
//!   ported in [`updater::get_updater_scope`]. Not ported: `Prefers` and
//!   `System_And_Prefers`, and the `TagSwitchTest` cases (5 tests, 2 each), which
//!   are all inside `#if BUILDFLAG(IS_WIN)`.
//! - `chrome/updater/util/util_unittest.cc`: ported in [`updater::util`]:
//!   `AppArgsAndAP` and `GetTagArgsForCommandLine` (each for the install and
//!   the handoff switch), `CeilingDivide`, `ToSignedIntegral`, `StreamEnumValue`,
//!   `OptionalBaseInsertion`, `WinUtil.GetDownloadProgress`,
//!   `GetFilesWithPredicate`, `IsValidAppId`, `WriteInstallerDataToTempFile`,
//!   `GetCrashDatabasePath` and `GetCrxCacheDirectory` (with a fake install
//!   directory), `DeleteExcept`, `EnumerateUpdateClientTempDirectories` and
//!   `GetUpdaterTempDir`. The C++ tests use the module directory, the current
//!   scope and the shared temporary directory. The ports use new directories,
//!   and `EnumerateUpdateClientTempDirectories` uses a stand-in product id
//!   (`kProdId` is a branding macro with no value in the tree). Not ported:
//!   - `UtilTaskNameTest.GetTaskNamePrefix` and `GetTaskDisplayName` (each for
//!     3 versions): they are inside `#if BUILDFLAG(IS_WIN)`.
//!
//! ## Differences from the C++
//!
//! - The device is `Rc`-shared, and its methods take `&self`. The callbacks
//!   run inside the device and may call it again. So the state is in
//!   `RefCell`s, and no borrow is held while a callback, a virtual method or
//!   the adapter runs.
//! - `BluetoothDevice::GetServiceData`, `GetManufacturerData`, `GetUUIDs` and
//!   the other accessors that return a reference in C++ return a copy here,
//!   since the state is behind a `RefCell`. The services are `Rc`s, not raw
//!   pointers.
//! - `std::unique_ptr<BluetoothGattConnection>` is an `Rc`, because the device
//!   keeps a reference to each connection. The device holds `Weak`s.
//! - The adapter is given the device by its address, not by its pointer.
//! - `NowFromSystemTime()` is the `Clock` given to [`bluetooth_device::DeviceBase::new`].
//! - `BatteryInfo::type` is `battery_type`, since `type` is a keyword. The
//!   `DCHECK_GE(percentage, 0)` is always true for `u8`, and it is not checked.
//! - [`bluetooth_device::IS_CHROMEOS`] is `true`: the ChromeOS branches are
//!   ported, including the audio UUID check of `GetDeviceType` and the
//!   blocked-by-policy state. A Linux build differs only in that check.
//! - `GetDeviceType`, `IsPairable` and the battery map follow the C++ order.
//!   The C++ `UUIDSet` and battery map are sorted, as here. The
//!   `ServiceDataMap` and `ManufacturerDataMap` are `BTreeMap`s, since the C++
//!   maps are unordered.
//! - The C++ `Pair` and `UpgradeToFullDiscovery` are `NOTREACHED` in the base
//!   class. The Rust defaults panic, as `NOTREACHED()` does.
//! - `GetOuiPortionOfBluetoothAddress` takes the first eight bytes of the
//!   address. Bytes are converted lossily, which only matters for an address
//!   that is not ASCII. Such an address never equals the two vendor strings
//!   that `IsPairable` compares with.
//! - `UpdateDeviceUUIDs` and the other `DeviceUUIDs` members are the same, but
//!   `ReplaceServiceUUIDs` has two overloads: the one that takes the GATT
//!   services is [`bluetooth_device::DeviceUuids::replace_service_uuids_from_gatt_services`].
//! - The `updater` functions that read the process command line take it as an
//!   argument, since `chromium-base` has no copy of it.
//! - [`updater::app::App::shutdown`] quits the run loop at once. The C++
//!   `QuitWhenIdleClosure` waits until the loop is idle.
//! - `GetAppArgs`, `GetTagArgs` and the other tag helpers take the command line.
//!   [`updater::util::get_decoded_install_data_from_app_args`] returns bytes,
//!   since the installer data is binary. It returns no bytes when the escaping
//!   is invalid, as the C++ comment says for the empty string.
//! - `GetFilesWithPredicate` does not follow symbolic links, and it does not
//!   report them. The C++ enumerator's behaviour for links was not checked.
//! - `GetDownloadProgress` and `CeilingDivide` compute in double precision, as
//!   the C++ does. `CeilingDivide` is for `i64` only, where the C++ template is
//!   for every integer type.
//! - [`updater::util::write_installer_data_to_temp_file`] creates its file with
//!   mode 0600, as `mkstemp` does. Its name is made from the process id, the
//!   time and a counter, not from random characters.
//! - [`updater::util::delete_except`] compares each entry's path with `except`,
//!   as the C++ compares `FilePath`s. The directory of a bare file name is `.`.
//! - [`updater::util::append_query_parameter`]: the comment in `util.h` shows the
//!   spec `http://example.com?name=value`. GURL puts a `/` after the host, so the
//!   spec is `http://example.com/?name=value`, and the port gives that. The
//!   comment was not changed.
//! - [`updater::util::wrong_user`] takes whether the effective user is root, since
//!   the port makes no system call.

pub mod bluetooth_device;
pub mod updater;
