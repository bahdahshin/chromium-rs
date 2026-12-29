// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/gdm_remote_user_desktop_session_creator.h` and
//! `.cc`.

use std::rc::{Rc, Weak};
use std::time::Duration;

use remoting_base_s1::loggable::Loggable;
use remoting_host_s2::linux::remote_user_desktop_session_creator::{
    Callback, RemoteUserDesktopSessionCreator,
};
use remoting_host_s4::linux::gvariant_ref::ObjectPathCStr;
use remoting_host_s9::linux::gdbus_connection_ref::{CallOptions, GDBusConnectionRef};

use crate::linux::dbus_specs::CreateUserDisplay;
use crate::linux::gdm_dbus_constants::{GDM_BUS_NAME, GDM_REMOTE_DISPLAY_FACTORY_PATH};

const CREATE_USER_DISPLAY_TIMEOUT: Duration = Duration::from_secs(40);

const D_BUS_UNKNOWN_METHOD_ERROR: &str = "org.freedesktop.DBus.Error.UnknownMethod";
const D_BUS_SERVICE_UNKNOWN_ERROR: &str = "org.freedesktop.DBus.Error.ServiceUnknown";

/// Creates a graphical session for a user through GDM's
/// `CreateUserDisplay` method.
pub struct GdmRemoteUserDesktopSessionCreator {
    connection: GDBusConnectionRef,
    // The callbacks hold a `Weak` to this token. When `self` is dropped, a
    // callback that is still waiting is dropped without running, as the C++
    // WeakPtr does.
    lifetime: Rc<()>,
}

impl GdmRemoteUserDesktopSessionCreator {
    /// `connection` must be an initialized system bus connection.
    pub fn new(connection: GDBusConnectionRef) -> Self {
        debug_assert!(connection.is_initialized());
        Self {
            connection,
            lifetime: Rc::new(()),
        }
    }

    /// Returns whether `error` from `CreateUserDisplay` means that GDM isn't
    /// running or doesn't support `CreateUserDisplay`.
    pub fn is_not_supported_error(error: &str) -> bool {
        error.contains(D_BUS_UNKNOWN_METHOD_ERROR) || error.contains(D_BUS_SERVICE_UNKNOWN_ERROR)
    }

    fn on_create_user_display_result(
        lifetime: Weak<()>,
        callback: Callback,
        result: Result<(), Loggable>,
    ) {
        if lifetime.upgrade().is_none() {
            return;
        }
        match result {
            Ok(()) => callback(Ok(())),
            Err(error) => callback(Err(error)),
        }
    }
}

impl RemoteUserDesktopSessionCreator for GdmRemoteUserDesktopSessionCreator {
    fn create_session(&mut self, username: &str, callback: Callback) {
        let object_path = match ObjectPathCStr::try_from(GDM_REMOTE_DISPLAY_FACTORY_PATH) {
            Ok(path) => path,
            Err(error) => {
                callback(Err(error));
                return;
            }
        };
        let lifetime = Rc::downgrade(&self.lifetime);
        self.connection
            .call_method::<CreateUserDisplay, (String,), ()>(
                Some(GDM_BUS_NAME),
                object_path,
                &(username.to_string(),),
                Box::new(move |result| {
                    Self::on_create_user_display_result(lifetime, callback, result);
                }),
                CallOptions {
                    timeout_msec: i32::try_from(CREATE_USER_DISPLAY_TIMEOUT.as_millis())
                        .unwrap_or(i32::MAX),
                    ..CallOptions::default()
                },
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_method_is_not_supported() {
        assert!(GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.freedesktop.DBus.Error.UnknownMethod: No such method 'CreateUserDisplay'"
        ));
    }

    #[test]
    fn service_unknown_is_not_supported() {
        assert!(GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.freedesktop.DBus.Error.ServiceUnknown: The name org.gnome.DisplayManager was not provided by any .service files"
        ));
    }

    #[test]
    fn other_errors_dont_mean_not_supported() {
        assert!(!GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.gtk.GDBus.UnmappedGError.Quark._gdm_2ddisplay_2derror.Code0: There's already an opened session for user alice"
        ));
        assert!(!GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.gtk.GDBus.UnmappedGError.Quark._gdm_2ddisplay_2derror.Code0: A display for user alice has already been created"
        ));
        assert!(!GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.freedesktop.DBus.Error.Failed: Error creating remote display"
        ));
        assert!(!GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            "Error invoking method: GDBus.Error:org.freedesktop.DBus.Error.AccessDenied: Not authorized"
        ));
        assert!(!GdmRemoteUserDesktopSessionCreator::is_not_supported_error(
            ""
        ));
    }
}
