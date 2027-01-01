// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The session controller of Ash, `ash/public/cpp/session/session_controller.h`.
//!
//! The C++ class is a process-wide singleton. Here the implementation is
//! registered per thread with `register_session_controller`, and
//! `SessionController::get` returns it while it is alive.
//!
//! The session types of `ash/public/cpp/session/` (`SessionInfo`, `UserSession`,
//! the client and the observers) are not ported yet. They are passed as `&dyn Any`
//! or as the marker traits below, and the methods that dispatch to observers are in
//! their own headers.

use std::any::Any;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::{Time, TimeDelta};
use components_user_manager_s1::account_id::AccountId;

/// A client of the session controller. Its methods are not ported yet.
pub trait SessionControllerClient {}

/// An observer of the session state. Its methods are not ported yet.
pub trait SessionObserver {}

/// An observer of the activation of one session. Its methods are not ported yet.
pub trait SessionActivationObserver {}

/// Invoked when ash is prepared for lock.
pub type PrepareForLockCallback = Box<dyn FnOnce()>;
/// Invoked with `locked`, which is true when ash is fully locked.
pub type StartLockCallback = Box<dyn FnOnce(bool)>;
/// Invoked with `true` if the unlock animation was aborted, resulting in the lock
/// screen being reshown.
pub type RunUnlockAnimationCallback = Box<dyn FnOnce(bool)>;
/// Invoked with whether the active multiprofile user can be switched.
pub type CanSwitchActiveUserCallback = Box<dyn FnOnce(bool)>;
/// Invoked with `on_accept` and `permanently_accept`. If `on_accept` is false,
/// `permanently_accept` is ignored.
pub type ShowMultiprofilesIntroDialogCallback = Box<dyn FnOnce(bool, bool)>;
/// Invoked with `on_accept` and `permanently_accept`. If `on_accept` is false,
/// `permanently_accept` is ignored.
pub type ShowTeleportWarningDialogCallback = Box<dyn FnOnce(bool, bool)>;

thread_local! {
    static INSTANCE: RefCell<Option<Weak<dyn SessionController>>> = const { RefCell::new(None) };
}

/// The session controller of Ash.
pub trait SessionController {
    /// Sets the client interface.
    fn set_client(&self, client: &dyn SessionControllerClient);

    /// Sets the ash session info.
    fn set_session_info(&self, info: &dyn Any);

    /// Updates a user session. This is called when a user session is added or its
    /// meta data (e.g. name, avatar) is changed. There is no method to remove a
    /// user session because ash/chrome does not support that. All users are logged
    /// out at the same time.
    fn update_user_session(&self, user_session: &dyn Any);

    /// Sets the order of user sessions. The order is keyed by the session id.
    /// Currently, session manager set a LRU order with the first one being the
    /// active user session.
    fn set_user_session_order(&self, user_session_ids: &[u32]);

    /// Prepares ash for lock screen. Currently this ensures the current active
    /// window could not be used to mimic the lock screen. Lock screen is created
    /// after this call returns.
    fn prepare_for_lock(&self, callback: PrepareForLockCallback);

    /// Runs the pre-lock animation to start locking ash. When the call returns,
    /// `locked` == true means that the ash post-lock animation is finished and ash
    /// is fully locked. Otherwise `locked` is false, which means something is wrong
    /// for the lock and ash is not locked.
    fn start_lock(&self, callback: StartLockCallback);

    /// Notifies ash that chrome lock animations are finished. This is the last
    /// event for locking. SessionController forwards it to PowerEventObserver.
    fn notify_chrome_lock_animations_complete(&self);

    /// Runs the pre-unlock animation. Invoked by the screen locker before
    /// dismissing. When the callback is run, the screen locker takes that as a
    /// signal of finished unlock animation and dismisses itself. The boolean
    /// parameter will be `true` if the unlock animation was aborted, resulting in
    /// the lock screen being reshown.
    fn run_unlock_animation(&self, callback: RunUnlockAnimationCallback);

