// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `dbus/bus.h`, `dbus/bus.cc`, `dbus/object_proxy.h` and
//! `dbus/object_proxy.cc`, as far as this slice goes.
//!
//! ## C++ files covered
//!
//! - `dbus/bus.h`, `dbus/bus.cc`: [`bus::Bus`], with its options and enums.
//! - `dbus/object_proxy.h`, `dbus/object_proxy.cc`: [`object_proxy::ObjectProxy`].
//!
//! ## Not ported
//!
//! - libdbus. The calls that the bus and the object proxy make are in
//!   [`transport::Transport`], which the caller implements. The message calls are
//!   in `dbus_s1::libdbus::LibDbus`.
//! - `base::FileDescriptorWatcher`. [`transport::Transport::watch_fd`] takes its
//!   place, and the caller supplies it.
//! - `dbus/exported_object.h` and `dbus/exported_object.cc`, and
//!   `dbus/object_manager.h` and `dbus/object_manager.cc`. The bus holds them
//!   through [`transport::ExportedObject`] and [`transport::ObjectManager`], and
//!   [`transport::Transport::new_exported_object`] and
//!   [`transport::Transport::new_object_manager`] make them.
//! - `dbus/dbus_statistics.h`: the counters of method calls and signals are left out.
//! - `dbus/util.h`: `GetAbsoluteMemberName` is a private function in
//!   `object_proxy.rs`.
//! - `dbus/scoped_dbus_error.h`: libdbus errors are returned as
//!   [`dbus_s1::error::Error`], so no scoped error is needed.
//! - Logging, `DCHECK`, `CHECK` and crash keys are left out. A failed `CHECK`
//!   does nothing where the C++ code aborts.
//! - `ObjectProxy::ErrorCallback`, `ObjectProxy::OnConnectedCallback` and the
//!   other callback typedefs are written out where they are used.
//!
//! ## Tests not ported
//!
//! - `dbus/bus_unittest.cc`: the tests that need a D-Bus daemon or a real
//!   connection: `DoubleAddAndRemoveMatch`, `ListenForServiceOwnerChange`,
//!   `GetConnectionName` and `DisconnectedCallback`. `RemoveObjectProxy`,
//!   `UnregisterExportedObject` and `ShutdownAndBlockWithDBusThread` start a
//!   D-Bus thread with its own message loop, which this single-thread port does
//!   not have. `GetObjectProxy`, `GetObjectProxyIgnoreUnknownService`,
//!   `GetExportedObject` and `ShutdownAndBlock` are in `bus_tests.rs`, with a
//!   transport that has no connection. `bus_tests.rs` also checks that a stop
//!   cancels every pending timeout check, which has no C++ test.
//! - `dbus/object_proxy_unittest.cc` needs a running D-Bus daemon and
//!   `dbus::TestService`, which is not in this slice.
//!
//! ## Differences from the C++
//!
//! - The port runs on one thread. The task runners are
//!   [`chromium_base::task::TaskQueue`]s, and when a bus has no D-Bus task
//!   runner, its D-Bus work runs on the origin task runner. The thread checks
//!   (`AssertOnOriginThread`, `AssertOnDBusThread`) always pass.
//! - [`bus::Options::origin_task_runner`] replaces the current default task
//!   runner that the C++ constructor reads.
//! - `Bus::ShutdownOnDBusThreadAndBlock` runs the shutdown on the D-Bus task
//!   runner immediately, since a blocking wait cannot run on one thread. It
//!   returns whether the shutdown finished.
//! - Objects are shared with `Rc`. `GetObjectProxy` and similar return a copy of
//!   the handle, not a raw pointer. Callbacks that take a pointer take a
//!   reference.
//! - A posted task is dropped if its task runner is missing, where C++ would
//!   fail a `DCHECK`.
//! - When a method call cannot be sent, its callback gets no reply. C++ crashes
//!   when the pending call is null.
//! - When the bus is disconnected without a callback, the port does nothing. C++
//!   aborts.
//! - The D-Bus filter and watch callbacks hold the bus weakly, so the bus can
//!   be freed while libdbus still refers to it.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]
// The callback types are written out in full, as the C++ spells them out.
#![allow(clippy::type_complexity)]

pub mod bus;
#[cfg(test)]
mod bus_tests;
pub mod object_proxy;
pub mod transport;
