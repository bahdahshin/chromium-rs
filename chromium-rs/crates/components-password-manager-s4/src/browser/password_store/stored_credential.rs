// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/stored_credential.h`
//! and `stored_credential.cc`.
//!
//! `base::Time::Now()` is replaced by a [`Clock`] argument. The C++ copy
//! constructor is deleted, so [`StoredCredential`] is not `Clone`.

use std::collections::BTreeMap;

use chromium_base::time::{Clock, Time};
use components_autofill_s8::form_data::FormData;
use components_password_manager_s1::browser::password_store::password_store_backend_error::PasswordStoreBackendError;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_signin_s1::gaia_id_hash::GaiaIdHash;
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

use crate::affiliations::match_type::MatchType;
use crate::browser::password_form::{
    to_u16, AlternativeElementVector, FormPrimaryKey, GenerationUploadStatus, InsecureType,
    InsecurityMetadata, PasswordNote, Scheme, Store, Type, PASSWORD_CHANGE_BACKUP_NOTE_NAME,
};

/// `password_manager::StoredCredential`: a credential as the password store
/// holds it.
#[derive(Debug, Default, PartialEq)]
pub struct StoredCredential {
    // Identification & URLs
    /// The primary key of the record in the database.
    pub primary_key: Option<FormPrimaryKey>,
    /// The scheme of the credential.
    pub scheme: Scheme,
    /// The signon realm, which is the primary key for the lookups.
    pub signon_realm: String,
    /// The URL of the form.
    pub url: GURL,
    /// The action target of the form.
    pub action: GURL,
    /// The origin of the identity provider used for federated login.
    pub federation_origin: SchemeHostPort,
    /// The change password URL of the website.
    pub change_password_url: GURL,

    // Elements
    /// The name of the submit button.
    pub submit_element: Vec<u16>,
    /// The name of the username input element.
    pub username_element: Vec<u16>,
    /// The name of the password input element.
    pub password_element: Vec<u16>,

    // Values
    /// The username value.
    pub username_value: Vec<u16>,
    /// The password.
    pub password_value: PasswordString,
    /// The possible username values.
    pub all_alternative_usernames: AlternativeElementVector,

    // Timestamps
    /// When the credential was saved.
    pub date_created: Time,
    /// When the credential was last used to log in.
    pub date_last_used: Time,
    /// When the credential was last filled.
    pub date_last_filled: Time,
    /// When the password was last changed.
    pub date_password_modified: Time,
    /// When the credential was received through password sharing.
    pub date_received: Time,

    // Metadata
    /// Whether the user opted to never remember passwords for this form.
    pub blocked_by_user: bool,
    /// The form type.
    pub r#type: Type,
    /// The number of times the credential was used in an HTML form.
    pub times_used_in_html_form: i32,
    /// The web realm affiliated with the Android application.
    pub affiliated_web_realm: String,
    /// The user friendly name to show in the UI.
    pub display_name: Vec<u16>,
    /// The URL of the credential's icon.
    pub icon_url: GURL,
    /// The display name of the Android application.
    pub app_display_name: String,
    /// The icon URL of the Android application.
    pub app_icon_url: GURL,
    /// Email address of the last sync account this password was associated with.
    pub previously_associated_sync_account_email: String,
    /// The match type, if the credential was requested with `GetLogins()`.
    pub match_type: Option<MatchType>,
    /// If true, Chrome will not return this credential without user interaction.
    pub skip_zero_click: bool,
    /// What information has been sent to the Autofill server about the form.
    pub generation_upload_status: GenerationUploadStatus,

    // Storage Specifics
    /// The stores that hold the credential.
    pub in_store: Store,
    /// Hashes of the Gaia IDs of the users who do not want to move this password.
    pub moving_blocked_for_list: Vec<GaiaIdHash>,
    /// The insecurity types of the credential, with their metadata.
    pub password_issues: BTreeMap<InsecureType, InsecurityMetadata>,
    /// The notes attached to the credential.
    pub notes: Vec<PasswordNote>,

    // Form Data
    /// The Autofill representation of the form.
    pub form_data: FormData,

