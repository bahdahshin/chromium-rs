// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/leak_detection/bulk_leak_check.h`.
//!
//! `LeakDetectionInitiator` is only declared in the header. Its definition is
//! in another file, so the interface takes the initiator as a type parameter.
//! `LeakCheckCredential` derives from `base::SupportsUserData`, whose user data
//! map is not ported: nothing in the slice reads it.

use components_password_manager_s1::browser::password_string::PasswordString;

/// `password_manager::LeakCheckCredential`: a username and a password to check
/// against the leak service. It is movable, but not copyable.
#[derive(Debug)]
pub struct LeakCheckCredential {
    username: Vec<u16>,
    password: PasswordString,
}

impl LeakCheckCredential {
    /// `LeakCheckCredential(std::u16string username, PasswordString password)`.
    pub fn new(username: Vec<u16>, password: PasswordString) -> Self {
        Self { username, password }
    }

    /// `username()`.
    pub fn username(&self) -> &[u16] {
        &self.username
    }

    /// `password()`.
    pub fn password(&self) -> &PasswordString {
        &self.password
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
