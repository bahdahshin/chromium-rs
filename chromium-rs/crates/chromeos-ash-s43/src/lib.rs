// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `chromeos/ash/services/` folders:
//! `secure_channel`, `nearby`, `quick_pair`, `orca`, `device_sync`,
//! `multidevice_setup` and `bluetooth_config`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chromeos/ash/services/secure_channel/ble_initiator_failure_type.h` and `.cc`:
//!   [`ble_initiator_failure_type`]
//! - `chromeos/ash/services/secure_channel/ble_weave_defines.h`: [`ble_weave_defines`]
//! - `chromeos/ash/services/secure_channel/ble_advertiser.h` and `.cc`: [`ble_advertiser`]
//! - `chromeos/ash/services/secure_channel/connection_metrics_logger.h` and `.cc`:
//!   [`connection_metrics_logger`]
//! - `chromeos/ash/services/secure_channel/data_with_timestamp.h` and `.cc`:
//!   [`data_with_timestamp`]
//! - `chromeos/ash/services/secure_channel/device_id_pair.h` and `.cc`:
//!   [`device_id_pair`]
//! - `chromeos/ash/services/secure_channel/pending_connection_request_delegate.h`
//!   and `.cc`: [`pending_connection_request_delegate`]
//! - `chromeos/ash/services/secure_channel/wire_message.h` and `.cc`: [`wire_message`]
//! - `chromeos/ash/services/secure_channel/public/cpp/shared/connection_priority.h`
//!   and `.cc`: [`connection_priority`]
//! - `chromeos/ash/services/secure_channel/public/cpp/client/secure_channel_client.h`:
//!   [`secure_channel_client`]
//! - `chromeos/ash/services/secure_channel/public/cpp/client/secure_channel_structured_metrics_logger.h`
//!   and `.cc`: [`secure_channel_structured_metrics_logger`]
//! - `chromeos/ash/services/secure_channel/public/cpp/client/connection_attempt.h`
//!   (no `.cc`): [`connection_attempt`]
//! - `chromeos/ash/services/secure_channel/public/cpp/client/nearby_connector.h`
//!   (no `.cc`): [`nearby_connector`]
//! - `chromeos/ash/services/device_sync/cryptauth_key.h` and `.cc`: [`cryptauth_key`]
//! - `chromeos/ash/services/device_sync/cryptauth_device_activity_getter.h` and `.cc`:
//!   [`cryptauth_device_activity_getter`]
//! - `chromeos/ash/services/device_sync/cryptauth_group_private_key_sharer.h` and `.cc`:
//!   [`cryptauth_group_private_key_sharer`]
//! - `chromeos/ash/services/device_sync/cryptauth_metadata_syncer.h` and `.cc`:
//!   [`cryptauth_metadata_syncer`]
//! - `chromeos/ash/services/multidevice_setup/account_status_change_delegate_notifier.h`
//!   and `.cc`: [`account_status_change_delegate_notifier`]
//! - `chromeos/ash/services/multidevice_setup/feature_state_manager.h` and `.cc`:
//!   [`feature_state_manager`]
//! - `chromeos/ash/services/multidevice_setup/host_backend_delegate.h` and `.cc`:
//!   [`host_backend_delegate`]
//! - `chromeos/ash/services/multidevice_setup/public/cpp/oobe_completion_tracker.h`
//!   and `.cc`: [`oobe_completion_tracker`]
//! - `chromeos/ash/services/bluetooth_config/device_cache.h` and `.cc`: [`device_cache`]
//! - `chromeos/ash/services/bluetooth_config/initializer.h`: [`initializer`]
//! - `chromeos/ash/services/bluetooth_config/system_properties_provider.h` and `.cc`:
//!   [`system_properties_provider`]
//! - `chromeos/ash/services/nearby/public/cpp/nearby_client_uuids.h` and `.cc`:
//!   [`nearby_client_uuids`]
//! - `chromeos/ash/services/quick_pair/public/cpp/not_discoverable_advertisement.h`
//!   and `.cc`: [`not_discoverable_advertisement`]
//! - `chromeos/ash/services/orca/public/cpp/orca_entry.h`: [`orca_entry`]
//! - `chromeos/ash/services/orca/orca_library.h` and `.cc`: [`orca_library`]
//!
//! ## Not ported
//!
//! Every file of the slice is ported. One test is left out, see below.
//!
//! ## Tests not ported
//!
//! - `chromeos/ash/services/orca/orca_library_unittest.cc`: `BindSharedLibrarySetsUpMojo`
//!   is not ported. The test loads `test_orca_shared_library_good`, which is built
//!   from `orca/testdata/test_orca_shared_library_good.cc`. That library runs an
//!   `OrcaService` with real mojo on its own thread, and the test calls `BindEditor`
//!   through associated endpoints. `chromium-mojom` has no Rust binding of the
//!   `OrcaService` mojom and no associated endpoints in its `bindings` module. A
//!   fake library would only log the `"Success"` that the test expects, so the test
//!   is left out rather than checked against a stand-in. The other four tests of that file
//!   are ported in [`orca_library`] against a fake library.
//!
//! The tests of `wire_message_unittest.cc` are ported in [`wire_message`], and those of
//! `cryptauth_key_unittest.cc` in [`cryptauth_key`]. The other files of the slice
//! have no C++ unit tests of their own.
//!
//! The C++ unit tests of the `...Impl` classes, which are in `*_impl_unittest.cc`
//! files, are not ported here. They test `DeviceCacheImpl`,
//! `SystemPropertiesProviderImpl`, `HostBackendDelegateImpl`,
//! `FeatureStateManagerImpl`, `BleAdvertiserImpl`,
//! `AccountStatusChangeDelegateNotifierImpl`, `CryptAuthDeviceActivityGetterImpl`,
//! `CryptAuthGroupPrivateKeySharerImpl`, `CryptAuthMetadataSyncerImpl` and
//! `SecureChannelClientImpl`. Those classes are implemented in `device_cache_impl.cc`,
//! `system_properties_provider_impl.cc` and so on, which are not in this slice and
//! are not ported by any crate. This crate tests its base classes with fakes
//! instead: the CryptAuth base classes, the feature state manager, the BLE
//! advertiser and the connection attempt. The device cache, the system
//! properties provider, the host backend delegate and the account status
//! notifier have no tests in this crate.
//!
//! ## Differences from the C++
//!
//! - Messages are parsed from bytes. `WireMessage` keeps its payload and body as
//!   `Vec<u8>`, and its feature as `String`.
//! - `WireMessage::sequence_number` is `Option<i32>`: `None` where the C++ keeps -1.
//! - `WireMessage::deserialize` returns a [`wire_message::DeserializeResult`]
//!   instead of writing through a `bool*`. The JSON body must be UTF-8 text.
//! - `DataWithTimestamp::to_debug_string` takes the time formatter as a parameter,
//!   because the C++ formatting depends on the locale.
//! - `DeviceIdPairSet` is a `HashSet`; its iteration order is not the C++ order.
//! - `CryptAuthKey` constructors and the handle computation take a
//!   `crypto_s1::primitives::Primitives` for SHA-256. The port does not implement
//!   hashing. `CryptAuthKey::Status` keeps the integer that the C++ casts to it.
//! - `cryptauthv2::KeyType` is written in [`cryptauth_key`], since `chromium-proto` does
//!   not have `cryptauth_common.proto`.
//! - The CryptAuth classes are base classes in C++. Here the derived type implements
//!   a trait (`CryptAuthMetadataSyncer`, `CryptAuthGroupPrivateKeySharer`,
//!   `CryptAuthDeviceActivityGetter`) and keeps the `...Base` struct, which holds the
//!   callbacks. The `cryptauthv2::RequestContext` message is not in `chromium-proto`,
//!   so the trait of the two attempts with a request context has an associated type
//!   for it. The const optional arguments of the callbacks are passed as `&Option<T>`.
//! - `OobeCompletionTracker` holds its observers weakly, in an `ObserverList`.
//! - `BleAdvertiserBase` holds its delegate weakly. A dropped delegate gets no more calls.
//! - Loading a native library is a trait, [`orca_library::OrcaLibraryLoader`]. The mojo
//!   receiver is passed as its `MojoHandle` (`u32`).
//! - `DCHECK`s are `debug_assert!`s. The log lines (`PA_LOG`, `LOG`, `BLUETOOTH_LOG`) of
//!   these files are not ported, except that the orca default sink writes to stderr.
//!   `format_feature_states_map` writes the Rust names of the enums, because the mojom
//!   enums have no `operator<<` in this tree.
//! - Metrics are recorded to a [`chromium_base::metrics::Histograms`] recorder. The
//!   latency histogram records milliseconds; its bounds are kept as constants.
//! - Observers and delegates are held weakly, and observer lists skip the ones that
//!   are gone. `AccountStatusChangeDelegateNotifier`, `SystemPropertiesProvider` and
//!   `SecureChannelStructuredMetricsLogger` keep their mojo remotes or receivers
//!   directly. A `mojo::RemoteSet` has no lookup by ID in this tree, so the system
//!   properties observers are a map by ID, which drops an entry when its pipe closes.
//! - `FlushForTesting()` runs the task queue until it is idle, since the calls of this
//!   crate are queued on a [`chromium_base::task::TaskQueue`].
//! - The C++ raw pointers to the adapter state controller, the device name manager
//!   and the device cache are `Rc`s in this crate, since the services keep them.
//! - The C++ classes that no crate ports are traits: [`connection_attempt::ConnectionAttempt`]
//!   and the five traits of [`initializer`]. Their traits have no methods where the
//!   C++ code only passes them on. `ConnectionMedium` of
//!   `public/cpp/shared/connection_medium.h` is ported in [`secure_channel_client`].
//! - The secure channel client takes the nearby connector and the structured metrics
//!   logger as `Weak` and `Option<&_>`, and the implementation of a mojo receiver is
//!   passed as an `Rc` to `generate_remote`, because the C++ class is the implementation.

pub mod account_status_change_delegate_notifier;
pub mod ble_advertiser;
pub mod ble_initiator_failure_type;
pub mod ble_weave_defines;
pub mod connection_attempt;
pub mod connection_metrics_logger;
pub mod connection_priority;
pub mod cryptauth_device_activity_getter;
pub mod cryptauth_group_private_key_sharer;
pub mod cryptauth_key;
pub mod cryptauth_metadata_syncer;
pub mod data_with_timestamp;
pub mod device_cache;
pub mod device_id_pair;
pub mod feature_state_manager;
pub mod host_backend_delegate;
pub mod initializer;
pub mod nearby_client_uuids;
pub mod nearby_connector;
pub mod not_discoverable_advertisement;
pub mod oobe_completion_tracker;
pub mod orca_entry;
pub mod orca_library;
pub mod pending_connection_request_delegate;
pub mod secure_channel_client;
pub mod secure_channel_structured_metrics_logger;
pub mod system_properties_provider;
pub mod wire_message;
