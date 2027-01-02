// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the C++ files of the secure channel, the device sync proto
//! helpers, the IME shared library interface, multidevice setup, Nearby, Quick
//! Pair and recording services of ChromeOS ash.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `chromeos/ash/services/device_sync/proto/cryptauth_proto_to_query_parameters_util`
//! - `chromeos/ash/services/ime/public/cpp/shared_lib/interfaces.h`
//! - `chromeos/ash/services/ime/ime_shared_library_wrapper`
//! - `chromeos/ash/services/ime/public/cpp/assistive_suggestions`
//! - `chromeos/ash/services/multidevice_setup/host_status_provider`
//! - `chromeos/ash/services/multidevice_setup/multidevice_setup_base`
//! - `chromeos/ash/services/nearby/public/cpp/nearby_process_manager`
//! - `chromeos/ash/services/quick_pair/quick_pair_process_manager`
//! - `chromeos/ash/services/recording/recording_file_io_helper`
//! - `chromeos/ash/services/secure_channel/authenticator`
//! - `chromeos/ash/services/secure_channel/ble_synchronizer_base`
//! - `chromeos/ash/services/secure_channel/client_connection_parameters`
//! - `chromeos/ash/services/secure_channel/session_keys`
//! - `chromeos/ash/services/secure_channel/device_to_device_initiator_helper`
//! - `chromeos/ash/services/secure_channel/util/histogram_util`
//!
//! ## Not ported
//!
//! - `base::KeyedService`, the base class of `NearbyProcessManager`, is not in
//!   any crate. The manager is the trait [`nearby_process_manager::NearbyProcessManager`].
//! - The `LOG` calls of `RecordingFileIoHelper` are not ported; the free space
//!   check and the failure notification are.
//! - The `operator==` of `HostStatusProvider::HostStatusWithDevice` and the copy
//!   constructor are the derived `PartialEq` and `Clone`.
//!
//! ## Dependencies that are traits here
//!
//! - `securegcm` (ukey2) and `securemessage` messages: the trait
//!   `device_to_device_initiator_helper::SecureGcmProtos`. Their `.proto` files
//!   are not in `chromium-proto`.
//! - `cryptauth_common.proto` and `cryptauth_devicesync.proto` messages: the
//!   traits in `cryptauth_proto_to_query_parameters_util`.
//! - `recording_service.mojom` (`RecordingStatus`, `DriveFsQuotaDelegate`): the
//!   type parameter and the trait in `recording_file_io_helper`.
//! - `dlopen` and the library symbols: the traits in `ime_shared_library_wrapper`.
//! - Bluetooth callbacks and advertisement types: the associated types of
//!   `ble_synchronizer_base::BleSynchronizerTypes`.
//! - `SecureContext` of `Authenticator`: an associated type of `Authenticate`.
//!
//! ## Differences from the C++
//!
//! - Classes that are bases of other slices (`ClientConnectionParameters`,
//!   `Authenticator`, `BleSynchronizerBase`, `HostStatusProvider`,
//!   `MultiDeviceSetupBase`) are a struct for their state plus a trait for the
//!   pure virtual methods. The subclass implements the trait.
//! - Callbacks that are bound to a `WeakPtr` run only while the object that made
//!   them is alive. Otherwise they are dropped without being called.
//! - Session keys are derived through the `crypto_s1::primitives::Primitives`
//!   that the caller passes, as the C++ uses `crypto::kdf`.
//! - UMA histograms are written to the `chromium_base::metrics::Histograms` that
//!   the caller passes.
//! - `base::ByteSize` is an `i64` count of bytes in the recording helper.
//! - Byte strings of the C++ (`std::string`) are `Vec<u8>` where they can hold
//!   arbitrary data (the query parameters, the assistive suggestion texts).
//! - `LOG(FATAL)` and `NOTREACHED` are panics.
//! - `ImeSharedLibraryWrapperImpl::GetInstance` is a thread-local instance, not
//!   a process-wide one, because the wrapper holds `Rc` state.
//! - The `Unused` methods of `ImeCrosPlatform` and `ImeClientDelegate` are
//!   obsolete vtable slots. Their Rust defaults panic, as `NOTREACHED` would.
//!
//! ## Tests not ported
//!
//! None. `session_keys_unittest.cc` is ported as the tests of `session_keys`.

pub mod session_keys;

pub mod assistive_suggestions;
pub mod authenticator;
pub mod ble_synchronizer_base;
pub mod client_connection_parameters;
pub mod cryptauth_proto_to_query_parameters_util;
pub mod device_to_device_initiator_helper;
pub mod host_status_provider;
pub mod ime_shared_library_wrapper;
pub mod multidevice_setup_base;
pub mod nearby_process_manager;
pub mod quick_pair_process_manager;
pub mod recording_file_io_helper;
pub mod shared_lib_interfaces;
pub mod util_histogram_util;
