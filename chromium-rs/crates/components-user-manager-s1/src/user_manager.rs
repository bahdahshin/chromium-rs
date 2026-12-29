// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/user_manager/user_manager.h` that
//! `components/session_manager/core/session_manager.cc` calls.
//!
//! The C++ `UserManager` interface is not ported here: it needs the observer
//! lists of the users and the `PrefService` types of every user. This trait
//! has only the calls that [`crate::session_manager::SessionManager`] makes,
//! so that another crate can implement the user manager.
//!
//! An implementation must not hold a borrow of its own state while it calls
//! back into the session manager, because the session manager is called from
//! inside these methods (for example, `switch_active_user` leads to
//! `SessionManager::active_user_changed`).

use std::rc::Rc;

use crate::account_id::AccountId;
use crate::user::User;

/// The calls that the session manager makes on the user manager.
pub trait UserManager {
    /// `UserManager::SwitchActiveUser()`: makes the user the active one.
    fn switch_active_user(&self, account_id: &AccountId);

    /// `UserManager::FindUser()`: the user with `account_id`, if any.
    fn find_user(&self, account_id: &AccountId) -> Option<Rc<User>>;

    /// `UserManager::SetIsCurrentUserNew()`.
    fn set_is_current_user_new(&self, is_current_user_new: bool);

    /// `UserManager::UserLoggedIn()`: logs in the user with `username_hash`.
    fn user_logged_in(&self, account_id: &AccountId, username_hash: &str);

    /// `UserManager::GetLoggedInUsers()`: the logged-in users, in the order
    /// that they logged in.
    fn get_logged_in_users(&self) -> Vec<Rc<User>>;

    /// `UserManager::GetActiveUser()`.
    fn get_active_user(&self) -> Option<Rc<User>>;

    /// `UserManager::GetPrimaryUser()`: the first logged-in user.
    fn get_primary_user(&self) -> Option<Rc<User>>;

    /// `UserManager::OnSessionStarted()`: updates the login state.
    fn on_session_started(&self);
}
