// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of
//! `components/safe_browsing/core/browser/password_protection/password_reuse_detection_manager_client.h`.
//!
//! The header has only the interface. The types that it names, the log
//! manager, the password reuse manager, the password type and the matching
//! credential, are in other slices. They are associated types here, so that
//! this crate does not depend on them.
//!
//! The `OnPasswordSelected` method exists only on Android, and is not ported.

/// `PasswordReuseDetectionManagerClient`.
pub trait PasswordReuseDetectionManagerClient {
    /// `password_manager::metrics_util::PasswordType`.
    type PasswordType: Copy;
    /// `password_manager::MatchingReusedCredential`.
    type MatchingReusedCredential;
    /// `autofill::LogManager`.
    type LogManager: ?Sized;
    /// `password_manager::PasswordReuseManager`.
    type PasswordReuseManager: ?Sized;

    /// Records a Chrome Sync event that GAIA password reuse was detected.
    fn maybe_log_password_reuse_detected_event(&mut self);

    /// Returns the log manager, or `None` when there is none.
    fn get_current_log_manager(&mut self) -> Option<&mut Self::LogManager>;

    /// Returns the password reuse manager of this client, or `None`.
    fn get_password_reuse_manager(&self) -> Option<&Self::PasswordReuseManager>;

    /// Checks whether `username` matches the sync account, and the history
    /// sync datatype is enabled.
    fn is_history_sync_account_email(&mut self, username: &str) -> bool;

    /// Checks whether a password field was detected on the page.
    fn is_password_field_detected_on_page(&mut self) -> bool;

    /// Checks the Safe Browsing reputation of the page where password reuse
    /// happens. It is called when a protected password is typed on the wrong
    /// domain. It may show a warning dialog if the page looks like phishing.
    /// `username` is the user name of the reused password, without validation.
    /// `domain` is the origin of the page. `reused_password_hash` is the hash of
    /// the reused password.
    fn check_protected_password_entry(
        &mut self,
        reused_password_type: Self::PasswordType,
        username: &str,
        matching_reused_credentials: &[Self::MatchingReusedCredential],
        password_field_exists: bool,
        reused_password_hash: u64,
        domain: &str,
    );
}
