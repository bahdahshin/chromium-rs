// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `message_encrypter`, with a test-only key library.
//!
//! The library is not BoringSSL. X25519 is a test-only scalar multiplication on
//! Curve25519, checked by one public key computed with an outside library.
//! AES-128-CTR-HMAC-SHA256 is built from the reference AES-CTR and HMAC of
//! `crypto_s1`.
//!
//! The MAC layout of the test AEAD is not BoringSSL's: BoringSSL's layout is not
//! in the tree, and the tag of the C++ known-gold message did not verify with
//! the layouts tried. So the two C++ tests that decrypt that message are not
//! ported. See the "Tests not ported" section of lib.rs.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use chromium_proto::components::encrypted_messages::encrypted_message::EncryptedMessage;
use crypto_s1::reference::{aes_ctr, hmac, Alg, ReferencePrimitives};
use crypto_s2::aead::{AeadLibrary, Algorithm as AeadAlgorithm};
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary, PrivateKey};

use super::{decrypt_message_for_testing, encrypt_serialized_message};

/// The key of [`TestLibrary`]: an X25519 private key or an X25519 public key.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TestKey {
    Private([u8; 32]),
    Public([u8; 32]),
}

/// A [`KeyLibrary`] that has X25519 and nothing else. Every other method returns
/// the failure value of its C++ function.
#[derive(Debug, Default)]
struct TestLibrary;

/// The base point of Curve25519.
const BASE_POINT: [u8; 32] = {
    let mut p = [0u8; 32];
    p[0] = 9;
    p
};

/// Returns 32 bytes that differ on each call.
fn random_bytes_32() -> [u8; 32] {
    let mut out = [0u8; 32];
    for chunk in out.chunks_mut(8) {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(chunk.len() as u64);
        let value = hasher.finish().to_le_bytes();
        chunk.copy_from_slice(&value[..chunk.len()]);
    }
    out
}

impl KeyLibrary for TestLibrary {
    type Key = TestKey;

    fn key_id(&self, key: &TestKey) -> KeyId {
        match key {
            TestKey::Private(_) | TestKey::Public(_) => KeyId::X25519,
        }
    }

    fn ec_curve(&self, _key: &TestKey) -> Option<Curve> {
        None
    }

    fn key_bits(&self, _key: &TestKey) -> usize {
        256
    }

    fn key_size(&self, _key: &TestKey) -> usize {
        32
    }

    fn ec_order_bits(&self, _curve: Curve) -> usize {
        0
    }

    fn generate_rsa(&self, _bits: usize) -> Option<TestKey> {
        None
    }

    fn generate(&self, algorithm: Algorithm) -> Option<TestKey> {
        match algorithm {
            Algorithm::X25519 => Some(TestKey::Private(random_bytes_32())),
            _ => None,
        }
    }

    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<TestKey> {
        None
    }

    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<TestKey> {
        None
    }

    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<TestKey> {
        None
    }

    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<TestKey> {
        None
    }

    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<TestKey> {
        None
    }

    fn raw_private_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<TestKey> {
        match (algorithm, <[u8; 32]>::try_from(raw)) {
            (Algorithm::X25519, Ok(key)) => Some(TestKey::Private(key)),
            _ => None,
        }
    }

    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<TestKey> {
        None
    }

    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<TestKey> {
        match (algorithm, <[u8; 32]>::try_from(raw)) {
            (Algorithm::X25519, Ok(key)) => Some(TestKey::Public(key)),
            _ => None,
        }
    }

    fn ec_uncompressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<TestKey> {
        None
    }

    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<TestKey> {
        None
    }

    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<TestKey> {
        None
    }

    fn copy_public_key(&self, key: &TestKey) -> Option<TestKey> {
        Some(TestKey::Public(self.raw_public_key(key)?.try_into().ok()?))
    }

