// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/keypair.h` and `crypto/keypair.cc`: private and public keys.
//!
//! The C++ keys wrap a reference-counted `EVP_PKEY`. Here the key handle is the
//! type parameter `K` of [`PrivateKey`] and [`PublicKey`], and every call into
//! BoringSSL goes through [`KeyLibrary`], which the caller supplies. Methods that
//! use the library take it as their first argument.

use crate::check;
use crate::kem::Kem;
use crypto_s1::subtle_passkey::SubtlePassKey;

/// The algorithms that `keypair.cc` can generate and import (`EVP_PKEY_ALG`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Rsa,
    EcP256,
    EcP384,
    EcP521,
    Ed25519,
    X25519,
    MlDsa44,
    MlDsa65,
    MlDsa87,
    MlKem768,
}

/// The elliptic curves of the EC keys (`NID_X9_62_prime256v1`, `NID_secp384r1`
/// and `NID_secp521r1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    P256,
    P384,
    P521,
}

/// `EVP_PKEY_id`. `Other` is a key type that this crate does not name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyId {
    Rsa,
    Ec,
    Ed25519,
    X25519,
    MlDsa44,
    MlDsa65,
    MlDsa87,
    MlKem768,
    Other,
}

const SUPPORTED_EVP_ALGORITHMS: [Algorithm; 10] = [
    Algorithm::Rsa,
    Algorithm::EcP256,
    Algorithm::EcP384,
    Algorithm::EcP521,
    Algorithm::Ed25519,
    Algorithm::X25519,
    Algorithm::MlDsa44,
    Algorithm::MlDsa65,
    Algorithm::MlDsa87,
    Algorithm::MlKem768,
];

/// `SupportedEvpAlgorithms`: the algorithms that the import functions accept.
#[must_use]
pub fn supported_evp_algorithms() -> &'static [Algorithm] {
    &SUPPORTED_EVP_ALGORITHMS
}

/// The BoringSSL functions that the keys call.
///
/// The key handle is `Key`. Cloning it adds a reference, as `EVP_PKEY_up_ref`
/// does. Every method is one library call, or a documented part of one. A
/// method returns `None` where the C++ call returns null or 0.
pub trait KeyLibrary {
    /// An `EVP_PKEY`.
    type Key: Clone;

    /// `EVP_PKEY_id`.
    fn key_id(&self, key: &Self::Key) -> KeyId;
    /// `EVP_PKEY_get_ec_curve_nid` for an EC key. `None` for other keys.
    fn ec_curve(&self, key: &Self::Key) -> Option<Curve>;
    /// `EVP_PKEY_bits`.
    fn key_bits(&self, key: &Self::Key) -> usize;
    /// `EVP_PKEY_size`.
    fn key_size(&self, key: &Self::Key) -> usize;
    /// `EC_GROUP_order_bits` for the group of `curve`.
    fn ec_order_bits(&self, curve: Curve) -> usize;

