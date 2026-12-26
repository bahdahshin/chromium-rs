// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Reference implementations of SHA-1, SHA-256, SHA-384, SHA-512, HMAC, HKDF,
//! PBKDF2, AES-CBC, AES-CTR and scrypt, written from FIPS 180-4, FIPS 197,
//! SP 800-38A, RFC 2104, RFC 5869, RFC 7914 and RFC 8018. They are test code
//! only: the crate itself takes these algorithms from its
//! [`crate::primitives::Primitives`]. The C++ test vectors are checked against
//! these functions, so that the tests compare real output and not values that
//! were put into a stand-in. The AES and scrypt code is slow and is used only
//! with small inputs.
//!
//! The module exists only in the tests of this crate and with the feature
//! `reference`. Other crates turn the feature on in their `[dev-dependencies]`, and
//! use [`ReferencePrimitives`] in their tests. Never use it in other code: it is
//! slow, and does not run in constant time.
//!
//! The round constants are not typed in. They are the fractional parts of the
//! roots of the first primes (FIPS 180-4, section 4.2), and were generated from
//! those definitions.

use crate::hash::{self, HashKind};
use crate::kdf::ScryptParams;
use crate::primitives::{HashState, HmacState, Primitives};

/// SHA-256 round constants: the first 32 bits of the fractional parts of the cube
/// roots of the first 64 primes.
const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 initial hash value: the fractional parts of the square roots of the
/// first 8 primes.
const IV256: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// SHA-512 round constants: the first 64 bits of the fractional parts of the cube
/// roots of the first 80 primes.
const K512: [u64; 80] = [
    0x428a2f98d728ae22,
    0x7137449123ef65cd,
    0xb5c0fbcfec4d3b2f,
    0xe9b5dba58189dbbc,
    0x3956c25bf348b538,
    0x59f111f1b605d019,
    0x923f82a4af194f9b,
    0xab1c5ed5da6d8118,
    0xd807aa98a3030242,
    0x12835b0145706fbe,
    0x243185be4ee4b28c,
    0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f,
    0x80deb1fe3b1696b1,
    0x9bdc06a725c71235,
    0xc19bf174cf692694,
    0xe49b69c19ef14ad2,
    0xefbe4786384f25e3,
    0x0fc19dc68b8cd5b5,
    0x240ca1cc77ac9c65,
    0x2de92c6f592b0275,
    0x4a7484aa6ea6e483,
    0x5cb0a9dcbd41fbd4,
    0x76f988da831153b5,
    0x983e5152ee66dfab,
    0xa831c66d2db43210,
    0xb00327c898fb213f,
    0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2,
    0xd5a79147930aa725,
    0x06ca6351e003826f,
    0x142929670a0e6e70,
    0x27b70a8546d22ffc,
    0x2e1b21385c26c926,
    0x4d2c6dfc5ac42aed,
    0x53380d139d95b3df,
    0x650a73548baf63de,
    0x766a0abb3c77b2a8,
    0x81c2c92e47edaee6,
    0x92722c851482353b,
    0xa2bfe8a14cf10364,
    0xa81a664bbc423001,
    0xc24b8b70d0f89791,
    0xc76c51a30654be30,
    0xd192e819d6ef5218,
    0xd69906245565a910,
    0xf40e35855771202a,
    0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8,
    0x1e376c085141ab53,
    0x2748774cdf8eeb99,
    0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63,
    0x4ed8aa4ae3418acb,
    0x5b9cca4f7763e373,
    0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc,
    0x78a5636f43172f60,
    0x84c87814a1f0ab72,
    0x8cc702081a6439ec,
    0x90befffa23631e28,
    0xa4506cebde82bde9,
    0xbef9a3f7b2c67915,
    0xc67178f2e372532b,
    0xca273eceea26619c,
    0xd186b8c721c0c207,
    0xeada7dd6cde0eb1e,
    0xf57d4f7fee6ed178,
    0x06f067aa72176fba,
    0x0a637dc5a2c898a6,
    0x113f9804bef90dae,
    0x1b710b35131c471b,
    0x28db77f523047d84,
    0x32caab7b40c72493,
    0x3c9ebe0a15c9bebc,
    0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6,
    0x597f299cfc657e2a,
    0x5fcb6fab3ad6faec,
    0x6c44198c4a475817,
];

