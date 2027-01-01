// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reference implementations for the tests of the GCM message cryptographer.
//!
//! BoringSSL is not in the tree, and no crate has AEAD_AES_128_GCM or P-256
//! ECDH. The tests of this module therefore use two small references, which
//! exist only in the test build:
//!
//! - [`ReferenceAes128Gcm`] is AES-128-GCM with an empty associated data, built
//!   from the AES-CTR of `crypto_s1::reference` and a GHASH over GF(2^128) as
//!   SP 800-38D defines it. The test vectors check its output.
//! - [`p256_ecdh_shared_secret`] is the ECDH of P-256 with Jacobian points and
//!   a bit-serial reduction modulo the field prime. It takes the private key
//!   as an unencrypted PKCS #8 block whose header is the one of the test keys.
//!
//! Both are slow and are not for production code.

use crypto_s1::reference::aes_ctr;
use crypto_s2::aead::{AeadLibrary, Algorithm};

/// Size of an AES-GCM tag, in bytes.
const TAG_LEN: usize = 16;

/// AES-128-GCM with empty associated data, for the tests.
pub(super) struct ReferenceAes128Gcm;

impl AeadLibrary for ReferenceAes128Gcm {
    type Context = [u8; 16];

    fn key_length(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128Gcm => 16,
            _ => 0,
        }
    }

    fn nonce_length(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128Gcm => 12,
            _ => 0,
        }
    }

    fn max_overhead(&self, algorithm: Algorithm) -> usize {
        match algorithm {
            Algorithm::Aes128Gcm => TAG_LEN,
            _ => 0,
        }
    }

    fn init(&self, algorithm: Algorithm, key: &[u8]) -> Option<Self::Context> {
        if algorithm != Algorithm::Aes128Gcm {
            return None;
        }
        <[u8; 16]>::try_from(key).ok()
    }

    fn seal(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        plaintext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        if !additional_data.is_empty() {
            return None;
        }
        let nonce: &[u8; 12] = nonce.try_into().ok()?;
        let (ciphertext, tag) = gcm_encrypt(ctx, nonce, plaintext)?;
        let mut out = ciphertext;
        out.extend_from_slice(&tag);
        Some(out)
    }

    fn open(
        &self,
        ctx: &Self::Context,
        nonce: &[u8],
        ciphertext: &[u8],
        additional_data: &[u8],
    ) -> Option<Vec<u8>> {
        if !additional_data.is_empty() || ciphertext.len() < TAG_LEN {
            return None;
        }
        let nonce: &[u8; 12] = nonce.try_into().ok()?;
        let (body, tag) = ciphertext.split_at(ciphertext.len() - TAG_LEN);
        let expected_tag = gcm_tag(ctx, nonce, body)?;
        // The tag is compared in full, and only then is the output released.
        if expected_tag.as_slice() != tag {
            return None;
        }
        aes_ctr(ctx, &inc32(&j0(nonce)), body)
    }
}

/// The pre-counter block J0 of GCM: the nonce and the counter 1.
fn j0(nonce: &[u8; 12]) -> [u8; 16] {
    let mut block = [0u8; 16];
    block[..12].copy_from_slice(nonce);
    block[15] = 1;
    block
}

/// Increments the low 32 bits of a counter block, as GCM does.
fn inc32(block: &[u8; 16]) -> [u8; 16] {
    let mut out = *block;
    let low = u32::from_be_bytes([block[12], block[13], block[14], block[15]]).wrapping_add(1);
    out[12..].copy_from_slice(&low.to_be_bytes());
    out
}

/// Encrypts with AES-CTR from J0 + 1, and returns the ciphertext and the tag.
fn gcm_encrypt(key: &[u8; 16], nonce: &[u8; 12], plaintext: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let ciphertext = aes_ctr(key, &inc32(&j0(nonce)), plaintext)?;
    let tag = gcm_tag(key, nonce, &ciphertext)?;
    Some((ciphertext, tag))
}

/// Computes the tag over `ciphertext` with no associated data.
fn gcm_tag(key: &[u8; 16], nonce: &[u8; 12], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let hash_key =
        u128::from_be_bytes(<[u8; 16]>::try_from(aes_ctr(key, &[0; 16], &[0; 16])?).ok()?);
    let mut state = 0u128;
    for chunk in ciphertext.chunks(16) {
        let mut block = [0u8; 16];
        block[..chunk.len()].copy_from_slice(chunk);
        state = gf128_mul(state ^ u128::from_be_bytes(block), hash_key);
    }
    // The length block: no associated data, then the ciphertext length in bits.
    let length_block = ((ciphertext.len() as u128) * 8).to_be_bytes();
    state = gf128_mul(state ^ u128::from_be_bytes(length_block), hash_key);
    let encrypted_j0 = aes_ctr(key, &j0(nonce), &[0; 16])?;
    let tag: Vec<u8> = encrypted_j0
        .iter()
        .zip(state.to_be_bytes())
        .map(|(a, b)| a ^ b)
        .collect();
    Some(tag)
}

