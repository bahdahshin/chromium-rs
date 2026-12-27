// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdm_dbus_constants.h`.
//!
//! The C++ constants are `ObjectPathCStr` values that are checked at compile
//! time. Here they are checked by `ObjectPathCStr::try_from` where they are
//! used, and by the test below.

/// D-Bus bus name exported by GDM (`org.gnome.DisplayManager`).
pub const GDM_BUS_NAME: &str = "org.gnome.DisplayManager";

/// The manager object of GDM.
pub const GDM_MANAGER_PATH: &str = "/org/gnome/DisplayManager/Manager";

/// The root of the display objects of GDM.
pub const GDM_DISPLAYS_PATH: &str = "/org/gnome/DisplayManager/Displays";

/// The object that creates remote displays.
pub const GDM_REMOTE_DISPLAY_FACTORY_PATH: &str = "/org/gnome/DisplayManager/RemoteDisplayFactory";

#[cfg(test)]
mod tests {
    use remoting_host_s4::linux::gvariant_ref::ObjectPathCStr;

    use super::*;

    #[test]
    fn constant_paths_are_object_paths() {
        assert!(ObjectPathCStr::try_from(GDM_MANAGER_PATH).is_ok());
        assert!(ObjectPathCStr::try_from(GDM_DISPLAYS_PATH).is_ok());
        assert!(ObjectPathCStr::try_from(GDM_REMOTE_DISPLAY_FACTORY_PATH).is_ok());
    }
}
