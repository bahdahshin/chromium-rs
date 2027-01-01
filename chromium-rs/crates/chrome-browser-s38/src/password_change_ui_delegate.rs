// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/passwords/password_change_ui_delegate.h`.

use components_password_manager_s1::browser::password_string::PasswordString;
use url_s2::gurl::GURL;

/// `PasswordChangeUIDelegate::State`: the internal state of a password change
/// flow. Corresponds to `PasswordChangeFlowState` in enums.xml. These values are
/// persisted to logs. Entries should not be renumbered and numeric values should
/// never be reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    /// Password change is being offered to the user, waiting for them to accept
    /// or reject it.
    OfferingPasswordChange = 0,
    /// Waiting for the user to accept privacy notice.
    WaitingForAgreement = 1,
    /// Delegate is waiting for change password form to appear.
    WaitingForChangePasswordForm = 2,
    /// Change password form wasn't found.
    ChangePasswordFormNotFound = 3,
    /// Change password form is detected. Generating and filling password fields.
    /// Delegate waits for submission confirmation.
    ChangingPassword = 4,
    /// Password is successfully updated.
    PasswordSuccessfullyChanged = 5,
    /// Password change failed.
    PasswordChangeFailed = 6,
    /// One time password (OTP) was detected on a page. The flow is stopped, user
    /// input is required.
    OtpDetected = 7,
    /// Password change was canceled by the user.
    Canceled = 8,
    /// The initial state before any UI is displayed. Transitions automatically
    /// into OfferingPasswordChange or WaitingForAgreement after no OTP is present
    /// on a main page.
    NoState = 9,
    /// Login form was detected on a page during an ongoing password change flow.
    /// The flow is not stopped, but the user action is required.
    LoginFormDetected = 10,
    // Deprecated: kLoginFormDetectedUserCanContinue = 11,
}

impl State {
    /// `PasswordChangeUIDelegate::State::kMaxValue`.
    pub const MAX_VALUE: State = State::LoginFormDetected;
}

/// `PasswordChangeUIDelegate`: the UI-facing delegate interface for a password
/// change flow, providing display metadata and handling user actions from
/// password change dialogs and toasts.
pub trait PasswordChangeUiDelegate {
    /// Returns current state.
    fn get_current_state(&self) -> State;

    /// Returns the target change-password URL for the flow.
    fn get_change_password_url(&self) -> &GURL;

    /// Returns origin string that is displayed in the UI.
    fn get_display_origin(&self) -> Vec<u16>;

    /// Returns the username of the credential being updated.
    fn get_username(&self) -> &[u16];

    /// Returns the newly generated password, if any.
    fn get_generated_password(&self) -> PasswordString;

    /// Called when the user accepts the first-run privacy notice dialog.
    fn on_privacy_notice_accepted(&mut self);

    /// Starts performing password change by looking for a change password form
    /// in a hidden tab.
    fn start_password_change_flow(&mut self);

    /// Called when the user declines the initial dialog offering password change.
    /// Terminates the password change flow.
    fn on_password_change_declined(&mut self);

    /// Cancels any ongoing password change operation and transitions to
    /// `State::Canceled`.
    fn cancel_password_change_flow(&mut self);

    /// Called when the user chooses to retry the login check (by clicking 'Retry'
    /// on the toast).
    fn retry_login_check(&mut self);

    /// Brings a tab where password change is ongoing to the foreground and
    /// terminates the automated flow.
    fn open_password_change_tab(&mut self);

    /// Called when a terminal dialog or toast is dismissed (either by the user or
    /// after its display timeout).
    fn on_ui_dismissed(&mut self);
}
