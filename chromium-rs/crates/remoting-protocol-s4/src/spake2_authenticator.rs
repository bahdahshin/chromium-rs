// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/protocol/spake2_authenticator.h` and `.cc`.
//!
//! The SPAKE2 protocol is BoringSSL's (`SPAKE2_CTX_new`, `SPAKE2_generate_msg`
//! and `SPAKE2_process_msg`, over Curve25519), so the protocol engine is the
//! trait [`Spake2Context`], which the caller supplies through a
//! [`Spake2Backend`]. The HMAC that checks the verification hash is
//! `crypto::hmac`, which is `crypto_s1`, so it is taken through the
//! [`Primitives`] of the backend.
//!
//! The C++ class holds the key pair of a host, which its `.cc` never reads.
//! This port does not take it, so the host constructor does not need the
//! key-library type parameter.
//!
//! The authenticator is a handle: clones share the state. The negotiating
//! authenticator keeps a clone so that callbacks can reach the authenticator
//! after it has been handed to the owner.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use components_sync_s6::signaling::jingle_data_structures::JingleAuthentication;
use crypto_s1::hash::HashKind;
use crypto_s1::hmac::HmacSigner;
use crypto_s1::primitives::Primitives;
use crypto_s1::secure_util::secure_mem_equal;
use remoting_base_s1::session_policies::SessionPolicies;
use remoting_host_s9::protocol::authenticator::{
    Authenticator, AuthenticatorBase, RejectionDetails, RejectionReason, State,
};
use remoting_protocol_s1::credentials_type::CredentialsType;

/// One SPAKE2 exchange, the BoringSSL `SPAKE2_CTX`.
pub trait Spake2Context {
    /// `SPAKE2_generate_msg`: returns the message that the peer needs, for the
    /// password `password`. `None` if BoringSSL fails.
    fn generate_msg(&mut self, password: &[u8]) -> Option<Vec<u8>>;

    /// `SPAKE2_process_msg`: processes the peer's message and returns the
    /// authentication key. `None` if the message is not valid.
    fn process_msg(&mut self, peer_msg: &[u8]) -> Option<Vec<u8>>;
}

/// The cryptography of the SPAKE2 authenticators: the BoringSSL SPAKE2 engine
/// and the `Primitives` for the HMAC.
pub trait Spake2Backend {
    /// The primitives for the HMAC of the verification hash.
    fn primitives(&self) -> &dyn Primitives;

    /// `SPAKE2_CTX_new`. The host is "bob" and the client is "alice".
    fn new_context(
        &self,
        is_host: bool,
        local_id: &[u8],
        remote_id: &[u8],
    ) -> Box<dyn Spake2Context>;
}

/// The state of a SPAKE2 authenticator that is shared by its clones.
struct Shared {
    base: AuthenticatorBase,
    backend: Rc<dyn Spake2Backend>,
    is_host: bool,
    local_id: Vec<u8>,
    remote_id: Vec<u8>,
    /// Only host authenticators have a certificate to send.
    local_cert: Vec<u8>,
    /// `local_spake_message_`: created in the constructor.
    local_spake_message: Vec<u8>,
    /// `auth_key_`: set once, when the peer's SPAKE2 message is processed. It is
    /// kept outside the `RefCell`, so that it can be
    /// read while `inner` is borrowed.
    auth_key: OnceCell<Vec<u8>>,
    inner: RefCell<Inner>,
}

struct Inner {
    context: Box<dyn Spake2Context>,
    /// `remote_cert_`: only client authenticators use it.
    remote_cert: Vec<u8>,
    state: State,
    started: bool,
    rejection_reason: RejectionReason,
    rejection_details: RejectionDetails,
    spake_message_sent: bool,
    outgoing_verification_hash: Vec<u8>,
    expected_verification_hash: Vec<u8>,
}

/// `Spake2Authenticator`: authenticates with a shared secret, using SPAKE2 over
/// Curve25519. Each peer sends two messages: the SPAKE2 message and the
/// verification hash.
#[derive(Clone)]
pub struct Spake2Authenticator {
    shared: Rc<Shared>,
}

impl Spake2Authenticator {
    /// `CreateForClient`.
    pub fn create_for_client(
        local_id: &str,
        remote_id: &str,
        shared_secret: &str,
        initial_state: State,
        backend: Rc<dyn Spake2Backend>,
    ) -> Self {
        Self::new(
            local_id.as_bytes(),
            remote_id.as_bytes(),
            shared_secret.as_bytes(),
            Vec::new(),
            false,
            initial_state,
            backend,
        )
    }