    /// `EVP_RSA_gen` with e = 65537.
    fn generate_rsa(&self, bits: usize) -> Option<Self::Key>;
    /// `EVP_PKEY_generate_from_alg`.
    fn generate(&self, algorithm: Algorithm) -> Option<Self::Key>;
    /// `EVP_PKEY_from_private_key_info`. Fails on trailing data.
    fn private_key_info_from_bytes(
        &self,
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<Self::Key>;
    /// `EVP_PKEY_from_subject_public_key_info`. Fails on trailing data.
    fn subject_public_key_info_from_bytes(
        &self,
        input: &[u8],
        algorithms: &[Algorithm],
    ) -> Option<Self::Key>;
    /// `EVP_PKEY_from_rsa_private_key`.
    fn rsa_private_key_from_bytes(&self, input: &[u8]) -> Option<Self::Key>;
    /// `EC_KEY_parse_private_key` with the P-256 group, then
    /// `EVP_PKEY_set1_EC_KEY`. Moves `input` past the key that it parses.
    fn parse_ec_p256_private_key(&self, input: &mut &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_ec_private_scalar`.
    fn ec_private_scalar_from_bytes(&self, curve: Curve, scalar: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_raw_private_key`.
    fn raw_private_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_private_seed`.
    fn private_seed_from_bytes(&self, algorithm: Algorithm, seed: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_raw_public_key`.
    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_ec_uncompressed_point`.
    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_from_ec_compressed_point`.
    fn ec_compressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<Self::Key>;
    /// `BN_bin2bn` for `n` and `e`, then `RSA_new_public_key` and
    /// `EVP_PKEY_set1_RSA`. Both are big-endian.
    fn rsa_public_key_from_components(&self, n: &[u8], e: &[u8]) -> Option<Self::Key>;
    /// `EVP_PKEY_copy_public`.
    fn copy_public_key(&self, key: &Self::Key) -> Option<Self::Key>;

    /// `EVP_marshal_private_key`: a PKCS#8 PrivateKeyInfo.
    fn marshal_private_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_marshal_public_key`: an X.509 SubjectPublicKeyInfo.
    fn marshal_public_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_marshal_rsa_private_key`.
    fn marshal_rsa_private_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EC_KEY_marshal_private_key` with `EC_PKEY_NO_PARAMETERS |
    /// EC_PKEY_NO_PUBKEY`.
    fn marshal_ec_p256_private_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_marshal_ec_private_scalar`: the big-endian scalar.
    fn marshal_ec_private_scalar(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_marshal_ec_uncompressed_point`.
    fn marshal_ec_uncompressed_point(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_get_raw_private_key`, all of the bytes.
    fn raw_private_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_get_raw_public_key`, all of the bytes.
    fn raw_public_key(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `EVP_PKEY_get_private_seed`.
    fn private_seed(&self, key: &Self::Key) -> Option<Vec<u8>>;
    /// `BN_bn2bin` of the RSA exponent, as many bytes as `BN_num_bytes`.
    fn rsa_exponent(&self, key: &Self::Key) -> Vec<u8>;
    /// `BN_bn2bin` of the RSA modulus, as many bytes as `BN_num_bytes`.
    fn rsa_modulus(&self, key: &Self::Key) -> Vec<u8>;

    /// `ECDH_compute_key` with the public point of `theirs` and the private key
    /// `ours`. Writes `out.len()` bytes and returns true if that many were
    /// written.
    fn ecdh(&self, ours: &Self::Key, theirs: &Self::Key, out: &mut [u8]) -> bool;
    /// `X25519`. Returns false for a low-order point.
    fn x25519(&self, out: &mut [u8; 32], private_key: &[u8; 32], peer: &[u8; 32]) -> bool;

    /// `EVP_PKEY_encrypt` with RSA-OAEP and SHA-1.
    fn rsa_oaep_sha1_encrypt(&self, key: &Self::Key, plaintext: &[u8]) -> Option<Vec<u8>>;
    /// `EVP_PKEY_decrypt` with RSA-OAEP and SHA-1.
    fn rsa_oaep_sha1_decrypt(&self, key: &Self::Key, ciphertext: &[u8]) -> Option<Vec<u8>>;

    /// `EVP_KEM_secret_len`.
    fn kem_secret_len(&self, kem: Kem) -> usize;
    /// `EVP_KEM_ciphertext_len`.
    fn kem_ciphertext_len(&self, kem: Kem) -> usize;
    /// `EVP_KEM_decap`. Writes `secret.len()` bytes and returns true on success.
    fn kem_decapsulate(
        &self,
        kem: Kem,
        key: &Self::Key,
        ciphertext: &[u8],
        secret: &mut [u8],
    ) -> bool;
    /// `EVP_KEM_encap`. Writes the two buffers and returns true on success.
    fn kem_encapsulate(
        &self,
        kem: Kem,
        key: &Self::Key,
        ciphertext: &mut [u8],
        secret: &mut [u8],
    ) -> bool;

    /// `ECDSA_SIG_from_bytes`. Returns the big-endian `r` and `s` with no
    /// leading zero bytes. Fails if the DER is not exactly one signature.
    fn ecdsa_sig_from_der(&self, der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)>;
    /// `BN_bin2bn` for `r` and `s`, then `ECDSA_SIG_marshal`.
    fn ecdsa_sig_to_der(&self, r: &[u8], s: &[u8]) -> Option<Vec<u8>>;
}

/// Converts a library result that the C++ code CHECKs.
fn check_bytes<const N: usize>(bytes: Option<Vec<u8>>, what: &str) -> [u8; N] {
    let bytes = check(bytes, what);
    check(<[u8; N]>::try_from(bytes).ok(), what)
}

/// `GenerateRsa`.
fn generate_rsa<L: KeyLibrary>(lib: &L, bits: usize) -> L::Key {
    check(lib.generate_rsa(bits), "EVP_RSA_gen")
}

/// `GeneratePkey`.
fn generate_pkey<L: KeyLibrary>(lib: &L, algorithm: Algorithm) -> L::Key {
    check(lib.generate(algorithm), "EVP_PKEY_generate_from_alg")
}

/// `CBBToVector`. The library returns the bytes as a `Vec`, so this only
/// returns them.
fn cbb_to_vector(bytes: Vec<u8>) -> Vec<u8> {
    bytes
}

/// `ExportEVPPublicKey`.
fn export_evp_public_key<L: KeyLibrary>(lib: &L, key: &L::Key) -> Vec<u8> {
    cbb_to_vector(check(lib.marshal_public_key(key), "EVP_marshal_public_key"))
}

/// `EVP_PKEYFromEcPoint`. Accepts the uncompressed form, which starts with 0x04,
/// and the compressed form.
fn evp_pkey_from_ec_point<L: KeyLibrary>(lib: &L, curve: Curve, p: &[u8]) -> Option<L::Key> {
    match p.first() {
        None => None,
        Some(0x04) => lib.ec_uncompressed_point_from_bytes(curve, p),
        Some(_) => lib.ec_compressed_point_from_bytes(curve, p),
    }
}

/// `EvpToUncompressedX962Point`.
fn evp_to_uncompressed_x962_point<L: KeyLibrary>(lib: &L, key: &L::Key) -> Vec<u8> {
    check(
        lib.marshal_ec_uncompressed_point(key),
        "EVP_PKEY_marshal_ec_uncompressed_point",
    )
}

/// `EvpToRawPublicKey`.
fn evp_to_raw_public_key<L: KeyLibrary>(lib: &L, key: &L::Key) -> Vec<u8> {
    check(lib.raw_public_key(key), "EVP_PKEY_get_raw_public_key")
}

/// `EvpIsRsa2048OrGreater`.
fn evp_is_rsa2048_or_greater<L: KeyLibrary>(lib: &L, key: &L::Key) -> bool {
    lib.key_id(key) == KeyId::Rsa && lib.key_bits(key) >= 2048
}

/// `crypto::keypair::PrivateKey`. Copying it adds a reference to the key.
#[derive(Clone)]
pub struct PrivateKey<K> {
    key: K,
}

impl<K: Clone> PrivateKey<K> {
    /// `PrivateKey(bssl::UniquePtr<EVP_PKEY>, crypto::SubtlePassKey)`.
    pub fn from_evp_pkey(key: K, _pass: SubtlePassKey) -> Self {
        Self { key }
    }

    /// `PrivateKey(bssl::UniquePtr<EVP_PKEY>)`, private in C++.
    fn new(key: K) -> Self {
        Self { key }
    }

    /// `PrivateKey::key`. The key handle, for other crates that call the library.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// `PrivateKey::GenerateRsa2048`: an RSA key of 2048 bits with e = 65537.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_rsa_2048<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_rsa(lib, 2048))
    }

    /// `PrivateKey::GenerateEcP256`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_ec_p256<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::EcP256))
    }

    /// `PrivateKey::GenerateEcP384`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_ec_p384<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::EcP384))
    }

    /// `PrivateKey::GenerateEd25519`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_ed25519<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::Ed25519))
    }

