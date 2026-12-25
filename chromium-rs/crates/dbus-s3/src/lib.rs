// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of Chromium's `dbus/property.h`, `dbus/property.cc`,
//! `dbus/object_manager.h` and `dbus/object_manager.cc`, as far as this slice
//! goes.
//!
//! ## C++ files covered
//!
//! - `dbus/property.h`, `dbus/property.cc`: [`property`]. [`property::PropertySet`]
//!   and [`property::Property`] are generic over the transport, which is
//!   [`dbus_s2::transport::Transport`]. The value types are the
//!   [`property::PropertyValue`] implementations, one for each type that the
//!   C++ code specializes.
//! - `dbus/object_manager.h`, `dbus/object_manager.cc`: [`object_manager`].
//!   [`object_manager::ObjectManager`] is created through
//!   [`dbus_s2::bus::Bus::get_object_manager`], which calls
//!   [`dbus_s2::transport::Transport::new_object_manager`]. The caller writes
//!   that call with [`object_manager::ObjectManager::create`].
//!
//! ## Not ported
//!
//! - `dbus/dbus_statistics.h`: the counts of received signals are left out,
//!   as in the bus.
//! - `dbus/util.h`: `GetAbsoluteMemberName` is a private function in
//!   `object_manager.rs`.
//! - Logging, `DCHECK` and `LOG_IF`: a warning that the C++ code logs is
//!   left out, and the code goes on as it does after the log.
//! - `dbus/test_service.h`, which the tests use, is not in any slice.
//! - Destroying a signal on the D-Bus task runner after its handler ran. The
//!   port drops the signal where the handler ends.
//!
//! ## Tests not ported
//!
//! - `dbus/property_unittest.cc`: the `PropertyTest` tests need a D-Bus
//!   daemon and `dbus::TestService`. The `PropertyTestStatic` tests need a
//!   libdbus implementation to build messages, and this crate does not ship
//!   one. They are the round trips of the maps, arrays of pairs and the
//!   variant-wrapped maps, and can be run once a caller supplies a libdbus
//!   with a [`dbus_s2::transport::Transport`].
//! - `dbus/object_manager_unittest.cc`: all tests need `dbus::TestService`
//!   and a running D-Bus daemon.
//!
//! ## Differences from the C++
//!
//! - C++ subclasses of `PropertySet` are structs in Rust. A struct holds an
//!   `Rc<PropertySet>` and its `Rc<Property>` fields, and implements
//!   [`property::PropertySetHolder`]. The object manager gets the holder from
//!   [`object_manager::Interface::create_properties`], and the client gets its
//!   own struct back with [`property::PropertySetHolder::as_any`].
//! - The virtual methods of `PropertySet` are not dispatched, except
//!   `ChangedReceived` (through [`property::PropertySetHolder::changed_received`]),
//!   which the object manager calls. A client that overrides `Get`, `Set` or
//!   `GetAll` changes nothing here.
//! - `Property` values are read with [`property::Property::value`], which
//!   returns a borrow. Mutating the value while that borrow lives panics, where
//!   the C++ code would see the old value.
//! - A `Property` used before it is registered, or a `Get` or `Set` on it, does
//!   nothing, where the C++ code would fail a `DCHECK`. A callback that is
//!   not called in C++ (no reply) is dropped here.
//! - The `ObjectManager` holds its bus weakly, and its interfaces weakly. An
//!   interface that is dropped without unregistering is skipped, where the C++
//!   code would use a dangling pointer.
//! - The bus calls [`dbus_s2::transport::ObjectManager::clean_up`] through its
//!   trait object. The object manager holds its object proxies and property
//!   sets in `Rc`s, not as owned raw pointers.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod object_manager;
pub mod property;