/// SHA-512 initial hash value: the fractional parts of the square roots of the
/// first 8 primes.
const IV512: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

/// SHA-384 initial hash value: the fractional parts of the square roots of primes
/// 9 to 16.
const IV384: [u64; 8] = [
    0xcbbb9d5dc1059ed8,
    0x629a292a367cd507,
    0x9159015a3070dd17,
    0x152fecd8f70e5939,
    0x67332667ffc00b31,
    0x8eb44a8768581511,
    0xdb0c2e0d64f98fa7,
    0x47b5481dbefa4fa4,
];

/// The hash functions of the reference implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alg {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Alg {
    /// The digest size in bytes.
    pub fn digest_len(self) -> usize {
        match self {
            Alg::Sha1 => 20,
            Alg::Sha256 => 32,
            Alg::Sha384 => 48,
            Alg::Sha512 => 64,
        }
    }

    /// The block size in bytes, which HMAC needs.
    fn block_len(self) -> usize {
        match self {
            Alg::Sha1 | Alg::Sha256 => 64,
            Alg::Sha384 | Alg::Sha512 => 128,
        }
    }
}

impl From<HashKind> for Alg {
    fn from(kind: HashKind) -> Self {
        match kind {
            HashKind::Sha256 => Alg::Sha256,
            HashKind::Sha384 => Alg::Sha384,
            HashKind::Sha512 => Alg::Sha512,
        }
    }
}

/// Appends the Merkle-Damgard padding: a 1 bit, zeros, then the message length
/// in bits as a big-endian integer of `len_bytes` bytes.
fn pad(data: &[u8], block_len: usize, len_bytes: usize) -> Vec<u8> {
    let mut out = data.to_vec();
    out.push(0x80);
    while !(out.len() + len_bytes).is_multiple_of(block_len) {
        out.push(0);
    }
    let bits = u128::try_from(data.len()).unwrap_or(0).wrapping_mul(8);
    let all = bits.to_be_bytes();
    out.extend_from_slice(all.get(16 - len_bytes..).unwrap_or(&all));
    out
}

fn sha1_compress(state: &mut [u32; 5], block: &[u8]) {
    let mut w = [0u32; 80];
    for (word, chunk) in w.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
            20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6),
        };
        let temp = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(k)
            .wrapping_add(*wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e]) {
        *s = s.wrapping_add(v);
    }
}

fn sha256_compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (word, chunk) in w.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (k, wi) in K256.iter().zip(w.iter()) {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(*k)
            .wrapping_add(*wi);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *s = s.wrapping_add(v);
    }
}

fn sha512_compress(state: &mut [u64; 8], block: &[u8]) {
    let mut w = [0u64; 80];
    for (word, chunk) in w.iter_mut().zip(block.chunks_exact(8)) {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(chunk);
        *word = u64::from_be_bytes(bytes);
    }
    for i in 16..80 {
        let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
        let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (k, wi) in K512.iter().zip(w.iter()) {
        let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
        let ch = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(*k)
            .wrapping_add(*wi);
        let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *s = s.wrapping_add(v);
    }
}

/// Hashes `data` with `alg`.
pub fn digest(alg: Alg, data: &[u8]) -> Vec<u8> {
    match alg {
        Alg::Sha1 => {
            let mut state = [
                0x6745_2301,
                0xEFCD_AB89,
                0x98BA_DCFE,
                0x1032_5476,
                0xC3D2_E1F0,
            ];
            for block in pad(data, 64, 8).chunks_exact(64) {
                sha1_compress(&mut state, block);
            }
            state.iter().flat_map(|w| w.to_be_bytes()).collect()
        }
        Alg::Sha256 => {
            let mut state = IV256;
            for block in pad(data, 64, 8).chunks_exact(64) {
                sha256_compress(&mut state, block);
            }
            state.iter().flat_map(|w| w.to_be_bytes()).collect()
        }
        Alg::Sha384 | Alg::Sha512 => {
            let mut state = if alg == Alg::Sha384 { IV384 } else { IV512 };
            for block in pad(data, 128, 16).chunks_exact(128) {
                sha512_compress(&mut state, block);
            }
            let all: Vec<u8> = state.iter().flat_map(|w| w.to_be_bytes()).collect();
            all.get(..alg.digest_len())
                .map(<[u8]>::to_vec)
                .unwrap_or_default()
        }
    }
}

/// HMAC (RFC 2104) with `alg`.
pub fn hmac(alg: Alg, key: &[u8], data: &[u8]) -> Vec<u8> {
    let block_len = alg.block_len();
    let mut key_block = if key.len() > block_len {
        digest(alg, key)
    } else {
        key.to_vec()
    };
    key_block.resize(block_len, 0);
    let mut inner: Vec<u8> = key_block.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(data);
    let inner_digest = digest(alg, &inner);
    let mut outer: Vec<u8> = key_block.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&inner_digest);
    digest(alg, &outer)
}

