// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/core/session.h` and `.cc`.
//!
//! The C++ `SessionId` is declared in `session_manager_types.h`, which has no
//! crate here, so the session id is a type parameter.

use components_user_manager_s1::account_id::AccountId;

/// `session_manager::Session`.
/// The C++ `Session` has a deleted copy constructor, so this type is not `Clone`.
#[derive(Debug, PartialEq)]
pub struct Session<SessionId> {
    session_id: SessionId,
    account_id: AccountId,
}

impl<SessionId: Copy> Session<SessionId> {
    /// `Session::Session(SessionId, const AccountId&)`.
    pub fn new(session_id: SessionId, account_id: AccountId) -> Self {
        Self {
            session_id,
            account_id,
        }
    }

    /// `Session::session_id()`.
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// `Session::account_id()`.
    pub fn account_id(&self) -> &AccountId {
        &self.account_id
    }
}
