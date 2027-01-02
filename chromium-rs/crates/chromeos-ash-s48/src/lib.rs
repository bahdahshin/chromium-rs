//! Rust port of part of the files of slice `chromeos-ash-s48`.
//!
//! C++ files covered:
//! - `dbus/string_util.h` and `dbus/string_util.cc`, in `dbus_string_util`.
//! - `device/base/synchronization/one_writer_seqlock.h` and `.cc`, in
//!   `one_writer_seqlock`.
//! - `device/vr/util/stage_utils.h` and `.cc`, in `stage_utils`.
//! - `chromeos/ash/services/secure_channel/shared_resource_scheduler.h` and
//!   `.cc`, in `shared_resource_scheduler`.
//! - `device/fido/cose_algorithm_inference.h` and `.cc`, in
//!   `cose_algorithm_inference`.
//! - `device/vr/public/mojom/pose.h` and `.cc`, in `pose`.
//! - `storage/browser/file_system/file_system_request_info.h` and `.cc`, in
//!   `file_system_request_info`.
//! - `chromeos/ash/services/secure_channel/nearby_connection_metrics_recorder.h`
//!   and `.cc`, in `nearby_connection_metrics_recorder`.
//! - `extensions/browser/content_verifier/scoped_uma_recorder.h`, in
//!   `scoped_uma_recorder`.
//!
//! - `chromeos/ash/services/multidevice_setup/multidevice_setup_client_impl.h`
//!   and `.cc` (under `public/cpp/`), with its unit test, in
//!   `multidevice_setup_client_impl`.
//! - `chromeos/ash/services/multidevice_setup/privileged_host_device_setter_impl.h`
//!   and `.cc`, with its unit test, in `privileged_host_device_setter_impl`.
//! - `chromeos/ash/services/multidevice_setup/public/cpp/first_run_field_trial.h`
//!   and `.cc`, in `first_run_field_trial`.
//! - `storage/common/quota/padding_key.h` and `.cc`, in `padding_key`.
//! - `chromeos/ash/services/nearby/public/mojom/nearby_connections_mojom_traits.{h,cc}`,
//!   in `nearby_connections_mojom_traits`.
//! - `chromeos/ash/services/secure_channel/bluetooth_helper.{h,cc}`, in
//!   `bluetooth_helper`.
//! - `chromeos/services/chromebox_for_meetings/cpp/ash/service_connection_ash.cc`,
//!   in `service_connection_ash`.
//! - `extensions/common/mojom/channel_mojom_traits.h`, in `channel_mojom_traits`.
//! - `extensions/common/mojom/url_pattern_set_mojom_traits.{h,cc}`, with its unit
//!   test, in `url_pattern_set_mojom_traits`.
//! - `extensions/common/mojom/stack_frame_mojom_traits.{h,cc}`, in
//!   `stack_frame_mojom_traits`.
//! - `chromeos/ash/services/nearby/public/mojom/tcp_server_socket_port_mojom_traits.{h,cc}`,
//!   in `tcp_server_socket_port_mojom_traits`.
//! - `extensions/browser/content_hash_tree.h` and `.cc`, in `content_hash_tree`,
//!   with its unit test, which uses the reference SHA-256 of `crypto-s1`.
//! - `chromeos/ash/services/secure_channel/pending_connection_request.h`,
//!   `pending_connection_request_base.h` with its unit test,
//!   `pending_ble_connection_request_base.h` with its unit test, and
//!   `pending_ble_initiator_connection_request.{h,cc}` with its unit test, in
//!   `pending_connection_request`, `pending_connection_request_base`,
//!   `pending_ble_connection_request_base` and
//!   `pending_ble_initiator_connection_request`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Not ported
//! These files of the slice are not ported yet. Their rows in `PORTED.tsv`
//! are marked `missing`.
//!
//! ## Tests not ported
//! None of the unit tests of the files of this slice is left out.
//!
//! ## Differences from the C++
//! - `is_valid_object_path` takes `&[u8]`, because the C++ takes a
//!   `std::string`, which may hold any bytes.
//! - `OneWriterSeqLock::read_begin` uses `u32::MAX` retries, as the C++ default
//!   argument does. `read_begin_max_retries` takes the limit explicitly.
//! - The data that the seqlock protects is a `[AtomicU32; 32]` in the tests,
//!   so that concurrent reads and writes are not a data race in Rust.
//! - `infer_cose_algorithm_from_signature` takes a `SignatureSizes`: the
//!   Ed25519 and ML-DSA signature sizes come from BoringSSL headers that are not
//!   in the source tree. Its test uses fake signatures of each length, since
//!   the function reads only the length; it does not sign anything.
//! - `NearbyConnectionMetricsRecorder` takes the `TaskQueue` that the C++ gets
//!   from the current thread, and the `Histograms` that the C++ records into.
//! - `ScopedUmaRecorder` takes the names of its two histograms as arguments,
//!   because Rust has no `&str` const generics.
//! - The multidevice client keeps its host status and feature states in a
//!   `Versioned` chain. The C++ base returns a reference that a later update
//!   replaces, so the old versions stay alive as long as the client does. Its
//!   observers hold a `Weak` reference to the client state, and the client is a
//!   newtype over `Rc<ClientState>`. Its timer is a `TaskQueue` timer, and the
//!   `Factory` takes the `TaskQueue` and the `Histograms` explicitly.
//! - The multidevice client converts the mojom `RemoteDevice` through the
//!   `multidevice_mojom_traits` of this slice's dependencies, not through
//!   the C++ mojom traits directly.
//! - The pending connection requests hold their delegate as a `Weak`, and the
//!   observers of the client parameters hold a `Weak` reference to the shared
//!   state. `PendingBleConnectionRequestBase` uses its own `BluetoothAdapter`
//!   trait, since the generic Bluetooth adapter in this tree is not usable here.
//! - `PrivilegedHostDeviceSetterImpl::Factory::Create` returns an `Rc` of the
//!   implementation, and the multidevice setup is held as a `Weak`. A call after
//!   it is gone drops its callback.
//! - `CreateFirstRunFieldTrial` takes the hardware model name and the
//!   `FieldTrialList` as arguments. The feature list is the trait
//!   `FeatureListOverrides`, and Instant Tethering is enabled through the
//!   trial with `register_field_trial_override`, as in C++.
//! - `ComputeTreeHashRoot` and `ComputeStableResponsePadding` take the SHA-256
//!   or HMAC-SHA256 implementation as a `Primitives` argument, since this crate
//!   has no hash of its own. `ComputeStableResponsePadding` also takes a
//!   `SecureRandom`. Its process-wide key is a `static` `OnceLock`, filled by
//!   the first call, as the C++ static is. The public suffix list is passed in.
//! - The mojom wire structs of `url_pattern_set_mojom_traits`,
//!   `stack_frame_mojom_traits`, `channel_mojom_traits`,
//!   `tcp_server_socket_port_mojom_traits` and `nearby_connections_mojom_traits`
//!   are plain Rust types, because their generated types are not in
//!   `chromium-mojom`. No Mojo message is encoded; the tests convert the data
//!   and back.
//! - `BluetoothHelper::IdentifyRemoteDevice` returns `None` where the C++
//!   `NOTREACHED` would end the process, when the identified device is not in
//!   the set.
//! - The Nearby log severity is the `Severity` of `chrome_services_s3`, which has
//!   the values of the Nearby header.

pub mod bluetooth_helper;
pub mod channel_mojom_traits;
pub mod content_hash_tree;
pub mod cose_algorithm_inference;
pub mod dbus_string_util;
pub mod file_system_request_info;
pub mod first_run_field_trial;
pub mod multidevice_setup_client_impl;
pub mod nearby_connection_metrics_recorder;
pub mod nearby_connections_mojom_traits;
pub mod one_writer_seqlock;
pub mod padding_key;
pub mod pending_ble_connection_request_base;
pub mod pending_ble_initiator_connection_request;
pub mod pending_connection_request;
pub mod pending_connection_request_base;
#[cfg(test)]
mod pending_connection_test_support;
pub mod pose;
pub mod privileged_host_device_setter_impl;
pub mod scoped_uma_recorder;
pub mod service_connection_ash;
pub mod shared_resource_scheduler;
pub mod stack_frame_mojom_traits;
pub mod stage_utils;
pub mod tcp_server_socket_port_mojom_traits;
pub mod url_pattern_set_mojom_traits;
