// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The D-Bus clients of `device/bluetooth/dbus/` that this slice has.

pub mod bluetooth_profile_manager_client;

/// `base::OnceClosure` of the clients.
pub type OnceClosure = Box<dyn FnOnce()>;

/// `BluetoothProfileManagerClient::ErrorCallback`: it gets the name of the
/// error and an optional message.
pub type ErrorCallback = Box<dyn FnOnce(&str, &str)>;
