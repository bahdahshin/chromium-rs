// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the audio device, on-device model and UDP socket files of Chromium's
//! services slice 16.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `services/audio/device_notifier.{h,cc}`: [`device_notifier`].
//! - `services/audio/output_glitch_counter.{h,cc}`: [`output_glitch_counter`].
//! - `services/on_device_model/public/cpp/chrome_ml_types_mojom_traits.{h,cc}`:
//!   [`chrome_ml_types_mojom_traits`].
//! - `services/on_device_model/public/cpp/model_assets_mojom_traits.{h,cc}`:
//!   [`model_assets_mojom_traits`].
//! - `services/network/udp_socket.{h,cc}`: [`udp_socket`].
//! - `services/network/restricted_udp_socket.{h,cc}`: [`restricted_udp_socket`].
//!
//! ## Not ported
//!
//! - The platform UDP socket, `net::UDPSocket` (`UDPSocketPosix`), is in no
//!   crate. [`udp_socket::NetUdpSocket`] is the part of it that the class calls,
//!   and the caller supplies the implementation through the factory of
//!   [`udp_socket::UDPSocket::new`].
//! - `base::SystemMonitor` (`base/system/system_monitor.cc`) is in no slice.
//!   [`system_monitor`] has only the part that `DeviceNotifier` uses. It is a
//!   stand-in, and its lines are not counted.
//! - Trace events (`TRACE_EVENT*`) and `DCHECK`s that are only compiled in
//!   debug builds. `DCHECK` is a `debug_assert!` where it guards an invariant.
//! - `base::SequencedTaskRunner::GetCurrentDefault()`. The task queue is passed
//!   to [`device_notifier::DeviceNotifier::new`].
//! - The C++ `base::SystemMonitor::Get()` singleton. The monitor is passed in.
//! - `LOG`, `DCHECK_IS_ON` and the `virtual` `ReportMissedCallback` used for
//!   testing. [`output_glitch_counter::OutputGlitchCounter`] is a concrete type.
//! - `media::AudioLatency::ToString`. It is in `media/base/audio_latency.cc`,
//!   which is in another slice. Its five strings are copied into
//!   [`output_glitch_counter`].
//! - The Windows branch of `TestSetDiffServCodePoint` (qWAVE), and the Windows
//!   and Apple branches of the sockets. Only the Linux and ChromeOS side is
//!   ported.
//! - `mojo::ReportBadMessage` in `services/network/restricted_udp_socket.cc`
//!   is not a mojo call here: the caller passes [`restricted_udp_socket::RestrictedUDPSocket::new`]
//!   a reporter that closes the pipe.
//!
//! ## Tests not ported
//!
//! - The C++ `services/audio/device_notifier_unittest.cc` test
//!   `DeviceNotifierTest.DeviceNotifierNotifies` is ported in
//!   [`device_notifier`].
//! - All `OutputGlitchCounterTest` and `OutputGlitchCounterNamesTest` cases of
//!   `services/audio/output_glitch_counter_unittest.cc` are ported in
//!   [`output_glitch_counter`].
//! - `services/network/udp_socket_unittest.cc`: `TestSendToInvalidAddress` is
//!   not ported. The C++ test checks that the mojo deserializer rejects an
//!   `IPEndPoint` with an invalid address and closes the pipe. That check is
//!   `StructTraits<IPAddressDataView>::Read` in
//!   `services/network/public/cpp/ip_address_mojom_traits.cc`, a class whose
//!   implementation is in no crate. The Rust bindings hand over the decoded
//!   struct, so no such check runs here. The other 15 cases
//!   are ported in `udp_socket/tests.rs`. `MAYBE_JoinMulticastGroup` is
//!   ported under its Linux name, without the macOS Sequoia skip.
//! - `services/network/test/udp_socket_test_util.{h,cc}` (the helper and the
//!   listener of the tests) is ported in `udp_socket/tests.rs`, not as a module.
//!
//! ## Differences from the C++
//!
//! - [`udp_socket::UDPSocket`] is a handle to shared state. Its mojom calls
//!   take `&self`, and the state is in a `RefCell`. No borrow is held while a
//!   callback runs, and a callback holds a `Weak` reference to the socket.
//! - A read from the wrapped socket returns `Ok((count, address))` when it
//!   finishes now, and `Err(ERR_IO_PENDING)` when the callback gets it later.
//!   The C++ writes the sender address into a pointer instead.
//! - The socket buffer for a read is a `FillOnceIOBuffer`, which the socket
//!   fills.
//! - A resolution that succeeds but has no address gives
//!   `ERR_NAME_NOT_RESOLVED`. A successful resolution always has an address,
//!   so this case is not reached in practice.
//! - [`udp_socket::ip_endpoint_from_mojom`] keeps any byte length of the
//!   address, as the C++ typemap does. The C++ typemap rejects a length other
//!   than 0, 4 or 16 bytes and closes the pipe. This port does not close the
//!   pipe: such an address is invalid, and JoinGroup and LeaveGroup answer
//!   `ERR_ADDRESS_INVALID` for it.
//! - `RestrictedUDPSocket::new` takes the feature flags and the bad message
//!   reporter. The C++ reads the flags from the global `base::FeatureList`.
//! - The ChromeOS connection tracker is kept on every build. It is only used
//!   on ChromeOS in C++, and nothing reads it.
//! - The transient network anonymization key is the non-empty default of the
//!   mojom struct. That is what `NetworkAnonymizationKey::CreateTransient()`
//!   gives, an opaque top frame site with the general partition.
//! - The mojom annotation hash is converted with `as i32`, as the C++ typemap
//!   does with `static_cast<int32_t>`.

pub mod chrome_ml_types_mojom_traits;
pub mod device_notifier;
pub mod model_assets_mojom_traits;
pub mod output_glitch_counter;
pub mod restricted_udp_socket;
pub mod system_monitor;
pub mod udp_socket;
