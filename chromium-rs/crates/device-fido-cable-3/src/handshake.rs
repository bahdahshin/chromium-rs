// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The caBLE v2 handshake, from `v2_handshake.cc`: key derivation, the Noise
//! handshakes, the post-handshake `Crypter`, and pairing signatures.
//!
//! Hashes, ciphers, P-256 and Noise come from the traits in `traits`.

use crate::constants::{P256_X962_LENGTH, PSK_SIZE, QR_SEED_SIZE};
use crate::traits::{Crypto, NoiseHandshakeType, NoiseState};
use crate::util::constant_time_eq;

/// Largest sequence number. Beyond it, every operation fails. This is far more
/// than any caBLE exchange will use.
const MAX_SEQUENCE: u32 = (1 << 24) - 1;

/// The length of a handshake response: an ephemeral point, then an empty
/// AES-GCM ciphertext, which is a 16-byte tag.
pub const RESPONSE_SIZE: usize = P256_X962_LENGTH + 16;

/// The hash of the handshake transcript. It can be used to bind signatures to
/// the connection.
pub type HandshakeHash = [u8; 32];

/// `HandshakeResult`: a `Crypter` and the handshake hash, or `None` on failure.
pub type HandshakeResult = Option<(Crypter, HandshakeHash)>;

/// `DerivedValueType`. These values are protocol constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum DerivedValueType {
    EidKey = 1,
    TunnelId = 2,
    Psk = 3,
    PairedSecret = 4,
    IdentityKeySeed = 5,
    PerContactIdSecret = 6,
}

/// `internal::Derive`. Fills `out` with HKDF over `secret`, with `nonce` as the
/// salt. The info is the type, in native byte order, as the C++ writes it.
pub fn derive_into<C: Crypto>(
    crypto: &C,
    out: &mut [u8],
    secret: &[u8],
    nonce: &[u8],
    ty: DerivedValueType,
) {
    let type32 = ty as u32;
    crypto.hkdf_sha256(out, secret, nonce, &type32.to_ne_bytes());
}

/// `Derive<N>`: a sub-secret of `N` bytes.
pub fn derive<C: Crypto, const N: usize>(
    crypto: &C,
    secret: &[u8],
    nonce: &[u8],
    ty: DerivedValueType,
) -> [u8; N] {
    let mut out = [0u8; N];
    derive_into(crypto, &mut out, secret, nonce, ty);
    out
}

/// `IdentityKey`: the P-256 key for the device, derived from its root secret.
pub fn identity_key<C: Crypto>(crypto: &C, root_secret: &[u8; 32]) -> Option<C::Key> {
    let seed: [u8; QR_SEED_SIZE] =
        derive::<C, QR_SEED_SIZE>(crypto, root_secret, &[], DerivedValueType::IdentityKeySeed);
    crypto.p256_key_from_seed(&seed)
}

/// `Crypter`: encrypts and decrypts the messages after the handshake.
///
/// Each message is padded to a multiple of 32 bytes. The last byte of the
/// padded message is the number of zero bytes added before it. Each message
/// uses the next counter as its nonce, so both sides must count in step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crypter {
    read_key: [u8; 32],
    write_key: [u8; 32],
    read_sequence_num: u32,
    write_sequence_num: u32,
}

/// `ConstructNonce`: twelve bytes, eight zeros then the counter, big-endian.
fn construct_nonce(counter: u32) -> Option<[u8; 12]> {
    if counter > MAX_SEQUENCE {
        return None;
    }
    let mut nonce = [0u8; 12];
    if let Some(tail) = nonce.get_mut(8..) {
        tail.copy_from_slice(&counter.to_be_bytes());
    }
    Some(nonce)
}

const CRYPTER_PADDING_GRANULARITY: usize = 32;

impl Crypter {
    pub fn new(read_key: [u8; 32], write_key: [u8; 32]) -> Self {
        Self {
            read_key,
            write_key,
            read_sequence_num: 0,
            write_sequence_num: 0,
        }
    }

    /// `Crypter::Encrypt`. Replaces `message` with the ciphertext. Returns
    /// false on failure, and then leaves `message` alone.
    pub fn encrypt<C: Crypto>(&mut self, crypto: &C, message: &mut Vec<u8>) -> bool {
        const G: usize = CRYPTER_PADDING_GRANULARITY;
        // Round up the message plus its one length byte to a multiple of G.
        let Some(padded_size) = message
            .len()
            .checked_add(1)
            .and_then(|n| n.checked_add(G - 1))
            .map(|n| n & !(G - 1))
        else {
            return false;
        };
        let Some(num_zeros) = padded_size
            .checked_sub(message.len())
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| u8::try_from(n).ok())
        else {
            return false;
        };

        let mut padded_message = Vec::with_capacity(padded_size);
        padded_message.extend_from_slice(message);
        padded_message.resize(padded_size - 1, 0);
        padded_message.push(num_zeros);

        // The counter advances even when the nonce is refused, as in the C++.
        let counter = self.write_sequence_num;
        self.write_sequence_num = self.write_sequence_num.wrapping_add(1);
        let Some(nonce) = construct_nonce(counter) else {
            return false;
        };

        *message = crypto.aes256_gcm_seal(&self.write_key, &nonce, &padded_message);
        true
    }

    /// `Crypter::Decrypt`. On success, writes the plaintext to `out_plaintext`.
    /// The read counter moves on once the ciphertext authenticates, even if the
    /// padding is then found to be bad.
    pub fn decrypt<C: Crypto>(
        &mut self,
        crypto: &C,
        ciphertext: &[u8],
        out_plaintext: &mut Vec<u8>,
    ) -> bool {
        let Some(nonce) = construct_nonce(self.read_sequence_num) else {
            return false;
        };
        let Some(mut plaintext) = crypto.aes256_gcm_open(&self.read_key, &nonce, ciphertext) else {
            return false;
        };
        self.read_sequence_num = self.read_sequence_num.wrapping_add(1);

        let Some(&last) = plaintext.last() else {
            return false;
        };
        let padding_length = usize::from(last);
        let Some(end) = plaintext
            .len()
            .checked_sub(padding_length)
            .and_then(|n| n.checked_sub(1))
        else {
            return false;
        };
        plaintext.truncate(end);
        *out_plaintext = plaintext;
        true
    }

    /// `IsCounterpartyOfForTesting`: true if `other` has the same keys, swapped.
    pub fn is_counterparty_of_for_testing(&self, other: &Crypter) -> bool {
        self.read_key == other.write_key && self.write_key == other.read_key
    }
}

