// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/password_store_change.h`
//! and `password_store_change.cc`. No crate has the header, so the data type is
//! ported here.

use std::fmt;

use super::password_form_converters::clone_stored_credential;
use super::stored_credential::StoredCredential;

/// `InsecureCredentialsChanged`: `base::StrongAlias<class InsecureCredentialsChangedTag, bool>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InsecureCredentialsChanged(pub bool);

/// `PasswordStoreChange::Type`. Used in enums.xml, so the order must be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChangeType {
    /// A credential was added.
    Add = 0,
    /// A credential was updated.
    Update = 1,
    /// A credential was removed.
    Remove = 2,
}

impl ChangeType {
    /// `kMaxValue`.
    pub const MAX_VALUE: ChangeType = ChangeType::Remove;
}

/// `password_manager::PasswordStoreChange`: one change of the password store.
#[derive(Debug)]
pub struct PasswordStoreChange {
    change_type: ChangeType,
    credential: StoredCredential,
    password_changed: bool,
    /// Whether the change affected insecure credentials.
    insecure_credentials_changed: InsecureCredentialsChanged,
}

impl PasswordStoreChange {
    /// `PasswordStoreChange(type, credential)`.
    pub fn new(change_type: ChangeType, credential: StoredCredential) -> Self {
        Self::with_password_changed(
            change_type,
            credential,
            false,
            InsecureCredentialsChanged(false),
        )
    }

    /// `PasswordStoreChange(type, credential, password_changed, insecure_changed)`.
    pub fn with_password_changed(
        change_type: ChangeType,
        credential: StoredCredential,
        password_changed: bool,
        insecure_changed: InsecureCredentialsChanged,
    ) -> Self {
        Self {
            change_type,
            credential,
            password_changed,
            insecure_credentials_changed: insecure_changed,
        }
    }

    /// `type()`.
    pub fn change_type(&self) -> ChangeType {
        self.change_type
    }

    /// `credential()`.
    pub fn credential(&self) -> &StoredCredential {
        &self.credential
    }

    /// `password_changed()`.
    pub fn password_changed(&self) -> bool {
        self.password_changed
    }

    /// `insecure_credentials_changed()`.
    pub fn insecure_credentials_changed(&self) -> InsecureCredentialsChanged {
        self.insecure_credentials_changed
    }
}

/// `PasswordStoreChange::operator==`. It compares the fields of the credential
/// that the store reports, and not the whole credential.
impl PartialEq for PasswordStoreChange {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.credential, &other.credential);
        self.change_type == other.change_type
            && a.signon_realm == b.signon_realm
            && a.url == b.url
            && a.action == b.action
            && a.submit_element == b.submit_element
            && a.username_element == b.username_element
            && a.username_value == b.username_value
            && a.password_element == b.password_element
            && a.password_value == b.password_value
            && a.date_last_used == b.date_last_used
            && a.date_last_filled == b.date_last_filled
            && a.date_created == b.date_created
            && a.blocked_by_user == b.blocked_by_user
            && a.password_issues == b.password_issues
            && self.password_changed == other.password_changed
            && self.insecure_credentials_changed == other.insecure_credentials_changed
    }
}

impl Clone for PasswordStoreChange {
    /// The copy constructor, which copies the credential with
    /// `CloneStoredCredential`.
    fn clone(&self) -> Self {
        Self {
            change_type: self.change_type,
            credential: clone_stored_credential(&self.credential),
            password_changed: self.password_changed,
            insecure_credentials_changed: self.insecure_credentials_changed,
        }
    }
}

/// `PasswordStoreChangeList`.
pub type PasswordStoreChangeList = Vec<PasswordStoreChange>;

/// `operator<<` for the unit tests. The type prints as its number, as the
/// unscoped C++ enum does.
impl fmt::Display for PasswordStoreChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "type: {}, password change: {}, signon_realm: {}",
            self.change_type as i32, self.password_changed, self.credential.signon_realm
        )
    }
}
