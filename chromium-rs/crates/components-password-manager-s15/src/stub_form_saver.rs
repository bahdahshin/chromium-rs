// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/stub_form_saver.cc`.

use components_password_manager_s4::browser::password_form::PasswordForm;
use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;
use components_password_manager_s5::form_saver::FormSaver;

/// `password_manager::StubFormSaver`: a `FormSaver` that does nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct StubFormSaver;

impl FormSaver for StubFormSaver {
    fn blocklist(&mut self, _digest: PasswordFormDigest) -> PasswordForm {
        PasswordForm::default()
    }

    fn unblocklist(&mut self, _digest: &PasswordFormDigest) {}

    fn save(&mut self, _pending: PasswordForm, _matches: &[&PasswordForm], _old_password: &[u16]) {}

    fn update(
        &mut self,
        _pending: PasswordForm,
        _matches: &[&PasswordForm],
        _old_password: &[u16],
    ) {
    }

    fn update_without_post_processing(&mut self, _pending: PasswordForm) {}

    fn update_replace(
        &mut self,
        _pending: PasswordForm,
        _matches: &[&PasswordForm],
        _old_password: &[u16],
        _old_unique_key: &PasswordForm,
    ) {
    }

    fn remove(&mut self, _form: &PasswordForm) {}

    /// `StubFormSaver::Clone()` returns `nullptr` in C++. The trait returns a
    /// `Box`, which cannot be null, so this returns another stub with the same
    /// (empty) state.
    fn clone_saver(&mut self) -> Box<dyn FormSaver> {
        Box::new(StubFormSaver)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocklist_returns_default_form() {
        let mut saver = StubFormSaver;
        let digest = PasswordFormDigest::default();
        assert_eq!(saver.blocklist(digest), PasswordForm::default());
    }
}
