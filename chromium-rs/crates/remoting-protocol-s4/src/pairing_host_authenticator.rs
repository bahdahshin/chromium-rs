// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/pairing_host_authenticator.h` and `.cc`.
//!
//! The host looks up the paired secret of the client, in the pairing registry.
//! If there is none, or it is unknown, the host uses the PIN and tells the
//! client so.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, CreateBaseAuthenticatorCallback, RejectionDetails,
    RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;
use remoting_protocol_s1::pairing_registry::{Pairing, PairingRegistry};

use crate::pairing_authenticator_base::PairingAuthenticatorBase;

/// The state that the handles of one pairing host share.
struct PairingHostShared {
    base: PairingAuthenticatorBase,
    pairing_registry: Rc<PairingRegistry>,
    create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
    pin: String,
    /// `waiting_for_paired_secret_`: the pairing lookup has not finished.
    waiting_for_paired_secret: Cell<bool>,
}

/// `PairingHostAuthenticator`: the host side of the pairing authentication.
/// Clones are handles to the same authenticator.
#[derive(Clone)]
pub struct PairingHostAuthenticator {
    shared: Rc<PairingHostShared>,
}

impl PairingHostAuthenticator {
    /// `PairingHostAuthenticator`. `pin` is the PIN, which is the shared secret
    /// for the authentication that does not use the paired secret.
    pub fn new(
        pairing_registry: Rc<PairingRegistry>,
        create_base_authenticator_callback: CreateBaseAuthenticatorCallback,
        pin: &str,
    ) -> Self {
        let create_for_pin = create_base_authenticator_callback.clone();
        let pin_for_create = pin.to_string();
        // `CreateSpakeAuthenticatorWithPin` of the host: creates the SPAKE2
        // authenticator with the PIN.
        let base = PairingAuthenticatorBase::new(Rc::new(move |initial_state: State| {
            (create_for_pin)(&pin_for_create, initial_state)
        }));
        Self {
            shared: Rc::new(PairingHostShared {
                base,
                pairing_registry,
                create_base_authenticator_callback,
                pin: pin.to_string(),
                waiting_for_paired_secret: Cell::new(false),
            }),
        }
    }

    /// `Initialize`: sets up the authenticator for the client with `client_id`,
    /// in `preferred_initial_state`. `resume_callback` runs when the pairing
    /// lookup has finished.
    pub fn initialize(
        &self,
        client_id: &str,
        preferred_initial_state: State,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        let shared = &self.shared;
        debug_assert!(!shared.base.has_spake2_authenticator());
        if client_id.is_empty() {
            shared.base.set_using_paired_secret(false);
            shared.base.set_error_message("client-id-unknown");
            shared
                .base
                .set_spake2_authenticator((shared.create_base_authenticator_callback)(
                    &shared.pin,
                    State::MessageReady,
                ));
            resume_callback();
            return;
        }

        shared.base.set_using_paired_secret(true);
        shared.waiting_for_paired_secret.set(true);
        let weak: Weak<PairingHostShared> = Rc::downgrade(&self.shared);
        shared.pairing_registry.get_pairing(
            client_id,
            Box::new(move |pairing: Pairing| {
                if let Some(shared) = weak.upgrade() {
                    PairingHostAuthenticator { shared }.initialize_with_pairing(
                        preferred_initial_state,
                        resume_callback,
                        pairing,
                    );
                }
            }),
        );
    }

    /// `InitializeWithPairing`: continues the set-up once the pairing of the
    /// client has been looked up.
    fn initialize_with_pairing(
        &self,
        preferred_initial_state: State,
        resume_callback: Box<dyn FnOnce()>,
        pairing: Pairing,
    ) {
        let shared = &self.shared;
        debug_assert!(shared.waiting_for_paired_secret.get());
        shared.waiting_for_paired_secret.set(false);
        let pairing_secret = pairing.shared_secret().to_string();
        if pairing_secret.is_empty() {
            // The C++ logs "Unknown client id".
            shared.base.set_error_message("unknown-client-id");
            shared.base.set_using_paired_secret(false);
            // If pairing wasn't found then always start in the MESSAGE_READY state.
            shared
                .base
                .set_spake2_authenticator((shared.create_base_authenticator_callback)(
                    &shared.pin,
                    State::MessageReady,
                ));
        } else {
            shared.base.set_using_paired_secret(true);
            shared
                .base
                .set_spake2_authenticator((shared.create_base_authenticator_callback)(
                    &pairing_secret,
                    preferred_initial_state,
                ));
        }
        resume_callback();
    }
}

impl Authenticator for PairingHostAuthenticator {
    fn base(&self) -> &AuthenticatorBase {
        self.shared.base.base()
    }

    fn credentials_type(&self) -> CredentialsType {
        self.shared.base.credentials_type()
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    /// While the pairing lookup runs, the state is `ProcessingMessage`.
    fn state(&self) -> State {
        if self.shared.waiting_for_paired_secret.get() {
            return State::ProcessingMessage;
        }
        self.shared.base.state()
    }

    fn started(&self) -> bool {
        self.shared.base.started()
    }

    fn rejection_reason(&self) -> RejectionReason {
        self.shared.base.rejection_reason()
    }

    fn rejection_details(&self) -> RejectionDetails {
        self.shared.base.rejection_details()
    }

    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        self.shared.base.process_message(message, resume_callback);
    }

    fn get_next_message(&mut self) -> JingleAuthentication {
        self.shared.base.get_next_message()
    }

    fn get_auth_key(&self) -> Vec<u8> {
        self.shared.base.auth_key()
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        self.shared.base.session_policies()
    }
}
