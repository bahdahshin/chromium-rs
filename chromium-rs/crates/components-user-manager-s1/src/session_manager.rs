// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/session_manager/core/session_manager.h` and `session_manager.cc`:
//! the user sessions of the device, their active session and their state.
//!
//! The C++ class is a process-wide singleton that is set in its constructor.
//! Here [`SessionManager::new`] returns an `Rc`, and a thread-local `Weak`
//! holds the instance that [`SessionManager::get`] returns. The methods take
//! `&self`, and the state is in `Cell`s and `RefCell`s, because the user
//! manager calls back into the session manager while the session manager
//! calls the user manager.
//!
//! The C++ class observes the `UserManager::Observer` and
//! `UserSessionStateObserver`. Here the user manager calls
//! [`SessionManager::on_user_profile_created`] and
//! [`SessionManager::active_user_changed`] itself.
//!
//! `NotifyNetworkErrorScreenShown()` is declared in the C++ header but is not
//! defined anywhere in the source tree, so it is not ported.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;

use crate::account_id::AccountId;
use crate::session::Session;
use crate::session_manager_delegate::SessionManagerDelegate;
use crate::session_manager_observer::SessionManagerObserver;
use crate::session_manager_types::{SessionId, SessionState, UnlockType};
use crate::user::User;
use crate::user_manager::UserManager;

/// The primary session, the first user session, has this id.
const PRIMARY_SESSION_ID: SessionId = 1;

thread_local! {
    /// `SessionManager::instance`: the session manager of this thread. It does
    /// not own the instance.
    static INSTANCE: RefCell<Weak<SessionManager>> = const { RefCell::new(Weak::new()) };
}

/// `session_manager::SessionManager`.
pub struct SessionManager {
    delegate: Box<dyn SessionManagerDelegate>,
    // The C++ pointer is not owned. Here the user manager is held strongly.
    user_manager: RefCell<Option<Rc<dyn UserManager>>>,
    session_state: Cell<SessionState>,
    // ID of the user just added to the session that needs to be activated as
    // soon as the user's profile is loaded. Empty when there is none.
    pending_active_account_id: RefCell<AccountId>,
    // True if `session_started` has been called.
    session_started: Cell<bool>,
    // True if `handle_user_session_start_up_task_completed` has been called.
    user_session_start_up_task_completed: Cell<bool>,
    // True if `notify_login_or_lock_screen_visible` has been called.
    login_or_lock_screen_shown_for_test: Cell<bool>,
    // ID assigned to the next session.
    next_id: Cell<SessionId>,
    // Keeps track of user sessions.
    sessions: RefCell<Vec<Rc<Session>>>,
    observers: ObserverList<dyn SessionManagerObserver>,
}

impl SessionManager {
    /// `SessionManager::SessionManager(delegate)`: makes the instance of this
    /// thread.
    ///
    /// # Panics
    ///
    /// Debug builds panic if another instance is already set (`DCHECK`).
    pub fn new(delegate: Box<dyn SessionManagerDelegate>) -> Rc<SessionManager> {
        debug_assert!(Self::get().is_none());
        let session_manager = Rc::new(SessionManager {
            delegate,
            user_manager: RefCell::new(None),
            session_state: Cell::new(SessionState::Unknown),
            pending_active_account_id: RefCell::new(AccountId::default()),
            session_started: Cell::new(false),
            user_session_start_up_task_completed: Cell::new(false),
            login_or_lock_screen_shown_for_test: Cell::new(false),
            next_id: Cell::new(PRIMARY_SESSION_ID),
            sessions: RefCell::new(Vec::new()),
            observers: ObserverList::default(),
        });
        Self::set_instance(Rc::downgrade(&session_manager));
        session_manager
    }

    /// `SessionManager::Get()`: the current instance, or `None` if there is no
    /// instance yet.
    pub fn get() -> Option<Rc<SessionManager>> {
        INSTANCE.with(|instance| instance.borrow().upgrade())
    }

    /// `SessionManager::SetSessionState()`.
    pub fn set_session_state(&self, state: SessionState) {
        if self.session_state.get() == state {
            return;
        }
        self.session_state.set(state);
        self.observers
            .notify(|observer| observer.on_session_state_changed());
    }

