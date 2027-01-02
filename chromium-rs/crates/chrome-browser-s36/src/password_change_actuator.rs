// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Interface for performing the password change on a website. Port of
//! `chrome/browser/password_manager/password_change/password_change_actuator.h`.
//! The header has no `.cc` file.
//!
//! The C++ types `password_manager::PasswordString` and
//! `PasswordChangeCredentialsProvider::Error` are associated types here.
//! `content::WebContents` and `PasswordFormManager` are also associated types.

use chromium_base::observers::ObserverList;
use std::rc::Rc;

/// `PasswordChangeActuator::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    /// Actuator is waiting for change password form to appear.
    WaitingForChangePasswordForm,
    /// Change password form wasn't found.
    ChangePasswordFormNotFound,
    /// Change password form is detected. Generating and filling password fields.
    /// Actuator waits for submission confirmation.
    ChangingPassword,
    /// Password is successfully updated.
    PasswordSuccessfullyChanged,
    /// Password change failed.
    PasswordChangeFailed,
    /// One time password (OTP) was detected on a page. User input is required.
    OtpDetected,
}

/// `PasswordChangeActuator::Observer`.
pub trait Observer {
    /// Notifies the observer that the actuation state has changed.
    fn on_actuation_state_changed(&self, new_state: State);
}

/// `PasswordChangeActuator::NewPasswordResult`.
pub type NewPasswordResult<Password, Error> = Result<Password, Error>;

/// Performs the actuation. The methods that the C++ declares `virtual` are
/// trait methods.
pub trait PasswordChangeActuator {
    /// The `password_manager::PasswordString` of the new password.
    type Password;
    /// `PasswordChangeCredentialsProvider::Error`.
    type Error;
    /// `content::WebContents`.
    type WebContents;
    /// `password_manager::PasswordFormManager`.
    type PasswordFormManager;

    /// The list of observers that `add_observer` and `remove_observer` use.
    fn observers(&self) -> &ObserverList<dyn Observer>;

    /// Starts the password change actuation flow.
    fn start(&mut self);

    /// Cancels the password change actuation flow (e.g. triggered by user cancel).
    fn cancel(&mut self);

    /// Returns the WebContents where the password change is being executed. Can
    /// be a hidden WebContents or a foreground tab.
    fn get_executor_web_contents(&self) -> Option<&Self::WebContents>;

    /// Brings the tab where the password change is occurring to the foreground
    /// or opens it in the browser tab strip.
    fn open_password_change_tab(&mut self, originator: &Self::WebContents);

    /// Returns the new password if it was already generated during the flow.
    /// Otherwise, if `form_manager` is given, generates a new password for the
    /// change password form observed by it, respecting its crowdsourced password
    /// requirements, and saves it as a backup of the credential being changed.
    /// Returns the generation error if no password was or could be generated;
    /// the returned password is never empty.
    fn get_or_generate_new_password(
        &mut self,
        form_manager: Option<&mut Self::PasswordFormManager>,
    ) -> NewPasswordResult<Self::Password, Self::Error>;

    /// Adds an observer, which stays registered until `remove_observer`.
    fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().add(observer);
    }

    /// Removes an observer.
    fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers().remove(observer);
    }

    /// Calls `on_actuation_state_changed` of each observer.
    fn notify_actuation_state_changed(&self, new_state: State) {
        self.observers()
            .notify(|observer| observer.on_actuation_state_changed(new_state));
    }
}
