// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_change/password_change_credentials_provider.h`.
//!
//! The class is an interface. `PasswordFormManager` has no crate yet, so the
//! trait takes it as an associated type.

use components_password_manager_s1::browser::password_string::PasswordString;

/// `PasswordChangeCredentialsProvider::Error`: why a password could not be
/// provided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No password change flow is running which could provide the password.
    NoPasswordChangeFlow,
    /// The new password could not be generated.
    GenerationFailed,
}

/// `PasswordChangeCredentialsProvider`: supplies the old and the new password
/// of a password change flow.
pub trait PasswordChangeCredentialsProvider {
    /// `PasswordFormManager`: the manager of the change password form.
    type FormManager;

    /// `GetOldPassword()`: the current password, which is being changed. An
    /// error when it is not available.
    fn get_old_password(&self) -> Result<PasswordString, Error>;

    /// `GetNewPassword(form_manager)`: the new password that should replace the
    /// old one. When it does not exist yet, it is generated for the change
    /// password form that `form_manager` observed, following its crowdsourced
    /// password requirements, and saved as a backup of the credential being
    /// changed. When `form_manager` is `None`, only an existing password is
    /// returned. The returned password is never empty. An error is returned
    /// when no new password could be provided.
    fn get_new_password(
        &mut self,
        form_manager: Option<&mut Self::FormManager>,
    ) -> Result<PasswordString, Error>;
}