    /// `SessionManager::CreateSession()`: creates the session of the user. A
    /// secondary user becomes active once its profile is created, unless
    /// `has_active_session` is set (crash recovery of the secondary users).
    pub fn create_session(
        &self,
        user_account_id: &AccountId,
        username_hash: &str,
        new_user: bool,
        has_active_session: bool,
    ) {
        // For secondary user log-in in common cases, the active session is
        // switched after the user's profile is created, so that the data that
        // the UI needs, such as the wallpaper, is ready on activation. For
        // crash recovery, every user is switched to only once all sessions are
        // created, so they are not switched here.
        if !has_active_session && !self.sessions.borrow().is_empty() {
            *self.pending_active_account_id.borrow_mut() = user_account_id.clone();
        }
        self.create_session_internal(user_account_id, username_hash, new_user);
    }

    /// `SessionManager::SwitchActiveSession()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no user manager, or no session for `account_id`
    /// (`CHECK`).
    pub fn switch_active_session(&self, account_id: &AccountId) {
        let user_manager = self.require_user_manager();
        assert!(self.has_session_for_account_id(account_id));
        user_manager.switch_active_user(account_id);
    }

    /// `SessionManager::RequestSignOut()`.
    pub fn request_sign_out(&self) {
        self.delegate.request_sign_out();
        self.observers
            .notify(|observer| observer.on_sign_out_requested());
    }

    /// `SessionManager::RequestRestart()`.
    pub fn request_restart(&self) {
        self.delegate.request_restart();
    }

    /// `SessionManager::OnUserManagerCreated()`: sets the user manager.
    pub fn on_user_manager_created(&self, user_manager: Rc<dyn UserManager>) {
        *self.user_manager.borrow_mut() = Some(user_manager);
    }

    /// `SessionManager::IsSessionStarted()`.
    pub fn is_session_started(&self) -> bool {
        self.session_started.get()
    }

    /// `SessionManager::IsUserSessionStartUpTaskCompleted()`.
    pub fn is_user_session_start_up_task_completed(&self) -> bool {
        self.user_session_start_up_task_completed.get()
    }

    /// `SessionManager::SessionStarted()`: the browser session is started.
    ///
    /// # Panics
    ///
    /// Panics if there is no user manager.
    pub fn session_started(&self) {
        self.session_started.set(true);
        let is_primary = self.sessions.borrow().len() == 1;
        self.observers
            .notify(|observer| observer.on_user_session_started(is_primary));
        self.set_session_state(SessionState::Active);
        // Notifies the user manager so that it can update the login state.
        self.require_user_manager().on_session_started();
    }

    /// `SessionManager::HasSessionForAccountId()`.
    pub fn has_session_for_account_id(&self, account_id: &AccountId) -> bool {
        self.find_session(account_id).is_some()
    }

    /// `SessionManager::FindSession()`: the session of `account_id`, if any.
    pub fn find_session(&self, account_id: &AccountId) -> Option<Rc<Session>> {
        self.sessions
            .borrow()
            .iter()
            .find(|session| session.account_id() == account_id)
            .cloned()
    }

    /// `SessionManager::GetActiveSession()`: the session of the active user.
    ///
    /// # Panics
    ///
    /// Panics if there is no user manager.
    pub fn get_active_session(&self) -> Option<Rc<Session>> {
        let user_manager = self.require_user_manager();
        let active_user = user_manager.get_active_user()?;
        self.find_session(active_user.get_account_id())
    }

    /// `SessionManager::GetPrimarySession()`: the first session, or `None`
    /// before the user logs in.
    ///
    /// # Panics
    ///
    /// Panics if the user manager and the sessions disagree about the primary
    /// user (`CHECK`).
    pub fn get_primary_session(&self) -> Option<Rc<Session>> {
        let user_manager = self.require_user_manager();
        let primary_user = user_manager.get_primary_user();
        let sessions = self.sessions.borrow();
        assert_eq!(primary_user.is_some(), !sessions.is_empty());
        let primary_session = sessions.first()?;
        let Some(primary_user) = primary_user else {
            panic!("the primary session has no primary user");
        };
        assert_eq!(primary_user.get_account_id(), primary_session.account_id());
        Some(Rc::clone(primary_session))
    }

    /// `SessionManager::IsInSecondaryLoginScreen()`.
    pub fn is_in_secondary_login_screen(&self) -> bool {
        self.session_state.get() == SessionState::LoginSecondary
    }