    /// `PrivateKey::GenerateX25519`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_x25519<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::X25519))
    }

    /// `PrivateKey::GenerateMldsa44`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_mldsa44<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::MlDsa44))
    }

    /// `PrivateKey::GenerateMldsa65`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_mldsa65<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::MlDsa65))
    }

    /// `PrivateKey::GenerateMldsa87`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_mldsa87<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::MlDsa87))
    }

    /// `PrivateKey::GenerateMlkem768`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot generate the key.
    pub fn generate_mlkem768<L: KeyLibrary<Key = K>>(lib: &L) -> Self {
        Self::new(generate_pkey(lib, Algorithm::MlKem768))
    }

    /// `PrivateKey::FromPrivateKeyInfo`. The input is a PKCS#8 PrivateKeyInfo
    /// with no trailing data.
    pub fn from_private_key_info<L: KeyLibrary<Key = K>>(lib: &L, pki: &[u8]) -> Option<Self> {
        lib.private_key_info_from_bytes(pki, supported_evp_algorithms())
            .map(Self::new)
    }

    /// `PrivateKey::FromRSAPrivateKey`. The input is an RFC 8017 RSA key.
    pub fn from_rsa_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8]) -> Option<Self> {
        lib.rsa_private_key_from_bytes(key).map(Self::new)
    }

    /// `PrivateKey::FromEcP256PrivateKey`. The input is an RFC 5915 key, which
    /// must use up all of its bytes.
    pub fn from_ec_p256_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8]) -> Option<Self> {
        let mut cbs = key;
        let pkey = lib.parse_ec_p256_private_key(&mut cbs)?;
        if !cbs.is_empty() {
            return None;
        }
        Some(Self::new(pkey))
    }

    /// `PrivateKey::FromEcP256PrivateScalar`. The input is a big-endian scalar.
    pub fn from_ec_p256_private_scalar<L: KeyLibrary<Key = K>>(
        lib: &L,
        key: &[u8],
    ) -> Option<Self> {
        lib.ec_private_scalar_from_bytes(Curve::P256, key)
            .map(Self::new)
    }

    /// `PrivateKey::FromEd25519PrivateKey`. Every input is a valid key.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the bytes.
    pub fn from_ed25519_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8; 32]) -> Self {
        Self::new(check(
            lib.raw_private_key_from_bytes(Algorithm::Ed25519, key),
            "EVP_PKEY_from_raw_private_key",
        ))
    }

    /// `PrivateKey::FromX25519PrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the bytes.
    pub fn from_x25519_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8; 32]) -> Self {
        Self::new(check(
            lib.raw_private_key_from_bytes(Algorithm::X25519, key),
            "EVP_PKEY_from_raw_private_key",
        ))
    }

    /// `PrivateKey::FromMldsa44PrivateKey`. The input is a 32-byte seed.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the seed.
    pub fn from_mldsa44_private_key<L: KeyLibrary<Key = K>>(lib: &L, seed: &[u8; 32]) -> Self {
        Self::new(check(
            lib.private_seed_from_bytes(Algorithm::MlDsa44, seed),
            "EVP_PKEY_from_private_seed",
        ))
    }

    /// `PrivateKey::FromMldsa65PrivateKey`. The input is a 32-byte seed.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the seed.
    pub fn from_mldsa65_private_key<L: KeyLibrary<Key = K>>(lib: &L, seed: &[u8; 32]) -> Self {
        Self::new(check(
            lib.private_seed_from_bytes(Algorithm::MlDsa65, seed),
            "EVP_PKEY_from_private_seed",
        ))
    }

    /// `PrivateKey::FromMldsa87PrivateKey`. The input is a 32-byte seed.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the seed.
    pub fn from_mldsa87_private_key<L: KeyLibrary<Key = K>>(lib: &L, seed: &[u8; 32]) -> Self {
        Self::new(check(
            lib.private_seed_from_bytes(Algorithm::MlDsa87, seed),
            "EVP_PKEY_from_private_seed",
        ))
    }

    /// `PrivateKey::FromMlkem768PrivateKey`. The input is a 64-byte seed.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the seed.
    pub fn from_mlkem768_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8; 64]) -> Self {
        Self::new(check(
            lib.private_seed_from_bytes(Algorithm::MlKem768, key),
            "EVP_PKEY_from_private_seed",
        ))
    }

    /// `PrivateKey::ToPrivateKeyInfo`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot marshal the key.
    pub fn to_private_key_info<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        check(
            lib.marshal_private_key(&self.key),
            "EVP_marshal_private_key",
        )
    }

    /// `PrivateKey::ToRSAPrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not RSA.
    pub fn to_rsa_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_rsa(lib), "CHECK(IsRsa()) failed");
        check(
            lib.marshal_rsa_private_key(&self.key),
            "EVP_PKEY_marshal_rsa_private_key",
        )
    }

    /// `PrivateKey::ToEcP256PrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not P-256.
    pub fn to_ec_p256_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_ec_p256(lib), "CHECK(IsEcP256()) failed");
        check(
            lib.marshal_ec_p256_private_key(&self.key),
            "EC_KEY_marshal_private_key",
        )
    }

    /// `PrivateKey::ToEcP256PrivateScalar`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not P-256.
    pub fn to_ec_p256_private_scalar<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_ec_p256(lib), "CHECK(IsEcP256()) failed");
        check_bytes(
            lib.marshal_ec_private_scalar(&self.key),
            "EVP_PKEY_marshal_ec_private_scalar",
        )
    }

    /// `PrivateKey::ToEd25519PrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not Ed25519.
    pub fn to_ed25519_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_ed25519(lib), "CHECK(IsEd25519()) failed");
        check_bytes(
            lib.raw_private_key(&self.key),
            "EVP_PKEY_get_raw_private_key",
        )
    }

    /// `PrivateKey::ToX25519PrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not X25519.
    pub fn to_x25519_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_x25519(lib), "CHECK(IsX25519()) failed");
        check_bytes(
            lib.raw_private_key(&self.key),
            "EVP_PKEY_get_raw_private_key",
        )
    }

    /// `PrivateKey::ToMldsa44PrivateKey`. Returns the seed.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-44.
    pub fn to_mldsa44_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_mldsa44(lib), "CHECK(IsMldsa44()) failed");
        check_bytes(lib.private_seed(&self.key), "EVP_PKEY_get_private_seed")
    }

    /// `PrivateKey::ToMldsa65PrivateKey`. Returns the seed.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-65.
    pub fn to_mldsa65_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_mldsa65(lib), "CHECK(IsMldsa65()) failed");
        check_bytes(lib.private_seed(&self.key), "EVP_PKEY_get_private_seed")
    }

    /// `PrivateKey::ToMldsa87PrivateKey`. Returns the seed.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-87.
    pub fn to_mldsa87_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_mldsa87(lib), "CHECK(IsMldsa87()) failed");
        check_bytes(lib.private_seed(&self.key), "EVP_PKEY_get_private_seed")
    }

    /// `PrivateKey::ToMlkem768PrivateKey`. Returns the seed.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-KEM-768.
    pub fn to_mlkem768_private_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 64] {
        assert!(self.is_mlkem768(lib), "CHECK(IsMlkem768()) failed");
        check_bytes(lib.private_seed(&self.key), "EVP_PKEY_get_private_seed")
    }

    /// `PrivateKey::ToSubjectPublicKeyInfo`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot marshal the public key.
    pub fn to_subject_public_key_info<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        export_evp_public_key(lib, &self.key)
    }

    /// `PrivateKey::ToUncompressedX962Point`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot marshal the point.
    pub fn to_uncompressed_x962_point<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        evp_to_uncompressed_x962_point(lib, &self.key)
    }

    /// `PrivateKey::ToEd25519PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not Ed25519.
    pub fn to_ed25519_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_ed25519(lib), "CHECK(IsEd25519()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PrivateKey::ToX25519PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not X25519.
    pub fn to_x25519_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_x25519(lib), "CHECK(IsX25519()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PrivateKey::ToMldsa44PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-44.
    pub fn to_mldsa44_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa44(lib), "CHECK(IsMldsa44()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PrivateKey::ToMldsa65PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-65.
    pub fn to_mldsa65_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa65(lib), "CHECK(IsMldsa65()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PrivateKey::ToMldsa87PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-87.
    pub fn to_mldsa87_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa87(lib), "CHECK(IsMldsa87()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PrivateKey::ToMlkem768PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-KEM-768.
    pub fn to_mlkem768_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 1184] {
        assert!(self.is_mlkem768(lib), "CHECK(IsMlkem768()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PrivateKey::IsRsa`.
    pub fn is_rsa<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Rsa
    }

    /// `PrivateKey::IsEc`.
    pub fn is_ec<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Ec
    }

    /// `PrivateKey::IsEd25519`.
    pub fn is_ed25519<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Ed25519
    }

    /// `PrivateKey::IsX25519`.
    pub fn is_x25519<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::X25519
    }

    /// `PrivateKey::IsMldsa44`.
    pub fn is_mldsa44<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa44
    }

    /// `PrivateKey::IsMldsa65`.
    pub fn is_mldsa65<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa65
    }

    /// `PrivateKey::IsMldsa87`.
    pub fn is_mldsa87<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa87
    }

    /// `PrivateKey::IsMlkem768`.
    pub fn is_mlkem768<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlKem768
    }

    /// `PrivateKey::IsEcP256`.
    pub fn is_ec_p256<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P256)
    }

    /// `PrivateKey::IsEcP384`.
    pub fn is_ec_p384<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P384)
    }

    /// `PrivateKey::IsEcP521`.
    pub fn is_ec_p521<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P521)
    }

    /// `PrivateKey::IsRsa2048OrGreater`.
    pub fn is_rsa2048_or_greater<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        evp_is_rsa2048_or_greater(lib, &self.key)
    }
}

