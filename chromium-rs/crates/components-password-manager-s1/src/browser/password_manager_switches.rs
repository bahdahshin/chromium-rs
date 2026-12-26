// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_switches.h`
//! and `password_manager_switches.cc`. The Linux switches are included.

pub const PASSWORD_STORE: &str = "password-store";
pub const ENABLE_ENCRYPTION_SELECTION: &str = "enable-encryption-selection";
pub const ENABLE_SHARE_BUTTON_UNBRANDED: &str = "enable-share-button-unbranded";
pub const USER_DATA_DIR: &str = "user-data-dir";
pub const PASSWORD_CHANGE_URL: &str = "password-change-url";
pub const CHANGE_PASSWORD_TOOL_MOCK_OLD_PASSWORD: &str = "change-password-tool-mock-old-password";
pub const CHANGE_PASSWORD_TOOL_MOCK_NEW_PASSWORD: &str = "change-password-tool-mock-new-password";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_names() {
        assert_eq!(PASSWORD_STORE, "password-store");
        assert_eq!(
            ENABLE_SHARE_BUTTON_UNBRANDED,
            "enable-share-button-unbranded"
        );
    }
}