/// HKDF (RFC 5869): extract, then expand to `len` bytes. An empty salt is a
/// string of zeros as long as the digest.
pub fn hkdf(alg: Alg, secret: &[u8], salt: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let zeros = vec![0u8; alg.digest_len()];
    let salt = if salt.is_empty() { &zeros[..] } else { salt };
    let prk = hmac(alg, salt, secret);
    let mut okm = Vec::new();
    let mut previous: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while okm.len() < len {
        let mut input = previous.clone();
        input.extend_from_slice(info);
        input.push(counter);
        previous = hmac(alg, &prk, &input);
        okm.extend_from_slice(&previous);
        counter = counter.wrapping_add(1);
    }
    okm.truncate(len);
    okm
}

/// PBKDF2 (RFC 8018) with HMAC-SHA1, for `len` bytes.
pub fn pbkdf2_hmac_sha1(password: &[u8], salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut block_index = 1u32;
    while out.len() < len {
        let mut input = salt.to_vec();
        input.extend_from_slice(&block_index.to_be_bytes());
        let mut u = hmac(Alg::Sha1, password, &input);
        let mut t = u.clone();
        for _ in 1..iterations {
            u = hmac(Alg::Sha1, password, &u);
            for (acc, byte) in t.iter_mut().zip(&u) {
                *acc ^= byte;
            }
        }
        out.extend_from_slice(&t);
        block_index += 1;
    }
    out.truncate(len);
    out
}

/// PBKDF2 (RFC 8018) with HMAC-`alg`, for `len` bytes.
pub fn pbkdf2(alg: Alg, password: &[u8], salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut block_index = 1u32;
    while out.len() < len {
        let mut input = salt.to_vec();
        input.extend_from_slice(&block_index.to_be_bytes());
        let mut u = hmac(alg, password, &input);
        let mut t = u.clone();
        for _ in 1..iterations {
            u = hmac(alg, password, &u);
            for (acc, byte) in t.iter_mut().zip(&u) {
                *acc ^= byte;
            }
        }
        out.extend_from_slice(&t);
        block_index += 1;
    }
    out.truncate(len);
    out
}

/// Multiplication in GF(2^8) with the AES polynomial x^8 + x^4 + x^3 + x + 1
/// (FIPS 197, section 4.2).
fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        let high_bit = a & 0x80;
        a <<= 1;
        if high_bit != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    product
}

/// The AES S-box and its inverse. Each entry is the multiplicative inverse in
/// GF(2^8), followed by the affine map of FIPS 197, section 5.1.1.
fn aes_sboxes() -> &'static ([u8; 256], [u8; 256]) {
    static TABLES: std::sync::OnceLock<([u8; 256], [u8; 256])> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| {
        let mut sbox = [0u8; 256];
        let mut inverse = [0u8; 256];
        for x in 0..=255u8 {
            let b = (1..=255u8).find(|&y| gf_mul(x, y) == 1).unwrap_or(0);
            let s = b
                ^ b.rotate_left(1)
                ^ b.rotate_left(2)
                ^ b.rotate_left(3)
                ^ b.rotate_left(4)
                ^ 0x63;
            sbox[usize::from(x)] = s;
            inverse[usize::from(s)] = x;
        }
        (sbox, inverse)
    })
}

