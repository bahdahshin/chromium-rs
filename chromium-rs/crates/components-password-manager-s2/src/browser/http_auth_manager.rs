// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/http_auth_manager.h`.
//!
//! The class is an interface. Its implementation, `HttpAuthManagerImpl`, is in
//! another file that is not part of this slice, so this is a trait. The
//! observer and the password form have no crate yet, so the trait takes them as
//! associated types.

/// `HttpAuthManager`: handles the credentials of HTTP authentication dialogs.
pub trait HttpAuthManager {
    /// `HttpAuthObserver`: notified when a form can be auto-filled.
    type Observer: ?Sized;
    /// `PasswordForm`: the form of an HTTP authentication dialog.
    type PasswordForm;

    /// `SetObserverAndDeliverCredentials(observer, observed_form)`: sets the
    /// observer, which is notified when a form can be auto-filled.
    fn set_observer_and_deliver_credentials(
        &mut self,
        observer: &Self::Observer,
        observed_form: &Self::PasswordForm,
    );

    /// `DetachObserver(observer)`: detaches `observer` if it is the current
    /// observer. The observer calls this when it is destroyed, to unregister
    /// itself.
    fn detach_observer(&mut self, observer: &Self::Observer);

    /// `OnPasswordFormSubmitted(password_form)`: handles the credentials that
    /// the `LoginHandler` submitted.
    fn on_password_form_submitted(&mut self, password_form: &Self::PasswordForm);

    /// `OnPasswordFormDismissed()`: called by the `LoginHandler` when the
    /// password form is dismissed.
    fn on_password_form_dismissed(&mut self);
}
