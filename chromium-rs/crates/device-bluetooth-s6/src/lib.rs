// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the Bluetooth files of Chromium's `device/bluetooth` and of
//! `content/browser/indexed_db/instance/sqlite/active_blob_streamer`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Files ported
//!
//! - `device/bluetooth/bluetooth_discovery_session.{h,cc}`: [`bluetooth_discovery_session`].
//! - `device/bluetooth/bluetooth_socket_net.{h,cc}`: [`bluetooth_socket_net`].
//! - `device/bluetooth/public/mojom/gatt_characteristic_mojom_traits.{h,cc}`:
//!   [`gatt_characteristic_mojom_traits`].
//!
//! ## Not ported
//!
//! - `device/bluetooth/dbus/bluetooth_adapter_client.{h,cc}`: not ported yet.
//! - `content/browser/indexed_db/instance/sqlite/active_blob_streamer.{h,cc}`:
//!   not ported yet.
//! - `BluetoothSocketNet::Accept` is not a method of this port. The C++ class
//!   leaves `Accept` pure virtual, so the class is not a `BluetoothSocket`, and
//!   [`bluetooth_socket_net::BluetoothSocketNet`] has `disconnect`, `receive`
//!   and `send` as inherent methods.
//! - `BluetoothSocketNet` has no thread checks (`DCHECK(RunsTasksInCurrentSequence)`).
//! - The `ScopedBlockingCall` of the socket thread is not ported. It only
//!   marks the blocking for the scheduler.
//! - The `net::NetLogSource` and the `net::NetLog` of `ResetTCPSocket` are the
//!   defaults. The caller gives the socket factory.
//!
//! ## Tests not ported
//!
//! None of the three ported C++ files has unit tests in the source tree.
//! The C++ test `content/browser/indexed_db/instance/sqlite/active_blob_streamer_unittest.cc`
//! is not ported, because its class `ActiveBlobStreamer` is not ported (see
//! "Not ported" above).
//!
//! ## Differences from the C++
//!
//! - `BluetoothDiscoverySession`: the adapter is the [`bluetooth_discovery_session::DiscoveryAdapter`]
//!   trait, and the session is named by its key when it is removed. The C++
//!   `GetDiscoveryFilter()` returns a borrow of the filter, which is a `Ref`.
//! - `BluetoothSocketNet`: the operations are posted to [`chromium_base::task::TaskQueue`]s.
//!   A negative receive size is an empty buffer, and the read is asked for
//!   0 bytes. The C++ DCHECKs it. A negative send size is passed on to the
//!   write, as the C++ does. The next write request is posted as an ordinary
//!   task, since `TaskQueue` has no non-nestable post.
//! - The gatt characteristic traits are free functions in two modules.
//!
//! It has no `unsafe` code.

pub mod bluetooth_discovery_session;
pub mod bluetooth_socket_net;
pub mod gatt_characteristic_mojom_traits;