    // iOS Specific
    /// The keychain identifier, on iOS.
    pub keychain_identifier: String,

    // Shared Password Metadata
    /// The sender email of a shared credential.
    pub sender_email: Vec<u16>,
    /// The sender name of a shared credential.
    pub sender_name: Vec<u16>,
    /// Whether the user has been notified about the shared credential.
    pub sharing_notification_displayed: bool,
    /// The URL of the profile image of the sender.
    pub sender_profile_image_url: GURL,

    // Actor Login
    /// Whether the actor login was approved.
    pub actor_login_approved: bool,
}

/// `StoredCredentialUniqueKey(f)`: (signon_realm, url, username_element,
/// username_value, password_element).
pub type StoredCredentialUniqueKey<'a> = (&'a str, &'a GURL, &'a [u16], &'a [u16], &'a [u16]);

/// `StoredCredentialUniqueKey(f)`.
pub fn stored_credential_unique_key(cred: &StoredCredential) -> StoredCredentialUniqueKey<'_> {
    (
        cred.signon_realm.as_str(),
        &cred.url,
        cred.username_element.as_slice(),
        cred.username_value.as_slice(),
        cred.password_element.as_slice(),
    )
}

/// `AreStoredCredentialUniqueKeysEqual(left, right)`.
pub fn are_stored_credential_unique_keys_equal(
    left: &StoredCredential,
    right: &StoredCredential,
) -> bool {
    stored_credential_unique_key(left) == stored_credential_unique_key(right)
}

/// `BackendLoginsOrErrorReply`: the callback that gets the logins or an error.
pub type BackendLoginsOrErrorReply =
    Box<dyn FnOnce(Result<Vec<StoredCredential>, PasswordStoreBackendError>)>;

impl StoredCredential {
    /// `IsUsingAccountStore()`.
    pub fn is_using_account_store(&self) -> bool {
        (self.in_store & Store::ACCOUNT_STORE) != Store::NOT_SET
    }

    /// `IsUsingProfileStore()`.
    pub fn is_using_profile_store(&self) -> bool {
        (self.in_store & Store::PROFILE_STORE) != Store::NOT_SET
    }

    /// `GetPasswordBackup()`: the value of the first password change backup note,
    /// if it is not empty.
    pub fn get_password_backup(&self) -> Option<Vec<u16>> {
        let name = to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME);
        self.notes
            .iter()
            .find(|note| note.unique_display_name == name)
            .and_then(|note| (!note.value.is_empty()).then(|| note.value.clone()))
    }

    /// `GetPasswordBackupDateCreated()`: the creation date of the first password
    /// change backup note, if its value is not empty.
    pub fn get_password_backup_date_created(&self) -> Option<Time> {
        let name = to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME);
        self.notes
            .iter()
            .find(|note| note.unique_display_name == name)
            .and_then(|note| (!note.value.is_empty()).then_some(note.date_created))
    }

    /// `GetPasswordNote()`: the value of the note with an empty
    /// `unique_display_name`, or an empty string.
    pub fn get_password_note(&self) -> Vec<u16> {
        self.notes
            .iter()
            .find(|note| note.unique_display_name.is_empty())
            .map(|note| note.value.clone())
            .unwrap_or_default()
    }

    /// `SetPasswordNote(new_note_value)`. `clock` gives the time for a new note,
    /// or for a note that was empty.
    pub fn set_password_note(&mut self, new_note_value: &[u16], clock: &dyn Clock) {
        match self
            .notes
            .iter_mut()
            .find(|note| note.unique_display_name.is_empty())
        {
            None => self.notes.push(PasswordNote::new(
                Vec::new(),
                new_note_value.to_vec(),
                clock.now(),
                false,
            )),
            Some(note) => {
                if note.value.is_empty() {
                    note.date_created = clock.now();
                }
                note.value = new_note_value.to_vec();
            }
        }
    }

    /// `DeletePasswordBackupNote()`: removes every password change backup note.
    pub fn delete_password_backup_note(&mut self) {
        let name = to_u16(PASSWORD_CHANGE_BACKUP_NOTE_NAME);
        self.notes.retain(|note| note.unique_display_name != name);
    }
}