/// `HandshakeInitiator`: starts a handshake and processes the one response.
/// The desktop always initiates.
pub struct HandshakeInitiator<'a, C: Crypto, N: NoiseState> {
    crypto: &'a C,
    noise: N,
    psk: Option<[u8; PSK_SIZE]>,
    peer_identity: Option<[u8; P256_X962_LENGTH]>,
    local_identity: Option<C::Key>,
    ephemeral_key: Option<C::Key>,
}

impl<'a, C: Crypto, N: NoiseState> HandshakeInitiator<'a, C, N> {
    /// `psk` comes from the nonce and the QR or pairing secret. `None` for
    /// enclave handshakes.
    ///
    /// `peer_identity` is set for a paired handshake. It is the peer's P-256
    /// key. Otherwise this is a QR handshake and `identity_seed` is the seed of
    /// this client's key. Exactly one of the two must be given.
    pub fn new(
        crypto: &'a C,
        psk: Option<&[u8; PSK_SIZE]>,
        peer_identity: Option<&[u8; P256_X962_LENGTH]>,
        identity_seed: Option<&[u8; QR_SEED_SIZE]>,
    ) -> Self {
        Self {
            crypto,
            noise: N::new(),
            psk: psk.copied(),
            peer_identity: peer_identity.copied(),
            local_identity: identity_seed.and_then(|seed| crypto.p256_key_from_seed(seed)),
            ephemeral_key: None,
        }
    }

    /// `BuildInitialMessage`: the first handshake message, sent to the peer.
    ///
    /// Returns `None` if the inputs do not allow a handshake. The C++ would
    /// dereference a missing value here.
    pub fn build_initial_message(&mut self) -> Option<Vec<u8>> {
        let crypto = self.crypto;
        match (self.psk, self.peer_identity) {
            (None, Some(peer)) => {
                self.noise.init(NoiseHandshakeType::NK);
                self.noise.mix_hash(&[0]);
                self.noise.mix_hash(&peer);
            }
            (Some(psk), Some(peer)) => {
                // NKpsk0: the peer identity is known, so the pattern checks it.
                self.noise.init(NoiseHandshakeType::NKpsk0);
                self.noise.mix_hash(&[0]);
                self.noise.mix_hash(&peer);
                self.noise.mix_key_and_hash(&psk);
            }
            (Some(psk), None) => {
                let identity = self.local_identity.as_ref()?;
                let identity_public = crypto.p256_public_uncompressed(identity);
                self.noise.init(NoiseHandshakeType::KNpsk0);
                self.noise.mix_hash(&[1]);
                self.noise.mix_hash(&identity_public);
                self.noise.mix_key_and_hash(&psk);
            }
            (None, None) => return None,
        }

        let ephemeral = crypto.p256_generate_key()?;
        let ephemeral_public = crypto.p256_public_uncompressed(&ephemeral);
        self.noise.mix_hash(&ephemeral_public);
        self.noise.mix_key(&ephemeral_public);

        if let Some(peer) = self.peer_identity {
            // With a known peer, the NKpsk0 pattern also mixes an ECDH between
            // the ephemeral key and the peer's identity. Other browsers that
            // know the PSK cannot then impersonate the authenticator.
            let peer_point = crypto.p256_point_from_x962(&peer)?;
            let es_key = crypto.p256_ecdh(&peer_point, &ephemeral)?;
            self.noise.mix_key(&es_key);
        }

        let ciphertext = self.noise.encrypt_and_hash(&[]);
        let mut message = Vec::with_capacity(ephemeral_public.len() + ciphertext.len());
        message.extend_from_slice(&ephemeral_public);
        message.extend_from_slice(&ciphertext);
        self.ephemeral_key = Some(ephemeral);
        Some(message)
    }

    /// `ProcessResponse`: checks the peer's response. On success, returns the
    /// `Crypter` and the handshake hash.
    pub fn process_response(&mut self, response: &[u8]) -> HandshakeResult {
        if response.len() != RESPONSE_SIZE {
            return None;
        }
        let (peer_point_bytes, ciphertext) = response.split_first_chunk::<P256_X962_LENGTH>()?;

        let crypto = self.crypto;
        let ephemeral = self.ephemeral_key.as_ref()?;
        let peer_point = crypto.p256_point_from_x962(peer_point_bytes)?;
        let shared_key_ee = crypto.p256_ecdh(&peer_point, ephemeral)?;

        self.noise.mix_hash(peer_point_bytes);
        self.noise.mix_key(peer_point_bytes);
        self.noise.mix_key(&shared_key_ee);

        if let Some(identity) = self.local_identity.as_ref() {
            let shared_key_se = crypto.p256_ecdh(&peer_point, identity)?;
            self.noise.mix_key(&shared_key_se);
        }

        let plaintext = self.noise.decrypt_and_hash(ciphertext)?;
        if !plaintext.is_empty() {
            return None;
        }

        let (write_key, read_key) = self.noise.traffic_keys();
        Some((
            Crypter::new(read_key, write_key),
            self.noise.handshake_hash(),
        ))
    }
}

