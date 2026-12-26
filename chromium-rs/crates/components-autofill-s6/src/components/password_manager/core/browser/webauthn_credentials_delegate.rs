// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/webauthn_credentials_delegate.h`.
//!
//! `PasskeyCredential` is not ported in any crate yet, so the delegate takes it
//! as the type parameter `Passkey`.

use std::rc::Weak;

/// `WebAuthnCredentialsDelegate::OnPasskeySelectedCallback`.
pub type OnPasskeySelectedCallback = Box<dyn FnOnce()>;

/// `WebAuthnCredentialsDelegate::PasskeysUnavailableReason`: why there is no
/// passkey list to return.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasskeysUnavailableReason {
    /// The passkey list has not been received.
    NotReceived,
    /// The WebAuthn request was aborted before passkeys became available.
    RequestAborted,
}

/// `WebAuthnCredentialsDelegate`.
pub trait WebAuthnCredentialsDelegate<Passkey: 'static> {
    /// Launches the WebAuthn flow that lets users use their phones (hybrid) or
    /// security keys to sign in. On Android this triggers Google Play Services.
    fn launch_security_key_or_hybrid_flow(&mut self);

    /// Returns the pre-generated CaBLEv2 QR code string if available.
    fn get_cable_qr_string(&self) -> Option<String>;

    /// Called when the inline hybrid passkey QR code suggestion is shown to the
    /// user in the Autofill dropdown.
    fn on_passkey_qr_code_suggestion_shown(&mut self) {}

    /// Called when the user selects a passkey from the autofill suggestion list.
    /// The selected credential must be from the list returned by the last call to
    /// `get_passkeys`. `callback` is invoked when the selected passkey is consumed.
    fn select_passkey(&mut self, backend_id: &str, callback: OnPasskeySelectedCallback);

    /// Returns the list of eligible passkeys to fulfill an ongoing WebAuthn
    /// request, if one has been received and is active.
    fn get_passkeys(&self) -> Result<&[Passkey], PasskeysUnavailableReason>;

    /// Called when a passkey consumer is displaying a UI surface that will include
    /// passkeys, if any are available. This is for metrics recording.
    fn notify_for_passkeys_display(&mut self);

    /// Returns whether an option to use a passkey on a security key or another
    /// device (e.g. phone via hybrid) should be offered. This option can be used
    /// to trigger `launch_security_key_or_hybrid_flow`.
    fn is_security_key_or_hybrid_flow_available(&self) -> bool;

    /// Retrieval of passkeys is initiated by the navigator.credentials.get()
    /// WebAuthn call. `callback` is invoked when the passkey list is available, or
    /// if the WebAuthn request is aborted before passkeys become available. It is
    /// invoked at once if the list has already been received. This can be called
    /// multiple times and all callbacks are invoked.
    fn request_notification_when_passkeys_ready(&mut self, callback: Box<dyn FnOnce()>);

    /// Returns true if and only if a passkey was selected via `select_passkey` and
    /// its callback has not been called yet.
    fn has_pending_passkey_selection(&mut self) -> bool;

    /// Returns a weak reference to the instance.
    fn as_weak_ptr(&self) -> Weak<dyn WebAuthnCredentialsDelegate<Passkey>>;
}
