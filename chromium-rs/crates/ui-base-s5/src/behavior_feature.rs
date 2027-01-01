// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `extensions::behavior_feature`: names of the behavior features.

pub const ZOOM_WITHOUT_BUBBLE: &str = "zoom_without_bubble";
pub const ALLOW_USB_DEVICES_PERMISSION_INTERFACE_CLASS: &str =
    "allow_usb_devices_permission_interface_class";
pub const SIGNIN_SCREEN: &str = "signin_screen";
pub const ALLOW_SECONDARY_KIOSK_APP_ENABLED_ON_LAUNCH: &str =
    "allow_secondary_kiosk_app_enabled_on_launch";
pub const KEY_PERMISSIONS_IN_LOGIN_SCREEN: &str = "key_permissions_in_login_screen";
pub const IMPRIVATA_EXTENSION: &str = "imprivata_extension";
pub const IMPRIVATA_IN_SESSION_EXTENSION: &str = "imprivata_in_session_extension";
pub const IMPRIVATA_LOGIN_SCREEN_EXTENSION: &str = "imprivata_login_screen_extension";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_cpp() {
        assert_eq!(ZOOM_WITHOUT_BUBBLE, "zoom_without_bubble");
        assert_eq!(SIGNIN_SCREEN, "signin_screen");
        assert_eq!(
            IMPRIVATA_LOGIN_SCREEN_EXTENSION,
            "imprivata_login_screen_extension"
        );
    }
}
