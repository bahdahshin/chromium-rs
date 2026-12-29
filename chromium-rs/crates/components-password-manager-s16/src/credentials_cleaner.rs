// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/credentials_cleaner.h/.cc`.

use components_password_manager_s4::browser::password_form::PasswordForm;

/// Receives the completion of a clean-up started with
/// [`CredentialsCleaner::start_cleaning`].
pub trait CredentialsCleanerObserver {
    /// Notifies the observer that the clean-up is completed.
    fn cleaning_completed(&self);
}

/// A clean-up task for the stored credentials.
pub trait CredentialsCleaner {
    /// Returns whether the clean-up needs to be executed. For example, this
    /// might return false, if the clean-up only needs to happen once and has
    /// been executed in the past.
    fn needs_cleaning(&self) -> bool;

    /// Starts the clean-up. Should be called only once in the lifetime of this
    /// object. The clean-up may consist of asynchronous tasks, so returning
    /// does not mean the clean-up is complete. `observer` is notified when it
    /// is.
    fn start_cleaning(&self, observer: std::rc::Weak<dyn CredentialsCleanerObserver>);
}

/// Removes the credentials whose signon realm does not have an HTTP or HTTPS
/// scheme. This filters out Android and federated credentials.
///
/// `CredentialsCleaner::RemoveNonHTTPOrHTTPSForms`.
pub fn remove_non_http_or_https_forms(mut forms: Vec<PasswordForm>) -> Vec<PasswordForm> {
    forms.retain(|form| url_parse_s1::gurl(&form.signon_realm).scheme_is_http_or_https());
    forms
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(signon_realm: &str) -> PasswordForm {
        PasswordForm {
            signon_realm: signon_realm.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn removes_non_http_or_https_forms() {
        let http_form = form("http://example.com");
        let https_form = form("https://example.com");
        let federated_form = form("federation://example.com/google.com");
        let android_form = form("android://hash@com.example.beta.android");
        let basic_auth_form =
            form("https://example.com/`My` |Realm| %With% <Special> {Chars}\r\t\n\x01");
        assert!(url_parse_s1::gurl(&basic_auth_form.signon_realm).is_valid());
        let basic_auth_form_with_null_character = form("http://example.com/valid\0Realm");
        assert!(url_parse_s1::gurl(&basic_auth_form_with_null_character.signon_realm).is_valid());
        let invalid_basic_auth_form = form("http://example[invalid].com/");
        assert!(!url_parse_s1::gurl(&invalid_basic_auth_form.signon_realm).is_valid());
        let another_invalid_form = form("http://");
        assert!(!url_parse_s1::gurl(&another_invalid_form.signon_realm).is_valid());

        let forms = vec![
            http_form.clone(),
            https_form.clone(),
            federated_form,
            android_form,
            basic_auth_form.clone(),
            basic_auth_form_with_null_character.clone(),
            invalid_basic_auth_form.clone(),
            another_invalid_form.clone(),
        ];
        // Only the federated and Android forms are removed.
        assert_eq!(
            remove_non_http_or_https_forms(forms),
            vec![
                http_form,
                https_form,
                basic_auth_form,
                basic_auth_form_with_null_character,
                invalid_basic_auth_form,
                another_invalid_form,
            ]
        );
    }
}
