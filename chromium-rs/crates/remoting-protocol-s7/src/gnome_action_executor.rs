// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gnome_action_executor.{h,cc}`.

use chromium_proto::remoting::proto::action::{ActionRequest, ActionRequest_Action};
use remoting_base_s1::loggable::Loggable;
use remoting_host_s1::action_executor::ActionExecutor;
use remoting_host_s18::linux::dbus_interfaces::org_gnome_screen_saver::Lock;
use remoting_host_s4::linux::gvariant_ref::ObjectPathCStr;
use remoting_host_s9::linux::gdbus_connection_ref::{CallOptions, GDBusConnectionRef};

/// Executes the actions of the client on GNOME, through the screen saver
/// service of the session bus.
pub struct GnomeActionExecutor {
    connection: GDBusConnectionRef,
}

impl GnomeActionExecutor {
    /// The connection must be on the session bus.
    pub fn new(connection: GDBusConnectionRef) -> Self {
        Self { connection }
    }
}

impl ActionExecutor for GnomeActionExecutor {
    fn execute_action(&mut self, request: &ActionRequest) {
        if request.action() != ActionRequest_Action::LOCK_WORKSTATION {
            return;
        }
        let Ok(object_path) = ObjectPathCStr::try_from("/org/gnome/ScreenSaver") else {
            return;
        };
        // The C++ logs a warning when the call fails. Logging is left out of
        // the port, so the result is ignored.
        self.connection.call_method::<Lock, (), ()>(
            Some("org.gnome.ScreenSaver"),
            object_path,
            &(),
            Box::new(|_result: Result<(), Loggable>| {}),
            CallOptions::default(),
        );
    }
}