/// Multiplication in GF(2^128), as in SP 800-38D, algorithm 1. The leftmost
/// bit of a block is the most significant bit of the integer.
fn gf128_mul(x: u128, y: u128) -> u128 {
    const R: u128 = 0xe1 << 120;
    let mut z = 0u128;
    let mut v = y;
    for i in 0..128 {
        if (x >> (127 - i)) & 1 == 1 {
            z ^= v;
        }
        v = if v & 1 == 1 { (v >> 1) ^ R } else { v >> 1 };
    }
    z
}

/// A 256-bit number as four little-endian 64-bit limbs.
type Limbs = [u64; 4];

/// The P-256 field prime p = 2^256 - 2^224 + 2^192 + 2^96 - 1.
const P: Limbs = [
    0xffff_ffff_ffff_ffff,
    0x0000_0000_ffff_ffff,
    0x0000_0000_0000_0000,
    0xffff_ffff_0000_0001,
];

/// The curve coefficient b of P-256.
const B: Limbs = [
    0x3bce_3c3e_27d2_604b,
    0x651d_06b0_cc53_b0f6,
    0xb3eb_bd55_7698_86bc,
    0x5ac6_35d8_aa3a_93e7,
];

/// The private-key PKCS #8 header of the test keys, up to the scalar: a
/// P-256 key with no attributes and no public key part.
const PKCS8_HEADER: [u8; 36] = [
    0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02,
    0x01, 0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07, 0x04, 0x6D, 0x30, 0x6B, 0x02,
    0x01, 0x01, 0x04, 0x20,
];

fn from_be_bytes(bytes: &[u8; 32]) -> Limbs {
    let mut limbs = [0u64; 4];
    for (i, limb) in limbs.iter_mut().enumerate() {
        let start = 32 - 8 * (i + 1);
        let mut word = [0u8; 8];
        word.copy_from_slice(&bytes[start..start + 8]);
        *limb = u64::from_be_bytes(word);
    }
    limbs
}

fn to_be_bytes(limbs: &Limbs) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, limb) in limbs.iter().enumerate() {
        let start = 32 - 8 * (i + 1);
        out[start..start + 8].copy_from_slice(&limb.to_be_bytes());
    }
    out
}