    fn marshal_private_key(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_public_key(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_rsa_private_key(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_p256_private_key(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_private_scalar(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_ec_uncompressed_point(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn raw_private_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        match key {
            TestKey::Private(private) => Some(private.to_vec()),
            TestKey::Public(_) => None,
        }
    }

    fn raw_public_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        match key {
            TestKey::Private(private) => Some(scalarmult(private, &BASE_POINT).to_vec()),
            TestKey::Public(public) => Some(public.to_vec()),
        }
    }

    fn private_seed(&self, _key: &TestKey) -> Option<Vec<u8>> {
        None
    }

    fn rsa_exponent(&self, _key: &TestKey) -> Vec<u8> {
        Vec::new()
    }

    fn rsa_modulus(&self, _key: &TestKey) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &TestKey, _theirs: &TestKey, _out: &mut [u8]) -> bool {
        false
    }

    fn x25519(&self, out: &mut [u8; 32], private_key: &[u8; 32], peer: &[u8; 32]) -> bool {
        *out = scalarmult(private_key, peer);
        // BoringSSL's X25519 fails where the shared secret is all zeros.
        out.iter().any(|&byte| byte != 0)
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &TestKey, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn rsa_oaep_sha1_decrypt(&self, _key: &TestKey, _ciphertext: &[u8]) -> Option<Vec<u8>> {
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
        _key: &TestKey,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &TestKey,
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

// X25519 (RFC 7748) as a test-only scalar multiplication, with the field
// arithmetic of TweetNaCl: 16 limbs of 16 bits in an i64.

type Gf = [i64; 16];

const GF0: Gf = [0; 16];
const GF1: Gf = {
    let mut g = [0i64; 16];
    g[0] = 1;
    g
};
const GF_121665: Gf = {
    let mut g = [0i64; 16];
    g[0] = 0xDB41;
    g[1] = 1;
    g
};

fn car25519(o: &mut Gf) {
    for i in 0..16 {
        o[i] += 1 << 16;
        let c = o[i] >> 16;
        if i < 15 {
            o[i + 1] += c - 1;
        } else {
            o[0] += 38 * (c - 1);
        }
        o[i] -= c << 16;
    }
}

/// Swaps `p` and `q` if `b` is 1.
fn sel25519(p: &mut Gf, q: &mut Gf, b: i64) {
    let mask = -b;
    for i in 0..16 {
        let t = mask & (p[i] ^ q[i]);
        p[i] ^= t;
        q[i] ^= t;
    }
}

fn pack25519(n: &Gf) -> [u8; 32] {
    let mut t = *n;
    car25519(&mut t);
    car25519(&mut t);
    car25519(&mut t);
    for _ in 0..2 {
        let mut m = [0i64; 16];
        m[0] = t[0] - 0xffed;
        for i in 1..15 {
            m[i] = t[i] - 0xffff - ((m[i - 1] >> 16) & 1);
            m[i - 1] &= 0xffff;
        }
        m[15] = t[15] - 0x7fff - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xffff;
        sel25519(&mut t, &mut m, 1 - b);
    }
    let mut o = [0u8; 32];
    for i in 0..16 {
        o[2 * i] = (t[i] & 0xff) as u8;
        o[2 * i + 1] = (t[i] >> 8) as u8;
    }
    o
}

fn unpack25519(n: &[u8; 32]) -> Gf {
    let mut o = GF0;
    for i in 0..16 {
        o[i] = i64::from(n[2 * i]) + (i64::from(n[2 * i + 1]) << 8);
    }
    o[15] &= 0x7fff;
    o
}

fn add(a: &Gf, b: &Gf) -> Gf {
    let mut o = GF0;
    for i in 0..16 {
        o[i] = a[i] + b[i];
    }
    o
}

fn sub(a: &Gf, b: &Gf) -> Gf {
    let mut o = GF0;
    for i in 0..16 {
        o[i] = a[i] - b[i];
    }
    o
}

fn mul(a: &Gf, b: &Gf) -> Gf {
    let mut t = [0i64; 31];
    for i in 0..16 {
        for j in 0..16 {
            t[i + j] += a[i] * b[j];
        }
    }
    for i in 0..15 {
        t[i] += 38 * t[i + 16];
    }
    let mut o = GF0;
    o.copy_from_slice(&t[..16]);
    car25519(&mut o);
    car25519(&mut o);
    o
}

fn square(a: &Gf) -> Gf {
    mul(a, a)
}

fn inv25519(i: &Gf) -> Gf {
    let mut c = *i;
    for a in (0..=253).rev() {
        c = square(&c);
        if a != 2 && a != 4 {
            c = mul(&c, i);
        }
    }
    c
}

/// X25519: the u-coordinate of `scalar` times the point `point`.
fn scalarmult(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    let mut z = *scalar;
    z[31] = (scalar[31] & 127) | 64;
    z[0] &= 248;

    let x = unpack25519(point);
    let mut a = GF1;
    let mut b = x;
    let mut c = GF0;
    let mut d = GF1;
    for i in (0..=254).rev() {
        let r = i64::from((z[i >> 3] >> (i & 7)) & 1);
        sel25519(&mut a, &mut b, r);
        sel25519(&mut c, &mut d, r);
        let e = add(&a, &c);
        a = sub(&a, &c);
        c = add(&b, &d);
        b = sub(&b, &d);
        d = square(&e);
        let f = square(&a);
        a = mul(&c, &a);
        c = mul(&b, &e);
        let e = add(&a, &c);
        a = sub(&a, &c);
        b = square(&a);
        c = sub(&d, &f);
        a = mul(&c, &GF_121665);
        a = add(&a, &d);
        c = mul(&c, &a);
        a = mul(&d, &f);
        d = mul(&b, &x);
        b = square(&e);
        sel25519(&mut a, &mut b, r);
        sel25519(&mut c, &mut d, r);
    }
    let inverse = inv25519(&c);
    pack25519(&mul(&a, &inverse))
}

/// AES-128-CTR-HMAC-SHA256 as a test-only [`AeadLibrary`]. The key is the AES
/// key (16 bytes) and then the HMAC key (32 bytes). The tag is the HMAC of the
/// associated data, the nonce, the ciphertext and the 8-byte length of the
/// associated data, and it is 32 bytes long. The counter block is the 12-byte
/// nonce and a 32-bit counter that starts at 0. The AES-CTR keystream of this
/// layout is the one that decrypts the C++ known-gold message; the MAC part is
/// not checked against it.
struct TestAeadLibrary;

/// The key length of AES-128-CTR-HMAC-SHA256: a 16-byte AES key and a 32-byte
/// HMAC key.
const AEAD_KEY_LEN: usize = 48;
/// The tag length of AES-128-CTR-HMAC-SHA256.
const AEAD_TAG_LEN: usize = 32;
/// The nonce length of AES-128-CTR-HMAC-SHA256.
const AEAD_NONCE_LEN: usize = 12;

fn aead_counter_block(nonce: &[u8]) -> [u8; 16] {
    let mut counter = [0u8; 16];
    counter[..AEAD_NONCE_LEN].copy_from_slice(nonce);
    counter
}

fn aead_tag(mac_key: &[u8], nonce: &[u8], ciphertext: &[u8], associated_data: &[u8]) -> Vec<u8> {
    let mut input = Vec::new();
    input.extend_from_slice(associated_data);
    input.extend_from_slice(nonce);
    input.extend_from_slice(ciphertext);
    input.extend_from_slice(&(associated_data.len() as u64).to_be_bytes());
    hmac(Alg::Sha256, mac_key, &input)
}

impl AeadLibrary for TestAeadLibrary {
    type Context = Vec<u8>;

    fn key_length(&self, _algorithm: AeadAlgorithm) -> usize {
        AEAD_KEY_LEN
    }

    fn nonce_length(&self, _algorithm: AeadAlgorithm) -> usize {
        AEAD_NONCE_LEN
    }

    fn max_overhead(&self, _algorithm: AeadAlgorithm) -> usize {
        AEAD_TAG_LEN
    }

    fn init(&self, _algorithm: AeadAlgorithm, key: &[u8]) -> Option<Vec<u8>> {
        (key.len() == AEAD_KEY_LEN).then(|| key.to_vec())
    }

    fn seal(
        &self,
        ctx: &Vec<u8>,
        nonce: &[u8],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        if nonce.len() != AEAD_NONCE_LEN {
            return None;
        }
        let (aes_key, mac_key) = ctx.split_at(16);
        let ciphertext = aes_ctr(aes_key, &aead_counter_block(nonce), plaintext)?;
        let tag = aead_tag(mac_key, nonce, &ciphertext, additional_data);
        let mut out = ciphertext;
        out.extend_from_slice(&tag);
        Some(out)
    }

    fn open(
        &self,
        ctx: &Vec<u8>,
        nonce: &[u8],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        if nonce.len() != AEAD_NONCE_LEN || ciphertext.len() < AEAD_TAG_LEN {
            return None;
        }
        let (aes_key, mac_key) = ctx.split_at(16);
        let (body, tag) = ciphertext.split_at(ciphertext.len() - AEAD_TAG_LEN);
        if aead_tag(mac_key, nonce, body, additional_data) != tag {
            return None;
        }
        aes_ctr(aes_key, &aead_counter_block(nonce), body)
    }
}

/// The library that the tests use: X25519 with [`TestLibrary`], and the AEAD
/// with [`TestAeadLibrary`].
struct Library {
    keys: TestLibrary,
    aead: TestAeadLibrary,
}

impl Library {
    fn new() -> Self {
        Self {
            keys: TestLibrary,
            aead: TestAeadLibrary,
        }
    }
}

// The trait bounds of `encrypt_serialized_message` are `KeyLibrary +
// AeadLibrary` on one type. These two impls delegate, so that one value has
// both, with the same method names kept apart.
impl KeyLibrary for Library {
    type Key = TestKey;
    fn key_id(&self, key: &TestKey) -> KeyId {
        self.keys.key_id(key)
    }
    fn ec_curve(&self, key: &TestKey) -> Option<Curve> {
        self.keys.ec_curve(key)
    }
    fn key_bits(&self, key: &TestKey) -> usize {
        self.keys.key_bits(key)
    }
    fn key_size(&self, key: &TestKey) -> usize {
        self.keys.key_size(key)
    }
    fn ec_order_bits(&self, curve: Curve) -> usize {
        self.keys.ec_order_bits(curve)
    }
    fn generate_rsa(&self, bits: usize) -> Option<TestKey> {
        self.keys.generate_rsa(bits)
    }
    fn generate(&self, algorithm: Algorithm) -> Option<TestKey> {
        self.keys.generate(algorithm)
    }
    fn private_key_info_from_bytes(
        &self,
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<TestKey> {
        self.keys.private_key_info_from_bytes(input, algorithms)
    }
    fn subject_public_key_info_from_bytes(
        &self,
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<TestKey> {
        self.keys
            .subject_public_key_info_from_bytes(input, algorithms)
    }
    fn rsa_private_key_from_bytes(&self, input: &[u8]) -> Option<TestKey> {
        self.keys.rsa_private_key_from_bytes(input)
    }
    fn parse_ec_p256_private_key(&self, input: &mut &[u8]) -> Option<TestKey> {
        self.keys.parse_ec_p256_private_key(input)
    }
    fn ec_private_scalar_from_bytes(&self, curve: Curve, scalar: &[u8]) -> Option<TestKey> {
        self.keys.ec_private_scalar_from_bytes(curve, scalar)
    }
    fn raw_private_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<TestKey> {
        self.keys.raw_private_key_from_bytes(algorithm, raw)
    }
    fn private_seed_from_bytes(&self, algorithm: Algorithm, seed: &[u8]) -> Option<TestKey> {
        self.keys.private_seed_from_bytes(algorithm, seed)
    }
    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<TestKey> {
        self.keys.raw_public_key_from_bytes(algorithm, raw)
    }
    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<TestKey> {
        self.keys.ec_uncompressed_point_from_bytes(curve, point)
    }
    fn ec_compressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<TestKey> {
        self.keys.ec_compressed_point_from_bytes(curve, point)
    }
    fn rsa_public_key_from_components(&self, n: &[u8], e: &[u8]) -> Option<TestKey> {
        self.keys.rsa_public_key_from_components(n, e)
    }
    fn copy_public_key(&self, key: &TestKey) -> Option<TestKey> {
        self.keys.copy_public_key(key)
    }
    fn marshal_private_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_private_key(key)
    }
    fn marshal_public_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_public_key(key)
    }
    fn marshal_rsa_private_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_rsa_private_key(key)
    }
    fn marshal_ec_p256_private_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_ec_p256_private_key(key)
    }
    fn marshal_ec_private_scalar(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_ec_private_scalar(key)
    }
    fn marshal_ec_uncompressed_point(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.marshal_ec_uncompressed_point(key)
    }
    fn raw_private_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.raw_private_key(key)
    }
    fn raw_public_key(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.raw_public_key(key)
    }
    fn private_seed(&self, key: &TestKey) -> Option<Vec<u8>> {
        self.keys.private_seed(key)
    }
    fn rsa_exponent(&self, key: &TestKey) -> Vec<u8> {
        self.keys.rsa_exponent(key)
    }
    fn rsa_modulus(&self, key: &TestKey) -> Vec<u8> {
        self.keys.rsa_modulus(key)
    }
    fn ecdh(&self, ours: &TestKey, theirs: &TestKey, out: &mut [u8]) -> bool {
        self.keys.ecdh(ours, theirs, out)
    }
    fn x25519(&self, out: &mut [u8; 32], private_key: &[u8; 32], peer: &[u8; 32]) -> bool {
        self.keys.x25519(out, private_key, peer)
    }
    fn rsa_oaep_sha1_encrypt(&self, key: &TestKey, plaintext: &[u8]) -> Option<Vec<u8>> {
        self.keys.rsa_oaep_sha1_encrypt(key, plaintext)
    }
    fn rsa_oaep_sha1_decrypt(&self, key: &TestKey, ciphertext: &[u8]) -> Option<Vec<u8>> {
        self.keys.rsa_oaep_sha1_decrypt(key, ciphertext)
    }
    fn kem_secret_len(&self, kem: Kem) -> usize {
        self.keys.kem_secret_len(kem)
    }
    fn kem_ciphertext_len(&self, kem: Kem) -> usize {
        self.keys.kem_ciphertext_len(kem)
    }
    fn kem_decapsulate(
        &self,
        kem: Kem,
        key: &TestKey,
        ciphertext: &[u8],
        secret: &mut [u8],
    ) -> bool {
        self.keys.kem_decapsulate(kem, key, ciphertext, secret)
    }
    fn kem_encapsulate(
        &self,
        kem: Kem,
        key: &TestKey,
        ciphertext: &mut [u8],
        secret: &mut [u8],
    ) -> bool {
        self.keys.kem_encapsulate(kem, key, ciphertext, secret)
    }
    fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        self.keys.ecdsa_sig_from_der(der)
    }
    fn ecdsa_sig_to_der(&self, r: &[u8], s: &[u8]) -> Option<Vec<u8>> {
        self.keys.ecdsa_sig_to_der(r, s)
    }
}

impl AeadLibrary for Library {
    type Context = Vec<u8>;
    fn key_length(&self, algorithm: AeadAlgorithm) -> usize {
        self.aead.key_length(algorithm)
    }
    fn nonce_length(&self, algorithm: AeadAlgorithm) -> usize {
        self.aead.nonce_length(algorithm)
    }
    fn max_overhead(&self, algorithm: AeadAlgorithm) -> usize {
        self.aead.max_overhead(algorithm)
    }
    fn init(&self, algorithm: AeadAlgorithm, key: &[u8]) -> Option<Vec<u8>> {
        self.aead.init(algorithm, key)
    }
    fn seal(
        &self,
        ctx: &Vec<u8>,
        nonce: &[u8],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        self.aead.seal(ctx, nonce, plaintext, additional_data)
    }
    fn open(
        &self,
        ctx: &Vec<u8>,
        nonce: &[u8],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        self.aead.open(ctx, nonce, ciphertext, additional_data)
    }
}

#[test]
fn encrypted_message_can_be_decrypted() {
    let lib = Library::new();
    let primitives = ReferencePrimitives;
    let server_private_key = [1u8; 32];

    let server_public_key =
        PrivateKey::from_x25519_private_key(&lib, &server_private_key).to_x25519_public_key(&lib);

    let mut message = EncryptedMessage::default();
    let test_message = b"test message".to_vec();
    assert!(encrypt_serialized_message(
        &lib,
        &primitives,
        &server_public_key,
        1,
        b"encryption test",
        &test_message,
        &mut message,
    ));
    let mut decrypted_message = Vec::new();
    assert!(decrypt_message_for_testing(
        &lib,
        &primitives,
        &server_private_key,
        b"encryption test",
        &message,
        &mut decrypted_message,
    ));
    assert_eq!(decrypted_message, test_message);
}

/// The test X25519 gives the public key of the all-ones private key. The expected
/// value was computed with an X25519 library outside the source tree.
#[test]
fn test_x25519_public_key_of_all_ones() {
    let expected: [u8; 32] = [
        0xa4, 0xe0, 0x92, 0x92, 0xb6, 0x51, 0xc2, 0x78, 0xb9, 0x77, 0x2c, 0x56, 0x9f, 0x5f, 0xa9,
        0xbb, 0x13, 0xd9, 0x06, 0xb4, 0x6a, 0xb6, 0x8c, 0x9d, 0xf9, 0xdc, 0x2b, 0x44, 0x09, 0xf8,
        0xa2, 0x09,
    ];
    assert_eq!(scalarmult(&[1u8; 32], &BASE_POINT), expected);
}