    /// `CreateForHost`. `local_cert` is the host's certificate.
    pub fn create_for_host(
        local_id: &str,
        remote_id: &str,
        local_cert: &str,
        shared_secret: &str,
        initial_state: State,
        backend: Rc<dyn Spake2Backend>,
    ) -> Self {
        Self::new(
            local_id.as_bytes(),
            remote_id.as_bytes(),
            shared_secret.as_bytes(),
            local_cert.as_bytes().to_vec(),
            true,
            initial_state,
            backend,
        )
    }

    /// The constructor. It generates the first message, so it is where the
    /// SPAKE2 context is used.
    ///
    /// # Panics
    ///
    /// Panics if the backend cannot generate the first message, which the C++
    /// `CHECK` also does.
    fn new(
        local_id: &[u8],
        remote_id: &[u8],
        shared_secret: &[u8],
        local_cert: Vec<u8>,
        is_host: bool,
        initial_state: State,
        backend: Rc<dyn Spake2Backend>,
    ) -> Self {
        let mut context = backend.new_context(is_host, local_id, remote_id);
        let local_spake_message = context
            .generate_msg(shared_secret)
            .unwrap_or_else(|| panic!("SPAKE2_generate_msg failed"));
        Self {
            shared: Rc::new(Shared {
                base: AuthenticatorBase::default(),
                backend,
                is_host,
                local_id: local_id.to_vec(),
                remote_id: remote_id.to_vec(),
                local_cert,
                local_spake_message,
                auth_key: OnceCell::new(),
                inner: RefCell::new(Inner {
                    context,
                    remote_cert: Vec::new(),
                    state: initial_state,
                    started: false,
                    rejection_reason: RejectionReason::InvalidCredentials,
                    rejection_details: RejectionDetails::default(),
                    spake_message_sent: false,
                    outgoing_verification_hash: Vec::new(),
                    expected_verification_hash: Vec::new(),
                }),
            }),
        }
    }

    /// Sets the state, for the test that makes the client send its message
    /// after it was rejected, as the C++ test does with `reinterpret_cast`.
    #[cfg(test)]
    pub(crate) fn set_state_for_test(&self, state: State) {
        self.shared.inner.borrow_mut().state = state;
    }

    /// `ProcessMessageInternal`.
    fn process_message_internal(&self, message: &JingleAuthentication) {
        let shared = &self.shared;
        let mut inner = shared.inner.borrow_mut();

        // Only update the remote certificate if the message provides one. This
        // keeps a valid certificate when a multi-step exchange sends it only in
        // the first message.
        if !message.certificate.is_empty() {
            inner.remote_cert = message.certificate.clone();
        }

        // The client always expects the certificate in the first message.
        if !shared.is_host && inner.remote_cert.is_empty() {
            reject(
                &mut inner,
                RejectionReason::InvalidState,
                "No valid host certificate.",
            );
            return;
        }

        // The authentication key is generated when <spake-message> is received.
        if shared.auth_key.get().is_none() {
            if message.spake_message.is_empty() {
                reject(
                    &mut inner,
                    RejectionReason::InvalidArgument,
                    "<spake-message> not found.",
                );
                return;
            }
            inner.started = true;
            let Some(key) = inner.context.process_msg(&message.spake_message) else {
                reject(
                    &mut inner,
                    RejectionReason::InvalidCredentials,
                    "Failed to process SPAKE2 message.",
                );
                return;
            };
            // The C++ `CHECK(key_size)`: BoringSSL never returns an empty key.
            assert!(!key.is_empty(), "SPAKE2_process_msg returned no key");
            // Set before the hashes are computed, which use the key.
            let _ = shared.auth_key.set(key);
            inner.outgoing_verification_hash = self.calculate_verification_hash(
                shared.is_host,
                &shared.local_id,
                &shared.remote_id,
            );
            inner.expected_verification_hash = self.calculate_verification_hash(
                !shared.is_host,
                &shared.remote_id,
                &shared.local_id,
            );
        } else if !message.spake_message.is_empty() {
            reject(
                &mut inner,
                RejectionReason::InvalidState,
                "Received duplicate <spake-message>.",
            );
            return;
        }

        if inner.spake_message_sent && message.verification_hash.is_empty() {
            reject(
                &mut inner,
                RejectionReason::InvalidState,
                "Didn't receive <verification-hash> when expected.",
            );
            return;
        }

        if !message.verification_hash.is_empty() {
            if !secure_mem_equal(
                &message.verification_hash,
                &inner.expected_verification_hash,
            ) {
                reject(
                    &mut inner,
                    RejectionReason::InvalidCredentials,
                    "Verification hash mismatched.",
                );
                return;
            }
            inner.state = State::Accepted;
            return;
        }

        inner.state = State::MessageReady;
    }

