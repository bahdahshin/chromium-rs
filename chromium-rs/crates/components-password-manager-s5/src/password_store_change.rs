// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_store/
//! password_store_change.{h,cc}`.
//!
//! The type and its code were ported with the other password store types, in
//! `components-password-manager-s4`. This module gives the C++ members and
//! constructors their names in this slice, and calls the code of that crate.

use components_password_manager_s4::browser::password_store::password_store_change::{
    ChangeType, InsecureCredentialsChanged, PasswordStoreChange,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;

/// `PasswordStoreChange(Type type, StoredCredential credential)`.
pub fn new(change_type: ChangeType, credential: StoredCredential) -> PasswordStoreChange {
    PasswordStoreChange::new(change_type, credential)
}

/// `PasswordStoreChange(Type type, StoredCredential credential, bool password_changed,
/// InsecureCredentialsChanged insecure_changed)`.
pub fn with_password_changed(
    change_type: ChangeType,
    credential: StoredCredential,
    password_changed: bool,
    insecure_changed: InsecureCredentialsChanged,
) -> PasswordStoreChange {
    PasswordStoreChange::with_password_changed(
        change_type,
        credential,
        password_changed,
        insecure_changed,
    )
}

/// `PasswordStoreChange::type()`.
pub fn change_type(change: &PasswordStoreChange) -> ChangeType {
    change.change_type()
}

/// `PasswordStoreChange::credential()`.
pub fn credential(change: &PasswordStoreChange) -> &StoredCredential {
    change.credential()
}

/// `PasswordStoreChange::password_changed()`.
pub fn password_changed(change: &PasswordStoreChange) -> bool {
    change.password_changed()
}

/// `PasswordStoreChange::insecure_credentials_changed()`.
pub fn insecure_credentials_changed(change: &PasswordStoreChange) -> InsecureCredentialsChanged {
    change.insecure_credentials_changed()
}
