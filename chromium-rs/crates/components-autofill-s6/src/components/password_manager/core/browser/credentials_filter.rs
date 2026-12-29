// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credentials_filter.h`.
//!
//! `PasswordForm` is not ported in any crate yet, so the filter takes it as the
//! type parameter `Form`.

/// `CredentialsFilter`: decides what may be saved.
pub trait CredentialsFilter<Form: ?Sized> {
    /// Should `form` be offered to be saved? This only refers to *saving*:
    /// *updating* an already stored credential should still be allowed even if
    /// this returns false.
    fn should_save(&self, form: &Form) -> bool;

    /// Returns true if the hash of the password in `form` should be saved for
    /// Gaia password reuse checking.
    fn should_save_gaia_password_hash(&self, form: &Form) -> bool;

    /// Returns true if the hash of the password in `form` should be saved for
    /// enterprise password reuse checking.
    fn should_save_enterprise_password_hash(&self, form: &Form) -> bool;

    /// If `username` matches the Chrome sync account email. For an incognito
    /// profile, it matches `username` against the sync account email used in its
    /// original profile.
    fn is_sync_account_email(&self, username: &str) -> bool;
}