/// `RespondToHandshake`. The phone runs this, since the desktop speaks first.
///
/// `identity` is the phone's key for a paired handshake. `peer_identity` is the
/// peer's key from a QR code. Exactly one of the two must be given.
/// On success, the response is appended to `out_response`.
pub fn respond_to_handshake<C: Crypto, N: NoiseState>(
    crypto: &C,
    psk: Option<&[u8; PSK_SIZE]>,
    identity: Option<C::Key>,
    peer_identity: Option<&[u8; P256_X962_LENGTH]>,
    input: &[u8],
    out_response: &mut Vec<u8>,
) -> HandshakeResult {
    let (peer_point_bytes, ciphertext) = input.split_first_chunk::<P256_X962_LENGTH>()?;

    let identity_public = identity
        .as_ref()
        .map(|key| crypto.p256_public_uncompressed(key));
    let mut noise = N::new();
    match (psk, identity_public, peer_identity) {
        (None, Some(identity_public), _) => {
            noise.init(NoiseHandshakeType::NK);
            noise.mix_hash(&[0]);
            noise.mix_hash(&identity_public);
        }
        (Some(psk), Some(identity_public), _) => {
            noise.init(NoiseHandshakeType::NKpsk0);
            noise.mix_hash(&[0]);
            noise.mix_hash(&identity_public);
            noise.mix_key_and_hash(psk);
        }
        (Some(psk), None, Some(peer)) => {
            noise.init(NoiseHandshakeType::KNpsk0);
            noise.mix_hash(&[1]);
            noise.mix_hash(peer);
            noise.mix_key_and_hash(psk);
        }
        _ => return None,
    }

    noise.mix_hash(peer_point_bytes);
    noise.mix_key(peer_point_bytes);

    let ephemeral = crypto.p256_generate_key()?;
    let peer_point = crypto.p256_point_from_x962(peer_point_bytes)?;

    if let Some(identity) = identity.as_ref() {
        let es_key = crypto.p256_ecdh(&peer_point, identity)?;
        noise.mix_key(&es_key);
    }

    let plaintext = noise.decrypt_and_hash(ciphertext)?;
    if !plaintext.is_empty() {
        return None;
    }

    let ephemeral_public = crypto.p256_public_uncompressed(&ephemeral);
    noise.mix_hash(&ephemeral_public);
    noise.mix_key(&ephemeral_public);

    let shared_key_ee = crypto.p256_ecdh(&peer_point, &ephemeral)?;
    noise.mix_key(&shared_key_ee);

    if let Some(peer) = peer_identity {
        let peer_identity_point = crypto.p256_point_from_x962(peer)?;
        let shared_key_se = crypto.p256_ecdh(&peer_identity_point, &ephemeral)?;
        noise.mix_key(&shared_key_se);
    }

    let my_ciphertext = noise.encrypt_and_hash(&[]);
    out_response.extend_from_slice(&ephemeral_public);
    out_response.extend_from_slice(&my_ciphertext);

    let (read_key, write_key) = noise.traffic_keys();
    Some((Crypter::new(read_key, write_key), noise.handshake_hash()))
}

/// `PairingSignature`: an HMAC over the handshake hash, keyed by the ECDH
/// secret between `identity_key` and the peer. `None` if the peer point is
/// not valid.
fn pairing_signature<C: Crypto>(
    crypto: &C,
    identity_key: &C::Key,
    peer_public_key_x962: &[u8; P256_X962_LENGTH],
    handshake_hash: &HandshakeHash,
) -> Option<[u8; 32]> {
    let peer_point = crypto.p256_point_from_x962(peer_public_key_x962)?;
    let shared_secret = crypto.p256_ecdh(&peer_point, identity_key)?;
    Some(crypto.hmac_sha256(&shared_secret, handshake_hash))
}

/// `VerifyPairingSignature`: true if `signature` is the signature of
/// `handshake_hash` by the peer's key, given the identity seed.
pub fn verify_pairing_signature<C: Crypto>(
    crypto: &C,
    identity_seed: &[u8; QR_SEED_SIZE],
    peer_public_key_x962: &[u8; P256_X962_LENGTH],
    handshake_hash: &HandshakeHash,
    signature: &[u8],
) -> bool {
    if crypto.p256_point_from_x962(peer_public_key_x962).is_none() {
        return false;
    }
    let Some(identity_key) = crypto.p256_key_from_seed(identity_seed) else {
        return false;
    };
    let Some(expected) =
        pairing_signature(crypto, &identity_key, peer_public_key_x962, handshake_hash)
    else {
        return false;
    };
    constant_time_eq(&expected, signature)
}