/// The round keys of AES for a key of 16, 24 or 32 bytes (FIPS 197, section 5.2).
/// Each round key is 16 bytes in the order of the input block.
fn aes_round_keys(key: &[u8]) -> Option<Vec<[u8; 16]>> {
    if !matches!(key.len(), 16 | 24 | 32) {
        return None;
    }
    let (sbox, _) = aes_sboxes();
    let nk = key.len() / 4;
    let rounds = nk + 6;
    let mut words: Vec<[u8; 4]> = key.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    let mut rcon = 1u8;
    for i in nk..4 * (rounds + 1) {
        let mut t = words[i - 1];
        if i % nk == 0 {
            t = [
                sbox[usize::from(t[1])] ^ rcon,
                sbox[usize::from(t[2])],
                sbox[usize::from(t[3])],
                sbox[usize::from(t[0])],
            ];
            rcon = gf_mul(rcon, 2);
        } else if nk > 6 && i % nk == 4 {
            t = t.map(|byte| sbox[usize::from(byte)]);
        }
        let previous = words[i - nk];
        words.push([
            previous[0] ^ t[0],
            previous[1] ^ t[1],
            previous[2] ^ t[2],
            previous[3] ^ t[3],
        ]);
    }
    let keys = words
        .chunks(4)
        .map(|four| {
            let mut round_key = [0u8; 16];
            for (j, word) in four.iter().enumerate() {
                round_key[4 * j..4 * j + 4].copy_from_slice(word);
            }
            round_key
        })
        .collect();
    Some(keys)
}

/// `state[r + 4c]` is row `r`, column `c`, which is the byte order of the block.
fn aes_shift_rows(state: &mut [u8; 16], inverse: bool) {
    let old = *state;
    for r in 1..4 {
        for c in 0..4 {
            let source_column = if inverse {
                (c + 4 - r) % 4
            } else {
                (c + r) % 4
            };
            state[r + 4 * c] = old[r + 4 * source_column];
        }
    }
}

fn aes_mix_columns(state: &mut [u8; 16], inverse: bool) {
    const FORWARD: [[u8; 4]; 4] = [[2, 3, 1, 1], [1, 2, 3, 1], [1, 1, 2, 3], [3, 1, 1, 2]];
    const INVERSE: [[u8; 4]; 4] = [
        [14, 11, 13, 9],
        [9, 14, 11, 13],
        [13, 9, 14, 11],
        [11, 13, 9, 14],
    ];
    let matrix = if inverse { INVERSE } else { FORWARD };
    for c in 0..4 {
        let column = [
            state[4 * c],
            state[4 * c + 1],
            state[4 * c + 2],
            state[4 * c + 3],
        ];
        for (r, row) in matrix.iter().enumerate() {
            state[4 * c + r] = (0..4).fold(0u8, |acc, k| acc ^ gf_mul(row[k], column[k]));
        }
    }
}

/// The AES block cipher, encrypting or decrypting one block with the standard
/// (not the equivalent inverse) cipher of FIPS 197, section 5.
fn aes_block(round_keys: &[[u8; 16]], block: &[u8; 16], decrypt: bool) -> [u8; 16] {
    let (sbox, inverse_sbox) = aes_sboxes();
    let table = if decrypt { inverse_sbox } else { sbox };
    let rounds = round_keys.len() - 1;
    let add = |state: &mut [u8; 16], key: &[u8; 16]| {
        for (s, k) in state.iter_mut().zip(key) {
            *s ^= k;
        }
    };
    let sub = |state: &mut [u8; 16]| {
        for s in state.iter_mut() {
            *s = table[usize::from(*s)];
        }
    };
    let mut state = *block;
    if decrypt {
        add(&mut state, &round_keys[rounds]);
        for round in (1..rounds).rev() {
            aes_shift_rows(&mut state, true);
            sub(&mut state);
            add(&mut state, &round_keys[round]);
            aes_mix_columns(&mut state, true);
        }
        aes_shift_rows(&mut state, true);
        sub(&mut state);
        add(&mut state, &round_keys[0]);
    } else {
        add(&mut state, &round_keys[0]);
        for round_key in round_keys.iter().take(rounds).skip(1) {
            sub(&mut state);
            aes_shift_rows(&mut state, false);
            aes_mix_columns(&mut state, false);
            add(&mut state, round_key);
        }
        sub(&mut state);
        aes_shift_rows(&mut state, false);
        add(&mut state, &round_keys[rounds]);
    }
    state
}

