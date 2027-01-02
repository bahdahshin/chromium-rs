// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/authenticator.h` and `.cc`.
//!
//! `SecureContext` is a class of another slice, so it is an associated type of
//! [`Authenticate`].

use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel::SecureChannelState;

/// `AUTHENTICATION_FEATURE`: `Authenticator::kAuthenticationFeature`.
pub const AUTHENTICATION_FEATURE: &str = "auth";

/// `secure_channel::AuthenticatorObserver`.
pub trait AuthenticatorObserver {
    /// `OnAuthenticationStateChanged`.
    fn on_authentication_state_changed(&self, secure_channel_state: SecureChannelState);
}

/// `Authenticator::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthenticationResult {
    /// `SUCCESS`.
    Success,
    /// `DISCONNECTED`.
    Disconnected,
    /// `FAILURE`.
    Failure,
}

/// `Authenticator::AuthenticationCallback`.
pub type AuthenticationCallback<S> = Box<dyn FnOnce(AuthenticationResult, Option<Box<S>>)>;

/// The pure virtual method of `Authenticator`, which a subclass implements.
pub trait Authenticate {
    /// `SecureContext`.
    type SecureContext;

    /// `Authenticate`.
    fn authenticate(&mut self, callback: AuthenticationCallback<Self::SecureContext>);
}

/// The observers that `Authenticator` holds for its subclass.
#[derive(Default)]
pub struct AuthenticatorBase {
    authentication_state_observers: ObserverList<dyn AuthenticatorObserver>,
}

impl AuthenticatorBase {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn AuthenticatorObserver>) {
        self.authentication_state_observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn AuthenticatorObserver>) {
        self.authentication_state_observers.remove(observer);
    }

    /// `NotifyAuthenticationStateChanged`.
    pub fn notify_authentication_state_changed(&self, secure_channel_state: SecureChannelState) {
        self.authentication_state_observers
            .notify(|observer| observer.on_authentication_state_changed(secure_channel_state));
    }
}
