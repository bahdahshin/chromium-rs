// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/form_saver.h`.

use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;

/// `password_manager::FormSaver`: saves passwords and blocklist entries in a
/// password store. The C++ `raw_ptr<const PasswordForm>` matches are `&PasswordForm`.
pub trait FormSaver {
    /// Blocklists the origin described by `digest`. Returns the `PasswordForm`
    /// pushed to the store.
    fn blocklist(&mut self, digest: PasswordFormDigest) -> PasswordForm;

    /// Unblocklists the origin described by `digest` by deleting all the
    /// corresponding blocklisted entries.
    fn unblocklist(&mut self, digest: &PasswordFormDigest);

    /// Saves the `pending` form.
    ///
    /// `matches` are the relevant credentials for the site. After saving
    /// `pending`, these clean-up steps are performed on the credentials stored
    /// on disk that correspond to `matches` (except matches that are only
    /// grouped):
    /// - empty-username credentials with the same password are removed.
    /// - if `old_password` is provided, the old credentials with the same
    ///   username and the old password are updated to the new password.
    fn save(&mut self, pending: PasswordForm, matches: &[&PasswordForm], old_password: &[u16]);

    /// Updates the saved credential in the password store that shares the same
    /// key as the `pending` form. The handling of `matches` and `old_password`
    /// is the same as in [`FormSaver::save`].
    fn update(&mut self, pending: PasswordForm, matches: &[&PasswordForm], old_password: &[u16]);

    /// Updates the saved credential in the password store that shares the same
    /// key as the `pending` form. This does not perform the post-processing
    /// steps of [`FormSaver::save`] and [`FormSaver::update`], because it is
    /// meant to be called before the form is submitted.
    fn update_without_post_processing(&mut self, pending: PasswordForm);

    /// Updates a credential whose unique key fields (`signon_realm`, `origin`,
    /// `username_element`, `username_value`, `password_element`) changed. It
    /// takes `old_unique_key`, the old values of those fields. The other fields
    /// of `old_unique_key` are ignored. The handling of `matches` and
    /// `old_password` is the same as in [`FormSaver::save`].
    fn update_replace(
        &mut self,
        pending: PasswordForm,
        matches: &[&PasswordForm],
        old_password: &[u16],
        old_unique_key: &PasswordForm,
    );

    /// Removes `form` from the password store.
    fn remove(&mut self, form: &PasswordForm);

    /// Creates a new `FormSaver` with the same state as `self`. This is
    /// `Clone()` in C++, renamed because Rust's `Clone` trait has the same name.
    fn clone_saver(&mut self) -> Box<dyn FormSaver>;
}
