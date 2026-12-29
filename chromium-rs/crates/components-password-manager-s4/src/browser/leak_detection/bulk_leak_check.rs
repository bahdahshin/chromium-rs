// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check.h`.
//!
//! `LeakDetectionInitiator` is only declared in the header. Its definition is
//! in another file, so the interface takes the initiator as a type parameter.
//! `LeakCheckCredential` derives from `base::SupportsUserData`. Of that class,
//! only `SetUserData` and `GetUserData` are here. The key is a string instead of
//! an address.

use std::any::Any;
use std::collections::BTreeMap;

use components_password_manager_s1::browser::password_string::PasswordString;

/// `password_manager::LeakCheckCredential`: a username and a password to check
/// against the leak service. It is movable, but not copyable.
/// The caller can attach any data to it.
#[derive(Debug)]
pub struct LeakCheckCredential {
    username: Vec<u16>,
    password: PasswordString,
    user_data: BTreeMap<&'static str, Box<dyn Any>>,
}

impl LeakCheckCredential {
    /// `LeakCheckCredential(std::u16string username, PasswordString password)`.
    pub fn new(username: Vec<u16>, password: PasswordString) -> Self {
        Self {
            username,
            password,
            user_data: BTreeMap::new(),
        }
    }

    /// `username()`.
    pub fn username(&self) -> &[u16] {
        &self.username
    }

    /// `password()`.
    pub fn password(&self) -> &PasswordString {
        &self.password
    }

    /// `SetUserData`: attaches `data` under `key`, in place of earlier data.
    pub fn set_user_data(&mut self, key: &'static str, data: Box<dyn Any>) {
        self.user_data.insert(key, data);
    }

    /// `GetUserData`: the data under `key`, if there is any.
    pub fn get_user_data(&self, key: &str) -> Option<&dyn Any> {
        self.user_data.get(key).map(Box::as_ref)
    }
}

/// `password_manager::BulkLeakCheck`: checks many credentials against the leak
/// service. It is neither copyable nor movable in C++, so an implementation is
/// held as a `Box`.
pub trait BulkLeakCheck<Initiator> {
    /// Appends `credentials` to the list of the credentials to check, and starts
    /// the pipeline if it is needed. The caller removes duplicates if it wants
    /// the check to be efficient.
    fn check_credentials(&mut self, initiator: Initiator, credentials: Vec<LeakCheckCredential>);

    /// Returns the number of credentials that are still pending.
    fn get_pending_checks_count(&self) -> usize;
}