/// AES-CBC with PKCS#7 padding (SP 800-38A, section 6.2). Returns `None` for a
/// key that is not 16, 24 or 32 bytes.
pub fn aes_cbc_encrypt(key: &[u8], iv: &[u8; 16], plaintext: &[u8]) -> Option<Vec<u8>> {
    let round_keys = aes_round_keys(key)?;
    let pad_len = 16 - plaintext.len() % 16;
    let mut padded = plaintext.to_vec();
    padded.extend(std::iter::repeat_n(
        u8::try_from(pad_len).unwrap_or(0),
        pad_len,
    ));
    let mut out = Vec::with_capacity(padded.len());
    let mut previous = *iv;
    for chunk in padded.chunks(16) {
        let mut block = [0u8; 16];
        for (b, (p, q)) in block.iter_mut().zip(chunk.iter().zip(previous.iter())) {
            *b = p ^ q;
        }
        previous = aes_block(&round_keys, &block, false);
        out.extend_from_slice(&previous);
    }
    Some(out)
}

/// AES-CBC decryption that removes PKCS#7 padding. Returns `None` if the key is
/// not supported, if the length is not a whole number of blocks, or if the
/// padding is not valid.
pub fn aes_cbc_decrypt(key: &[u8], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>> {
    let round_keys = aes_round_keys(key)?;
    if ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return None;
    }
    let mut out = Vec::with_capacity(ciphertext.len());
    let mut previous = *iv;
    for chunk in ciphertext.chunks(16) {
        let mut block = [0u8; 16];
        block.copy_from_slice(chunk);
        let decrypted = aes_block(&round_keys, &block, true);
        for (d, p) in decrypted.iter().zip(previous.iter()) {
            out.push(d ^ p);
        }
        previous = block;
    }
    let pad_len = usize::from(*out.last()?);
    if !(1..=16).contains(&pad_len) || pad_len > out.len() {
        return None;
    }
    let body_len = out.len() - pad_len;
    if out[body_len..]
        .iter()
        .any(|&byte| usize::from(byte) != pad_len)
    {
        return None;
    }
    out.truncate(body_len);
    Some(out)
}

/// AES-CTR (SP 800-38A, section 6.5) with a 128-bit big-endian counter that
/// increments over the whole block. Returns `None` for a key that is not 16, 24
/// or 32 bytes.
pub fn aes_ctr(key: &[u8], counter: &[u8; 16], input: &[u8]) -> Option<Vec<u8>> {
    let round_keys = aes_round_keys(key)?;
    let mut block = *counter;
    let mut out = Vec::with_capacity(input.len());
    for chunk in input.chunks(16) {
        let keystream = aes_block(&round_keys, &block, false);
        for (byte, k) in chunk.iter().zip(keystream.iter()) {
            out.push(byte ^ k);
        }
        let next = u128::from_be_bytes(block).wrapping_add(1);
        block = next.to_be_bytes();
    }
    Some(out)
}