/// `crypto::keypair::PublicKey`. Copying it adds a reference to the key.
#[derive(Clone)]
pub struct PublicKey<K> {
    key: K,
}

impl<K: Clone> PublicKey<K> {
    /// `PublicKey(bssl::UniquePtr<EVP_PKEY>, crypto::SubtlePassKey)`.
    pub fn from_evp_pkey(key: K, _pass: SubtlePassKey) -> Self {
        Self { key }
    }

    /// `PublicKey(bssl::UniquePtr<EVP_PKEY>)`, private in C++.
    fn new(key: K) -> Self {
        Self { key }
    }

    /// `PublicKey::key`. The key handle, for other crates that call the library.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// `PublicKey::FromPrivateKey`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot copy the public part.
    pub fn from_private_key<L: KeyLibrary<Key = K>>(lib: &L, key: &PrivateKey<K>) -> Self {
        Self::new(check(
            lib.copy_public_key(key.key()),
            "EVP_PKEY_copy_public",
        ))
    }

    /// `PublicKey::FromSubjectPublicKeyInfo`. Fails on trailing data.
    pub fn from_subject_public_key_info<L: KeyLibrary<Key = K>>(
        lib: &L,
        spki: &[u8],
    ) -> Option<Self> {
        lib.subject_public_key_info_from_bytes(spki, supported_evp_algorithms())
            .map(Self::new)
    }

