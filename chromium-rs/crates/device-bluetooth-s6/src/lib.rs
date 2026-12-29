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
//! - `device/bluetooth/dbus/bluetooth_adapter_client.{h,cc}`:
//!   [`bluetooth_adapter_client`]. The D-Bus object manager and proxy are the
//!   `dbus_s2` and `dbus_s3` types, and the metrics are `device_fido_s3`.
//! - `content/browser/indexed_db/instance/sqlite/active_blob_streamer.{h,cc}`:
//!   [`active_blob_streamer`]. The SQLite blob is the `sql_s1` handle, and the
//!   writable signal of the data pipe is polled, as the module documentation says.
//!
//! ## Not ported
//!
//! - The constants of `bluetooth_adapter::`, `bluetooth_device::` and
//!   `bluetooth_object_manager::` in
//!   `third_party/cros_system_api/dbus/service_constants.h`, which is not in the
//!   source tree. [`bluetooth_adapter_client`] uses the BlueZ names of these
//!   interfaces, methods, properties and options. They are not compared with
//!   that header.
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
//! The C++ files of the bluetooth discovery session, the socket and the gatt
//! mojom traits have no unit tests in the source tree. `bluetooth_adapter_client`
//! has none either.
//!
//! The three tests of `content/browser/indexed_db/instance/sqlite/active_blob_streamer_unittest.cc`
//! are ported in [`active_blob_streamer`]: `DestructionCancelsActiveReads`,
//! `SynchronousCompletion` and `RemotePipeClosure`. The SQLite blob is a fake
//! of 4096 zero bytes. Two more tests there check the bytes across chunks and
//! the form of the UUID.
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
//! - `bluetooth_adapter_client`: `create` takes the histograms and the clock,
//!   since the C++ `Create()` reads the global histograms and `base::Time::Now()`.
//!   `GetAdapters` returns no adapters, and `GetProperties` returns `None`,
//!   when `init` has not run. The methods that need the object manager then
//!   report the unknown adapter error. The deprecated `StartDiscovery` and
//!   `StopDiscovery` overloads with a closure are the `*_with_closure` trait
//!   methods.
//! - `active_blob_streamer`: see the module documentation for the reads that
//!   wait for room in a pipe, and for the owner, which is an `Rc`.
//!
//! It has no `unsafe` code.

pub mod active_blob_streamer;
pub mod bluetooth_adapter_client;
pub mod bluetooth_discovery_session;
pub mod bluetooth_socket_net;
pub mod gatt_characteristic_mojom_traits;
