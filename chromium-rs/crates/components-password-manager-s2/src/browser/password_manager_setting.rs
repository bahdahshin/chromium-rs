// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_setting.h`.

/// `PasswordManagerSetting`: the settings that the password manager reads
/// through [`crate::browser::password_manager_settings_service`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordManagerSetting {
    /// Whether the password manager offers password saving.
    OfferToSavePasswords = 0,
    /// Whether the password manager may sign users in automatically with their
    /// saved passwords on sites that support this.
    AutoSignIn = 1,
    /// Whether biometric re-authentication is required before password
    /// filling.
    BiometricReauthBeforePwdFilling = 2,
}

impl PasswordManagerSetting {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BiometricReauthBeforePwdFilling;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(PasswordManagerSetting::OfferToSavePasswords as i32, 0);
        assert_eq!(PasswordManagerSetting::AutoSignIn as i32, 1);
        assert_eq!(PasswordManagerSetting::MAX_VALUE as i32, 2);
    }
}