fn is_less(a: &Limbs, b: &Limbs) -> bool {
    for i in (0..4).rev() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

/// `a - b` for `a >= b`, returning the difference and the borrow.
fn sub_raw(a: &Limbs, b: &Limbs) -> (Limbs, bool) {
    let mut out = [0u64; 4];
    let mut borrow = 0u64;
    for i in 0..4 {
        let (d1, b1) = a[i].overflowing_sub(b[i]);
        let (d2, b2) = d1.overflowing_sub(borrow);
        out[i] = d2;
        borrow = u64::from(b1 || b2);
    }
    (out, borrow != 0)
}

fn add_mod(a: &Limbs, b: &Limbs) -> Limbs {
    let mut out = [0u64; 4];
    let mut carry = 0u64;
    for i in 0..4 {
        let (s1, c1) = a[i].overflowing_add(b[i]);
        let (s2, c2) = s1.overflowing_add(carry);
        out[i] = s2;
        carry = u64::from(c1 || c2);
    }
    // a + b < 2p < 2^257, so a carry out means the sum is at least p.
    if carry != 0 || !is_less(&out, &P) {
        out = sub_raw(&out, &P).0;
    }
    out
}

fn sub_mod(a: &Limbs, b: &Limbs) -> Limbs {
    let (diff, borrow) = sub_raw(a, b);
    if borrow {
        // The difference wrapped by 2^256, so adding p wraps it back into [0, p).
        let mut out = [0u64; 4];
        let mut carry = 0u64;
        for i in 0..4 {
            let (s1, c1) = diff[i].overflowing_add(P[i]);
            let (s2, c2) = s1.overflowing_add(carry);
            out[i] = s2;
            carry = u64::from(c1 || c2);
        }
        out
    } else {
        diff
    }
}

/// Reduces a 512-bit product modulo p, one bit at a time.
fn reduce_wide(t: &[u64; 8]) -> Limbs {
    // The running value stays below p, so it doubles to less than 2p + 2 and
    // needs a fifth limb.
    let mut r = [0u64; 5];
    for bit_index in (0..512).rev() {
        let bit = (t[bit_index / 64] >> (bit_index % 64)) & 1;
        let mut carry = bit;
        for limb in r.iter_mut() {
            let next_carry = *limb >> 63;
            *limb = (*limb << 1) | carry;
            carry = next_carry;
        }
        // r >= p is decided on the fifth limb and the low four limbs.
        let mut p5 = [0u64; 5];
        p5[..4].copy_from_slice(&P);
        let geq = if r[4] != 0 {
            true
        } else {
            !is_less(&[r[0], r[1], r[2], r[3]], &P)
        };
        if geq {
            let mut borrow = 0u64;
            for i in 0..5 {
                let (d1, b1) = r[i].overflowing_sub(p5[i]);
                let (d2, b2) = d1.overflowing_sub(borrow);
                r[i] = d2;
                borrow = u64::from(b1 || b2);
            }
        }
    }
    [r[0], r[1], r[2], r[3]]
}

fn mul_mod(a: &Limbs, b: &Limbs) -> Limbs {
    let mut t = [0u64; 8];
    for i in 0..4 {
        let mut carry: u128 = 0;
        for j in 0..4 {
            let cur = u128::from(t[i + j]) + u128::from(a[i]) * u128::from(b[j]) + carry;
            t[i + j] = cur as u64;
            carry = cur >> 64;
        }
        t[i + 4] = carry as u64;
    }
    reduce_wide(&t)
}

/// `a^e mod p`, for the exponent `e` given as limbs.
fn pow_mod(a: &Limbs, e: &Limbs) -> Limbs {
    let mut result: Limbs = [1, 0, 0, 0];
    for i in (0..256).rev() {
        result = mul_mod(&result, &result);
        if (e[i / 64] >> (i % 64)) & 1 == 1 {
            result = mul_mod(&result, a);
        }
    }
    result
}

fn inv_mod(a: &Limbs) -> Limbs {
    // p - 2, by Fermat's little theorem.
    let exponent: Limbs = [
        0xffff_ffff_ffff_fffd,
        0x0000_0000_ffff_ffff,
        0x0000_0000_0000_0000,
        0xffff_ffff_0000_0001,
    ];
    pow_mod(a, &exponent)
}

fn is_zero(a: &Limbs) -> bool {
    a.iter().all(|&limb| limb == 0)
}

/// A point in Jacobian coordinates (X, Y, Z), with x = X / Z^2 and y = Y / Z^3.
/// The point at infinity has Z = 0.
#[derive(Clone, Copy)]
struct Jacobian {
    x: Limbs,
    y: Limbs,
    z: Limbs,
}

impl Jacobian {
    const INFINITY: Jacobian = Jacobian {
        x: [1, 0, 0, 0],
        y: [1, 0, 0, 0],
        z: [0, 0, 0, 0],
    };

    fn from_affine(x: Limbs, y: Limbs) -> Self {
        Jacobian {
            x,
            y,
            z: [1, 0, 0, 0],
        }
    }

    /// Point doubling for a = -3 (dbl-2001-b).
    fn double(&self) -> Jacobian {
        if is_zero(&self.z) || is_zero(&self.y) {
            return Jacobian::INFINITY;
        }
        let delta = mul_mod(&self.z, &self.z);
        let gamma = mul_mod(&self.y, &self.y);
        let beta = mul_mod(&self.x, &gamma);
        let t1 = sub_mod(&self.x, &delta);
        let t2 = add_mod(&self.x, &delta);
        let t3 = mul_mod(&t1, &t2);
        let alpha = add_mod(&add_mod(&t3, &t3), &t3);
        let beta2 = add_mod(&beta, &beta);
        let beta4 = add_mod(&beta2, &beta2);
        let beta8 = add_mod(&beta4, &beta4);
        let x3 = sub_mod(&mul_mod(&alpha, &alpha), &beta8);
        let yz = add_mod(&self.y, &self.z);
        let z3 = sub_mod(&sub_mod(&mul_mod(&yz, &yz), &gamma), &delta);
        let gamma2 = mul_mod(&gamma, &gamma);
        let gamma2_2 = add_mod(&gamma2, &gamma2);
        let gamma2_4 = add_mod(&gamma2_2, &gamma2_2);
        let gamma2_8 = add_mod(&gamma2_4, &gamma2_4);
        let y3 = sub_mod(&mul_mod(&alpha, &sub_mod(&beta4, &x3)), &gamma2_8);
        Jacobian {
            x: x3,
            y: y3,
            z: z3,
        }
    }

    /// Point addition (add-2007-bl), with the doubling and infinity cases.
    fn add(&self, other: &Jacobian) -> Jacobian {
        if is_zero(&self.z) {
            return *other;
        }
        if is_zero(&other.z) {
            return *self;
        }
        let z1z1 = mul_mod(&self.z, &self.z);
        let z2z2 = mul_mod(&other.z, &other.z);
        let u1 = mul_mod(&self.x, &z2z2);
        let u2 = mul_mod(&other.x, &z1z1);
        let s1 = mul_mod(&mul_mod(&self.y, &other.z), &z2z2);
        let s2 = mul_mod(&mul_mod(&other.y, &self.z), &z1z1);
        let h = sub_mod(&u2, &u1);
        let r = sub_mod(&s2, &s1);
        if is_zero(&h) {
            return if is_zero(&r) {
                self.double()
            } else {
                Jacobian::INFINITY
            };
        }
        let r2 = add_mod(&r, &r);
        let h2 = add_mod(&h, &h);
        let i = mul_mod(&h2, &h2);
        let j = mul_mod(&h, &i);
        let v = mul_mod(&u1, &i);
        let x3 = sub_mod(&sub_mod(&mul_mod(&r2, &r2), &j), &add_mod(&v, &v));
        let s1j = mul_mod(&s1, &j);
        let y3 = sub_mod(&mul_mod(&r2, &sub_mod(&v, &x3)), &add_mod(&s1j, &s1j));
        let zsum = add_mod(&self.z, &other.z);
        let z3 = mul_mod(&sub_mod(&sub_mod(&mul_mod(&zsum, &zsum), &z1z1), &z2z2), &h);
        Jacobian {
            x: x3,
            y: y3,
            z: z3,
        }
    }

    /// The affine x coordinate, or `None` at infinity.
    fn affine_x(&self) -> Option<Limbs> {
        if is_zero(&self.z) {
            return None;
        }
        let z_inv = inv_mod(&self.z);
        let z_inv2 = mul_mod(&z_inv, &z_inv);
        Some(mul_mod(&self.x, &z_inv2))
    }
}

/// Multiplies `point` by the scalar `k`, most significant bit first.
fn scalar_mul(k: &Limbs, point: &Jacobian) -> Jacobian {
    let mut acc = Jacobian::INFINITY;
    for i in (0..256).rev() {
        acc = acc.double();
        if (k[i / 64] >> (i % 64)) & 1 == 1 {
            acc = acc.add(point);
        }
    }
    acc
}

/// Checks that an affine point satisfies y^2 = x^3 - 3x + b.
fn is_on_curve(x: &Limbs, y: &Limbs) -> bool {
    let three_x = add_mod(&add_mod(x, x), x);
    let x_cubed = mul_mod(&mul_mod(x, x), x);
    let rhs = add_mod(&sub_mod(&x_cubed, &three_x), &B);
    mul_mod(y, y) == rhs
}

/// Computes the ECDH shared secret: the x coordinate of `d * Q`, as 32 bytes.
///
/// `private_key_info` is the PKCS #8 block of the local P-256 key, and
/// `peer_public_key` is the peer's uncompressed point (0x04 || x || y). Returns
/// `None` if the key is not a P-256 key with the header of the test keys, if the
/// point is not on the curve, or if the result is the point at infinity.
pub(super) fn p256_ecdh_shared_secret(
    private_key_info: &[u8],
    peer_public_key: &[u8],
) -> Option<Vec<u8>> {
    if private_key_info.len() < 68 || private_key_info[..36] != PKCS8_HEADER {
        return None;
    }
    let scalar_bytes: [u8; 32] = private_key_info[36..68].try_into().ok()?;
    let scalar = from_be_bytes(&scalar_bytes);

    if peer_public_key.len() != 65 || peer_public_key[0] != 0x04 {
        return None;
    }
    let x_bytes: [u8; 32] = peer_public_key[1..33].try_into().ok()?;
    let y_bytes: [u8; 32] = peer_public_key[33..65].try_into().ok()?;
    let x = from_be_bytes(&x_bytes);
    let y = from_be_bytes(&y_bytes);
    // The coordinates must be reduced: less than p.
    if !is_less(&x, &P) || !is_less(&y, &P) || !is_on_curve(&x, &y) {
        return None;
    }

    let shared = scalar_mul(&scalar, &Jacobian::from_affine(x, y));
    Some(to_be_bytes(&shared.affine_x()?).to_vec())
}