    /// `SessionManager::IsScreenLocked()`.
    pub fn is_screen_locked(&self) -> bool {
        self.session_state.get() == SessionState::Locked
    }

    /// `SessionManager::IsUserSessionBlocked()`.
    pub fn is_user_session_blocked(&self) -> bool {
        self.session_state.get() != SessionState::Active
    }

    /// `SessionManager::AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn SessionManagerObserver>) {
        self.observers.add(observer);
    }

    /// `SessionManager::RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn SessionManagerObserver>) {
        self.observers.remove(observer);
    }

    /// `SessionManager::HandleUserSessionStartUpTaskCompleted()`.
    ///
    /// # Panics
    ///
    /// Panics if it is called twice (`CHECK`).
    pub fn handle_user_session_start_up_task_completed(&self) {
        // This method must not be called twice.
        assert!(!self.user_session_start_up_task_completed.get());
        self.user_session_start_up_task_completed.set(true);
        self.observers.notify(|observer| {
            observer.on_user_session_start_up_task_completed();
        });
    }

    /// `SessionManager::OnUserProfileCreated()`: the user manager calls this
    /// when the profile of `user` is created. A pending secondary session
    /// becomes the active one.
    ///
    /// The C++ notes that "profile created" happens in two steps, and that this
    /// is the first one.
    ///
    /// # Panics
    ///
    /// Panics if there is no user manager and a session is pending.
    pub fn on_user_profile_created(&self, _user: &User) {
        let pending = std::mem::take(&mut *self.pending_active_account_id.borrow_mut());
        if pending.is_valid() {
            self.require_user_manager().switch_active_user(&pending);
        }
    }

    /// `SessionManager::ActiveUserChanged()`: the user manager calls this when
    /// the active user changes.
    ///
    /// # Panics
    ///
    /// Panics if the user has no session (`CHECK_DEREF`).
    pub fn active_user_changed(&self, active_user: &User) {
        let session = self
            .find_session(active_user.get_account_id())
            .expect("the active user has no session");
        self.observers
            .notify(|observer| observer.on_active_session_switched(&session));
    }

    /// `SessionManager::NotifyUserProfileLoaded()`.
    pub fn notify_user_profile_loaded(&self, account_id: &AccountId) {
        self.observers
            .notify(|observer| observer.on_user_profile_loaded(account_id));
    }

    /// `SessionManager::NotifyLoginOrLockScreenVisible()`.
    pub fn notify_login_or_lock_screen_visible(&self) {
        self.login_or_lock_screen_shown_for_test.set(true);
        self.observers
            .notify(|observer| observer.on_login_or_lock_screen_visible());
    }

    /// `SessionManager::NotifyUnlockAttempt()`.
    pub fn notify_unlock_attempt(&self, success: bool, unlock_type: UnlockType) {
        self.observers
            .notify(|observer| observer.on_unlock_screen_attempt(success, unlock_type));
    }

    /// `SessionManager::session_state()`.
    pub fn session_state(&self) -> SessionState {
        self.session_state.get()
    }

    /// `SessionManager::sessions()`. The borrow must end before any call that
    /// may create or remove a session.
    pub fn sessions(&self) -> Ref<'_, Vec<Rc<Session>>> {
        self.sessions.borrow()
    }

    /// `SessionManager::login_or_lock_screen_shown_for_test()`.
    pub fn login_or_lock_screen_shown_for_test(&self) -> bool {
        self.login_or_lock_screen_shown_for_test.get()
    }

    /// `SessionManager::user_manager()`: the user manager, if it is set.
    pub fn user_manager(&self) -> Option<Rc<dyn UserManager>> {
        self.user_manager.borrow().clone()
    }

    /// `SessionManager::SetInstance()`.
    fn set_instance(session_manager: Weak<SessionManager>) {
        INSTANCE.with(|instance| *instance.borrow_mut() = session_manager);
    }

    /// The user manager, which the C++ `CHECK`s or dereferences.
    ///
    /// # Panics
    ///
    /// Panics if the user manager is not set (`CHECK`).
    fn require_user_manager(&self) -> Rc<dyn UserManager> {
        self.user_manager()
            .expect("the user manager must be set before this call")
    }

    /// `SessionManager::CreateSessionInternal()`.
    ///
    /// # Panics
    ///
    /// Panics if there is no user manager, or no user for `user_account_id`,
    /// or if the sessions and the logged-in users disagree (`CHECK`).
    fn create_session_internal(
        &self,
        user_account_id: &AccountId,
        username_hash: &str,
        new_user: bool,
    ) {
        let user_manager = self.require_user_manager();
        debug_assert!(!self.has_session_for_account_id(user_account_id));
        let user = user_manager
            .find_user(user_account_id)
            .expect("the user must exist before its session is created");
        // For a kiosk app user, this may be updated later by the user session
        // manager.
        user_manager.set_is_current_user_new(
            (new_user && user.has_gaia_account_by_type())
                || user.get_type() == crate::user_type::UserType::PublicAccount,
        );
        self.observers.notify(|observer| {
            observer.on_session_creation_started(user_account_id);
        });
        // The session is added before the user is logged in, because the user
        // manager may switch the active session while it logs the user in.
        let session_id = self.next_id.get();
        self.next_id.set(session_id + 1);
        self.sessions
            .borrow_mut()
            .push(Rc::new(Session::new(session_id, user_account_id)));
        user_manager.user_logged_in(user_account_id, username_hash);

        // The created sessions and the logged-in users in the user manager
        // should be the same list.
        let logged_in_users = user_manager.get_logged_in_users();
        {
            let sessions = self.sessions.borrow();
            assert_eq!(sessions.len(), logged_in_users.len());
            for (session, logged_in_user) in sessions.iter().zip(&logged_in_users) {
                assert_eq!(session.account_id(), logged_in_user.get_account_id());
            }
        }
        self.observers.notify(|observer| {
            observer.on_session_created(user_account_id);
        });
    }
}

