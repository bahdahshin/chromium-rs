// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/password_form_classification.h`.

use crate::unique_ids::FieldGlobalId;

/// The result of classifying a form as a password form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordFormClassification {
    pub r#type: PasswordFormType,
    /// The IDs of fields of the `PasswordForm`, if they exist.
    pub username_field: Option<FieldGlobalId>,
    pub password_field: Option<FieldGlobalId>,
}

/// `PasswordFormClassification::Type`. The values are persisted to logs, so
/// they must not be renumbered or reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PasswordFormType {
    /// The form is not password-related.
    #[default]
    NoPasswordForm = 0,
    /// The form is a predicted to be a login form, i.e. it has a username and
    /// a password field.
    LoginForm = 1,
    /// The form is predicted to be a signup form, i.e. it has a username field
    /// and a new password field.
    SignupForm = 2,
    /// The form is predicted to be a change password form, i.e. it has a
    /// current password field and a new password field.
    ChangePasswordForm = 3,
    /// The form is predicted to be a reset password form, i.e. it has a new
    /// password field.
    ResetPasswordForm = 4,
    /// The form is predicted to be the username form of a username-first flow,
    /// i.e. there is only a username field.
    SingleUsernameForm = 5,
}

/// The name that the C++ gives the enum, `PasswordFormClassification::Type`.
/// Rust has no nested types in a struct, so this alias lets other crates find
/// it under that name.
pub type PasswordFormClassificationType = PasswordFormType;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_no_password_form() {
        let classification = PasswordFormClassification::default();
        assert_eq!(classification.r#type, PasswordFormType::NoPasswordForm);
        assert_eq!(classification.username_field, None);
        assert_eq!(classification.password_field, None);
    }

    #[test]
    fn type_numbers_are_the_logged_values() {
        assert_eq!(PasswordFormType::SingleUsernameForm as u8, 5);
        assert_eq!(PasswordFormType::LoginForm as u8, 1);
    }
}
