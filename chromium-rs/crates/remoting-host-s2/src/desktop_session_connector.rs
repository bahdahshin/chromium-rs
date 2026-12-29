// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/desktop_session_connector.h`.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_host_s1::base::screen_resolution::ScreenResolution;

/// Provides a way to connect a terminal (a remote client) with a desktop
/// session (the screen, keyboard and the rest).
///
/// The C++ `DesktopSessionProxy` is not in any crate. The connector only passes
/// it on and keeps it, so it is the associated type `DesktopSessionProxy`. The
/// C++ raw pointer is a `Weak` reference: the connector does not own the proxy.
pub trait DesktopSessionConnector {
    /// The `DesktopSessionProxy` class.
    type DesktopSessionProxy: ?Sized;

    /// Requests the daemon process to create a desktop session and associates
    /// `desktop_session_proxy` with it. The proxy must be disconnected from the
    /// desktop session (see `disconnect_terminal()`) before it can be deleted.
    fn connect_terminal(
        &mut self,
        desktop_session_proxy: Weak<RefCell<Self::DesktopSessionProxy>>,
        resolution: &ScreenResolution,
        is_curtained: bool,
    );

    /// Requests the daemon process to disconnect `desktop_session_proxy` from
    /// the associated desktop session.
    fn disconnect_terminal(
        &mut self,
        desktop_session_proxy: Weak<RefCell<Self::DesktopSessionProxy>>,
    );

    /// Changes the screen resolution of the desktop session.
    fn set_screen_resolution(
        &mut self,
        desktop_session_proxy: Weak<RefCell<Self::DesktopSessionProxy>>,
        resolution: &ScreenResolution,
    );

    /// If set to a non-empty value, the login user of the desktop session must
    /// match `username`. This can only be set when there are no active
    /// connections.
    fn set_required_username(&mut self, username: &str);
}
