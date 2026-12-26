// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/`: the names and GVariant types
//! of the D-Bus interfaces, from the generated headers. The headers have no
//! functions, so each one is a module of constants, described in its own file.

pub mod org_freedesktop_dbus_object_manager;
pub mod org_freedesktop_host_portal_registry;
pub mod org_freedesktop_portal_remote_desktop;
pub mod org_freedesktop_portal_screen_cast;
pub mod org_gnome_display_manager;
pub mod org_gnome_mutter_remote_desktop;