    /// `CalculateVerificationHash`: HMAC-SHA256 of the direction, then each
    /// identifier prefixed by its length as a 32-bit big-endian number.
    fn calculate_verification_hash(
        &self,
        from_host: bool,
        local_id: &[u8],
        remote_id: &[u8],
    ) -> Vec<u8> {
        let key = self.shared.auth_key.get().map_or(&[][..], Vec::as_slice);
        let mut signer = HmacSigner::new(self.shared.backend.primitives(), HashKind::Sha256, key);
        let direction: &[u8] = if from_host { b"host" } else { b"client" };
        signer.update(direction);
        signer.update(&length_as_u32_be(local_id));
        signer.update(local_id);
        signer.update(&length_as_u32_be(remote_id));
        signer.update(remote_id);
        signer.finish()
    }
}

/// `base::U32ToBigEndian` of the length of `bytes`. A length that does not fit
/// in 32 bits is cut to its low 32 bits, as the C++ `size_t` conversion does.
fn length_as_u32_be(bytes: &[u8]) -> [u8; 4] {
    (bytes.len() as u32).to_be_bytes()
}

/// Sets the rejected state with `reason` and `details`.
fn reject(inner: &mut Inner, reason: RejectionReason, details: &str) {
    inner.state = State::Rejected;
    inner.rejection_reason = reason;
    inner.rejection_details = RejectionDetails::new(details, remoting_base_s1::from_here!());
}

impl Authenticator for Spake2Authenticator {
    fn base(&self) -> &AuthenticatorBase {
        &self.shared.base
    }

    fn credentials_type(&self) -> CredentialsType {
        CredentialsType::SharedSecret
    }

    fn implementing_authenticator(&self) -> &dyn Authenticator {
        self
    }

    fn state(&self) -> State {
        let inner = self.shared.inner.borrow();
        if inner.state == State::Accepted && !inner.outgoing_verification_hash.is_empty() {
            return State::MessageReady;
        }
        inner.state
    }

    fn started(&self) -> bool {
        self.shared.inner.borrow().started
    }

    /// Can be called only in the rejected state. Panics otherwise, as the C++
    /// `DCHECK_EQ` does in debug builds.
    fn rejection_reason(&self) -> RejectionReason {
        debug_assert_eq!(self.state(), State::Rejected);
        self.shared.inner.borrow().rejection_reason
    }

    fn rejection_details(&self) -> RejectionDetails {
        debug_assert_eq!(self.state(), State::Rejected);
        self.shared.inner.borrow().rejection_details.clone()
    }

    fn process_message(
        &mut self,
        message: &JingleAuthentication,
        resume_callback: Box<dyn FnOnce()>,
    ) {
        debug_assert_eq!(self.state(), State::WaitingMessage);
        self.process_message_internal(message);
        resume_callback();
    }

    fn get_next_message(&mut self) -> JingleAuthentication {
        debug_assert_eq!(self.state(), State::MessageReady);
        let shared = &self.shared;
        let mut inner = shared.inner.borrow_mut();
        let mut message = JingleAuthentication::default();
        if !inner.spake_message_sent {
            if !shared.local_cert.is_empty() {
                message.certificate = shared.local_cert.clone();
            }
            message.spake_message = shared.local_spake_message.clone();
            inner.spake_message_sent = true;
        }
        if !inner.outgoing_verification_hash.is_empty() {
            message.verification_hash = std::mem::take(&mut inner.outgoing_verification_hash);
        }
        if inner.state != State::Accepted {
            inner.state = State::WaitingMessage;
        }
        message
    }

    /// Empty before the peer's SPAKE2 message is processed.
    fn get_auth_key(&self) -> Vec<u8> {
        self.shared.auth_key.get().cloned().unwrap_or_default()
    }

    fn get_session_policies(&self) -> Option<&SessionPolicies> {
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::rc::Rc;

    use crypto_s1::hash::sha256;
    use crypto_s1::primitives::Primitives;
    use crypto_s1::reference::ReferencePrimitives;

    use super::*;

    const KHOST_ID: &str = "alice@gmail.com/123";
    const KCLIENT_ID: &str = "alice@gmail.com/abc";
    const KTEST_SHARED_SECRET: &str = "1234-1234-5678";
    const KTEST_SHARED_SECRET_BAD: &str = "0000-0000-0001";
    /// The C++ fixture reads a test certificate from the source tree. This
    /// authenticator only passes the bytes along, so any non-empty value
    /// exercises the same path.
    const KHOST_CERT: &str = "stand-in host certificate";

    /// A stand-in for BoringSSL's SPAKE2, for the tests only. It has the same
    /// message flow and the same key agreement: both peers derive the same key
    /// when they have the same secret, and different keys otherwise. The key
    /// is SHA-256 over the secret and the two fixed messages, so it is not the
    /// SPAKE2 key.
    struct FakeSpake2Context {
        primitives: Rc<dyn Primitives>,
        is_host: bool,
        secret: Vec<u8>,
    }

    impl FakeSpake2Context {
        fn own_message(&self) -> &'static [u8] {
            if self.is_host {
                b"fake-spake2-host"
            } else {
                b"fake-spake2-client"
            }
        }
    }