/// `CalculatePairingSignature`: a signature that `verify_pairing_signature`
/// accepts.
///
/// Returns `None` where the C++ CHECK-fails, for a peer point that is not on
/// the curve.
pub fn calculate_pairing_signature<C: Crypto>(
    crypto: &C,
    identity_key: &C::Key,
    peer_public_key_x962: &[u8; P256_X962_LENGTH],
    handshake_hash: &HandshakeHash,
) -> Option<Vec<u8>> {
    pairing_signature(crypto, identity_key, peer_public_key_x962, handshake_hash)
        .map(|sig| sig.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_is_eight_zeros_then_the_big_endian_counter() {
        assert_eq!(
            construct_nonce(0x0001_0203),
            Some([0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3])
        );
        assert_eq!(construct_nonce(MAX_SEQUENCE).map(|n| n[11]), Some(0xff));
        assert_eq!(construct_nonce(MAX_SEQUENCE + 1), None);
    }

    #[test]
    fn response_is_a_point_and_an_empty_ciphertext_tag() {
        assert_eq!(RESPONSE_SIZE, 65 + 16);
    }
}

#[cfg(test)]
mod recording_tests {
    //! Tests of the message layout and of the order of the key-schedule calls.
    //!
    //! The fakes record every call, in order, into a thread-local log. A fake
    //! key carries a label, and a point is the public key of a label. ECDH is
    //! `label ^ label`, which is symmetric as real ECDH is. The fake Noise hash
    //! depends on every input in order, so the two sides agree only when they
    //! mix the same values in the same order. The output bytes are not checked
    //! against the C++ vectors: those need real primitives.

    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::traits::NoiseHandshakeType;

    const PEER_LABEL: u8 = 0x55;
    const RESPONDER_LABEL: u8 = 0x07;
    const INITIATOR_EPHEMERAL: u8 = 0xe0;
    const RESPONDER_EPHEMERAL: u8 = 0xe1;
    const PSK: [u8; PSK_SIZE] = [0x77; PSK_SIZE];
    const IDENTITY_SEED: [u8; QR_SEED_SIZE] = [0x02; QR_SEED_SIZE];

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum NoiseCall {
        Init(NoiseHandshakeType),
        MixHash(Vec<u8>),
        MixKey(Vec<u8>),
        MixKeyAndHash(Vec<u8>),
        EncryptAndHash(Vec<u8>),
        DecryptAndHash(Vec<u8>),
        HandshakeHash,
        TrafficKeys,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Call {
        Noise(NoiseCall),
        KeyFromSeed([u8; QR_SEED_SIZE]),
        Generate(u8),
        Ecdh {
            peer: u8,
            key: u8,
        },
        Hkdf {
            secret: Vec<u8>,
            salt: Vec<u8>,
            info: Vec<u8>,
            out_len: usize,
        },
        Hmac {
            key: Vec<u8>,
            data: Vec<u8>,
        },
        GcmSeal {
            key: [u8; 32],
            nonce: [u8; 12],
            plaintext: Vec<u8>,
        },
        GcmOpen {
            key: [u8; 32],
            nonce: [u8; 12],
            ciphertext: Vec<u8>,
        },
    }

    thread_local! {
        static CALLS: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
    }

    fn record(call: Call) {
        CALLS.with(|calls| calls.borrow_mut().push(call));
    }

    fn record_noise(call: NoiseCall) {
        record(Call::Noise(call));
    }

    /// Returns the calls made since the last call to this function.
    fn take_calls() -> Vec<Call> {
        CALLS.with(|calls| std::mem::take(&mut *calls.borrow_mut()))
    }

    /// Hashes `data` into `acc`, in order. This is not a real hash.
    fn fold(acc: u64, tag: u8, data: &[u8]) -> u64 {
        data.iter()
            .fold(acc.rotate_left(7) ^ u64::from(tag), |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
            })
    }

    /// Expands a hash into `N` bytes. This is not a real KDF.
    fn expand<const N: usize>(acc: u64, salt: u8) -> [u8; N] {
        let mut state = acc ^ u64::from(salt).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut out = [0u8; N];
        for slot in &mut out {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            *slot = (state >> 56) as u8;
        }
        out
    }

    fn gcm_tag(key: &[u8; 32], nonce: &[u8; 12], plaintext: &[u8]) -> [u8; 16] {
        expand(
            fold(fold(fold(0, 0x47, key), 0x4e, nonce), 0x50, plaintext),
            0x47,
        )
    }

    /// The uncompressed public key of `label`. Every byte after the type byte
    /// is the label, so `label_of` can read it back.
    fn public_of(label: u8) -> [u8; P256_X962_LENGTH] {
        let mut out = [label; P256_X962_LENGTH];
        if let Some(tag) = out.first_mut() {
            *tag = 4;
        }
        out
    }

    /// The label of a point made by `public_of`. `None` for any other bytes.
    fn label_of(bytes: &[u8]) -> Option<u8> {
        let (&tag, body) = bytes.split_first()?;
        let (&label, rest) = body.split_first()?;
        let valid = tag == 4 && bytes.len() == P256_X962_LENGTH && rest.iter().all(|&b| b == label);
        valid.then_some(label)
    }

    fn nonce_of(counter: u8) -> [u8; 12] {
        let mut nonce = [0u8; 12];
        if let Some(last) = nonce.last_mut() {
            *last = counter;
        }
        nonce
    }

    /// Splits a message into its leading point and the rest.
    fn split_point(bytes: &[u8]) -> (&[u8], &[u8]) {
        bytes
            .split_at_checked(P256_X962_LENGTH)
            .expect("the message holds a point")
    }

    /// The fake crypto. Generated keys get labels from `0xe0` upward.
    #[derive(Debug, Default)]
    struct FakeCrypto {
        generated: Cell<u8>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct FakeKey(u8);

    impl Crypto for FakeCrypto {
        type Key = FakeKey;
        type Point = u8;

        fn sha256(&self, data: &[u8]) -> [u8; 32] {
            expand(fold(0x5a5a, 0x55, data), 0x55)
        }

        fn hmac_sha256(&self, key: &[u8], data: &[u8]) -> [u8; 32] {
            record(Call::Hmac {
                key: key.to_vec(),
                data: data.to_vec(),
            });
            expand(fold(fold(0x4d, 0x48, key), 0x49, data), 0x48)
        }

        fn hkdf_sha256(&self, out: &mut [u8], secret: &[u8], salt: &[u8], info: &[u8]) {
            record(Call::Hkdf {
                secret: secret.to_vec(),
                salt: salt.to_vec(),
                info: info.to_vec(),
                out_len: out.len(),
            });
            let stream: [u8; 32] = expand(
                fold(fold(fold(0x4b, 0x4b, secret), 0x4c, salt), 0x4d, info),
                0x4b,
            );
            for (dst, src) in out.iter_mut().zip(stream) {
                *dst = src;
            }
        }

        fn aes256_encrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
            panic!("AES is not used by these tests")
        }

        fn aes256_decrypt_block(&self, _: &[u8; 32], _: &[u8; 16]) -> [u8; 16] {
            panic!("AES is not used by these tests")
        }

        fn aes256_gcm_seal(&self, key: &[u8; 32], nonce: &[u8; 12], plaintext: &[u8]) -> Vec<u8> {
            record(Call::GcmSeal {
                key: *key,
                nonce: *nonce,
                plaintext: plaintext.to_vec(),
            });
            let mut out = plaintext.to_vec();
            out.extend_from_slice(&gcm_tag(key, nonce, plaintext));
            out
        }

        fn aes256_gcm_open(
            &self,
            key: &[u8; 32],
            nonce: &[u8; 12],
            ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            record(Call::GcmOpen {
                key: *key,
                nonce: *nonce,
                ciphertext: ciphertext.to_vec(),
            });
            let split = ciphertext.len().checked_sub(16)?;
            let (plaintext, tag) = ciphertext.split_at_checked(split)?;
            (tag == gcm_tag(key, nonce, plaintext).as_slice()).then(|| plaintext.to_vec())
        }

        fn p256_key_from_seed(&self, seed: &[u8; 32]) -> Option<FakeKey> {
            record(Call::KeyFromSeed(*seed));
            seed.first().map(|&label| FakeKey(label))
        }

        fn p256_generate_key(&self) -> Option<FakeKey> {
            let n = self.generated.get();
            self.generated.set(n.checked_add(1)?);
            let label = INITIATOR_EPHEMERAL.checked_add(n)?;
            record(Call::Generate(label));
            Some(FakeKey(label))
        }

        fn p256_public_uncompressed(&self, key: &FakeKey) -> [u8; 65] {
            public_of(key.0)
        }

        fn p256_public_compressed(&self, key: &FakeKey) -> [u8; 33] {
            let mut out = [key.0; 33];
            if let Some(tag) = out.first_mut() {
                *tag = 2;
            }
            out
        }

        /// Accepts only the uncompressed points that `public_of` makes.
        fn p256_point_from_x962(&self, bytes: &[u8]) -> Option<u8> {
            label_of(bytes)
        }

        fn p256_point_to_uncompressed(&self, point: &u8) -> [u8; 65] {
            public_of(*point)
        }

        fn p256_ecdh(&self, peer: &u8, key: &FakeKey) -> Option<[u8; 32]> {
            record(Call::Ecdh {
                peer: *peer,
                key: key.0,
            });
            Some([*peer ^ key.0; 32])
        }
    }

    /// The fake Noise state. Its hash depends on each input, in order, so the
    /// final keys agree only if both sides make the same calls.
    #[derive(Debug)]
    struct FakeNoise {
        acc: u64,
    }

    fn pattern_byte(handshake: NoiseHandshakeType) -> u8 {
        match handshake {
            NoiseHandshakeType::KNpsk0 => 1,
            NoiseHandshakeType::NKpsk0 => 2,
            NoiseHandshakeType::NK => 3,
        }
    }

    impl NoiseState for FakeNoise {
        fn new() -> Self {
            Self { acc: 0x5eed }
        }

        fn init(&mut self, handshake: NoiseHandshakeType) {
            record_noise(NoiseCall::Init(handshake));
            self.acc = fold(0x5eed, 0x10, &[pattern_byte(handshake)]);
        }

        fn mix_hash(&mut self, data: &[u8]) {
            record_noise(NoiseCall::MixHash(data.to_vec()));
            self.acc = fold(self.acc, 0x01, data);
        }

        fn mix_key(&mut self, ikm: &[u8]) {
            record_noise(NoiseCall::MixKey(ikm.to_vec()));
            self.acc = fold(self.acc, 0x02, ikm);
        }

        fn mix_key_and_hash(&mut self, ikm: &[u8]) {
            record_noise(NoiseCall::MixKeyAndHash(ikm.to_vec()));
            self.acc = fold(self.acc, 0x03, ikm);
        }

        fn encrypt_and_hash(&mut self, plaintext: &[u8]) -> Vec<u8> {
            record_noise(NoiseCall::EncryptAndHash(plaintext.to_vec()));
            let tag: [u8; 16] = expand(self.acc, 0x45);
            let mut out = plaintext.to_vec();
            out.extend_from_slice(&tag);
            self.acc = fold(self.acc, 0x04, &out);
            out
        }

        fn decrypt_and_hash(&mut self, ciphertext: &[u8]) -> Option<Vec<u8>> {
            record_noise(NoiseCall::DecryptAndHash(ciphertext.to_vec()));
            let split = ciphertext.len().checked_sub(16)?;
            let (plaintext, tag) = ciphertext.split_at_checked(split)?;
            let expected: [u8; 16] = expand(self.acc, 0x45);
            if tag != expected.as_slice() {
                return None;
            }
            self.acc = fold(self.acc, 0x04, ciphertext);
            Some(plaintext.to_vec())
        }

        fn handshake_hash(&self) -> [u8; 32] {
            record_noise(NoiseCall::HandshakeHash);
            expand(self.acc, 0x03)
        }

        fn traffic_keys(&self) -> ([u8; 32], [u8; 32]) {
            record_noise(NoiseCall::TrafficKeys);
            (expand(self.acc, 0x01), expand(self.acc, 0x02))
        }
    }

    /// Runs a whole handshake between two fakes that share one crypto
    /// instance. Returns the initiator's and the responder's results.
    fn round_trip(
        psk: Option<[u8; PSK_SIZE]>,
        initiator_peer: Option<[u8; P256_X962_LENGTH]>,
        initiator_seed: Option<[u8; QR_SEED_SIZE]>,
        responder_seed: Option<[u8; QR_SEED_SIZE]>,
        responder_peer: Option<[u8; P256_X962_LENGTH]>,
    ) -> (Crypter, HandshakeHash, Crypter, HandshakeHash) {
        let crypto = FakeCrypto::default();
        let mut initiator = HandshakeInitiator::<FakeCrypto, FakeNoise>::new(
            &crypto,
            psk.as_ref(),
            initiator_peer.as_ref(),
            initiator_seed.as_ref(),
        );
        let message = initiator
            .build_initial_message()
            .expect("the initiator has a key");
        let identity = responder_seed.and_then(|seed| crypto.p256_key_from_seed(&seed));
        let mut response = Vec::new();
        let (responder, responder_hash) = respond_to_handshake::<FakeCrypto, FakeNoise>(
            &crypto,
            psk.as_ref(),
            identity,
            responder_peer.as_ref(),
            &message,
            &mut response,
        )
        .expect("the responder accepts the message");
        let (initiator_crypter, initiator_hash) = initiator
            .process_response(&response)
            .expect("the initiator accepts the response");
        (initiator_crypter, initiator_hash, responder, responder_hash)
    }

    #[test]
    fn nk_initial_message_mixes_the_peer_key_then_the_ephemeral_key() {
        let crypto = FakeCrypto::default();
        let peer = public_of(PEER_LABEL);
        let mut initiator =
            HandshakeInitiator::<FakeCrypto, FakeNoise>::new(&crypto, None, Some(&peer), None);
        take_calls();

        let message = initiator
            .build_initial_message()
            .expect("NK has a peer key");
        let ephemeral = public_of(INITIATOR_EPHEMERAL);
        assert_eq!(
            take_calls(),
            vec![
                Call::Noise(NoiseCall::Init(NoiseHandshakeType::NK)),
                Call::Noise(NoiseCall::MixHash(vec![0])),
                Call::Noise(NoiseCall::MixHash(peer.to_vec())),
                Call::Generate(INITIATOR_EPHEMERAL),
                Call::Noise(NoiseCall::MixHash(ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(ephemeral.to_vec())),
                Call::Ecdh {
                    peer: PEER_LABEL,
                    key: INITIATOR_EPHEMERAL,
                },
                Call::Noise(NoiseCall::MixKey(vec![
                    PEER_LABEL ^ INITIATOR_EPHEMERAL;
                    32
                ])),
                Call::Noise(NoiseCall::EncryptAndHash(Vec::new())),
            ]
        );
        // The message is the uncompressed ephemeral key, then the tag of the
        // empty payload.
        let (point, tag) = split_point(&message);
        assert_eq!(point, ephemeral.as_slice());
        assert_eq!(tag.len(), 16);
        assert_eq!(message.len(), P256_X962_LENGTH + 16);
    }

    #[test]
    fn nkpsk0_initial_message_mixes_the_psk_after_the_peer_key() {
        let crypto = FakeCrypto::default();
        let peer = public_of(PEER_LABEL);
        let mut initiator = HandshakeInitiator::<FakeCrypto, FakeNoise>::new(
            &crypto,
            Some(&PSK),
            Some(&peer),
            None,
        );
        take_calls();

        let message = initiator
            .build_initial_message()
            .expect("NKpsk0 has a peer key");
        let ephemeral = public_of(INITIATOR_EPHEMERAL);
        assert_eq!(
            take_calls(),
            vec![
                Call::Noise(NoiseCall::Init(NoiseHandshakeType::NKpsk0)),
                Call::Noise(NoiseCall::MixHash(vec![0])),
                Call::Noise(NoiseCall::MixHash(peer.to_vec())),
                Call::Noise(NoiseCall::MixKeyAndHash(PSK.to_vec())),
                Call::Generate(INITIATOR_EPHEMERAL),
                Call::Noise(NoiseCall::MixHash(ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(ephemeral.to_vec())),
                Call::Ecdh {
                    peer: PEER_LABEL,
                    key: INITIATOR_EPHEMERAL,
                },
                Call::Noise(NoiseCall::MixKey(vec![
                    PEER_LABEL ^ INITIATOR_EPHEMERAL;
                    32
                ])),
                Call::Noise(NoiseCall::EncryptAndHash(Vec::new())),
            ]
        );
        assert_eq!(message.len(), P256_X962_LENGTH + 16);
    }

    #[test]
    fn knpsk0_initial_message_uses_the_local_key_and_no_peer_ecdh() {
        let crypto = FakeCrypto::default();
        let mut initiator = HandshakeInitiator::<FakeCrypto, FakeNoise>::new(
            &crypto,
            Some(&PSK),
            None,
            Some(&IDENTITY_SEED),
        );
        // The local key is derived from the seed when the initiator is made.
        assert_eq!(take_calls(), vec![Call::KeyFromSeed(IDENTITY_SEED)]);

        let message = initiator
            .build_initial_message()
            .expect("KNpsk0 has a local key");
        let identity = public_of(IDENTITY_SEED[0]);
        let ephemeral = public_of(INITIATOR_EPHEMERAL);
        assert_eq!(
            take_calls(),
            vec![
                Call::Noise(NoiseCall::Init(NoiseHandshakeType::KNpsk0)),
                Call::Noise(NoiseCall::MixHash(vec![1])),
                Call::Noise(NoiseCall::MixHash(identity.to_vec())),
                Call::Noise(NoiseCall::MixKeyAndHash(PSK.to_vec())),
                Call::Generate(INITIATOR_EPHEMERAL),
                Call::Noise(NoiseCall::MixHash(ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(ephemeral.to_vec())),
                Call::Noise(NoiseCall::EncryptAndHash(Vec::new())),
            ]
        );
        assert_eq!(message.len(), P256_X962_LENGTH + 16);
    }

    #[test]
    fn initial_message_needs_a_peer_key_or_a_local_key() {
        let crypto = FakeCrypto::default();
        let mut neither =
            HandshakeInitiator::<FakeCrypto, FakeNoise>::new(&crypto, None, None, None);
        let mut psk_only =
            HandshakeInitiator::<FakeCrypto, FakeNoise>::new(&crypto, Some(&PSK), None, None);
        take_calls();

        assert_eq!(neither.build_initial_message(), None);
        assert_eq!(psk_only.build_initial_message(), None);
        // Neither case starts a Noise handshake.
        assert_eq!(take_calls(), Vec::new());
    }

    #[test]
    fn process_response_checks_the_size_and_the_point_before_any_key_use() {
        let crypto = FakeCrypto::default();
        let mut initiator = HandshakeInitiator::<FakeCrypto, FakeNoise>::new(
            &crypto,
            Some(&PSK),
            None,
            Some(&IDENTITY_SEED),
        );
        initiator
            .build_initial_message()
            .expect("KNpsk0 has a local key");
        take_calls();

        assert_eq!(initiator.process_response(&[4; 80]), None);
        assert_eq!(initiator.process_response(&[4; 82]), None);
        // The right size, but the first 65 bytes are not a point.
        assert_eq!(initiator.process_response(&[5; 81]), None);
        assert_eq!(take_calls(), Vec::new());
    }

    #[test]
    fn nk_response_mixes_in_the_order_the_initiator_expects() {
        let crypto = FakeCrypto::default();
        let peer = public_of(RESPONDER_LABEL);
        let mut initiator =
            HandshakeInitiator::<FakeCrypto, FakeNoise>::new(&crypto, None, Some(&peer), None);
        let message = initiator
            .build_initial_message()
            .expect("NK has a peer key");
        let responder_identity = crypto.p256_key_from_seed(&[RESPONDER_LABEL; QR_SEED_SIZE]);
        take_calls();

        let mut response = Vec::new();
        let responder = respond_to_handshake::<FakeCrypto, FakeNoise>(
            &crypto,
            None,
            responder_identity,
            None,
            &message,
            &mut response,
        );
        let initiator_ephemeral = public_of(INITIATOR_EPHEMERAL);
        let responder_ephemeral = public_of(RESPONDER_EPHEMERAL);
        let (_, ciphertext) = split_point(&message);
        assert_eq!(
            take_calls(),
            vec![
                Call::Noise(NoiseCall::Init(NoiseHandshakeType::NK)),
                Call::Noise(NoiseCall::MixHash(vec![0])),
                Call::Noise(NoiseCall::MixHash(peer.to_vec())),
                Call::Noise(NoiseCall::MixHash(initiator_ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(initiator_ephemeral.to_vec())),
                Call::Generate(RESPONDER_EPHEMERAL),
                Call::Ecdh {
                    peer: INITIATOR_EPHEMERAL,
                    key: RESPONDER_LABEL,
                },
                Call::Noise(NoiseCall::MixKey(vec![
                    INITIATOR_EPHEMERAL ^ RESPONDER_LABEL;
                    32
                ])),
                Call::Noise(NoiseCall::DecryptAndHash(ciphertext.to_vec())),
                Call::Noise(NoiseCall::MixHash(responder_ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(responder_ephemeral.to_vec())),
                Call::Ecdh {
                    peer: INITIATOR_EPHEMERAL,
                    key: RESPONDER_EPHEMERAL,
                },
                Call::Noise(NoiseCall::MixKey(vec![
                    INITIATOR_EPHEMERAL
                        ^ RESPONDER_EPHEMERAL;
                    32
                ])),
                Call::Noise(NoiseCall::EncryptAndHash(Vec::new())),
                Call::Noise(NoiseCall::TrafficKeys),
                Call::Noise(NoiseCall::HandshakeHash),
            ]
        );
        // The response is the responder's ephemeral key, then the 16-byte tag.
        assert_eq!(response.len(), RESPONSE_SIZE);
        let (point, tag) = split_point(&response);
        assert_eq!(point, responder_ephemeral.as_slice());
        assert_eq!(tag.len(), 16);
        let Some((responder_crypter, responder_hash)) = responder else {
            panic!("the responder accepts the initiator's message");
        };

        take_calls();
        let Some((initiator_crypter, initiator_hash)) = initiator.process_response(&response)
        else {
            panic!("the initiator accepts the responder's message");
        };
        let (_, response_ciphertext) = split_point(&response);
        assert_eq!(
            take_calls(),
            vec![
                Call::Ecdh {
                    peer: RESPONDER_EPHEMERAL,
                    key: INITIATOR_EPHEMERAL,
                },
                Call::Noise(NoiseCall::MixHash(responder_ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(responder_ephemeral.to_vec())),
                Call::Noise(NoiseCall::MixKey(vec![
                    RESPONDER_EPHEMERAL
                        ^ INITIATOR_EPHEMERAL;
                    32
                ])),
                Call::Noise(NoiseCall::DecryptAndHash(response_ciphertext.to_vec())),
                Call::Noise(NoiseCall::TrafficKeys),
                Call::Noise(NoiseCall::HandshakeHash),
            ]
        );
        assert_eq!(initiator_hash, responder_hash);
        assert!(initiator_crypter.is_counterparty_of_for_testing(&responder_crypter));
    }

    #[test]
    fn responder_rejects_a_truncated_message_before_any_call() {
        let crypto = FakeCrypto::default();
        let peer = public_of(PEER_LABEL);
        take_calls();

        let mut response = Vec::new();
        let result = respond_to_handshake::<FakeCrypto, FakeNoise>(
            &crypto,
            None,
            None,
            Some(&peer),
            &[4; 64],
            &mut response,
        );
        assert!(result.is_none());
        assert!(response.is_empty());
        assert_eq!(take_calls(), Vec::new());
    }

    #[test]
    fn all_three_handshakes_agree_on_the_hash_and_the_keys() {
        // NK: the initiator knows the responder's key from a pairing.
        let (initiator, initiator_hash, responder, responder_hash) = round_trip(
            None,
            Some(public_of(RESPONDER_LABEL)),
            None,
            Some([RESPONDER_LABEL; QR_SEED_SIZE]),
            None,
        );
        assert_eq!(initiator_hash, responder_hash);
        assert!(initiator.is_counterparty_of_for_testing(&responder));

        // NKpsk0: as NK, with the PSK mixed in.
        let (initiator, initiator_hash, responder, responder_hash) = round_trip(
            Some(PSK),
            Some(public_of(RESPONDER_LABEL)),
            None,
            Some([RESPONDER_LABEL; QR_SEED_SIZE]),
            None,
        );
        assert_eq!(initiator_hash, responder_hash);
        assert!(initiator.is_counterparty_of_for_testing(&responder));

        // KNpsk0: the initiator has a QR seed, and the responder knows its key.
        let (initiator, initiator_hash, responder, responder_hash) = round_trip(
            Some(PSK),
            None,
            Some(IDENTITY_SEED),
            None,
            Some(public_of(IDENTITY_SEED[0])),
        );
        assert_eq!(initiator_hash, responder_hash);
        assert!(initiator.is_counterparty_of_for_testing(&responder));
    }

    #[test]
    fn a_different_psk_is_rejected_by_the_responder() {
        let crypto = FakeCrypto::default();
        let peer = public_of(RESPONDER_LABEL);
        let mut initiator = HandshakeInitiator::<FakeCrypto, FakeNoise>::new(
            &crypto,
            Some(&PSK),
            Some(&peer),
            None,
        );
        let message = initiator
            .build_initial_message()
            .expect("NKpsk0 has a peer key");
        let identity = crypto.p256_key_from_seed(&[RESPONDER_LABEL; QR_SEED_SIZE]);
        let other_psk = [0x78; PSK_SIZE];

        let mut response = Vec::new();
        let result = respond_to_handshake::<FakeCrypto, FakeNoise>(
            &crypto,
            Some(&other_psk),
            identity,
            None,
            &message,
            &mut response,
        );
        assert!(result.is_none());
        assert!(response.is_empty());
    }

    #[test]
    fn derive_hkdf_takes_the_secret_then_the_nonce_as_salt_then_the_type() {
        let crypto = FakeCrypto::default();
        let secret = [9u8; 32];
        let nonce = [3u8; 4];
        let mut out = [0u8; 16];
        take_calls();

        derive_into(
            &crypto,
            &mut out,
            &secret,
            &nonce,
            DerivedValueType::PairedSecret,
        );
        assert_eq!(
            take_calls(),
            vec![Call::Hkdf {
                secret: secret.to_vec(),
                salt: nonce.to_vec(),
                info: 4u32.to_ne_bytes().to_vec(),
                out_len: 16,
            }]
        );
    }

    #[test]
    fn identity_key_is_derived_from_the_root_with_an_empty_salt() {
        let crypto = FakeCrypto::default();
        let root = [9u8; 32];
        let mut expected_seed = [0u8; QR_SEED_SIZE];
        crypto.hkdf_sha256(&mut expected_seed, &root, &[], &5u32.to_ne_bytes());
        take_calls();

        let key = identity_key(&crypto, &root);
        assert_eq!(
            take_calls(),
            vec![
                Call::Hkdf {
                    secret: root.to_vec(),
                    salt: Vec::new(),
                    info: 5u32.to_ne_bytes().to_vec(),
                    out_len: QR_SEED_SIZE,
                },
                Call::KeyFromSeed(expected_seed),
            ]
        );
        assert_eq!(key, expected_seed.first().map(|&label| FakeKey(label)));
    }

    #[test]
    fn derived_value_types_have_the_protocol_numbers() {
        let numbers = [
            (DerivedValueType::EidKey, 1),
            (DerivedValueType::TunnelId, 2),
            (DerivedValueType::Psk, 3),
            (DerivedValueType::PairedSecret, 4),
            (DerivedValueType::IdentityKeySeed, 5),
            (DerivedValueType::PerContactIdSecret, 6),
        ];
        for (ty, number) in numbers {
            assert_eq!(ty as u32, number);
        }
    }

    #[test]
    fn encrypt_pads_to_a_multiple_of_32_and_counts_the_padding_in_the_last_byte() {
        let crypto = FakeCrypto::default();
        for (len, padded_len) in [(0usize, 32usize), (30, 32), (31, 32), (32, 64)] {
            let mut crypter = Crypter::new([1; 32], [2; 32]);
            let mut message = vec![7u8; len];
            take_calls();

            assert!(crypter.encrypt(&crypto, &mut message));
            let mut plaintext = vec![7u8; len];
            plaintext.resize(padded_len - 1, 0);
            let zeros = u8::try_from(padded_len - len - 1).expect("at most 31 zeros");
            plaintext.push(zeros);
            assert_eq!(
                take_calls(),
                vec![Call::GcmSeal {
                    key: [2; 32],
                    nonce: [0; 12],
                    plaintext,
                }]
            );
            assert_eq!(message.len(), padded_len + 16);
        }
    }

    #[test]
    fn each_message_uses_the_next_counter_as_its_nonce() {
        let crypto = FakeCrypto::default();
        let mut crypter = Crypter::new([1; 32], [2; 32]);
        take_calls();

        for _ in 0..3 {
            let mut message = vec![1u8];
            assert!(crypter.encrypt(&crypto, &mut message));
        }
        let nonces: Vec<[u8; 12]> = take_calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::GcmSeal { nonce, .. } => Some(nonce),
                _ => None,
            })
            .collect();
        assert_eq!(nonces, vec![nonce_of(0), nonce_of(1), nonce_of(2)]);
    }

    #[test]
    fn a_refused_nonce_keeps_the_message_and_still_uses_up_the_counter() {
        let crypto = FakeCrypto::default();
        let mut crypter = Crypter::new([1; 32], [2; 32]);
        crypter.write_sequence_num = MAX_SEQUENCE + 1;
        let mut message = vec![1u8, 2];
        take_calls();

        assert!(!crypter.encrypt(&crypto, &mut message));
        assert_eq!(message, vec![1, 2]);
        assert_eq!(take_calls(), Vec::new());
        assert_eq!(crypter.write_sequence_num, MAX_SEQUENCE + 2);
    }

    #[test]
    fn decrypt_moves_the_read_counter_only_after_authentication() {
        let crypto = FakeCrypto::default();
        let mut sender = Crypter::new([1; 32], [2; 32]);
        let mut receiver = Crypter::new([2; 32], [1; 32]);
        let mut first = b"first".to_vec();
        let mut second = b"second".to_vec();
        assert!(sender.encrypt(&crypto, &mut first));
        assert!(sender.encrypt(&crypto, &mut second));
        let mut tampered = first.clone();
        if let Some(byte) = tampered.first_mut() {
            *byte ^= 1;
        }
        take_calls();

        let mut out = Vec::new();
        assert!(!receiver.decrypt(&crypto, &tampered, &mut out));
        assert_eq!(receiver.read_sequence_num, 0);
        assert!(receiver.decrypt(&crypto, &first, &mut out));
        assert_eq!(out, b"first");
        assert!(receiver.decrypt(&crypto, &second, &mut out));
        assert_eq!(out, b"second");
        assert_eq!(receiver.read_sequence_num, 2);

        let nonces: Vec<[u8; 12]> = take_calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::GcmOpen { nonce, key, .. } => {
                    assert_eq!(key, [2; 32]);
                    Some(nonce)
                }
                _ => None,
            })
            .collect();
        assert_eq!(nonces, vec![nonce_of(0), nonce_of(0), nonce_of(1)]);
    }

    #[test]
    fn decrypt_counts_bad_padding_as_read_and_refuses_an_exhausted_counter() {
        let crypto = FakeCrypto::default();
        let mut receiver = Crypter::new([1; 32], [2; 32]);
        let mut out = Vec::new();

        // The last byte claims five bytes of padding, but there is only one.
        let forged = crypto.aes256_gcm_seal(&[1; 32], &nonce_of(0), &[5]);
        assert!(!receiver.decrypt(&crypto, &forged, &mut out));
        assert_eq!(receiver.read_sequence_num, 1);
        assert!(out.is_empty());

        // An empty plaintext has no padding byte at all.
        let empty = crypto.aes256_gcm_seal(&[1; 32], &nonce_of(1), &[]);
        assert!(!receiver.decrypt(&crypto, &empty, &mut out));
        assert_eq!(receiver.read_sequence_num, 2);

        receiver.read_sequence_num = MAX_SEQUENCE + 1;
        take_calls();
        assert!(!receiver.decrypt(&crypto, &forged, &mut out));
        assert_eq!(take_calls(), Vec::new());
    }

    #[test]
    fn pairing_signature_is_an_hmac_of_the_hash_keyed_by_the_ecdh_secret() {
        let crypto = FakeCrypto::default();
        let identity = crypto
            .p256_key_from_seed(&[1; QR_SEED_SIZE])
            .expect("a key from a seed");
        let peer = public_of(PEER_LABEL);
        let hash = [0x33; 32];
        take_calls();

        let signature = calculate_pairing_signature(&crypto, &identity, &peer, &hash)
            .expect("the peer is a point");
        let secret = [PEER_LABEL ^ 1; 32];
        assert_eq!(
            take_calls(),
            vec![
                Call::Ecdh {
                    peer: PEER_LABEL,
                    key: 1,
                },
                Call::Hmac {
                    key: secret.to_vec(),
                    data: hash.to_vec(),
                },
            ]
        );
        assert_eq!(signature, crypto.hmac_sha256(&secret, &hash).to_vec());
    }

    #[test]
    fn verify_accepts_only_the_signature_for_this_hash_and_peer() {
        let crypto = FakeCrypto::default();
        let authenticator = crypto
            .p256_key_from_seed(&[0; QR_SEED_SIZE])
            .expect("a key from a seed");
        let authenticator_public = public_of(0);
        let client_seed = [1u8; QR_SEED_SIZE];
        let hash = [0x33u8; 32];
        let signature = calculate_pairing_signature(&crypto, &authenticator, &public_of(1), &hash)
            .expect("the peer is a point");

        assert!(verify_pairing_signature(
            &crypto,
            &client_seed,
            &authenticator_public,
            &hash,
            &signature
        ));

        let mut other_hash = hash;
        if let Some(byte) = other_hash.first_mut() {
            *byte ^= 1;
        }
        assert!(!verify_pairing_signature(
            &crypto,
            &client_seed,
            &authenticator_public,
            &other_hash,
            &signature
        ));

        let mut bad_signature = signature.clone();
        if let Some(byte) = bad_signature.first_mut() {
            *byte ^= 1;
        }
        assert!(!verify_pairing_signature(
            &crypto,
            &client_seed,
            &authenticator_public,
            &hash,
            &bad_signature
        ));

        let short = signature.get(..31).unwrap_or(&[]);
        assert!(!verify_pairing_signature(
            &crypto,
            &client_seed,
            &authenticator_public,
            &hash,
            short
        ));

        let mut not_a_point = authenticator_public;
        if let Some(tag) = not_a_point.first_mut() {
            *tag = 5;
        }
        assert!(!verify_pairing_signature(
            &crypto,
            &client_seed,
            &not_a_point,
            &hash,
            &signature
        ));
    }
}