/// scrypt (RFC 7914) with `cost` as N, `block_size` as r and `parallelization`
/// as p. Returns `None` for the parameters that scrypt rejects: N must be a power
/// of two of at least 2, and r and p must not be zero. The memory limit of
/// BoringSSL is not checked here.
pub fn scrypt(
    password: &[u8],
    salt: &[u8],
    cost: u64,
    block_size: u64,
    parallelization: u64,
    len: usize,
) -> Option<Vec<u8>> {
    if cost < 2 || !cost.is_power_of_two() || block_size == 0 || parallelization == 0 {
        return None;
    }
    let r = usize::try_from(block_size).ok()?;
    let n = usize::try_from(cost).ok()?;
    let p = usize::try_from(parallelization).ok()?;
    let block_bytes = 128 * r;
    let blocks = pbkdf2(Alg::Sha256, password, salt, 1, p * block_bytes);
    let mut mixed = Vec::with_capacity(blocks.len());
    for chunk in blocks.chunks(block_bytes) {
        mixed.extend(scrypt_ro_mix(chunk, n, r));
    }
    Some(pbkdf2(Alg::Sha256, password, &mixed, 1, len))
}

/// Salsa20/8 core (RFC 7914, section 3), in place on 16 little-endian words.
fn salsa20_8(b: &mut [u32; 16]) {
    let mut x = *b;
    for _ in 0..4 {
        // Column round.
        x[4] ^= x[0].wrapping_add(x[12]).rotate_left(7);
        x[8] ^= x[4].wrapping_add(x[0]).rotate_left(9);
        x[12] ^= x[8].wrapping_add(x[4]).rotate_left(13);
        x[0] ^= x[12].wrapping_add(x[8]).rotate_left(18);
        x[9] ^= x[5].wrapping_add(x[1]).rotate_left(7);
        x[13] ^= x[9].wrapping_add(x[5]).rotate_left(9);
        x[1] ^= x[13].wrapping_add(x[9]).rotate_left(13);
        x[5] ^= x[1].wrapping_add(x[13]).rotate_left(18);
        x[14] ^= x[10].wrapping_add(x[6]).rotate_left(7);
        x[2] ^= x[14].wrapping_add(x[10]).rotate_left(9);
        x[6] ^= x[2].wrapping_add(x[14]).rotate_left(13);
        x[10] ^= x[6].wrapping_add(x[2]).rotate_left(18);
        x[3] ^= x[15].wrapping_add(x[11]).rotate_left(7);
        x[7] ^= x[3].wrapping_add(x[15]).rotate_left(9);
        x[11] ^= x[7].wrapping_add(x[3]).rotate_left(13);
        x[15] ^= x[11].wrapping_add(x[7]).rotate_left(18);
        // Row round.
        x[1] ^= x[0].wrapping_add(x[3]).rotate_left(7);
        x[2] ^= x[1].wrapping_add(x[0]).rotate_left(9);
        x[3] ^= x[2].wrapping_add(x[1]).rotate_left(13);
        x[0] ^= x[3].wrapping_add(x[2]).rotate_left(18);
        x[6] ^= x[5].wrapping_add(x[4]).rotate_left(7);
        x[7] ^= x[6].wrapping_add(x[5]).rotate_left(9);
        x[4] ^= x[7].wrapping_add(x[6]).rotate_left(13);
        x[5] ^= x[4].wrapping_add(x[7]).rotate_left(18);
        x[11] ^= x[10].wrapping_add(x[9]).rotate_left(7);
        x[8] ^= x[11].wrapping_add(x[10]).rotate_left(9);
        x[9] ^= x[8].wrapping_add(x[11]).rotate_left(13);
        x[10] ^= x[9].wrapping_add(x[8]).rotate_left(18);
        x[12] ^= x[15].wrapping_add(x[14]).rotate_left(7);
        x[13] ^= x[12].wrapping_add(x[15]).rotate_left(9);
        x[14] ^= x[13].wrapping_add(x[12]).rotate_left(13);
        x[15] ^= x[14].wrapping_add(x[13]).rotate_left(18);
    }
    for (out, add) in b.iter_mut().zip(x) {
        *out = out.wrapping_add(add);
    }
}

