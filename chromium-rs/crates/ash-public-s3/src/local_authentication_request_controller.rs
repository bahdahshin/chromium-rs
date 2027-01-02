// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/login/local_authentication_request_controller.h` and `.cc`.

use chromeos_ash_s16::user_context::UserContext;

/// Runs when the local authentication dialog closes, with whether the
/// authentication succeeded and the user context.
pub type LocalAuthenticationCallback = Box<dyn FnOnce(bool, Option<Box<UserContext>>)>;

/// Serves the local authentication requests of the re-auth session. It shows
/// and hides the UI.
pub trait LocalAuthenticationRequestController {
    /// Shows a standalone local authentication dialog. `callback` runs when
    /// the widget closes, for example with the back button or with the right
    /// code. Returns whether the dialog could be opened: it fails when another
    /// dialog is already open.
    fn show_widget(
        &self,
        callback: LocalAuthenticationCallback,
        user_context: Option<Box<UserContext>>,
    ) -> bool;

    fn is_dialog_visible(&self) -> bool;

    fn is_pin_supported(&self) -> bool;
}

interface_singleton!(LocalAuthenticationRequestController, INSTANCE, assert);