    /// `PublicKey::FromRsaPublicKeyComponents`. `n` and `e` are big-endian.
    pub fn from_rsa_public_key_components<L: KeyLibrary<Key = K>>(
        lib: &L,
        n: &[u8],
        e: &[u8],
    ) -> Option<Self> {
        lib.rsa_public_key_from_components(n, e).map(Self::new)
    }

    /// `PublicKey::FromEcP256Point`. Accepts the uncompressed and compressed forms.
    pub fn from_ec_p256_point<L: KeyLibrary<Key = K>>(lib: &L, p: &[u8]) -> Option<Self> {
        evp_pkey_from_ec_point(lib, Curve::P256, p).map(Self::new)
    }

    /// `PublicKey::FromEcP384Point`. Accepts the uncompressed and compressed forms.
    pub fn from_ec_p384_point<L: KeyLibrary<Key = K>>(lib: &L, p: &[u8]) -> Option<Self> {
        evp_pkey_from_ec_point(lib, Curve::P384, p).map(Self::new)
    }

    /// `PublicKey::FromEcP521Point`. Accepts the uncompressed and compressed forms.
    pub fn from_ec_p521_point<L: KeyLibrary<Key = K>>(lib: &L, p: &[u8]) -> Option<Self> {
        evp_pkey_from_ec_point(lib, Curve::P521, p).map(Self::new)
    }

