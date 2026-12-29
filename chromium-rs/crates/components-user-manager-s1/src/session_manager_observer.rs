// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/core/session_manager_observer.h`: the
//! observer of [`crate::session_manager::SessionManager`]. Every method has an
//! empty default, as in the C++ class.

use crate::account_id::AccountId;
use crate::session::Session;
use crate::session_manager_types::UnlockType;

/// `session_manager::SessionManagerObserver`.
pub trait SessionManagerObserver {
    /// Invoked when session state is changed.
    fn on_session_state_changed(&self) {}

    /// Invoked when session creation is triggered.
    fn on_session_creation_started(&self, _account_id: &AccountId) {}

    /// Invoked when session is created. The session may not be ready to be
    /// started yet: profile creation and other steps follow.
    fn on_session_created(&self, _account_id: &AccountId) {}

    /// Invoked when the active session is switched to `session`. This is also
    /// invoked on the primary user log-in, between
    /// `on_session_creation_started` and `on_session_created`.
    fn on_active_session_switched(&self, _session: &Session) {}

    /// Invoked when a user profile is loaded.
    fn on_user_profile_loaded(&self, _account_id: &AccountId) {}

    /// Invoked when a user session is started. For a new user on the machine,
    /// this is called after the post-login steps are finished.
    fn on_user_session_started(&self, _is_primary_user: bool) {}

    /// Invoked when the login or lock WebUI is considered visible.
    fn on_login_or_lock_screen_visible(&self) {}

    /// Invoked when the user attempts to unlock the lock screen.
    fn on_unlock_screen_attempt(&self, _success: bool, _unlock_type: UnlockType) {}

    /// Invoked when the tasks that make a user session work are completed.
    fn on_user_session_start_up_task_completed(&self) {}

    /// Invoked when sign-out is requested.
    fn on_sign_out_requested(&self) {}
}