/// BlockMix (RFC 7914, section 4) on `2r` blocks of 16 words.
fn scrypt_block_mix(input: &[u32], r: usize) -> Vec<u32> {
    let blocks = 2 * r;
    let mut x = [0u32; 16];
    x.copy_from_slice(&input[(blocks - 1) * 16..blocks * 16]);
    let mut output = vec![0u32; input.len()];
    for i in 0..blocks {
        for (word, b) in x.iter_mut().zip(&input[i * 16..(i + 1) * 16]) {
            *word ^= b;
        }
        salsa20_8(&mut x);
        // Even blocks go to the first half, odd blocks to the second.
        let target = if i % 2 == 0 { i / 2 } else { r + i / 2 };
        output[target * 16..(target + 1) * 16].copy_from_slice(&x);
    }
    output
}

/// ROMix (RFC 7914, section 5) on one block of `128 * r` bytes.
fn scrypt_ro_mix(block: &[u8], n: usize, r: usize) -> Vec<u8> {
    let words = 32 * r;
    let mut x: Vec<u32> = block
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let mut v: Vec<Vec<u32>> = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(x.clone());
        x = scrypt_block_mix(&x, r);
    }
    for _ in 0..n {
        // Integerify: the first word of the last block, as an index modulo N.
        let index = usize::try_from(x[words - 16]).unwrap_or(0) % n;
        for (word, other) in x.iter_mut().zip(&v[index]) {
            *word ^= other;
        }
        x = scrypt_block_mix(&x, r);
    }
    x.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// [`Primitives`] for tests. Every call is made by the functions of this module.
pub struct ReferencePrimitives;

/// The hash and MAC states compute the digest with the reference
/// implementation, so the C++ vectors are checked against real digests.
struct ReferenceHash {
    kind: HashKind,
    data: Vec<u8>,
}

impl HashState for ReferenceHash {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        digest(Alg::from(self.kind), &self.data)
    }
    fn digest_size(&self) -> usize {
        hash::digest_size_for_hash_kind(self.kind)
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(ReferenceHash {
            kind: self.kind,
            data: self.data.clone(),
        })
    }
}

struct ReferenceHmac {
    kind: HashKind,
    key: Vec<u8>,
    data: Vec<u8>,
}

impl HmacState for ReferenceHmac {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        hmac(Alg::from(self.kind), &self.key, &self.data)
    }
}

impl Primitives for ReferencePrimitives {
    fn hash_start(&self, kind: HashKind) -> Box<dyn HashState> {
        Box::new(ReferenceHash {
            kind,
            data: Vec::new(),
        })
    }

    fn hmac_start(&self, kind: HashKind, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(ReferenceHmac {
            kind,
            key: key.to_vec(),
            data: Vec::new(),
        })
    }

    fn hkdf(
        &self,
        kind: HashKind,
        secret: &[u8],
        salt: &[u8],
        info: &[u8],
        out: &mut [u8],
    ) -> bool {
        let okm = hkdf(Alg::from(kind), secret, salt, info, out.len());
        out.copy_from_slice(&okm);
        true
    }

    fn pbkdf2_hmac_sha1(
        &self,
        password: &[u8],
        salt: &[u8],
        iterations: u32,
        out: &mut [u8],
    ) -> bool {
        let okm = pbkdf2_hmac_sha1(password, salt, iterations, out.len());
        out.copy_from_slice(&okm);
        true
    }

    fn scrypt(&self, password: &[u8], salt: &[u8], params: &ScryptParams, out: &mut [u8]) -> bool {
        match scrypt(
            password,
            salt,
            params.cost,
            params.block_size,
            params.parallelization,
            out.len(),
        ) {
            Some(bytes) => {
                out.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    fn aes_cbc_encrypt(&self, key: &[u8], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
        aes_cbc_encrypt(key, iv, plaintext).expect("the crate checks the key size")
    }

    fn aes_cbc_decrypt(&self, key: &[u8], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>> {
        aes_cbc_decrypt(key, iv, ciphertext)
    }

    fn aes_ctr(&self, key: &[u8], counter: &[u8; 16], input: &[u8], output: &mut [u8]) -> bool {
        match aes_ctr(key, counter, input) {
            Some(bytes) => {
                output.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    fn clear_errors(&self) {}
}
