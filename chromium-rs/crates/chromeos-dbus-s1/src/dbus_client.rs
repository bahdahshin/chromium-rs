// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/dbus/common/dbus_client.h`.

use std::rc::Rc;

use dbus_s2::bus::Bus;
use dbus_s2::transport::Transport;

/// Interface for all D-Bus clients that the D-Bus thread manager owns.
///
/// C++ limits `Init` to `DBusThreadManager` with `friend` and `protected`. Rust
/// has no such friends, so the caller is trusted to call [`DBusClient::init`]
/// once with the bus that the client uses. Dropping a client is its destructor.
pub trait DBusClient {
    /// The transport that the bus uses. It is generic in the port of `dbus::Bus`.
    type Transport: Transport;

    /// Called once with the bus. Only unit tests, which do not use the thread
    /// manager, call this directly.
    fn init(&mut self, bus: &Rc<Bus<Self::Transport>>);
}