impl Drop for SessionManager {
    /// `SessionManager::~SessionManager()`: clears the instance of this thread.
    fn drop(&mut self) {
        INSTANCE.with(|instance| {
            let mut instance = instance.borrow_mut();
            let is_this = std::ptr::eq(Weak::as_ptr(&instance), self as *const SessionManager);
            debug_assert!(is_this, "the instance is not this session manager");
            if is_this {
                *instance = Weak::new();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_manager_delegate::SessionManagerDelegate;
    use crate::user_type::UserType;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    fn account_id_1() -> AccountId {
        AccountId::from_user_email_gaia_id(
            "user1@example.com",
            GaiaId::new("fake-gaia-id-1".to_owned()),
        )
    }

    fn account_id_2() -> AccountId {
        AccountId::from_user_email_gaia_id(
            "user2@example.com",
            GaiaId::new("fake-gaia-id-2".to_owned()),
        )
    }

    struct FakeDelegate;

    impl SessionManagerDelegate for FakeDelegate {
        fn request_sign_out(&self) {}
        fn request_restart(&self) {}
    }

    /// Records the account ids of the active session switches.
    #[derive(Default)]
    struct ActiveSessionSwitchedRecorder {
        switched_account_ids: RefCell<Vec<AccountId>>,
    }

    impl SessionManagerObserver for ActiveSessionSwitchedRecorder {
        fn on_active_session_switched(&self, session: &Session) {
            self.switched_account_ids
                .borrow_mut()
                .push(session.account_id().clone());
        }
    }

    /// A user manager that does what the real one does for these calls: the
    /// first logged-in user becomes the active one, and every switch of the
    /// active user calls back into the session manager.
    #[derive(Default)]
    struct FakeUserManager {
        session_manager: RefCell<Weak<SessionManager>>,
        users: RefCell<Vec<Rc<User>>>,
        logged_in_users: RefCell<Vec<Rc<User>>>,
        active_user: RefCell<Option<Rc<User>>>,
    }

    impl FakeUserManager {
        fn add_regular_user(&self, account_id: &AccountId) {
            let user = User::create_regular_user(account_id, UserType::Regular);
            self.users.borrow_mut().push(Rc::new(user));
        }

        fn user_by_id(&self, account_id: &AccountId) -> Rc<User> {
            self.users
                .borrow()
                .iter()
                .find(|user| user.get_account_id() == account_id)
                .cloned()
                .expect("the test added the user")
        }

        /// Calls the `ActiveUserChanged` of the session manager, if it exists.
        /// The caller must not hold a borrow of this object.
        fn notify_active_user_changed(&self, user: &User) {
            let session_manager = self.session_manager.borrow().upgrade();
            if let Some(session_manager) = session_manager {
                session_manager.active_user_changed(user);
            }
        }

        /// The `UserManager::Observer::OnUserProfileCreated` of the fake.
        fn on_user_profile_created(&self, account_id: &AccountId) {
            let user = self.user_by_id(account_id);
            let session_manager = self.session_manager.borrow().upgrade();
            if let Some(session_manager) = session_manager {
                session_manager.on_user_profile_created(&user);
            }
        }
    }

    impl UserManager for FakeUserManager {
        fn switch_active_user(&self, account_id: &AccountId) {
            let user = self.user_by_id(account_id);
            *self.active_user.borrow_mut() = Some(Rc::clone(&user));
            self.notify_active_user_changed(&user);
        }

        fn find_user(&self, account_id: &AccountId) -> Option<Rc<User>> {
            self.users
                .borrow()
                .iter()
                .find(|user| user.get_account_id() == account_id)
                .cloned()
        }

        fn set_is_current_user_new(&self, _is_current_user_new: bool) {}

        fn user_logged_in(&self, account_id: &AccountId, _username_hash: &str) {
            let user = self.user_by_id(account_id);
            self.logged_in_users.borrow_mut().push(Rc::clone(&user));
            let has_active_user = self.active_user.borrow().is_some();
            if !has_active_user {
                *self.active_user.borrow_mut() = Some(Rc::clone(&user));
                self.notify_active_user_changed(&user);
            }
        }

        fn get_logged_in_users(&self) -> Vec<Rc<User>> {
            self.logged_in_users.borrow().clone()
        }

        fn get_active_user(&self) -> Option<Rc<User>> {
            self.active_user.borrow().clone()
        }

        fn get_primary_user(&self) -> Option<Rc<User>> {
            self.logged_in_users.borrow().first().cloned()
        }

        fn on_session_started(&self) {}
    }

    /// Makes a session manager with a fake user manager, as the test
    /// environment of the C++ does.
    fn setup() -> (Rc<SessionManager>, Rc<FakeUserManager>) {
        let session_manager = SessionManager::new(Box::new(FakeDelegate));
        let user_manager = Rc::new(FakeUserManager::default());
        *user_manager.session_manager.borrow_mut() = Rc::downgrade(&session_manager);
        session_manager.on_user_manager_created(user_manager.clone());
        (session_manager, user_manager)
    }

    #[test]
    fn get_returns_the_instance_until_it_is_dropped() {
        let (session_manager, _user_manager) = setup();
        let current = SessionManager::get().expect("the instance is set");
        assert!(Rc::ptr_eq(&current, &session_manager));
        drop(current);
        drop(session_manager);
        assert!(SessionManager::get().is_none());
    }

    #[test]
    fn on_active_session_switched() {
        let (session_manager, user_manager) = setup();
        user_manager.add_regular_user(&account_id_1());
        user_manager.add_regular_user(&account_id_2());

        let recorder = Rc::new(ActiveSessionSwitchedRecorder::default());
        let observer: Rc<dyn SessionManagerObserver> = recorder.clone();
        session_manager.add_observer(&observer);
        let switched = || recorder.switched_account_ids.borrow().clone();

        // Primary user log-in. Creating the primary session makes it active.
        session_manager.create_session(&account_id_1(), "hash-1", false, false);
        assert_eq!(switched(), vec![account_id_1()]);
        user_manager.on_user_profile_created(&account_id_1());
        session_manager.session_started();
        assert_eq!(switched(), vec![account_id_1()]);

        // Secondary user log-in. The active session switching is pending until
        // the user's profile is created.
        session_manager.create_session(&account_id_2(), "hash-2", false, false);
        assert_eq!(switched(), vec![account_id_1()]);
        user_manager.on_user_profile_created(&account_id_2());
        assert_eq!(switched(), vec![account_id_1(), account_id_2()]);
        session_manager.session_started();
        assert_eq!(switched(), vec![account_id_1(), account_id_2()]);

        // Explicit switching.
        session_manager.switch_active_session(&account_id_1());
        assert_eq!(
            switched(),
            vec![account_id_1(), account_id_2(), account_id_1()]
        );
    }
}
