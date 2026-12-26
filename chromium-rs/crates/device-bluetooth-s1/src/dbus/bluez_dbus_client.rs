// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/bluetooth/dbus/bluez_dbus_client.h`.

use std::rc::Rc;

use dbus_s2::bus::Bus;
use dbus_s2::transport::Transport;

/// `bluez::BluezDBusClient`: a client of one BlueZ interface. The C++ `Init`
/// is protected and called by `BluezDBusManager`; here it is public.
pub trait BluezDBusClient<T: Transport> {
    /// `Init(bus, bluetooth_service_name)`.
    fn init(&self, bus: &Rc<Bus<T>>, bluetooth_service_name: &str);
}
