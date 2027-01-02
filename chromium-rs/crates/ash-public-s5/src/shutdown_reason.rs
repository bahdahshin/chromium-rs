// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/shutdown_reason.h`: why the device shuts down.

/// `ash::ShutdownReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownReason {
    /// User pressed the (physical) power button.
    PowerButton,
    /// User pressed the login screen shut down button.
    LoginShutDownButton,
    /// User pressed the tray shut down button.
    TrayShutDownButton,
    /// ARC power button is invoked.
    ArcPowerButton,
    /// Power menu debug accelerator (DEBUG_TOGGLE_POWER_BUTTON_MENU) is pressed.
    DebugAccelerator,
}

/// `ash::ShutdownReasonToString`.
pub fn shutdown_reason_to_string(reason: ShutdownReason) -> &'static str {
    match reason {
        ShutdownReason::PowerButton => "power button",
        ShutdownReason::LoginShutDownButton => "login shut down button",
        ShutdownReason::TrayShutDownButton => "tray shut down button",
        ShutdownReason::ArcPowerButton => "arc power button",
        ShutdownReason::DebugAccelerator => "debug accelerator",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_have_their_strings() {
        assert_eq!(
            shutdown_reason_to_string(ShutdownReason::PowerButton),
            "power button"
        );
        assert_eq!(
            shutdown_reason_to_string(ShutdownReason::LoginShutDownButton),
            "login shut down button"
        );
        assert_eq!(
            shutdown_reason_to_string(ShutdownReason::TrayShutDownButton),
            "tray shut down button"
        );
        assert_eq!(
            shutdown_reason_to_string(ShutdownReason::ArcPowerButton),
            "arc power button"
        );
        assert_eq!(
            shutdown_reason_to_string(ShutdownReason::DebugAccelerator),
            "debug accelerator"
        );
    }
}