    /// Notifies that chrome is terminating.
    fn notify_chrome_terminating(&self);

    /// Adds a countdown timer to the system tray menu and creates or updates a
    /// notification saying the session length is limited (e.g. a public session in
    /// a library). Setting `length_limit` to zero removes the notification.
    fn set_session_length_limit(&self, length_limit: TimeDelta, start_time: Time);

    /// Returns whether it's ok to switch the active multiprofile user. May affect
    /// or be affected by system state such as window overview mode and screen
    /// casting.
    fn can_switch_active_user(&self, callback: CanSwitchActiveUserCallback);

    /// Shows a dialog to explain the implications of signing in multiple users.
    fn show_multiprofiles_intro_dialog(&self, callback: ShowMultiprofilesIntroDialogCallback);

    /// Shows a dialog to confirm that the user wants to teleport a window to
    /// another desktop.
    fn show_teleport_warning_dialog(&self, callback: ShowTeleportWarningDialogCallback);

    /// Shows a dialog that explains that the given user is no longer allowed in
    /// the session due to a policy change, and aborts the session.
    fn show_multiprofiles_session_aborted_dialog(&self, user_email: &str);

    /// Adds a session activation observer. The observer is called when the session
    /// with `account_id` is becoming active or inactive. The observer is
    /// immediately called for upon registration with the current status.
    fn add_session_activation_observer_for_account_id(
        &self,
        account_id: &AccountId,
        observer: &Rc<dyn SessionActivationObserver>,
    );

    /// Removes a session activation observer.
    fn remove_session_activation_observer_for_account_id(
        &self,
        account_id: &AccountId,
        observer: &Rc<dyn SessionActivationObserver>,
    );

    /// Adds a session observer.
    fn add_observer(&self, observer: &Rc<dyn SessionObserver>);

    /// Removes a session observer.
    fn remove_observer(&self, observer: &Rc<dyn SessionObserver>);

    /// Returns true if the screen is currently locked.
    fn is_screen_locked(&self) -> bool;

    /// Returns the number of users that have previously logged in on the device.
    /// Returns `None` in the event where we cannot query the number of existing
    /// users, for instance, when `UserManager` is uninitialized.
    fn get_existing_users_count(&self) -> Option<i32>;

    /// Notifies the first user session has finished post login works.
    fn notify_first_session_ready(&self);

    /// Notifies the user specified by `account_id` is going to be removed soon.
    fn notify_user_to_be_removed(&self, account_id: &AccountId);
}

impl dyn SessionController {
    /// Returns the registered session controller of this thread, if it is alive.
    pub fn get() -> Option<Rc<dyn SessionController>> {
        INSTANCE.with(|i| i.borrow().as_ref().and_then(Weak::upgrade))
    }
}

/// Registers `controller` as the session controller of this thread. The
/// registration ends when the returned guard is dropped.
///
/// Panics if another session controller of this thread is alive.
pub fn register_session_controller(
    controller: &Rc<dyn SessionController>,
) -> SessionControllerRegistration {
    let weak = Rc::downgrade(controller);
    INSTANCE.with(|i| {
        let mut slot = i.borrow_mut();
        assert!(
            slot.as_ref().and_then(Weak::upgrade).is_none(),
            "SessionController already registered"
        );
        *slot = Some(weak.clone());
    });
    SessionControllerRegistration { weak }
}

/// The registration of a `SessionController`. Dropping it ends the registration.
#[must_use]
pub struct SessionControllerRegistration {
    weak: Weak<dyn SessionController>,
}

impl Drop for SessionControllerRegistration {
    fn drop(&mut self) {
        let this = self.weak.as_ptr() as *const ();
        INSTANCE.with(|i| {
            let mut slot = i.borrow_mut();
            let is_this = slot
                .as_ref()
                .is_some_and(|w| std::ptr::eq(w.as_ptr() as *const (), this));
            assert!(
                is_this,
                "SessionController is not the registered controller"
            );
            if is_this {
                *slot = None;
            }
        });
    }
}
