// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Fakes for the unit tests of this crate.
//!
//! The C++ tests use `FakeSignalStrategy`, `FakeOAuthTokenGetter` and the
//! fixed RSA key of `remoting/base/test_rsa_key_pair.h`. The key library of the
//! C++ tests is BoringSSL. The library here makes keys that are only bytes, so
//! the tests that need a key pair generate one and compare with its public key.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::time::TimeDelta;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};
use remoting_base_s1::oauth_token_getter::{OAuthTokenGetter, TokenCallback, TokenStatus};
use remoting_base_s1::oauth_token_info::OAuthTokenInfo;
use remoting_host_s12::signal_strategy::{
    Error, Listener as SignalListener, SignalStrategy, State,
};
use remoting_signaling_4::signaling_address::SignalingAddress;

/// A key library whose keys are byte strings. It makes RSA keys and marshals
/// their public part. The other methods return the failure value of their C++
/// function, since the tests that use this library do not call them.
#[derive(Debug, Default)]
pub struct FakeKeyLibrary;

impl KeyLibrary for FakeKeyLibrary {
    type Key = Vec<u8>;

    fn key_id(&self, _key: &Self::Key) -> KeyId {
        KeyId::Rsa
    }

    fn ec_curve(&self, _key: &Self::Key) -> Option<Curve> {
        None
    }

    fn key_bits(&self, _key: &Self::Key) -> usize {
        2048
    }

    fn key_size(&self, _key: &Self::Key) -> usize {
        256
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }

    fn generate_rsa(&self, _bits: usize) -> Option<Self::Key> {
        Some(b"fake-rsa-private-key".to_vec())
    }

    fn generate(&self, _algorithm: Algorithm) -> Option<Self::Key> {
        None
    }

    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }

    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<Self::Key> {
        None
    }

    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<Self::Key> {
        None
    }

    fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Self::Key> {
        None
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<Self::Key> {
        None
    }

    fn raw_public_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Self::Key> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Self::Key> {
        None
    }

    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<Self::Key> {
        None
    }

    fn copy_public_key(&self, _key: &Self::Key) -> Option<Self::Key> {
        None
    }

    fn marshal_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, key: &Self::Key) -> Option<Vec<u8>> {
        let mut public = b"fake-public-key:".to_vec();
        public.extend_from_slice(key);
        Some(public)
    }

    fn marshal_rsa_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn raw_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn raw_public_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn private_seed(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &Self::Key, _theirs: &Self::Key, _out: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &Self::Key, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _key: &Self::Key, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }

    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn ecdsa_sig_from_der(&self, _der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }

    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// The signal strategy of the tests. It only keeps its state and its listeners.
/// The tests change the state with [`FakeSignalStrategy::set_state`], which
/// calls the listeners outside of the borrow of the strategy, as the listeners
/// may remove themselves.
pub struct FakeSignalStrategy {
    state: State,
    local_address: SignalingAddress,
    listeners: Vec<Weak<RefCell<dyn SignalListener<JingleMessage = (), JingleMessageReply = ()>>>>,
}

impl FakeSignalStrategy {
    /// A disconnected strategy with the local address `local_address`.
    pub fn new(local_address: SignalingAddress) -> Self {
        Self {
            state: State::Disconnected,
            local_address,
            listeners: Vec::new(),
        }
    }

    /// Changes the state to `state` and tells the listeners.
    pub fn set_state(strategy: &Rc<RefCell<Self>>, state: State) {
        let listeners: Vec<_> = {
            let mut this = strategy.borrow_mut();
            this.state = state;
            this.listeners.iter().filter_map(Weak::upgrade).collect()
        };
        for listener in listeners {
            listener.borrow_mut().on_signaling_state_changed(state);
        }
    }
}

impl SignalStrategy for FakeSignalStrategy {
    type JingleMessage = ();
    type JingleMessageReply = ();
    type Listener = dyn SignalListener<JingleMessage = (), JingleMessageReply = ()>;

    fn connect(&mut self) {
        self.state = State::Connecting;
    }

    fn disconnect(&mut self) {
        self.state = State::Disconnected;
    }

    fn get_state(&self) -> State {
        self.state
    }

    fn get_error(&self) -> Error {
        Error::Ok
    }

    fn get_local_address(&self) -> &SignalingAddress {
        &self.local_address
    }

    fn add_listener(&mut self, listener: Weak<RefCell<Self::Listener>>) {
        self.listeners.push(listener);
    }

    fn remove_listener(&mut self, listener: &Weak<RefCell<Self::Listener>>) {
        self.listeners
            .retain(|candidate| !Weak::ptr_eq(candidate, listener));
    }

    fn send_message(&mut self, _message: ()) -> bool {
        false
    }

    fn send_reply(&mut self, _message: ()) -> bool {
        false
    }

    fn get_next_id(&mut self) -> String {
        String::new()
    }
}

/// An OAuth token getter that always gives the same token.
pub struct FakeOAuthTokenGetter;

impl OAuthTokenGetter for FakeOAuthTokenGetter {
    fn call_with_token(&mut self, on_access_token: TokenCallback) {
        on_access_token(
            TokenStatus::Success,
            &OAuthTokenInfo::new("fake_access_token"),
        );
    }

    fn invalidate_cache(&mut self) {}
}

/// The timeout of the support IDs that the tests expect: five minutes.
pub const SUPPORT_ID_LIFETIME: TimeDelta = TimeDelta::from_minutes(5);
