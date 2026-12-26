// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `chromeos/dbus/common` and `chromeos/dbus/power` files, as
//! far as this slice goes.
//!
//! ## C++ files covered
//!
//! - `chromeos/dbus/common/dbus_callback.h`: [`dbus_callback`].
//! - `chromeos/dbus/common/dbus_client.h`: [`dbus_client::DBusClient`].
//!
//! ## Not ported
//!
//! - `chromeos/dbus/power/power_manager_client.h`, all of it that needs the
//!   power_manager protocol buffers. The protobuf types (`PowerSupplyProperties`,
//!   `BacklightBrightnessChange`, `SwitchStates` proto enums and the others) are
//!   from `cros_system_api`. They are not in `chromium-proto`, and their source
//!   is not in this checkout, so their field numbers cannot be checked. Those
//!   methods are left out of the traits. The traits in [`power_manager_client`]
//!   say which ones.
//! - `chromeos/dbus/power/power_manager_client.h`: the static `Initialize`,
//!   `InitializeFake`, `Shutdown` and `Get`, and the constructor and destructor
//!   that set the global instance. They need `PowerManagerClientImpl` and
//!   `FakePowerManagerClient`, which are not ported.
//! - `chromeos/dbus/power/power_manager_client.cc`: `PowerManagerClientImpl`, all
//!   of it. Every method needs the power_manager protocol buffers, the D-Bus
//!   method, signal and interface names from `cros_system_api`'s
//!   `dbus-constants.h`, or `base::PowerMonitorDeviceSource`. None of these is in
//!   this checkout.
//! - `chromeos/dbus/power/power_manager_client.cc`: `SanitizePowerSupplyProperties`
//!   and the `...FromProtoEnum` functions. They convert power_manager protos.
//! - The logging (`POWER_LOG`, `LOG`, `DCHECK`) in all the files.
//!
//! ## Tests not ported
//!
//! - `chromeos/dbus/power/power_manager_client_unittest.cc`: it tests
//!   `PowerManagerClientImpl` against a fake D-Bus bus and the power_manager
//!   protocol buffers, so it is not ported.
//!
//! ## Differences from the C++
//!
//! - The `Observer` and `PowerManagerClient` methods take `&self`. Implementations
//!   that change state use interior mutability.
//! - Observers are `Rc<dyn Observer>`, and the delegate is a `Weak` pointer.
//! - Destructors and the `operator=` that C++ deletes are left to Rust.
//! - `DBusClient::init` takes `&Rc<Bus<T>>` in place of `dbus::Bus*`. The
//!   friend restriction to `DBusThreadManager` is not expressed in Rust.
//! - `clockid_t` is `i32`, and an owned `ScopedFD` is `std::os::fd::OwnedFd`.
//! - `on_create_arc_timers_dbus_method` and `on_void_dbus_method` are generic in
//!   the libdbus calls, as the other `dbus_s1` types are.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod dbus_callback;
pub mod dbus_client;
pub mod power_manager_client;