    /// `PublicKey::FromEd25519PublicKey`. Every input is a valid key.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the bytes.
    pub fn from_ed25519_public_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8; 32]) -> Self {
        Self::new(check(
            lib.raw_public_key_from_bytes(Algorithm::Ed25519, key),
            "EVP_PKEY_from_raw_public_key",
        ))
    }

    /// `PublicKey::FromX25519PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the library rejects the bytes.
    pub fn from_x25519_public_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8; 32]) -> Self {
        Self::new(check(
            lib.raw_public_key_from_bytes(Algorithm::X25519, key),
            "EVP_PKEY_from_raw_public_key",
        ))
    }

    /// `PublicKey::FromMldsa44PublicKey`. The input is an RFC 9881 raw key.
    pub fn from_mldsa44_public_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8]) -> Option<Self> {
        lib.raw_public_key_from_bytes(Algorithm::MlDsa44, key)
            .map(Self::new)
    }

    /// `PublicKey::FromMldsa65PublicKey`. The input is an RFC 9881 raw key.
    pub fn from_mldsa65_public_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8]) -> Option<Self> {
        lib.raw_public_key_from_bytes(Algorithm::MlDsa65, key)
            .map(Self::new)
    }

    /// `PublicKey::FromMldsa87PublicKey`. The input is an RFC 9881 raw key.
    pub fn from_mldsa87_public_key<L: KeyLibrary<Key = K>>(lib: &L, key: &[u8]) -> Option<Self> {
        lib.raw_public_key_from_bytes(Algorithm::MlDsa87, key)
            .map(Self::new)
    }

    /// `PublicKey::FromMlkem768PublicKey`.
    pub fn from_mlkem768_public_key<L: KeyLibrary<Key = K>>(
        lib: &L,
        key: &[u8; 1184],
    ) -> Option<Self> {
        lib.raw_public_key_from_bytes(Algorithm::MlKem768, key)
            .map(Self::new)
    }

    /// `PublicKey::ToSubjectPublicKeyInfo`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot marshal the key.
    pub fn to_subject_public_key_info<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        export_evp_public_key(lib, &self.key)
    }

    /// `PublicKey::ToUncompressedX962Point`.
    ///
    /// # Panics
    ///
    /// Panics if the library cannot marshal the point.
    pub fn to_uncompressed_x962_point<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        evp_to_uncompressed_x962_point(lib, &self.key)
    }

    /// `PublicKey::ToEd25519PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not Ed25519.
    pub fn to_ed25519_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_ed25519(lib), "CHECK(IsEd25519()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PublicKey::ToX25519PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not X25519.
    pub fn to_x25519_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 32] {
        assert!(self.is_x25519(lib), "CHECK(IsX25519()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PublicKey::ToMldsa44PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-44.
    pub fn to_mldsa44_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa44(lib), "CHECK(IsMldsa44()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PublicKey::ToMldsa65PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-65.
    pub fn to_mldsa65_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa65(lib), "CHECK(IsMldsa65()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PublicKey::ToMldsa87PublicKey`: the RFC 9881 raw public key.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-DSA-87.
    pub fn to_mldsa87_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_mldsa87(lib), "CHECK(IsMldsa87()) failed");
        evp_to_raw_public_key(lib, &self.key)
    }

    /// `PublicKey::ToMlkem768PublicKey`.
    ///
    /// # Panics
    ///
    /// Panics if the key is not ML-KEM-768.
    pub fn to_mlkem768_public_key<L: KeyLibrary<Key = K>>(&self, lib: &L) -> [u8; 1184] {
        assert!(self.is_mlkem768(lib), "CHECK(IsMlkem768()) failed");
        check_bytes(lib.raw_public_key(&self.key), "EVP_PKEY_get_raw_public_key")
    }

    /// `PublicKey::GetRsaExponent`: the big-endian e, without leading zeros.
    ///
    /// # Panics
    ///
    /// Panics if the key is not RSA.
    pub fn get_rsa_exponent<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_rsa(lib), "CHECK(IsRsa()) failed");
        lib.rsa_exponent(&self.key)
    }

    /// `PublicKey::GetRsaModulus`: the big-endian n, without leading zeros.
    ///
    /// # Panics
    ///
    /// Panics if the key is not RSA.
    pub fn get_rsa_modulus<L: KeyLibrary<Key = K>>(&self, lib: &L) -> Vec<u8> {
        assert!(self.is_rsa(lib), "CHECK(IsRsa()) failed");
        lib.rsa_modulus(&self.key)
    }

    /// `PublicKey::IsRsa`.
    pub fn is_rsa<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Rsa
    }

    /// `PublicKey::IsEc`.
    pub fn is_ec<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Ec
    }

    /// `PublicKey::IsEd25519`.
    pub fn is_ed25519<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::Ed25519
    }

    /// `PublicKey::IsX25519`.
    pub fn is_x25519<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::X25519
    }

    /// `PublicKey::IsMldsa44`.
    pub fn is_mldsa44<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa44
    }

    /// `PublicKey::IsMldsa65`.
    pub fn is_mldsa65<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa65
    }

    /// `PublicKey::IsMldsa87`.
    pub fn is_mldsa87<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlDsa87
    }

    /// `PublicKey::IsMlkem768`.
    pub fn is_mlkem768<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.key_id(&self.key) == KeyId::MlKem768
    }

    /// `PublicKey::IsEcP256`.
    pub fn is_ec_p256<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P256)
    }

    /// `PublicKey::IsEcP384`.
    pub fn is_ec_p384<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P384)
    }

    /// `PublicKey::IsEcP521`.
    pub fn is_ec_p521<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        lib.ec_curve(&self.key) == Some(Curve::P521)
    }

    /// `PublicKey::IsRsa2048OrGreater`.
    pub fn is_rsa2048_or_greater<L: KeyLibrary<Key = K>>(&self, lib: &L) -> bool {
        evp_is_rsa2048_or_greater(lib, &self.key)
    }
}

#[cfg(test)]
mod tests;
