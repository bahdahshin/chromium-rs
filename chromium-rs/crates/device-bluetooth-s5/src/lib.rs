// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the base classes of a remote GATT characteristic and of a remote
//! GATT service, the notification session of a characteristic, and the SDP
//! records of Floss.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `device/bluetooth/bluetooth_gatt_notify_session.h`, `.cc`:
//!   [`bluetooth_gatt_notify_session`].
//! - `device/bluetooth/bluetooth_remote_gatt_characteristic.h`, `.cc`:
//!   [`bluetooth_remote_gatt_characteristic`].
//! - `device/bluetooth/bluetooth_remote_gatt_service.h`, `.cc`:
//!   [`bluetooth_remote_gatt_service`].
//! - `device/bluetooth/floss/floss_sdp_types.h`, `.cc`: [`floss_sdp_types`].
//!
//! ## Not ported
//!
//! - The platform classes that implement the pure virtual methods: BlueZ,
//!   Floss, Android, Apple and WinRT. They are not in this slice. The
//!   interfaces they implement are
//!   [`bluetooth_remote_gatt_characteristic::BluetoothRemoteGattCharacteristicPlatform`]
//!   and [`bluetooth_remote_gatt_service::BluetoothRemoteGattServicePlatform`].
//! - `LOG(...)`, `DCHECK` and `DCHECK_CALLED_ON_VALID_SEQUENCE`. The handles
//!   are `Rc`, which cannot leave their thread, so the sequence check is not
//!   needed.
//! - `BluetoothDevice` is the empty marker trait in
//!   [`device_bluetooth_s1::not_in_slice`]. The service returns it as such.
//!
//! ## Tests not ported
//!
//! The two C++ test files use the fixtures `BluetoothTest` and
//! `BluetoothTestWinrt`. Those fixtures build platform classes, which are not
//! in this crate, so none of the tests below can run here. Every test of the
//! two files is listed below with its reason.
//!
//! `bluetooth_remote_gatt_characteristic_unittest.cc` has 185 tests.
//!
//! - 81 `TEST_P` tests of `BluetoothRemoteGattCharacteristicTestWinrt`. They
//!   are compiled only for Windows:
//!
//!   `GetIdentifier`, `GetUUID`, `GetProperties`, `GetService`, `GetDeviceMtu`,
//!   `ReadRemoteCharacteristic_Empty`, `WriteRemoteCharacteristic_Empty`,
//!   `DeprecatedWriteRemoteCharacteristic_Empty`,
//!   `Retry_ReadRemoteCharacteristic_DuringDestruction_Fails`,
//!   `Retry_WriteRemoteCharacteristic_DuringDestruction_Fails`,
//!   `Retry_DeprecatedWriteRemoteCharacteristic_DuringDestruction_Fails`,
//!   `ReadRemoteCharacteristic_Disconnected`,
//!   `WriteRemoteCharacteristic_Disconnected`,
//!   `DeprecatedWriteRemoteCharacteristic_Disconnected`,
//!   `ReadRemoteCharacteristic`,
//!   `ReadRemoteCharacteristic_GattCharacteristicValueChangedNotCalled`,
//!   `WriteRemoteCharacteristic`, `DeprecatedWriteRemoteCharacteristic`,
//!   `ReadRemoteCharacteristic_Twice`, `WriteRemoteCharacteristic_Twice`,
//!   `DeprecatedWriteRemoteCharacteristic_Twice`,
//!   `ReadRemoteCharacteristic_MultipleCharacteristics`,
//!   `WriteRemoteCharacteristic_MultipleCharacteristics`,
//!   `DeprecatedWriteRemoteCharacteristic_MultipleCharacteristics`,
//!   `RemoteCharacteristic_Nested_Read_Read`,
//!   `RemoteCharacteristic_Nested_Write_Write`,
//!   `RemoteCharacteristic_Nested_DeprecatedWrite_DeprecatedWrite`,
//!   `RemoteCharacteristic_Nested_Read_Write`,
//!   `RemoteCharacteristic_Nested_Read_DeprecatedWrite`,
//!   `RemoteCharacteristic_Nested_Write_Read`,
//!   `RemoteCharacteristic_Nested_DeprecatedWrite_Read`, `ReadError`,
//!   `WriteError`, `DeprecatedWriteError`,
//!   `ReadRemoteCharacteristic_ReadPending`,
//!   `WriteRemoteCharacteristic_WritePending`,
//!   `DeprecatedWriteRemoteCharacteristic_WritePending`,
//!   `ReadRemoteCharacteristic_WritePending`,
//!   `ReadRemoteCharacteristic_DeprecatedWritePending`,
//!   `WriteRemoteCharacteristic_ReadPending`,
//!   `DeprecatedWriteRemoteCharacteristic_ReadPending`,
//!   `Notification_During_ReadRemoteCharacteristic`,
//!   `Notification_During_WriteRemoteCharacteristic`,
//!   `Notification_During_DeprecatedWriteRemoteCharacteristic`,
//!   `StartNotifySession_NoNotifyOrIndicate`,
//!   `StartNotifySession_NoConfigDescriptor`,
//!   `StartNotifySession_MultipleConfigDescriptor`, `StartNotifySession`,
//!   `StartNotifySession_OnIndicate`, `StartNotifySession_OnNotifyAndIndicate`,
//!   `StartNotifySession_Multiple`, `StartNotifySessionError_Multiple`,
//!   `StartNotifySessionDisconnectOnError`, `StartNotifySession_BeforeDeleted`,
//!   `StartNotifySession_Reentrant_Success_Success`, `StopNotifySession`,
//!   `StopNotifySession_SessionDeleted`, `StopNotifySession_SessionDeleted2`,
//!   `StopNotifySession_Cancelled`, `StopNotifySession_AfterDeleted`,
//!   `StopNotifySession_OnIndicate`, `StopNotifySession_OnNotifyAndIndicate`,
//!   `StopNotifySession_Error`, `StopNotifySession_Multiple1`,
//!   `StopNotifySession_Multiple2`, `StopNotifySession_StopStart`,
//!   `StopNotifySession_StartStopStart`, `StopNotifySession_StopStopStart`,
//!   `StopNotifySession_Reentrant_Success_Stop`,
//!   `StopNotifySession_Reentrant_Stop_StartSuccess`,
//!   `StopNotifySession_Reentrant_Stop_StartError`, `GattCharacteristicAdded`,
//!   `GattCharacteristicValueChanged`,
//!   `GattCharacteristicValueChanged_DisconnectDuring`,
//!   `GetDescriptors_FindNone`, `GetDescriptors_and_GetDescriptor`,
//!   `GetDescriptorsByUUID`,
//!   `WriteWithoutResponseOnlyCharacteristic_WriteRemoteCharacteristicDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_DeprecatedWriteRemoteCharacteristicDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_CloseConnectionDuringDisconnect`,
//!   `DeprecatedWriteWithoutResponseOnlyCharacteristic_CloseConnectionDuringDisconnect`.
//!
//! - 3 tests in `#if BUILDFLAG(IS_APPLE)` blocks:
//!
//!   `GetDeviceMtuAndNotifyChangeOnRead`,
//!   `SimulateDeviceModificationWhileDiscoveringDescriptors`,
//!   `ExtraDidDiscoverDescriptorsCall`.
//!
//! - 101 tests that gtest disables on Linux and ChromeOS. Each one is written
//!   with a `MAYBE_` macro that expands to `DISABLED_` on those systems:
//!
//!   `GetIdentifier`, `GetUUID`, `GetProperties`, `GetService`,
//!   `ReadRemoteCharacteristic_Empty`, `WriteRemoteCharacteristic_Empty`,
//!   `DeprecatedWriteRemoteCharacteristic_Empty`,
//!   `Retry_ReadRemoteCharacteristic_DuringDestruction_Fails`,
//!   `Retry_WriteRemoteCharacteristic_DuringDestruction_Fails`,
//!   `Retry_DeprecatedWriteRemoteCharacteristic_DuringDestruction_Fails`,
//!   `ReadRemoteCharacteristic_AfterDeleted`,
//!   `ReadRemoteCharacteristic_Disconnected`,
//!   `WriteRemoteCharacteristic_AfterDeleted`,
//!   `DeprecatedWriteRemoteCharacteristic_AfterDeleted`,
//!   `WriteRemoteCharacteristic_Disconnected`,
//!   `DeprecatedWriteRemoteCharacteristic_Disconnected`,
//!   `ReadRemoteCharacteristic`,
//!   `ReadRemoteCharacteristic_GattCharacteristicValueChangedNotCalled`,
//!   `WriteRemoteCharacteristic`, `DeprecatedWriteRemoteCharacteristic`,
//!   `ReadRemoteCharacteristic_Twice`, `WriteRemoteCharacteristic_Twice`,
//!   `DeprecatedWriteRemoteCharacteristic_Twice`,
//!   `ReadRemoteCharacteristic_MultipleCharacteristics`,
//!   `WriteRemoteCharacteristic_MultipleCharacteristics`,
//!   `DeprecatedWriteRemoteCharacteristic_MultipleCharacteristics`,
//!   `RemoteCharacteristic_Nested_Read_Read`,
//!   `RemoteCharacteristic_Nested_Write_Write`,
//!   `RemoteCharacteristic_Nested_DeprecatedWrite_DeprecatedWrite`,
//!   `RemoteCharacteristic_Nested_Read_Write`,
//!   `RemoteCharacteristic_Nested_Read_DeprecatedWrite`,
//!   `RemoteCharacteristic_Nested_Write_Read`,
//!   `RemoteCharacteristic_Nested_DeprecatedWrite_Read`, `ReadError`,
//!   `WriteError`, `DeprecatedWriteError`, `ReadSynchronousError`,
//!   `WriteSynchronousError`, `DeprecatedWriteSynchronousError`,
//!   `ReadRemoteCharacteristic_ReadPending`,
//!   `WriteRemoteCharacteristic_WritePending`,
//!   `DeprecatedWriteRemoteCharacteristic_WritePending`,
//!   `ReadRemoteCharacteristic_WritePending`,
//!   `ReadRemoteCharacteristic_DeprecatedWritePending`,
//!   `WriteRemoteCharacteristic_ReadPending`,
//!   `DeprecatedWriteRemoteCharacteristic_ReadPending`,
//!   `Notification_During_ReadRemoteCharacteristic`,
//!   `Notification_During_WriteRemoteCharacteristic`,
//!   `Notification_During_DeprecatedWriteRemoteCharacteristic`,
//!   `StartNotifySession_NoNotifyOrIndicate`,
//!   `StartNotifySession_NoConfigDescriptor`,
//!   `StartNotifySession_MultipleConfigDescriptor`,
//!   `StartNotifySession_FailToSetCharacteristicNotification`,
//!   `StartNotifySession_WriteDescriptorSynchronousError`,
//!   `StartNotifySession`, `StartNotifySession_OnIndicate`,
//!   `StartNotifySession_OnNotifyAndIndicate`, `StartNotifySession_Multiple`,
//!   `StartNotifySessionError_Multiple`, `StartNotifySessionDisconnectOnError`,
//!   `StartNotifySession_AfterDeleted`, `StartNotifySession_BeforeDeleted`,
//!   `StartNotifySession_Reentrant_Success_Success`, `StopNotifySession`,
//!   `StopNotifySession_SessionDeleted`, `StopNotifySession_SessionDeleted2`,
//!   `StopNotifySession_Cancelled`, `StopNotifySession_AfterDeleted`,
//!   `StopNotifySession_OnIndicate`, `StopNotifySession_OnNotifyAndIndicate`,
//!   `StopNotifySession_Error`, `StopNotifySession_Multiple1`,
//!   `StopNotifySession_Multiple2`, `StopNotifySession_StopStart`,
//!   `StopNotifySession_StartStopStart`, `StopNotifySession_StopStopStart`,
//!   `StopNotifySession_Reentrant_Success_Stop`,
//!   `StopNotifySession_Reentrant_Stop_StartSuccess`,
//!   `StopNotifySession_Reentrant_Stop_StartError`, `GattCharacteristicAdded`,
//!   `GattCharacteristicValueChanged`, `TwoGattCharacteristicValueChanges`,
//!   `GattCharacteristicValueChanged_AfterDeleted`,
//!   `GattCharacteristicValueChanged_DisconnectDuring`,
//!   `GetDescriptors_FindNone`, `GetDescriptors_and_GetDescriptor`,
//!   `GetDescriptorsByUUID`, `ReadDuringDisconnect`, `WriteDuringDisconnect`,
//!   `DeprecatedWriteDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_WriteRemoteCharacteristicDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_DeprecatedWriteRemoteCharacteristicDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_CloseConnectionDuringDisconnect`,
//!   `DeprecatedWriteWithoutResponseOnlyCharacteristic_CloseConnectionDuringDisconnect`,
//!   `WriteWithoutResponseOnlyCharacteristic_DisconnectCalledDuringWriteRemoteCharacteristic`,
//!   `DeprecatedWriteWithoutResponseOnlyCharacteristic_DisconnectCalledDuringWriteRemoteCharacteristic`,
//!   `WriteWithoutResponseOnlyCharacteristic_DisconnectCalledBeforeWriteRemoteCharacteristic`,
//!   `DeprecatedWriteWithoutResponseOnlyCharacteristic_DisconnectCalledBeforeWriteRemoteCharacteristic`,
//!   `StartNotifySessionDuringDisconnect`, `StopNotifySessionDuringDisconnect`,
//!   `DeleteNotifySessionDuringDisconnect`.
//!
//! `bluetooth_remote_gatt_service_unittest.cc` has 18 tests.
//!
//! - 7 `TEST_P` tests of `BluetoothRemoteGattServiceTestWinrt`, compiled only
//!   for Windows:
//!
//!   `IsDiscoveryComplete`, `GetIdentifier`, `GetUUID`,
//!   `GetCharacteristics_FindNone`, `GetCharacteristics_and_GetCharacteristic`,
//!   `GetCharacteristicsByUUID`, `SimulateGattServiceRemove`.
//!
//! - 3 tests in `#if BUILDFLAG(IS_APPLE)` blocks:
//!
//!   `SimulateDeviceModificationWhileDiscoveringCharacteristics`,
//!   `ExtraDidDiscoverServicesCall`, `ExtraDidDiscoverCharacteristicsCall`.
//!
//! - 8 tests that gtest disables on Linux and ChromeOS, with the same
//!   `MAYBE_` macros:
//!
//!   `IsDiscoveryComplete`, `GetIdentifier`, `GetUUID`,
//!   `GetCharacteristics_FindNone`, `GetCharacteristics_and_GetCharacteristic`,
//!   `GetCharacteristicsByUUID`, `GattCharacteristics_ObserversCalls`,
//!   `SimulateGattServiceRemove`.
//!
//! The Rust tests of this crate are not ported C++ tests. They check the
//! notification queue of the characteristic and the lists of the service with
//! a fake platform, and the SDP helpers. They are in `tests.rs` files next to
//! the modules. `floss_sdp_types.cc` has no C++ tests. Its D-Bus encodings
//! are not run by the Rust tests, since this crate has no fake `LibDbus`.
//!
//! ## Differences from the C++
//!
//! - The abstract base classes are split in two. The pure virtual methods are
//!   the platform trait. The handle (`BluetoothRemoteGattCharacteristic`,
//!   `BluetoothRemoteGattService`) holds the state of the descriptors, the
//!   characteristics and the notification queue. A handle is an `Rc`. The
//!   callbacks that the platform answers later hold a `Weak`, which is the C++
//!   `WeakPtr`. A callback that finds the object gone does nothing.
//! - No borrow of the object is held while the platform is called, or while a
//!   callback of the user runs. So a platform may run its callback inside the
//!   call, and a callback may call back into the characteristic.
//! - The callbacks are `Box<dyn FnOnce>`. `base::SplitOnceCallback` is an
//!   `Rc<RefCell<Option<_>>>` slot that the execute part and the cancel part
//!   share, so only the first one that runs takes the callback.
//! - `base::SingleThreadTaskRunner::GetCurrentDefault()` is the
//!   `chromium_base::task::TaskQueue` that the constructors are given.
//! - `StartNotifySession` and `SubscribeToNotifications` take the notification
//!   type that ChromeOS takes. When the caller gives none, the base class
//!   computes it from the properties, as ChromeOS does. The platform always
//!   receives a type.
//! - `GetValue()` returns a copy of the value, not a reference.
//! - The C++ raw pointers become handles. `GetDescriptors()` returns the
//!   descriptors as `Rc<RefCell<dyn BluetoothRemoteGattDescriptor>>`, shared
//!   with the platform. The services and sessions return clones of the handles.
//!   A null pointer is `None`.
//! - The descriptor and characteristic maps are `BTreeMap`s, in key order.
//! - The notification session ids are `Id` values from a per-thread counter.
//!   The C++ counter is process-wide.
//! - The notification commands run one at a time, in the order they were
//!   queued. A queued start or stop receives the status of the command before
//!   it, as in C++.
//! - `IsNotificationTypeSupported` has no logs. `NotificationType::kNone` is
//!   refused, as in C++.
//! - In `floss_sdp_types`, `BtSdpType` is a newtype over `u32`, since a C++ enum
//!   class of `uint32_t` keeps any value that is read. The named values are
//!   constants. The struct readers are built for each call, where C++ keeps a
//!   static `NoDestructor`. The byte arrays are written with the generic array
//!   writer of `device-bluetooth-s3`, which writes the same `ay` signature.

pub mod bluetooth_gatt_notify_session;
pub mod bluetooth_remote_gatt_characteristic;
pub mod bluetooth_remote_gatt_service;
pub mod floss_sdp_types;
