// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/core/session.h` and `session.cc`: one user
//! session, identified by a session id and by the account of its user.

use crate::account_id::AccountId;
use crate::session_manager_types::SessionId;

/// `session_manager::Session`.
#[derive(Clone, Debug)]
pub struct Session {
    session_id: SessionId,
    // Still the account id, as in the C++: the user is not part of this crate's
    // session type.
    account_id: AccountId,
}

impl Session {
    /// `Session::Session(session_id, account_id)`.
    pub fn new(session_id: SessionId, account_id: &AccountId) -> Session {
        Session {
            session_id,
            account_id: account_id.clone(),
        }
    }

    /// `Session::session_id()`: the ID of this session.
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// `Session::account_id()`: the account of the user of this session.
    pub fn account_id(&self) -> &AccountId {
        &self.account_id
    }
}
