// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_change/password_change_service_interface.h`
//! and `password_change_service_interface.cc`.
//!
//! `LeakedPasswordDetails`, `LogInWithChangedPasswordOutcome` and
//! `PasswordChangeCredentialsProvider` are not ported in a crate yet. They are
//! associated types of the trait.

use chromium_base::command_line::CommandLine;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use crate::browser::password_manager_switches::PASSWORD_CHANGE_URL;

/// `PasswordChangeServiceInterface`.
pub trait PasswordChangeServiceInterface {
    /// `LeakedPasswordDetails`.
    type LeakedPasswordDetails: ?Sized;
    /// `LogInWithChangedPasswordOutcome`.
    type LogInWithChangedPasswordOutcome: Copy;
    /// `PasswordChangeCredentialsProvider`.
    type CredentialsProvider: ?Sized;

    /// Checks whether current user is eligible to use password change.
    fn is_password_change_available(&self) -> bool;

    /// Checks whether password change is supported for `details`.
    fn is_password_change_supported(
        &self,
        details: &Self::LeakedPasswordDetails,
        is_non_password_login_detected: bool,
    ) -> bool;

    /// Records the outcome of the first login attempt using a previously saved
    /// APC-password and immediately uploads it to the server.
    fn record_login_attempt_quality(
        &self,
        outcome: Self::LogInWithChangedPasswordOutcome,
        page_url: &GURL,
    );

    /// Add overridden change password URL.
    fn add_change_password_url_override(&mut self, url: &GURL);

    /// Returns the credentials provider of the active password change flow on
    /// the actor surface `actor_surface_id`, or `None` if there is no eligible
    /// executor flow.
    fn get_credentials_provider_for_actor_surface(
        &mut self,
        actor_surface_id: i32,
    ) -> Option<&mut Self::CredentialsProvider>;
}

/// `GetChangePasswordUrlOverrides()`: the comma-separated URLs of the
/// `password-change-url` switch. Empty entries are skipped and the other
/// entries keep their whitespace, as in `base::SplitStringPiece` with
/// `KEEP_WHITESPACE` and `SPLIT_WANT_NONEMPTY`.
///
/// The C++ function reads `base::CommandLine::ForCurrentProcess()`. Here the
/// caller passes that command line. As in `GetSwitchValueASCII`, a value that
/// is not ASCII gives no URLs.
pub fn get_change_password_url_overrides(command_line: &CommandLine) -> Vec<GURL> {
    let urls = command_line.switch_value(PASSWORD_CHANGE_URL);
    if !urls.is_ascii() {
        return Vec::new();
    }
    urls.split(',')
        .filter(|piece| !piece.is_empty())
        .map(gurl)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_switch_gives_no_urls() {
        let command_line = CommandLine::from_argv(["chrome"]);
        assert!(get_change_password_url_overrides(&command_line).is_empty());
    }

    #[test]
    fn non_ascii_value_gives_no_urls() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(PASSWORD_CHANGE_URL, "https://a.com/,https://b\u{e9}.com/");
        assert!(get_change_password_url_overrides(&command_line).is_empty());
    }

    #[test]
    fn splits_on_commas_and_skips_empty_entries() {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(PASSWORD_CHANGE_URL, "https://a.com/,,https://b.com/x");
        let urls = get_change_password_url_overrides(&command_line);
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0].spec(), b"https://a.com/");
        assert_eq!(urls[1].spec(), b"https://b.com/x");
    }
}