    impl Spake2Context for FakeSpake2Context {
        fn generate_msg(&mut self, password: &[u8]) -> Option<Vec<u8>> {
            self.secret = password.to_vec();
            Some(self.own_message().to_vec())
        }

        fn process_msg(&mut self, peer_msg: &[u8]) -> Option<Vec<u8>> {
            let (alice, bob): (&[u8], &[u8]) = if self.is_host {
                (peer_msg, self.own_message())
            } else {
                (self.own_message(), peer_msg)
            };
            let mut data = self.secret.clone();
            data.extend_from_slice(alice);
            data.extend_from_slice(bob);
            Some(sha256(self.primitives.as_ref(), &data).to_vec())
        }
    }

    struct FakeSpake2Backend {
        primitives: Rc<dyn Primitives>,
    }

    impl Spake2Backend for FakeSpake2Backend {
        fn primitives(&self) -> &dyn Primitives {
            self.primitives.as_ref()
        }

        fn new_context(
            &self,
            is_host: bool,
            _local_id: &[u8],
            _remote_id: &[u8],
        ) -> Box<dyn Spake2Context> {
            Box::new(FakeSpake2Context {
                primitives: self.primitives.clone(),
                is_host,
                secret: Vec::new(),
            })
        }
    }

    pub(crate) fn backend() -> Rc<dyn Spake2Backend> {
        Rc::new(FakeSpake2Backend {
            primitives: Rc::new(ReferencePrimitives),
        })
    }

    /// `ContinueAuthExchangeWith`: sends the next message from `sender` to
    /// `receiver`, and continues from the receiver's resume callback until the
    /// authentication completes.
    fn continue_auth_exchange(mut sender: Spake2Authenticator, mut receiver: Spake2Authenticator) {
        if matches!(sender.state(), State::Accepted | State::Rejected) {
            return;
        }
        assert_ne!(sender.state(), State::WaitingMessage);
        assert_eq!(sender.state(), State::MessageReady);
        let message = sender.get_next_message();
        assert!(!message.is_empty());
        assert_ne!(sender.state(), State::MessageReady);
        assert_eq!(receiver.state(), State::WaitingMessage);
        let next_receiver = receiver.clone();
        let next_sender = sender.clone();
        receiver.process_message(
            &message,
            Box::new(move || continue_auth_exchange(next_receiver, next_sender)),
        );
    }

    fn init_authenticators(
        client_secret: &str,
        host_secret: &str,
    ) -> (Spake2Authenticator, Spake2Authenticator) {
        let host = Spake2Authenticator::create_for_host(
            KHOST_ID,
            KCLIENT_ID,
            KHOST_CERT,
            host_secret,
            State::WaitingMessage,
            backend(),
        );
        let client = Spake2Authenticator::create_for_client(
            KCLIENT_ID,
            KHOST_ID,
            client_secret,
            State::MessageReady,
            backend(),
        );
        (host, client)
    }

    #[test]
    fn successful_auth() {
        let (host, client) = init_authenticators(KTEST_SHARED_SECRET, KTEST_SHARED_SECRET);
        continue_auth_exchange(client.clone(), host.clone());
        assert_eq!(host.state(), State::Accepted);
        assert_eq!(client.state(), State::Accepted);
        assert_eq!(host.get_auth_key(), client.get_auth_key());
        assert_eq!(host.get_auth_key().len(), 32);
    }

    // Verify that connection is rejected when secrets don't match.
    #[test]
    fn invalid_secret() {
        let (mut host, mut client) =
            init_authenticators(KTEST_SHARED_SECRET_BAD, KTEST_SHARED_SECRET);
        continue_auth_exchange(client.clone(), host.clone());
        assert_eq!(client.state(), State::Rejected);
        assert_eq!(
            client.rejection_reason(),
            RejectionReason::InvalidCredentials
        );

        // Change `client` so that we can get the last message.
        client.set_state_for_test(State::MessageReady);
        let message = client.get_next_message();
        assert!(!message.is_empty());
        assert_eq!(client.state(), State::WaitingMessage);

        host.process_message(&message, Box::new(|| {}));
        // This assumes that Spake2Authenticator::ProcessMessage runs synchronously.
        assert_eq!(host.state(), State::Rejected);
    }
}
