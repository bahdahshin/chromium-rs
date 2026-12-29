// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/stub_credentials_filter.{h,cc}`.

use components_autofill_s6::components::password_manager::core::browser::credentials_filter::CredentialsFilter;

/// `password_manager::StubCredentialsFilter`: a filter that saves every form
/// and never saves password hashes. `Form` is the `PasswordForm` type, which
/// is not ported in any crate yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct StubCredentialsFilter;

impl StubCredentialsFilter {
    /// `StubCredentialsFilter()`.
    pub fn new() -> Self {
        Self
    }
}

impl<Form: ?Sized> CredentialsFilter<Form> for StubCredentialsFilter {
    fn should_save(&self, _form: &Form) -> bool {
        true
    }

    fn should_save_gaia_password_hash(&self, _form: &Form) -> bool {
        false
    }

    fn should_save_enterprise_password_hash(&self, _form: &Form) -> bool {
        false
    }

    fn is_sync_account_email(&self, _username: &str) -> bool {
        false
    }
}
