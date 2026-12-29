// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/actionable_error.h`.

/// The errors that the user can act on, or that are shown in the UI. The values
/// are not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActionableError {
    /// No known errors.
    NoError = 0,
    /// An error that can't be remedied by user action.
    Inactionable = 1,
    /// Like `Inactionable`, but the error is likely temporary, so offering to
    /// save is fine.
    InactionableTemporaryError = 2,
    /// The user needs to sign in to use the password manager.
    SignInNeeded = 3,
    /// The platform keychain needs unlocking (used on Mac and Linux).
    KeychainError = 4,
    /// The user may be signed in but their trusted vault is locked.
    TrustedVaultKeyNeeded = 5,
    /// The user needs to enter a passphrase to continue.
    NeedsPassphrase = 6,
}

impl ActionableError {
    pub const MAX_VALUE: Self = Self::NeedsPassphrase;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_max() {
        assert_eq!(ActionableError::NoError as i32, 0);
        assert_eq!(ActionableError::NeedsPassphrase as i32, 6);
        assert_eq!(ActionableError::MAX_VALUE, ActionableError::NeedsPassphrase);
    }
}
